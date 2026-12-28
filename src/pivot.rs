// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Pivot diagrams: break the devices of a page down by their data, level by level, as a tree. Pick up to
//! three data fields (for example Site, then Model, then Status): the top box counts every device, each
//! level below has a box per value of the field with how many devices it holds, and the last level can list
//! the devices themselves. Made as a new generated page; generating again replaces it.

use crate::app::*;
use crate::model::*;
use crate::vlanview::{banner, finish_page, is_device};
use eframe::egui::{self, Align2, Color32, RichText, pos2, vec2};
use std::collections::BTreeMap;

/// Levels a pivot can break down by.
pub const MAX_LEVELS: usize = 3;
/// Boxes one pivot page holds before it stops (and says so).
pub const MAX_NODES: usize = 400;
const NODE_W: f32 = 150.0;
const NODE_H: f32 = 50.0;
const SLOT: f32 = 170.0;
const ROW: f32 = 130.0;
const NONE: &str = "(none)";

/// What the window keeps.
#[derive(Default)]
pub struct PivotState {
    pub open: bool,
    pub fields: Vec<String>,
    pub show_devices: bool,
}

struct Node {
    text: String,
    children: Vec<Node>,
    /// Devices below this box (for the leaf level's list).
    ids: Vec<u64>,
}

fn value_of(s: &Shape, field: &str) -> String {
    s.data.iter().find(|d| d.label.eq_ignore_ascii_case(field) && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string()).unwrap_or_else(|| NONE.into())
}

fn build(page: &Page, ids: &[u64], fields: &[String], label: String) -> Node {
    let count = format!("{} device{}", ids.len(), if ids.len() == 1 { "" } else { "s" });
    let mut node = Node { text: format!("{label}\n{count}"), children: Vec::new(), ids: ids.to_vec() };
    if let Some((field, rest)) = fields.split_first() {
        let mut groups: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for id in ids {
            if let Some(s) = page.shape(*id) {
                groups.entry(value_of(s, field)).or_default().push(*id);
            }
        }
        // Biggest groups first, then alphabetical.
        let mut groups: Vec<(String, Vec<u64>)> = groups.into_iter().collect();
        groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        node.children = groups.into_iter().map(|(v, g)| build(page, &g, rest, v)).collect();
    }
    node
}

fn leaves(n: &Node, with_devices: bool) -> usize {
    if n.children.is_empty() {
        return if with_devices { n.ids.len().max(1) } else { 1 };
    }
    n.children.iter().map(|c| leaves(c, with_devices)).sum::<usize>().max(1)
}

fn node_shape(id: u64, text: &str, at: egui::Pos2, level: usize) -> Shape {
    let mut s = Shape::new(id, ShapeKind::RoundedRect, at);
    s.size = vec2(NODE_W, NODE_H);
    s.text = text.to_string();
    let tints = [(0x1B, 0x4F, 0x9C), (0x2B, 0x7C, 0xE0), (0x5B, 0x9B, 0xD5), (0x9D, 0xC3, 0xE6)];
    let (r, g, b) = tints[level.min(3)];
    s.style.fill = Color32::from_rgb(r, g, b);
    s.style.line = Color32::from_rgb(r / 2, g / 2, b / 2);
    s.style.text_color = if level >= 3 { Color32::from_gray(20) } else { Color32::WHITE };
    s.style.font_size = 11.0;
    s
}

