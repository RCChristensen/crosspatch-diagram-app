// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The dependencies drawn as a page: Servers > Dependencies > Draw as a Page. What everything stands on is at the top (the edge router, the switches, the
//! hosts) and what stands on it below, with an arrow from each shape to what it needs. Like the VLAN view it is a generated page: drawing it again replaces it,
//! it has a Back button, and it is left out of every check (its boxes are pictures of the drawing's shapes, not devices).

use super::*;
use crate::vlanview::{banner, finish_page};
use eframe::egui::{Color32, Vec2, pos2, vec2};
use std::collections::{BTreeSet, HashMap};

/// The kind written in `Page::generated` for this page.
pub const PAGE_KIND: &str = "dependencies";
const PAGE_NAME: &str = "Dependency map";
/// Most boxes and arrows drawn on the page.
const MAX_BOXES: usize = 150;
const MAX_ARROWS: usize = 600;
const BOX: Vec2 = vec2(116.0, 44.0);
const COLUMN: f32 = 140.0;
const ROW: f32 = 120.0;

/// The page for a map: with a shape chosen (`focus`), only it, what it needs and what stops with it; otherwise everything that is part of a need.
pub fn dependency_page(doc: &mut Document, map: &DepMap, focus: Option<usize>, source: &str) -> Result<Page, String> {
    if map.is_empty() {
        return Err("There are no needs to draw yet: write some first (Depends On Selected, Depends On Line or a Depends on field)".into());
    }
    let involved = |i: usize| !map.needs[i].is_empty() || map.needs.iter().any(|n| n.contains(&i));
    let mut keep: Vec<usize> = match focus {
        Some(f) => {
            let mut set: BTreeSet<usize> = BTreeSet::from([f]);
            set.extend(map.blast_radius(f).into_iter().map(|(w, _)| w));
            set.extend(map.needs_chain(f).into_iter().map(|(w, _)| w));
            set.into_iter().collect()
        }
        None => (0..map.nodes.len()).filter(|&i| involved(i)).collect(),
    };
    let total = keep.len();
    keep.truncate(MAX_BOXES);
    let in_page: HashMap<usize, usize> = keep.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let circle: BTreeSet<usize> = map.circles().into_iter().collect();

    // Levels: 0 is what needs nothing; every shape sits one row below the lowest row of what it needs (the ends of a circle are not counted against each other).
    let mut level = vec![0usize; keep.len()];
    for _ in 0..keep.len() {
        let mut changed = false;
        for (k, &i) in keep.iter().enumerate() {
            for &b in &map.needs[i] {
                let Some(&kb) = in_page.get(&b) else { continue };
                if circle.contains(&i) && circle.contains(&b) {
                    continue;
                }
                if level[k] < level[kb] + 1 {
                    level[k] = level[kb] + 1;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let rows = level.iter().copied().max().unwrap_or(0) + 1;
    // Order inside a row: by the middle of what each needs (so lines are short and cross little), the first row by name.
    let mut x_of: Vec<f32> = vec![0.0; keep.len()];
    let mut by_row: Vec<Vec<usize>> = vec![Vec::new(); rows];
    for (k, l) in level.iter().enumerate() {
        by_row[*l].push(k);
    }
    let widest = by_row.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let page_w = (widest as f32 * COLUMN + 80.0).max(11.0 * PX_PER_INCH);
    for (r, row) in by_row.iter_mut().enumerate() {
        let middle = |k: usize| -> f32 {
            let xs: Vec<f32> = map.needs[keep[k]].iter().filter_map(|b| in_page.get(b)).map(|&kb| x_of[kb]).collect();
            if xs.is_empty() { 0.0 } else { xs.iter().sum::<f32>() / xs.len() as f32 }
        };
        if r == 0 {
            row.sort_by_key(|&k| map.name(keep[k]).to_lowercase());
        } else {
            row.sort_by(|&a, &b| middle(a).total_cmp(&middle(b)).then_with(|| map.name(keep[a]).to_lowercase().cmp(&map.name(keep[b]).to_lowercase())));
        }
        let left = (page_w - row.len() as f32 * COLUMN) / 2.0;
        for (c, &k) in row.iter().enumerate() {
            x_of[k] = left + COLUMN / 2.0 + c as f32 * COLUMN;
        }
    }

    let (mut shapes, mut conns): (Vec<Shape>, Vec<Connector>) = (Vec::new(), Vec::new());
    let mut ids: Vec<u64> = Vec::new();
    for (k, &i) in keep.iter().enumerate() {
        let node = &map.nodes[i];
        let kind = doc.pages.get(node.page).and_then(|p| p.shape(node.shape)).map(|s| (s.kind, field(s, HOSTNAME).is_some()));
        let fill = if circle.contains(&i) {
            Color32::from_rgb(0xF9, 0xD6, 0xD5)
        } else if map.network.contains(&i) || matches!(kind, Some((ShapeKind::Switch | ShapeKind::Router | ShapeKind::Firewall | ShapeKind::Cloud, _))) {
            Color32::from_rgb(0xD6, 0xE4, 0xF5)
        } else if matches!(kind, Some((ShapeKind::Container | ShapeKind::Server, _))) {
            Color32::from_rgb(0xDD, 0xF0, 0xDA)
        } else {
            Color32::from_rgb(0xFF, 0xF4, 0xD6)
        };
        let id = doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::RoundedRect, pos2(x_of[k], 200.0 + level[k] as f32 * ROW));
        s.size = BOX;
        s.text = node.name.clone();
        s.style.fill = fill;
        s.style.text_color = Color32::from_gray(30);
        if circle.contains(&i) {
            s.style.line = Color32::from_rgb(0xC6, 0x28, 0x28);
        }
        shapes.push(s);
        ids.push(id);
    }
    let implied: std::collections::HashSet<(usize, usize)> = map.implied.iter().copied().collect();
    'arrows: for (k, &i) in keep.iter().enumerate() {
        for &b in &map.needs[i] {
            let Some(&kb) = in_page.get(&b) else { continue };
            if conns.len() >= MAX_ARROWS {
                break 'arrows;
            }
            let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: ids[k] }, End::Shape { shape: ids[kb] }, Routing::Straight);
            if implied.contains(&(i, b)) {
                c.style.pattern = LinePattern::Dash;
            }
            conns.push(c);
        }
    }
    let cut = if total > keep.len() { format!(" Showing the first {MAX_BOXES} of {total} shapes.") } else { String::new() };
    let what = focus.map(|f| format!("{}, what it needs and what stops with it. ", map.name(f))).unwrap_or_default();
    shapes.push(banner(
        doc.alloc_id(),
        &format!("Dependencies: {what}an arrow goes from a shape to what it needs, so what everything stands on is at the top. Dashed arrows were worked out from the network lines; solid ones were written. Blue: network, green: hosts and servers{}.{cut}", if circle.is_empty() { "" } else { ", red: needs each other in a circle" }),
    ));
    let size = vec2(page_w, 200.0 + rows as f32 * ROW + 60.0);
    Ok(finish_page(PAGE_NAME.to_string(), PAGE_KIND, source, shapes, conns, size))
}

