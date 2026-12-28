// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Everyday drawing tools that Visio has and a diagram needs: Connect Shapes (join the selected shapes in the order they were selected), Change Shape (turn
//! the selected shapes into another kind and keep their text, data, size and lines), Select Similar (all shapes of the same kind, fill or layer), and
//! dropping a shape onto a line, which splits the line so it runs through the shape.

use crate::app::*;
use crate::model::*;
use eframe::egui::Pos2;

/// Most shapes joined by one Connect Shapes.
const MAX_CONNECT: usize = 500;

/// The kinds Change Shape offers, in groups for the menu.
pub const CHANGE_TO: [(&str, &[ShapeKind]); 4] = [
    ("Basic", &[ShapeKind::Rectangle, ShapeKind::RoundedRect, ShapeKind::Square, ShapeKind::Ellipse, ShapeKind::Circle, ShapeKind::Triangle, ShapeKind::Diamond, ShapeKind::Pentagon, ShapeKind::Hexagon, ShapeKind::Octagon, ShapeKind::Star, ShapeKind::Parallelogram, ShapeKind::Trapezoid]),
    ("Flowchart", &[ShapeKind::Process, ShapeKind::Decision, ShapeKind::Terminator, ShapeKind::Data, ShapeKind::Document, ShapeKind::PredefinedProcess, ShapeKind::ManualInput, ShapeKind::Preparation, ShapeKind::Database, ShapeKind::Delay, ShapeKind::Display]),
    ("Network", &[ShapeKind::Switch, ShapeKind::Router, ShapeKind::Server, ShapeKind::Monitor, ShapeKind::Firewall]),
    ("Other", &[ShapeKind::Cloud, ShapeKind::Note, ShapeKind::Callout, ShapeKind::Person]),
];

/// What Select Similar compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Similar {
    Kind,
    Fill,
    Layer,
}

impl Similar {
    pub const ALL: [Similar; 3] = [Similar::Kind, Similar::Fill, Similar::Layer];

    pub fn label(self) -> &'static str {
        match self {
            Similar::Kind => "Same shape type",
            Similar::Fill => "Same fill color",
            Similar::Layer => "Same layer",
        }
    }
}

/// Can a shape be turned into another kind? Imported outlines, text blocks, lanes and containers keep what they are.
fn can_change(s: &Shape) -> bool {
    !(s.kind == ShapeKind::Custom || s.kind == ShapeKind::Text || s.kind.is_container() || !s.paths.is_empty() || s.lock.size)
}

/// How far a point is from a polyline, and the nearest spot on it.
fn distance_to_path(p: Pos2, path: &[Pos2]) -> f32 {
    let mut best = f32::INFINITY;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let len2 = ab.length_sq();
        let t = if len2 <= f32::EPSILON { 0.0 } else { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) };
        let d = p.distance(a + ab * t);
        if d < best {
            best = d;
        }
    }
    best
}