/// The pivot page for the devices of `source`, broken down by `fields` (field names in order).
pub fn pivot_view(doc: &mut Document, source: usize, fields: &[String], show_devices: bool) -> Result<Page, String> {
    let src = doc.pages[source].clone();
    let ids: Vec<u64> = src.shapes.iter().filter(|s| is_device(s)).map(|s| s.id).collect();
    if ids.is_empty() {
        return Err("There are no devices on this page to break down".into());
    }
    let fields: Vec<String> = fields.iter().filter(|f| !f.trim().is_empty()).take(MAX_LEVELS).cloned().collect();
    if fields.is_empty() {
        return Err("Choose at least one data field to break the devices down by".into());
    }
    let root = build(&src, &ids, &fields, "All devices".into());
    let (mut shapes, mut conns) = (Vec::new(), Vec::new());
    let mut nodes = 0usize;
    let mut capped = false;

    // Place a box and everything below it; returns its id and its horizontal middle.
    #[allow(clippy::too_many_arguments)] // a plain list of numbers and flags that belong together only in this one call; grouping them into a struct would only move the same list elsewhere
    fn place(doc: &mut Document, src: &Page, n: &Node, level: usize, x0: f32, show: bool, shapes: &mut Vec<Shape>, conns: &mut Vec<Connector>, nodes: &mut usize, capped: &mut bool) -> Option<(u64, f32)> {
        if *nodes >= MAX_NODES {
            *capped = true;
            return None;
        }
        *nodes += 1;
        let is_leaf_level = n.children.is_empty();
        let w = leaves(n, show) as f32 * SLOT;
        let y = 150.0 + level as f32 * ROW;
        let id = doc.alloc_id();
        let mut kids: Vec<(u64, f32)> = Vec::new();
        if !is_leaf_level {
            let mut x = x0;
            for c in &n.children {
                let cw = leaves(c, show) as f32 * SLOT;
                if let Some(k) = place(doc, src, c, level + 1, x, show, shapes, conns, nodes, capped) {
                    kids.push(k);
                }
                x += cw;
            }
        } else if show {
            // The devices themselves, side by side under the last box.
            let mut names: Vec<(u64, String)> = n.ids.iter().filter_map(|i| src.shape(*i).map(|s| (*i, name_of(s)))).collect();
            names.sort_by_key(|(_, t)| t.to_lowercase());
            for (k, (_, name)) in names.iter().enumerate() {
                if *nodes >= MAX_NODES {
                    *capped = true;
                    break;
                }
                *nodes += 1;
                let cid = doc.alloc_id();
                let mut d = node_shape(cid, name, pos2(x0 + SLOT / 2.0 + k as f32 * SLOT, y + ROW), 4);
                d.style.fill = Color32::WHITE;
                d.style.line = Color32::from_gray(150);
                d.style.font_size = 10.0;
                d.size = vec2(NODE_W, 34.0);
                kids.push((cid, d.center.x));
                shapes.push(d);
            }
        }
        let cx = if kids.is_empty() { x0 + w / 2.0 } else { (kids.first().unwrap().1 + kids.last().unwrap().1) / 2.0 };
        shapes.push(node_shape(id, &n.text, pos2(cx, y), level));
        for (cid, _) in kids {
            let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: id }, End::Shape { shape: cid }, Routing::RightAngle);
            c.end_arrow = ArrowHead::None;
            conns.push(c);
        }
        Some((id, cx))
    }
    place(doc, &src, &root, 0, 40.0, show_devices, &mut shapes, &mut conns, &mut nodes, &mut capped);

    let depth = fields.len() + 1 + usize::from(show_devices);
    let width = (leaves(&root, show_devices) as f32 * SLOT + 80.0).max(11.0 * PX_PER_INCH);
    let more = if capped { format!(" Stopped at {MAX_NODES} boxes; choose fewer levels or hide the devices.") } else { String::new() };
    shapes.push(banner(doc.alloc_id(), &format!("Generated pivot of \"{}\" by {} \u{2014} {} devices.{more} Generate it again to refresh; changes made on this page are replaced.", src.name, fields.join(" \u{2192} "), ids.len())));
    Ok(finish_page(format!("Pivot ({})", src.name), "pivot", &src.name, shapes, conns, vec2(width, 150.0 + depth as f32 * ROW + 60.0)))
}

impl App {
    pub fn generate_pivot(&mut self) {
        let fields = self.pivot.fields.clone();
        let show = self.pivot.show_devices;
        let source = self.cur().generated.as_ref().and_then(|g| self.page_index(&g.source)).unwrap_or(self.page);
        let source_name = self.doc.pages[source].name.clone();
        let mut scratch = self.doc.clone();
        let page = match pivot_view(&mut scratch, source, &fields, show) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        self.doc.pages.retain(|p| !p.generated.as_ref().is_some_and(|g| g.kind == "pivot" && g.source == source_name));
        let mut name = page.name.clone();
        let mut k = 2;
        while self.doc.pages.iter().any(|q| q.name == name) {
            name = format!("{} {k}", page.name);
            k += 1;
        }
        self.doc.pages.push(Page { name, ..page });
        let idx = self.doc.pages.len() - 1;
        let src = self.page_index(&source_name).unwrap_or(0);
        self.ensure_back_link(idx, src);
        self.page = src;
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("Pivot diagram by {} generated from \"{source_name}\"; use its Back button to return", fields.join(", "));
    }

