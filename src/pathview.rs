// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Trace Path > "Draw this path on a new page": a page with only the devices on the traced path, joined in order, with the
//! hop-by-hop details of the Network Checks window written underneath. Drawing it again replaces the page of the same name.

use crate::app::*;
use crate::netcheck::{ALT_COLOR_NAMES, ALT_COLORS, Route, Trace};
use crate::model::*;
use crate::vlanview::{banner, copy_device, finish_page};
use eframe::egui::{Color32, Pos2, pos2, vec2};
use std::collections::HashMap;

/// Devices in a row before the path turns back (rows alternate direction, so neighbors on the path stay neighbors on the page).
const PER_ROW: usize = 5;
/// Most devices (all paths together) drawn on one path page.
const MAX_STOPS: usize = 400;
const X_STEP: f32 = 210.0;
const Y_STEP: f32 = 170.0;

/// The page for a trace: the main path, and the other paths when given. Copies the devices (and the lines between them, in the style of the
/// lines they stand for) from the drawing; a device on more than one path is drawn once.
pub fn path_page(doc: &mut Document, trace: &Trace, with_alternates: bool, title: &str, note: &str) -> Result<Page, String> {
    if trace.stops.is_empty() {
        return Err("There is no path to draw".into());
    }
    if trace.stops.len() + trace.alternates.iter().map(|a| a.stops.len()).sum::<usize>() > MAX_STOPS {
        return Err(format!("This path is too long to draw on one page (more than {MAX_STOPS} devices); the list in the window has all of it"));
    }
    let mut routes: Vec<Route> = vec![trace.main_route()];
    if with_alternates {
        routes.extend(trace.alternates.iter().cloned());
    }
    let mut shapes: Vec<Shape> = Vec::new();
    let mut conns: Vec<Connector> = Vec::new();
    let mut copy_of: HashMap<usize, u64> = HashMap::new();
    let (x0, y0) = (130.0f32, 220.0f32);
    let mut base_row = 0usize;
    for route in &routes {
        for (i, (stop, dev)) in route.stops.iter().zip(route.devs.iter()).enumerate() {
            if copy_of.contains_key(dev) {
                continue;
            }
            let (row, col) = (base_row + i / PER_ROW, i % PER_ROW);
            let col = if (i / PER_ROW).is_multiple_of(2) { col } else { PER_ROW - 1 - col };
            let center = pos2(x0 + col as f32 * X_STEP, y0 + row as f32 * Y_STEP);
            let Some(src) = doc.pages.get(stop.page).and_then(|p| p.shape(stop.shape)).cloned() else { return Err("A device on the path is no longer in the drawing: trace it again".into()) };
            let copy = copy_device(&src, doc.alloc_id(), center);
            copy_of.insert(*dev, copy.id);
            shapes.push(copy);
        }
        base_row += route.stops.len().div_ceil(PER_ROW);
    }
    for (r, route) in routes.iter().enumerate() {
        for (i, hop) in route.hops.iter().enumerate() {
            let (Some(&a), Some(&b)) = (route.devs.get(i).and_then(|d| copy_of.get(d)), route.devs.get(i + 1).and_then(|d| copy_of.get(d))) else { continue };
            let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
            if let Some(sc) = doc.pages.get(hop.conn.0).and_then(|p| p.connector(hop.conn.1)).cloned() {
                c.style = sc.style;
                c.link_type = sc.link_type;
                if let Some((col, w, pat)) = c.link_type.map(|t| t.look()) {
                    (c.style.line, c.style.line_width, c.style.pattern) = (col, w, pat);
                }
                c.data = sc.data.clone();
                // Ports on the ends, in the order the path runs.
                let leaves_from_start = sc.from.glued_shape() == Some(route.stops[i].shape);
                (c.start_label, c.end_label) = if leaves_from_start { (sc.start_label.clone(), sc.end_label.clone()) } else { (sc.end_label.clone(), sc.start_label.clone()) };
            }
            // The other paths are drawn in their own color (named in the list underneath).
            if r > 0 {
                c.style.line = ALT_COLORS[(r - 1) % ALT_COLORS.len()];
                c.style.line_width = c.style.line_width.max(2.5);
            }
            c.end_arrow = ArrowHead::None;
            c.start_arrow = ArrowHead::None;
            // The number matches the numbered list underneath.
            c.text = if r == 0 { (i + 1).to_string() } else { format!("{}{}", (b'a' + ((r - 1) % 26) as u8) as char, i + 1) };
            conns.push(c);
        }
    }
    // The details, as in the window.
    let mut lines = vec![title.to_string(), String::new()];
    if !note.is_empty() {
        lines.push(note.to_string());
        lines.push(String::new());
    }
    if !trace.how.is_empty() {
        lines.push(trace.how.clone());
        lines.push(String::new());
    }
    for (r, route) in routes.iter().enumerate() {
        if routes.len() > 1 {
            lines.push(if r == 0 { "Main path:".to_string() } else { format!("{} {r}, {} lines (numbered {}1, {}2...):", if trace.how.starts_with("Spanning tree") { "Backup path" } else { "Other path" }, ALT_COLOR_NAMES[(r - 1) % ALT_COLOR_NAMES.len()], (b'a' + ((r - 1) % 26) as u8) as char, (b'a' + ((r - 1) % 26) as u8) as char) });
        }
        for (i, h) in route.hops.iter().enumerate() {
            lines.push(format!("{}.  {}", i + 1, h.text));
        }
        lines.push(String::new());
    }
    if let Some(s) = trace.slowest_mbps {
        lines.push(format!("Slowest link on the main path: {}", if s >= 1000.0 { format!("{} Gbit/s", (s / 1000.0 * 100.0).round() / 100.0) } else { format!("{} Mbit/s", (s * 100.0).round() / 100.0) }));
    }
    lines.push(if trace.redundant { "A second path exists that shares no link with the main one.".into() } else { "No second path: losing any link on this one cuts the two devices apart.".to_string() });
    let rows = base_row.max(1);
    let top = y0 + (rows - 1) as f32 * Y_STEP + 90.0;
    let text_h = lines.len() as f32 * 17.0 + 14.0;
    let mut details = Shape::new(doc.alloc_id(), ShapeKind::Text, Pos2::ZERO);
    details.size = vec2(1000.0, text_h);
    details.center = pos2(40.0 + details.size.x / 2.0, top + text_h / 2.0);
    details.text = lines.join("\n");
    details.style.font_size = 12.0;
    details.style.align = HAlign::Left;
    details.style.text_color = Color32::from_gray(40);
    shapes.push(details);
    shapes.push(banner(doc.alloc_id(), "Generated path view \u{2014} only the devices on the traced path. Draw it again from Trace Path to refresh; changes made on this page are replaced."));
    let size = vec2(x0 + PER_ROW as f32 * X_STEP + 60.0, top + text_h + 50.0);
    let source = doc.pages.get(trace.stops[0].page).map(|p| p.name.clone()).unwrap_or_default();
    Ok(finish_page(format!("Path ({})", short_title(title)), "path", &source, shapes, conns, size))
}