impl App {
    /// Connect Shapes: a line from each selected shape to the next, in the order they were selected (click the first, then Shift-click the others in order).
    pub fn connect_shapes(&mut self) {
        let ids: Vec<u64> = self.selected_shapes();
        if ids.len() < 2 {
            self.status = "Connect Shapes: select two or more shapes first, one after the other in the order to join them".into();
            return;
        }
        if ids.len() > MAX_CONNECT {
            self.status = format!("Connect Shapes joins up to {MAX_CONNECT} shapes at a time: select fewer");
            return;
        }
        self.checkpoint();
        let mut made = Vec::new();
        for w in ids.windows(2) {
            let (a, b) = (w[0], w[1]);
            let joined = self.cur().connectors.iter().any(|c| matches!((c.from.glued_shape(), c.to.glued_shape()), (Some(x), Some(y)) if (x == a && y == b) || (x == b && y == a)));
            if a == b || joined {
                continue;
            }
            let id = self.doc.alloc_id();
            let c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, self.default_routing);
            self.cur_mut().connectors.push(c);
            made.push(Sel::Conn(id));
        }
        if made.is_empty() {
            self.undo.pop();
            self.status = "Connect Shapes: those shapes are already joined in that order".into();
            return;
        }
        self.status = format!("Connected {} shapes with {} line{}", ids.len(), made.len(), if made.len() == 1 { "" } else { "s" });
        self.selection = made;
    }

    /// Change Shape: the selected shapes become `kind`, keeping their text, data, size, style and lines.
    pub fn change_shape(&mut self, kind: ShapeKind) {
        let ids = self.selected_shapes();
        let can: Vec<u64> = ids.iter().copied().filter(|id| self.cur().shape(*id).is_some_and(|s| can_change(s) && s.kind != kind)).collect();
        if ids.is_empty() {
            self.status = "Change Shape: select a shape first".into();
            return;
        }
        if can.is_empty() {
            self.status = if kind.is_container() { "Change Shape: lanes and containers are added from the Insert tab".into() } else { "Change Shape: nothing to change (the shapes are already that kind, or are imported outlines, text blocks, lanes or containers)".to_string() };
            return;
        }
        self.checkpoint();
        for id in &can {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                let was_below = s.kind.label_below();
                s.kind = kind;
                // The label goes where the new kind wants it, unless it was moved on purpose.
                if s.text_below == was_below {
                    s.text_below = kind.label_below();
                }
                // Connection points of its own were made for the old outline, so a shape with none keeps the standard four.
                s.custom_points.clear();
                s.custom_point_names.clear();
            }
        }
        // Lines that were glued to a connection point number of the old kind attach to the whole shape instead (it picks the nearest side).
        let changed: std::collections::HashSet<u64> = can.iter().copied().collect();
        for c in &mut self.cur_mut().connectors {
            if let End::Point { shape, idx } = c.from
                && changed.contains(&shape)
                && idx >= 4
            {
                c.from = End::Shape { shape };
            }
            if let End::Point { shape, idx } = c.to
                && changed.contains(&shape)
                && idx >= 4
            {
                c.to = End::Shape { shape };
            }
        }
        let skipped = ids.len() - can.len();
        self.status = format!("Changed {} shape{} to {}{}", can.len(), if can.len() == 1 { "" } else { "s" }, kind.label(), if skipped > 0 { format!(" ({skipped} left as they were)") } else { String::new() });
    }

    /// Select Similar: every shape on the page that matches the selected one(s) on the chosen point.
    pub fn select_similar(&mut self, by: Similar) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            self.status = "Select Similar: select a shape first".into();
            return;
        }
        let page = self.cur();
        let model: Vec<&Shape> = ids.iter().filter_map(|i| page.shape(*i)).collect();
        let same = |a: &Shape, b: &Shape| match by {
            Similar::Kind => a.kind == b.kind && (a.kind != ShapeKind::Custom || format!("{:?}", a.paths) == format!("{:?}", b.paths)),
            Similar::Fill => a.style.fill == b.style.fill && a.style.no_fill == b.style.no_fill,
            Similar::Layer => a.layer == b.layer,
        };
        let found: Vec<Sel> = page.shapes.iter().filter(|s| !page.layer_blocked(s.layer) && model.iter().any(|m| same(s, m))).map(|s| Sel::Shape(s.id)).collect();
        let n = found.len();
        self.selection = found;
        self.status = format!("Selected {n} shape{} ({})", if n == 1 { "" } else { "s" }, by.label().to_lowercase());
    }

    /// A shape that was just moved lands on a line: the line is split so that it runs into the shape and out of it. Only for a single shape that has no
    /// lines of its own, whose middle is on the line. Returns whether a line was split.
    pub fn split_line_with_shape(&mut self, shape: u64) -> bool {
        let page = self.cur();
        let Some(s) = page.shape(shape) else { return false };
        // (A shape set to sit in front of lines, and the oval of a port channel above all, is meant to lie on lines: dropping it must not cut them in two.)
        if s.kind.is_container() || matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout) || s.lock.pos || s.over_lines || s.bundle_of.is_some() || page.layer_blocked(s.layer) {
            return false;
        }
        if page.connectors.iter().any(|c| c.from.glued_shape() == Some(shape) || c.to.glued_shape() == Some(shape)) {
            return false;
        }
        let reach = (s.size.x.min(s.size.y) / 4.0).max(3.0);
        let mut best: Option<(f32, u64)> = None;
        for c in &page.connectors {
            let (Some(a), Some(b)) = (c.from.glued_shape(), c.to.glued_shape()) else { continue };
            // A line that is part of a port channel (the first of it, or one of the others) is left whole.
            let in_bundle = c.bundle_of.is_some() || page.connectors.iter().any(|o| o.parallel.is_some_and(|(l, _)| l == c.id) || o.bundle_of.is_some_and(|(l, _)| l == c.id));
            if in_bundle {
                continue;
            }
            if a == b || c.parallel.is_some() || c.dimension || page.connectors.iter().any(|o| o.from.glued_line() == Some(c.id) || o.to.glued_line() == Some(c.id)) || page.connectors.iter().any(|o| o.parallel.is_some_and(|(lead, _)| lead == c.id)) || page.layer_blocked(c.layer) {
                continue;
            }
            let d = distance_to_path(s.center, &page.connector_path(c));
            if d <= reach && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, c.id));
            }
        }
        let Some((_, cid)) = best else { return false };
        let new_id = self.doc.alloc_id();
        let page = self.cur_mut();
        let Some(pos) = page.connectors.iter().position(|c| c.id == cid) else { return false };
        let mut second = page.connectors[pos].clone();
        second.id = new_id;
        second.from = End::Shape { shape };
        second.start_arrow = ArrowHead::None;
        second.start_label = String::new();
        second.text = String::new();
        second.waypoints.clear();
        second.snap_undo = None;
        let first = &mut page.connectors[pos];
        first.to = End::Shape { shape };
        first.end_label = String::new();
        first.waypoints.clear();
        first.snap_undo = None;
        page.connectors.insert(pos + 1, second);
        self.status = "The line now runs through the shape (Undo puts it back)".into();
        true
    }
}