    pub fn pivot_window(&mut self, ctx: &egui::Context) {
        if !self.pivot.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let labels = self.data_labels();
        if self.pivot.fields.is_empty() {
            self.pivot.fields = labels.iter().find(|l| l.eq_ignore_ascii_case("Site")).or(labels.first()).cloned().into_iter().collect();
        }
        crate::app::window("Pivot Diagram").open(&mut open).resizable(false).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Break the devices on this page down by their data, level by level, as a tree with a count in every box.")).size(11.0).color(Color32::from_gray(110)));
            if labels.is_empty() {
                ui.label(&*crate::locale::t("No shape data on this page yet: add some (right-click > Edit Data) or link a spreadsheet."));
            }
            let mut remove = None;
            for i in 0..self.pivot.fields.len() {
                ui.horizontal(|ui| {
                    ui.label(if i == 0 { "Break down by" } else { "then by" });
                    egui::ComboBox::from_id_salt(("pivotfield", i)).selected_text(self.pivot.fields[i].clone()).show_ui(ui, |ui| {
                        for l in &labels {
                            ui.selectable_value(&mut self.pivot.fields[i], l.clone(), l);
                        }
                    });
                    if self.pivot.fields.len() > 1 && ui.small_button(SYM_CLOSE).clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.pivot.fields.remove(i);
            }
            if self.pivot.fields.len() < MAX_LEVELS && !labels.is_empty() && ui.button(&*crate::locale::t("+ Another level")).clicked() {
                self.pivot.fields.push(labels.first().cloned().unwrap_or_default());
            }
            ui.checkbox(&mut self.pivot.show_devices, &*crate::locale::t("List the devices at the bottom"));
            if ui.add(crate::app::primary_button(&*crate::locale::t("Draw the pivot"))).clicked() {
                go = true;
            }
        });
        if go {
            self.generate_pivot();
            open = false;
        }
        self.pivot.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        for (name, site, model) in [("a", "Oslo", "C9300"), ("b", "Oslo", "C9300"), ("c", "Oslo", "C9500"), ("d", "Bergen", "C9300"), ("e", "", "C9200")] {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(100.0, 100.0));
            s.text = name.into();
            s.data = vec![DataField { label: "Site".into(), value: site.into() }, DataField { label: "Model".into(), value: model.into() }];
            app.cur_mut().shapes.push(s);
        }
        app
    }

    #[test]
    fn devices_are_counted_level_by_level() {
        let mut app = world();
        app.pivot.fields = vec!["Site".into(), "Model".into()];
        app.generate_pivot();
        assert_eq!(app.doc.pages.len(), 2);
        let p = &app.doc.pages[1];
        assert_eq!(p.generated.as_ref().map(|g| g.kind.as_str()), Some("pivot"));
        let texts: Vec<&str> = p.shapes.iter().map(|s| s.text.as_str()).collect();
        assert!(texts.contains(&"All devices\n5 devices"), "{texts:?}");
        assert!(texts.contains(&"Oslo\n3 devices") && texts.contains(&"Bergen\n1 device") && texts.contains(&"(none)\n1 device"));
        assert!(texts.contains(&"C9300\n2 devices"), "Oslo has two C9300");
        // Boxes: 1 root + 3 sites + (Oslo: 2 models, Bergen: 1, none: 1) = 8, each below one parent.
        assert_eq!(p.shapes.iter().filter(|s| s.kind == ShapeKind::RoundedRect && s.text.contains("device") && !s.text.starts_with("\u{2190}")).count(), 8);
        assert_eq!(p.connectors.len(), 7);
        // The biggest group is first (leftmost) and a parent sits over its children.
        let x = |t: &str| p.shapes.iter().find(|s| s.text == t).unwrap().center.x;
        assert!(x("Oslo\n3 devices") < x("Bergen\n1 device"));
        let kids = [x("C9300\n2 devices"), x("C9500\n1 device")];
        assert!((x("Oslo\n3 devices") - (kids[0] + kids[1]) / 2.0).abs() < 1.0);
        // Generating again replaces it, with the devices listed this time.
        app.pivot.show_devices = true;
        app.generate_pivot();
        assert_eq!(app.doc.pages.len(), 2);
        assert!(app.doc.pages[1].shapes.iter().any(|s| s.text == "a") && app.doc.pages[1].shapes.iter().any(|s| s.text == "e"));
    }

    #[test]
    fn nothing_chosen_or_nothing_to_count_says_so() {
        let mut app = world();
        app.pivot.fields.clear();
        app.generate_pivot();
        assert_eq!(app.doc.pages.len(), 1);
        assert!(app.status.contains("at least one"), "{}", app.status);
        let mut empty = App::with_ctx(&egui::Context::default(), None, vec![], false);
        empty.doc = Document::blank();
        empty.pivot.fields = vec!["Site".into()];
        empty.generate_pivot();
        assert!(empty.status.contains("no devices"));
    }
}