/// "Path from a to b" -> "a to b".
fn short_title(title: &str) -> String {
    title.strip_prefix("Path from ").unwrap_or(title).chars().take(60).collect()
}

impl App {
    /// The "Draw this path on a new page" button of the trace window.
    pub fn generate_path_page(&mut self) {
        let Some(trace) = self.netcheck.trace.clone() else { return };
        let from_page = self.page;
        let mut scratch = self.doc.clone();
        let page = match path_page(&mut scratch, &trace, self.net_show_alts, &self.netcheck.title, &self.netcheck.note) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        let existing = self.doc.pages.iter().position(|p| p.name == page.name && p.generated.as_ref().is_some_and(|g| g.kind == "path"));
        let idx = match existing {
            Some(i) => {
                let old = self.doc.pages[i].clone();
                self.doc.pages[i] = Page { name: old.name, theme: old.theme, header_footer: old.header_footer, title_block: old.title_block, ..page };
                i
            }
            None => {
                let mut name = page.name.clone();
                let mut k = 2;
                while self.doc.pages.iter().any(|p| p.name == name) {
                    name = format!("{} {k}", page.name);
                    k += 1;
                }
                self.doc.pages.push(Page { name, ..page });
                self.doc.pages.len() - 1
            }
        };
        self.net_pick = None;
        self.ensure_back_link(idx, from_page.min(self.doc.pages.len() - 1));
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("Path drawn on the page \"{}\"; use its Back button to return", self.doc.pages[idx].name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netcheck::{Logic, Spot};

    fn find(h: &crate::tests::ui::Harness, name: &str) -> Spot {
        for (pi, p) in h.app.doc.pages.iter().enumerate() {
            if let Some(s) = p.shapes.iter().find(|s| s.text == name) {
                return Spot { page: pi, shape: s.id };
            }
        }
        panic!("no {name}");
    }

    fn example() -> crate::tests::ui::Harness {
        let mut h = crate::tests::ui::Harness::new();
        h.app.new_from_template(crate::templates::Template::Example);
        for _ in 0..3 {
            h.frame();
        }
        h
    }

    #[test]
    fn the_trace_window_can_draw_its_path_and_the_other_paths_on_a_page_of_its_own() {
        let mut h = example();
        let (a, b) = (find(&h, "acc-a1"), find(&h, "core1"));
        h.app.netcheck.all_pages = true;
        h.app.switch_page(a.page);
        let before = h.app.doc.pages.len();
        let orig_shapes: usize = h.app.doc.pages.iter().map(|p| p.shapes.len()).sum();
        h.app.run_trace_between(a, b);
        let t = h.app.netcheck.trace.clone().expect("a path from the access switch to the core");
        assert!(t.stops.len() >= 3 && t.stops.len() == t.hops.len() + 1 && t.devs.len() == t.stops.len());
        assert!(!t.alternates.is_empty(), "the example has more than one way up");
        for alt in &t.alternates {
            assert!(alt.hops.iter().all(|x| !t.hops.iter().any(|m| m.conn == x.conn)), "alternatives share no line with the main path");
        }
        // With the other paths shown.
        h.app.net_show_alts = true;
        h.app.generate_path_page();
        assert_eq!(h.app.doc.pages.len(), before + 1);
        let made = h.app.doc.pages[h.app.page].clone();
        assert!(made.generated.as_ref().is_some_and(|g| g.kind == "path") && made.name.starts_with("Path ("), "{}", made.name);
        let devices = made.shapes.iter().filter(|s| crate::vlanview::is_device(s)).count();
        let mut unique: Vec<usize> = t.devs.clone();
        for alt in &t.alternates {
            unique.extend(alt.devs.iter().copied());
        }
        unique.sort();
        unique.dedup();
        assert_eq!(devices, unique.len(), "every device on a path once, nothing else");
        let hops = t.hops.len() + t.alternates.iter().map(|x| x.hops.len()).sum::<usize>();
        assert_eq!(made.connectors.len(), hops);
        assert!(made.connectors.iter().all(|c| c.from.glued_shape().is_some() && c.to.glued_shape().is_some()));
        let details = made.shapes.iter().find(|s| s.text.contains("1.  ")).expect("the hop list is written on the page");
        for hop in t.hops.iter().chain(t.alternates.iter().flat_map(|x| x.hops.iter())) {
            assert!(details.text.contains(&hop.text), "{}", hop.text);
        }
        assert!(made.shapes.iter().any(|s| s.page_link.is_some()), "a way back");
        // Nothing else in the drawing changed.
        let name = made.name.clone();
        let now: usize = h.app.doc.pages.iter().filter(|p| p.name != name).map(|p| p.shapes.len()).sum();
        assert_eq!(now, orig_shapes, "the drawing's own pages are untouched");
        // Drawing it again replaces the page instead of adding another.
        h.app.switch_page(a.page);
        h.app.generate_path_page();
        assert_eq!(h.app.doc.pages.len(), before + 1);
        // Without the other paths: just the main one.
        h.app.net_show_alts = false;
        h.app.generate_path_page();
        let only = &h.app.doc.pages[h.app.page];
        assert_eq!(only.connectors.len(), t.hops.len());
        assert_eq!(only.shapes.iter().filter(|s| crate::vlanview::is_device(s)).count(), t.stops.len());
        for p in 0..h.app.doc.pages.len() {
            h.app.switch_page(p);
            h.frame();
            h.frame();
        }
        h.app.find_weak_points();
        h.frame();
    }

    #[test]
    fn spanning_tree_blocks_the_loop_and_traffic_follows_the_tree() {
        let mut h = example();
        h.app.netcheck.all_pages = true;
        let (a, b) = (find(&h, "acc-a1"), find(&h, "acc-b1"));
        h.app.run_trace_between(a, b);
        let shortest = h.app.netcheck.trace.clone().unwrap();
        h.app.net_logic = Logic::SpanningTree;
        h.app.run_trace_between(a, b);
        let t = h.app.netcheck.trace.clone().expect("a path on the tree");
        assert!(t.how.starts_with("Spanning tree (flat VLAN): root bridge"), "{}", t.how);
        assert!(!t.blocked.is_empty(), "the example has loops, so some links are blocked");
        assert!(t.hops.len() >= shortest.hops.len(), "the tree path is never shorter than the shortest");
        assert!(t.hops.iter().all(|x| !t.blocked.contains(&x.conn)), "the path uses no blocked link");
        // Choosing a root: lowest priority wins whatever it is called.
        let pick = find(&h, "acc-b1");
        {
            let s = h.app.doc.pages[pick.page].shapes.iter_mut().find(|s| s.id == pick.shape).unwrap();
            s.data.push(DataField { label: "STP priority".into(), value: "4096".into() });
        }
        h.app.run_trace_between(a, b);
        let t2 = h.app.netcheck.trace.clone().unwrap();
        assert!(t2.how.contains("root bridge acc-b1") && !t2.how.contains("guessed"), "{}", t2.how);
        // The page it makes draws and survives analysis.
        h.app.generate_path_page();
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.doc.pages[h.app.page].shapes.iter().any(|s| s.text.contains("Spanning tree (flat VLAN)")));
    }
}