impl App {
    /// The first movement of an Option-drag: what is being dragged is copied where it stands, and the copies become the selection and what the drag moves
    /// (the originals stay). Lines between the copied shapes are copied too. The undo step made when the drag began covers all of it.
    pub fn start_copy_drag(&mut self) {
        let Drag::Move { start, orig, conn_orig, wp_orig, primary, .. } = std::mem::replace(&mut self.drag, Drag::None) else { return };
        // Everything the drag carries is copied, including shapes that ride along because they sit inside a selected container.
        let mut sel: Vec<Sel> = orig.iter().map(|o| Sel::Shape(o.0)).collect();
        sel.extend(self.selection.iter().filter(|s| matches!(s, Sel::Conn(_))).copied());
        let before = std::mem::replace(&mut self.selection, sel);
        let saved = (self.clipboard.clone(), self.paste_count);
        self.copy_selection();
        let clip = self.clipboard.clone();
        self.clipboard = saved.0;
        self.paste_count = saved.1;
        let (made, shape_map, conn_map) = self.paste_clip_mapped(clip, eframe::egui::Vec2::ZERO);
        if shape_map.is_empty() {
            // Nothing could be copied: carry on moving what was grabbed.
            self.selection = before;
            self.drag = Drag::Move { start, orig, conn_orig, wp_orig, moved: false, primary, copy: false };
            return;
        }
        self.selection = made;
        let orig: Vec<(u64, Pos2)> = orig.into_iter().filter_map(|(id, c)| shape_map.get(&id).map(|n| (*n, c))).collect();
        let conn_orig = conn_orig.into_iter().filter_map(|(id, f, t)| conn_map.get(&id).map(|n| (*n, f, t))).collect();
        let wp_orig = wp_orig.into_iter().filter_map(|(id, w)| conn_map.get(&id).map(|n| (*n, w))).collect();
        let primary = shape_map.get(&primary).copied().or_else(|| orig.first().map(|o| o.0)).unwrap_or(0);
        self.drag = Drag::Move { start, orig, conn_orig, wp_orig, moved: false, primary, copy: false };
        self.status = "Copying: let go to drop the copy; the original stays where it was".into();
    }