impl App {
    /// Make (or remake) the dependency page of the drawing, from the current page (or the page the current generated page was made from).
    pub fn draw_dependency_page(&mut self, focus: Option<(usize, u64)>) {
        let source = match self.cur().generated.as_ref().and_then(|g| self.page_index(&g.source)) {
            Some(i) => i,
            None => self.page,
        };
        let source_name = self.doc.pages[source].name.clone();
        let map = DepMap::build(&self.doc);
        let focus = focus.and_then(|(p, id)| map.nodes.iter().position(|n| n.page == p && n.shape == id));
        let mut scratch = self.doc.clone();
        let page = match dependency_page(&mut scratch, &map, focus, &source_name) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        let existing = self.doc.pages.iter().position(|p| p.generated.as_ref().is_some_and(|g| g.kind == PAGE_KIND && g.source == source_name));
        let idx = match existing {
            Some(i) => {
                // Same page and name (links to it keep working); only its contents are replaced.
                let old = self.doc.pages[i].clone();
                self.doc.pages[i] = Page { name: old.name, header_footer: old.header_footer, title_block: old.title_block, theme: old.theme, ..page };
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
        self.ensure_back_link(idx, source);
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("Dependency map drawn from \"{source_name}\"; use its Back button to return");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = example_network_and_servers();
        a.page = 1;
        a
    }

    #[test]
    fn the_dependencies_are_drawn_as_a_page_that_is_left_out_of_every_check_and_replaced_when_drawn_again() {
        let mut a = app();
        let before = DepMap::build(&a.doc);
        let devices = crate::netcheck::Net::build(&a.doc, None).device_count();
        a.draw_dependency_page(None);
        assert_eq!(a.doc.pages.len(), 3);
        let page = a.cur().clone();
        assert_eq!(page.name, "Dependency map");
        assert_eq!(page.generated.as_ref().map(|g| (g.kind.as_str(), g.source.as_str())), Some((PAGE_KIND, "Servers")));
        // One box for each shape that is part of a need, one arrow for each need, the worked-out ones dashed.
        let involved = (0..before.nodes.len()).filter(|&i| !before.needs[i].is_empty() || before.needs.iter().any(|n| n.contains(&i))).count();
        let boxes: Vec<&Shape> = page.shapes.iter().filter(|s| s.kind == ShapeKind::RoundedRect && s.page_link.is_none()).collect();
        assert_eq!(boxes.len(), involved);
        let arrows: usize = before.needs.iter().map(Vec::len).sum();
        assert_eq!(page.connectors.len(), arrows);
        assert_eq!(page.connectors.iter().filter(|c| c.style.pattern == LinePattern::Dash).count(), before.implied.len());
        // What everything stands on is at the top, and nothing overlaps.
        let y = |name: &str| boxes.iter().find(|s| s.text == name).unwrap().center.y;
        assert!(y("isp-edge") < y("dist1") && y("dist1") < y("acc1") && y("acc1") < y("esx1") && y("esx1") < y("app01") && y("app01") < y("web01"));
        for (i, s) in boxes.iter().enumerate() {
            assert!(boxes.iter().skip(i + 1).all(|t| !s.bounds().intersects(t.bounds())), "{} overlaps another box", s.text);
        }
        // The page does not change the drawing's own answers.
        assert_eq!(DepMap::build(&a.doc), before);
        assert_eq!(crate::netcheck::Net::build(&a.doc, None).device_count(), devices);
        // Drawing it again replaces it.
        a.draw_dependency_page(None);
        assert_eq!(a.doc.pages.len(), 3);
    }

    #[test]
    fn with_a_shape_chosen_only_it_what_it_needs_and_what_stops_with_it_are_drawn() {
        let mut a = app();
        let acc1 = a.doc.pages[0].shapes.iter().find(|s| s.text == "acc1").unwrap().id;
        a.draw_dependency_page(Some((0, acc1)));
        let names: BTreeSet<String> = a.cur().shapes.iter().filter(|s| s.kind == ShapeKind::RoundedRect && s.page_link.is_none()).map(|s| s.text.clone()).collect();
        assert_eq!(names.into_iter().collect::<Vec<_>>(), ["acc1", "app01", "db01", "dist1", "esx1", "isp-edge", "web01"]);
        assert!(a.cur().shapes.iter().any(|s| s.text.contains("acc1, what it needs and what stops with it")));
    }

    #[test]
    fn network_devices_are_left_out_of_the_start_up_and_shut_down_order() {
        let map = DepMap::build(&example_network_and_servers());
        let order = order_text(&map);
        for name in ["isp-edge", "dist1", "acc1", "acc2"] {
            assert!(!order.contains(name), "{name} is network: {order}");
        }
        assert!(order.contains("esx1") && order.contains("db01") && order.contains("web02"), "{order}");
        // They still stop with a failure.
        let i = map.nodes.iter().position(|n| n.name == "isp-edge").unwrap();
        assert_eq!(map.blast_radius(i).len(), 10);
    }

    #[test]
    fn nothing_to_draw_says_so_and_adds_no_page() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a.draw_dependency_page(None);
        assert_eq!(a.doc.pages.len(), 1);
        assert!(a.status.contains("no needs to draw"), "{}", a.status);
    }
}