    /// Bring Forward or Send Backward: the selection moves one step in front of, or behind, the nearest shape it overlaps (not all the way).
    pub fn step_order(&mut self, forward: bool) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            self.status = "Select a shape first".into();
            return;
        }
        let mut order: Vec<(u64, eframe::egui::Rect)> = self.cur().shapes.iter().map(|s| (s.id, s.bounds())).collect();
        let before: Vec<u64> = order.iter().map(|o| o.0).collect();
        let n = order.len();
        let picked: Vec<usize> = (0..n).filter(|i| ids.contains(&order[*i].0)).collect();
        let overlaps = |a: &eframe::egui::Rect, b: &eframe::egui::Rect| a.intersects(*b);
        if forward {
            for &i in picked.iter().rev() {
                let me = order[i].1;
                if let Some(j) = (i + 1..n).find(|j| !ids.contains(&order[*j].0) && overlaps(&me, &order[*j].1)) {
                    let item = order.remove(i);
                    order.insert(j, item);
                }
            }
        } else {
            for &i in &picked {
                let me = order[i].1;
                if let Some(j) = (0..i).rev().find(|j| !ids.contains(&order[*j].0) && overlaps(&me, &order[*j].1)) {
                    let item = order.remove(i);
                    order.insert(j, item);
                }
            }
        }
        let after: Vec<u64> = order.iter().map(|o| o.0).collect();
        if after == before {
            self.status = format!("Already {}: nothing it overlaps is {} it", if forward { "in front" } else { "at the back" }, if forward { "in front of" } else { "behind" });
            return;
        }
        self.checkpoint();
        let place: std::collections::HashMap<u64, usize> = after.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        self.cur_mut().shapes.sort_by_key(|s| place.get(&s.id).copied().unwrap_or(usize::MAX));
        self.status = if forward { "Brought forward one step" } else { "Sent backward one step" }.into();
    }

    /// Option-click: the shape under the one selected (and then the next, round and round) at this spot.
    pub fn select_underneath(&mut self, p: Pos2) {
        let stack = self.cur().shapes_at(p);
        if stack.is_empty() {
            return;
        }
        let current = match self.selected_shapes()[..] {
            [only] if self.selection.len() == 1 => stack.iter().position(|i| *i == only),
            _ => None,
        };
        let at = current.map_or(0, |i| (i + 1) % stack.len());
        self.selection = vec![Sel::Shape(stack[at])];
        self.status = if stack.len() > 1 { format!("Selected shape {} of {} at this spot (Option-click again for the next one down)", at + 1, stack.len()) } else { "Only one shape is here".into() };
    }

    /// Select the next (or previous) shape in reading order (top to bottom, then left to right), wrapping round. Nothing selected starts at the first.
    pub fn step_selection(&mut self, forward: bool) {
        let page = self.cur();
        let mut order: Vec<(i64, i64, u64)> = page.shapes.iter().filter(|s| !page.layer_blocked(s.layer) && !page.layer_hidden(s.layer)).map(|s| ((s.center.y / 24.0).round() as i64, s.center.x.round() as i64, s.id)).collect();
        if order.is_empty() {
            self.status = "There are no shapes to step through".into();
            return;
        }
        order.sort();
        let ids: Vec<u64> = order.iter().map(|o| o.2).collect();
        let at = match self.selected_shapes()[..] {
            [only] if self.selection.len() == 1 => ids.iter().position(|i| *i == only),
            _ => None,
        };
        let n = ids.len();
        let next = match (at, forward) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.selection = vec![Sel::Shape(ids[next])];
        self.go_to_shape(self.page, ids[next]);
        self.status = format!("Shape {} of {}", next + 1, n);
    }

    /// Paste in Place: what was copied goes back exactly where it was copied from (a second copy on top of the first).
    pub fn paste_in_place(&mut self) {
        if self.clipboard.0.is_empty() && self.clipboard.1.is_empty() {
            self.status = "Paste in Place: nothing has been copied yet".into();
            return;
        }
        self.checkpoint();
        let clip = self.clipboard.clone();
        self.selection = self.paste_clip(clip, eframe::egui::Vec2::ZERO);
        self.cur_mut().fit_containers();
        self.status = "Pasted in place".into();
    }
}

/// How the selection is placed on the page.
pub const PAGE_ALIGNS: [(&str, &str); 8] = [
    ("center", "Center on Page"),
    ("hcenter", "Center Across the Page"),
    ("vcenter", "Center Down the Page"),
    ("left", "Align to Page Left"),
    ("right", "Align to Page Right"),
    ("top", "Align to Page Top"),
    ("bottom", "Align to Page Bottom"),
    ("margin", "Move onto the Page"),
];

impl App {
    /// Align to page: the selected shapes move together, as one block, so that the block is centered on the page or against one of its edges. (A line between
    /// two moved shapes takes its own bends along; a shape whose position is locked does not move.)
    pub fn align_to_page(&mut self, how: &str) {
        let ids: Vec<u64> = self.expand_groups(&self.selected_shapes());
        let page = self.cur();
        let movable: Vec<u64> = ids.into_iter().filter(|i| page.shape(*i).is_some_and(|s| !s.lock.pos)).collect();
        if movable.is_empty() {
            self.status = "Align to Page: select the shapes to place first".into();
            return;
        }
        let block = movable.iter().filter_map(|i| page.shape(*i)).fold(eframe::egui::Rect::NOTHING, |r, s| r.union(s.bounds()));
        let sheet = eframe::egui::Rect::from_min_size(Pos2::ZERO, page.size());
        if !block.is_positive() || !sheet.is_positive() {
            return;
        }
        let mut d = eframe::egui::vec2(0.0, 0.0);
        match how {
            "center" => d = sheet.center() - block.center(),
            "hcenter" => d.x = sheet.center().x - block.center().x,
            "vcenter" => d.y = sheet.center().y - block.center().y,
            "left" => d.x = sheet.min.x - block.min.x,
            "right" => d.x = sheet.max.x - block.max.x,
            "top" => d.y = sheet.min.y - block.min.y,
            "bottom" => d.y = sheet.max.y - block.max.y,
            // Whatever hangs over an edge is brought back inside; a block that already fits does not move.
            _ => {
                d.x = if block.min.x < sheet.min.x { sheet.min.x - block.min.x } else if block.max.x > sheet.max.x { sheet.max.x - block.max.x } else { 0.0 };
                d.y = if block.min.y < sheet.min.y { sheet.min.y - block.min.y } else if block.max.y > sheet.max.y { sheet.max.y - block.max.y } else { 0.0 };
            }
        }
        if d.length() < 0.01 {
            self.status = "Align to Page: already there".into();
            return;
        }
        self.checkpoint();
        let moved: std::collections::HashSet<u64> = movable.iter().copied().collect();
        let selected_lines = self.selected_conns();
        let page = self.cur_mut();
        for s in page.shapes.iter_mut().filter(|s| moved.contains(&s.id)) {
            s.center += d;
        }
        for c in &mut page.connectors {
            let both = matches!((c.from.glued_shape(), c.to.glued_shape()), (Some(a), Some(b)) if moved.contains(&a) && moved.contains(&b));
            if both || selected_lines.contains(&c.id) {
                for w in &mut c.waypoints {
                    *w += d;
                }
            }
            if selected_lines.contains(&c.id) {
                if let End::Free(p) = c.from {
                    c.from = End::Free(p + d);
                }
                if let End::Free(p) = c.to {
                    c.to = End::Free(p + d);
                }
            }
        }
        self.status = format!("Moved {} shape{} ({})", moved.len(), if moved.len() == 1 { "" } else { "s" }, PAGE_ALIGNS.iter().find(|a| a.0 == how).map(|a| a.1.to_lowercase()).unwrap_or_default());
    }
}

/// The drawing tools as menu items (used by the Operations menu and the right-click menu).
pub fn tools_menu(app: &mut App, ui: &mut eframe::egui::Ui) {
    let shapes = app.selected_shapes().len();
    if ui.add_enabled(shapes >= 2, eframe::egui::Button::new(&*crate::locale::t("Connect Shapes"))).on_hover_text(&*crate::locale::t("Join the selected shapes with lines in the order you selected them (click the first, then Shift-click the others)")).clicked() {
        app.connect_shapes();
        ui.close();
    }
    ui.add_enabled_ui(shapes >= 1, |ui| {
        ui.menu_button(&*crate::locale::t("Change Shape"), |ui| {
            for (group, kinds) in CHANGE_TO {
                ui.label(eframe::egui::RichText::new(group).size(11.0).weak());
                for k in kinds {
                    if ui.button(k.label()).clicked() {
                        app.change_shape(*k);
                        ui.close();
                    }
                }
            }
        })
        .response
        .on_hover_text(&*crate::locale::t("Turn the selected shapes into another kind and keep their text, data, size and lines"));
        ui.menu_button(&*crate::locale::t("Select Similar"), |ui| {
            for by in Similar::ALL {
                if ui.button(by.label()).clicked() {
                    app.select_similar(by);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(&*crate::locale::t("Select every shape on the page that matches the selected one"));
    });
    if ui.add_enabled(shapes >= 1, eframe::egui::Button::new(&*crate::locale::t("Array..."))).on_hover_text(&*crate::locale::t("Copy the selected shapes into a grid of rows and columns")).clicked() {
        app.feat.array.open = true;
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn shape(a: &mut App, kind: ShapeKind, x: f32, y: f32) -> u64 {
        let id = a.add_shape(kind, pos2(x, y));
        a.cur_mut().shape_mut(id).unwrap().size = vec2(80.0, 40.0);
        id
    }

    #[test]
    fn align_to_page_moves_the_selection_as_one_block() {
        let mut a = app();
        let page = a.cur().size();
        let (p, q) = (shape(&mut a, ShapeKind::Process, 100.0, 100.0), shape(&mut a, ShapeKind::Process, 300.0, 160.0));
        for (id, x, y) in [(p, 100.0, 100.0), (q, 300.0, 160.0)] {
            a.cur_mut().shape_mut(id).unwrap().center = pos2(x, y);
        }
        let cid = a.doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: p }, End::Shape { shape: q }, Routing::Straight);
        c.waypoints = vec![pos2(200.0, 130.0)];
        a.cur_mut().connectors.push(c);
        a.selection = vec![Sel::Shape(p), Sel::Shape(q)];
        let before = (a.cur().shape(q).unwrap().center - a.cur().shape(p).unwrap().center, a.cur().shape(p).unwrap().bounds().union(a.cur().shape(q).unwrap().bounds()).center());
        a.align_to_page("center");
        let (sp, sq) = (a.cur().shape(p).unwrap().clone(), a.cur().shape(q).unwrap().clone());
        let block = sp.bounds().union(sq.bounds());
        assert!((block.center().x - page.x / 2.0).abs() < 0.01 && (block.center().y - page.y / 2.0).abs() < 0.01, "{block:?}");
        assert_eq!(sq.center - sp.center, before.0, "the shapes keep their places relative to each other");
        let moved_by = block.center() - before.1;
        assert!((a.cur().connectors[0].waypoints[0] - pos2(200.0, 130.0) - moved_by).length() < 0.01, "the line's bend came along");
        // To an edge.
        a.align_to_page("left");
        let block = a.cur().shape(p).unwrap().bounds().union(a.cur().shape(q).unwrap().bounds());
        assert!(block.min.x.abs() < 0.01);
        a.align_to_page("bottom");
        let block = a.cur().shape(p).unwrap().bounds().union(a.cur().shape(q).unwrap().bounds());
        assert!((block.max.y - page.y).abs() < 0.01);
        // Already there: no undo step. Locked and nothing selected: refused.
        let undo = a.undo.len();
        a.align_to_page("bottom");
        assert_eq!(a.undo.len(), undo);
        a.cur_mut().shape_mut(p).unwrap().lock.pos = true;
        a.cur_mut().shape_mut(q).unwrap().lock.pos = true;
        a.align_to_page("center");
        assert!(a.status.contains("select the shapes"));
        a.selection.clear();
        a.align_to_page("center");
        assert!(a.status.contains("select the shapes"));
    }

    #[test]
    fn move_onto_the_page_brings_back_what_hangs_over_and_leaves_the_rest() {
        let mut a = app();
        let page = a.cur().size();
        let p = shape(&mut a, ShapeKind::Process, 100.0, 100.0);
        a.cur_mut().shape_mut(p).unwrap().center = pos2(page.x + 20.0, 50.0);
        a.selection = vec![Sel::Shape(p)];
        a.align_to_page("margin");
        let b = a.cur().shape(p).unwrap().bounds();
        assert!((b.max.x - page.x).abs() < 0.01 && b.min.y >= 0.0, "{b:?}");
        let undo = a.undo.len();
        a.align_to_page("margin");
        assert_eq!(a.undo.len(), undo, "it already fits");
    }

    #[test]
    fn bring_forward_and_send_backward_go_one_step_past_what_overlaps() {
        let mut a = app();
        // Three overlapping shapes and one far away, bottom to top: p, q, r, far.
        let (p, q, r, far) = (shape(&mut a, ShapeKind::Process, 100.0, 100.0), shape(&mut a, ShapeKind::Process, 120.0, 100.0), shape(&mut a, ShapeKind::Process, 140.0, 100.0), shape(&mut a, ShapeKind::Process, 900.0, 600.0));
        for (id, x, y) in [(p, 100.0, 100.0), (q, 120.0, 100.0), (r, 140.0, 100.0), (far, 900.0, 600.0)] {
            a.cur_mut().shape_mut(id).unwrap().center = pos2(x, y);
        }
        let order = |a: &App| a.cur().shapes.iter().map(|s| s.id).collect::<Vec<u64>>();
        assert_eq!(order(&a), vec![p, q, r, far]);
        a.selection = vec![Sel::Shape(p)];
        a.step_order(true);
        assert_eq!(order(&a), vec![q, p, r, far], "one step: past q only, not to the front");
        a.step_order(true);
        assert_eq!(order(&a), vec![q, r, p, far], "past r; the far shape does not overlap so it is not passed");
        a.step_order(true);
        assert!(a.status.contains("Already in front"), "{}", a.status);
        assert_eq!(order(&a), vec![q, r, p, far]);
        // Backward the same way, and a no-op leaves no undo step.
        a.step_order(false);
        assert_eq!(order(&a), vec![q, p, r, far]);
        let undo = a.undo.len();
        a.selection = vec![Sel::Shape(q)];
        a.step_order(false);
        assert_eq!(a.undo.len(), undo, "already at the back");
        // Two selected together keep their order among themselves.
        a.selection = vec![Sel::Shape(q), Sel::Shape(p)];
        a.step_order(true);
        let o = order(&a);
        assert!(o.iter().position(|i| *i == q).unwrap() < o.iter().position(|i| *i == p).unwrap());
        assert!(o.iter().position(|i| *i == r).unwrap() < o.iter().position(|i| *i == q).unwrap(), "{o:?}");
        a.selection.clear();
        a.step_order(true);
        assert!(a.status.contains("Select a shape"));
    }

    #[test]
    fn option_click_goes_down_through_a_pile_and_paste_in_place_keeps_the_position() {
        let mut a = app();
        let (bottom, top) = (shape(&mut a, ShapeKind::Process, 300.0, 300.0), shape(&mut a, ShapeKind::Process, 310.0, 300.0));
        for (id, x) in [(bottom, 300.0), (top, 310.0)] {
            a.cur_mut().shape_mut(id).unwrap().center = pos2(x, 300.0);
        }
        let spot = pos2(305.0, 300.0);
        a.selection.clear();
        a.select_underneath(spot);
        assert_eq!(a.selected_shapes(), vec![top], "the first Option-click picks the top one");
        a.select_underneath(spot);
        assert_eq!(a.selected_shapes(), vec![bottom]);
        a.select_underneath(spot);
        assert_eq!(a.selected_shapes(), vec![top], "and round again");
        a.selection.clear();
        a.select_underneath(pos2(2000.0, 2000.0));
        assert!(a.selection.is_empty(), "nothing there");
        // Paste in place.
        a.status.clear();
        a.paste_in_place();
        assert!(a.status.contains("nothing has been copied"));
        a.selection = vec![Sel::Shape(bottom)];
        a.copy_selection();
        let n = a.cur().shapes.len();
        a.paste_in_place();
        assert_eq!(a.cur().shapes.len(), n + 1);
        let copy = a.cur().shapes.last().unwrap();
        assert_eq!(copy.center, a.cur().shape(bottom).unwrap().center, "exactly on top of the original");
        assert_eq!(a.selected_shapes(), vec![copy.id]);
        a.do_undo();
        assert_eq!(a.cur().shapes.len(), n);
    }

    #[test]
    fn stepping_through_shapes_goes_in_reading_order_and_wraps() {
        let mut a = app();
        // Two rows: top row left to right (b, a), bottom row (c); created in a different order from how they read.
        let (a1, b1, c1) = (shape(&mut a, ShapeKind::Process, 0.0, 0.0), shape(&mut a, ShapeKind::Process, 0.0, 0.0), shape(&mut a, ShapeKind::Process, 0.0, 0.0));
        for (id, x, y) in [(a1, 400.0, 100.0), (b1, 100.0, 104.0), (c1, 250.0, 300.0)] {
            a.cur_mut().shape_mut(id).unwrap().center = pos2(x, y);
        }
        a.selection.clear();
        a.step_selection(true);
        assert_eq!(a.selected_shapes(), vec![b1], "the first in reading order (the tops of the row are a few points apart, still one row)");
        a.step_selection(true);
        assert_eq!(a.selected_shapes(), vec![a1]);
        a.step_selection(true);
        assert_eq!(a.selected_shapes(), vec![c1]);
        a.step_selection(true);
        assert_eq!(a.selected_shapes(), vec![b1], "round again");
        a.step_selection(false);
        assert_eq!(a.selected_shapes(), vec![c1], "and backwards");
        a.selection.clear();
        a.step_selection(false);
        assert_eq!(a.selected_shapes(), vec![c1], "nothing selected going back starts at the last");
        let empty = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        let mut empty = empty;
        empty.doc = Document::blank();
        empty.step_selection(true);
        assert!(empty.status.contains("no shapes"));
    }

    #[test]
    fn connect_shapes_joins_them_in_selection_order_and_skips_what_is_joined() {
        let mut a = app();
        let (s1, s2, s3) = (shape(&mut a, ShapeKind::Process, 100.0, 100.0), shape(&mut a, ShapeKind::Process, 300.0, 100.0), shape(&mut a, ShapeKind::Process, 200.0, 300.0));
        a.selection = vec![Sel::Shape(s3), Sel::Shape(s1), Sel::Shape(s2)];
        a.connect_shapes();
        let pairs: Vec<(u64, u64)> = a.cur().connectors.iter().map(|c| (c.from.glued_shape().unwrap(), c.to.glued_shape().unwrap())).collect();
        assert_eq!(pairs, vec![(s3, s1), (s1, s2)], "in the order selected, not the order drawn");
        assert_eq!(a.selection.len(), 2);
        // Doing it again adds nothing and leaves no empty undo step.
        a.selection = vec![Sel::Shape(s3), Sel::Shape(s1), Sel::Shape(s2)];
        let undo = a.undo.len();
        a.connect_shapes();
        assert_eq!(a.cur().connectors.len(), 2);
        assert_eq!(a.undo.len(), undo);
        // One shape is not enough.
        a.selection = vec![Sel::Shape(s1)];
        a.connect_shapes();
        assert!(a.status.contains("two or more"));
        a.do_undo();
    }

    #[test]
    fn change_shape_keeps_text_data_size_and_lines_and_leaves_lanes_alone() {
        let mut a = app();
        let p = shape(&mut a, ShapeKind::Process, 100.0, 100.0);
        let q = shape(&mut a, ShapeKind::Process, 300.0, 100.0);
        let lane = a.add_shape(ShapeKind::Swimlane, pos2(500.0, 500.0));
        {
            let s = a.cur_mut().shape_mut(p).unwrap();
            s.text = "Check stock".into();
            crate::multifield::set_field(s, "Owner", "Ann");
            s.custom_points = vec![pos2(0.1, 0.1)];
        }
        let cid = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(cid, End::Point { shape: p, idx: 4 }, End::Shape { shape: q }, Routing::Straight));
        a.selection = vec![Sel::Shape(p), Sel::Shape(lane)];
        a.change_shape(ShapeKind::Decision);
        let s = a.cur().shape(p).unwrap();
        assert_eq!((s.kind, s.text.as_str(), s.size), (ShapeKind::Decision, "Check stock", vec2(80.0, 40.0)));
        assert_eq!(s.data.len(), 1);
        assert!(s.custom_points.is_empty());
        assert_eq!(a.cur().shape(lane).unwrap().kind, ShapeKind::Swimlane, "a lane keeps being a lane");
        assert_eq!(a.cur().connector(cid).unwrap().from, End::Shape { shape: p }, "a line on a custom point now attaches to the shape");
        assert!(a.status.contains("1 left as they were"), "{}", a.status);
        // Into a network icon the label moves below; back, it moves inside again.
        a.selection = vec![Sel::Shape(p)];
        a.change_shape(ShapeKind::Server);
        assert!(a.cur().shape(p).unwrap().text_below);
        a.change_shape(ShapeKind::Rectangle);
        assert!(!a.cur().shape(p).unwrap().text_below);
        // Nothing selected, or the same kind: it says so and makes no undo step.
        let undo = a.undo.len();
        a.change_shape(ShapeKind::Rectangle);
        assert_eq!(a.undo.len(), undo);
        a.selection.clear();
        a.change_shape(ShapeKind::Ellipse);
        assert!(a.status.contains("select a shape"));
    }

    #[test]
    fn select_similar_picks_by_kind_fill_or_layer() {
        let mut a = app();
        let (r1, r2, e1) = (shape(&mut a, ShapeKind::Rectangle, 100.0, 100.0), shape(&mut a, ShapeKind::Rectangle, 300.0, 100.0), shape(&mut a, ShapeKind::Ellipse, 500.0, 100.0));
        let red = eframe::egui::Color32::from_rgb(200, 30, 30);
        for id in [r1, e1] {
            a.cur_mut().shape_mut(id).unwrap().style.fill = red;
        }
        a.selection = vec![Sel::Shape(r1)];
        a.select_similar(Similar::Kind);
        assert_eq!(a.selected_shapes(), vec![r1, r2]);
        a.selection = vec![Sel::Shape(r1)];
        a.select_similar(Similar::Fill);
        assert_eq!(a.selected_shapes(), vec![r1, e1]);
        a.selection = vec![Sel::Shape(e1)];
        a.select_similar(Similar::Layer);
        assert_eq!(a.selected_shapes().len(), 3, "all three are on the same layer");
        a.selection.clear();
        a.select_similar(Similar::Kind);
        assert!(a.status.contains("select a shape"));
    }

    #[test]
    fn a_shape_dropped_on_a_line_splits_it_but_a_connected_or_distant_shape_does_not() {
        let mut a = app();
        let (l, r) = (shape(&mut a, ShapeKind::Process, 100.0, 300.0), shape(&mut a, ShapeKind::Process, 500.0, 300.0));
        let cid = a.doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: l }, End::Shape { shape: r }, Routing::Straight);
        c.text = "to".into();
        c.end_label = "Gi1".into();
        a.cur_mut().connectors.push(c);
        let far = shape(&mut a, ShapeKind::Process, 300.0, 100.0);
        assert!(!a.split_line_with_shape(far), "nowhere near the line");
        let mid = shape(&mut a, ShapeKind::Process, 300.0, 302.0);
        assert!(a.split_line_with_shape(mid));
        let cs = &a.cur().connectors;
        assert_eq!(cs.len(), 2);
        assert_eq!((cs[0].from.glued_shape(), cs[0].to.glued_shape()), (Some(l), Some(mid)));
        assert_eq!((cs[1].from.glued_shape(), cs[1].to.glued_shape()), (Some(mid), Some(r)));
        assert_eq!((cs[0].text.as_str(), cs[1].text.as_str(), cs[0].end_label.as_str(), cs[1].end_label.as_str()), ("to", "", "", "Gi1"), "text stays with the first half, the far port name with the second");
        // Now it is connected, so moving it about does not split anything else.
        assert!(!a.split_line_with_shape(mid));
        // Locked, text blocks and containers are never inserted.
        let note = shape(&mut a, ShapeKind::Text, 100.0, 300.0);
        assert!(!a.split_line_with_shape(note));
    }
}
