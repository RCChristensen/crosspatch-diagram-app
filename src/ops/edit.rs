// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Changing shapes: adding, deleting, copying, pasting, ordering, grouping, aligning, turning and styling them.

use super::*;

/// The look of a direct link: straight, a small dot on each end.
pub fn apply_direct_look(c: &mut Connector) {
    c.routing = Routing::Straight;
    c.start_arrow = ArrowHead::Dot;
    c.end_arrow = ArrowHead::Dot;
    c.arrow_size = 0;
}

/// Whether a line from `from` to `to` joins two ports of devices that sit right against each other (stacked or side by side, as an HA pair does),
/// where a routed line would only loop around the devices.
pub fn is_direct_pair(page: &Page, from: &End, to: &End) -> bool {
    let (End::Point { shape: a, .. }, End::Point { shape: b, .. }) = (from, to) else { return false };
    if a == b {
        return false;
    }
    let (Some(sa), Some(sb)) = (page.shape(*a), page.shape(*b)) else { return false };
    sa.bounds().expand(DIRECT_GAP).intersects(sb.bounds())
}

/// Whether a line joins one of your own ports on one device to one on another (a port-to-port link, wherever the devices are): it is a link between two
/// named places, so it gets the small dots instead of a big arrowhead.
pub fn is_port_link(page: &Page, from: &End, to: &End) -> bool {
    let (End::Point { shape: a, idx: ia }, End::Point { shape: b, idx: ib }) = (from, to) else { return false };
    a != b && *ia >= 4 && *ib >= 4 && page.shape(*a).is_some() && page.shape(*b).is_some()
}

/// The look of a port-to-port link whose route stays as it is: a small dot on each end.
pub fn apply_port_link_look(c: &mut Connector) {
    c.start_arrow = ArrowHead::Dot;
    c.end_arrow = ArrowHead::Dot;
    c.arrow_size = 0;
}

/// How close (in pixels) two devices must be for a line between their ports to be a direct link.
const DIRECT_GAP: f32 = 14.0;

/// What goes on the Mac's clipboard when shapes are copied: their labels, one per line (what pasting into a text document would give), or a note when none has one.
pub fn words_of_copy(shapes: &[Shape]) -> String {
    let words: Vec<String> = shapes.iter().map(|s| s.text.trim().to_string()).filter(|t| !t.is_empty()).collect();
    let text = words.join("\n");
    let text: String = text.chars().take(2000).collect();
    if text.trim().is_empty() { "Crosspatch shapes".to_string() } else { text }
}

impl App {
    pub fn add_shape(&mut self, kind: ShapeKind, center: Pos2) -> u64 {
        self.checkpoint();
        let id = self.doc.alloc_id();
        let mut s = Shape::new(id, kind, center);
        self.theme_new_shape(&mut s);
        if self.snap {
            let r = Rect::from_center_size(center, s.size);
            s.center = snap_pos(r.min, self.snap_step()) + s.size / 2.0;
        }
        if kind == ShapeKind::Swimlane {
            // New lanes line up under the existing ones, same width; the first one fills the page width.
            let lanes: Vec<Rect> = self.cur().shapes.iter().filter(|o| o.kind == ShapeKind::Swimlane).map(|o| o.bounds()).collect();
            match lanes.iter().max_by(|a, b| a.max.y.total_cmp(&b.max.y)) {
                Some(last) => {
                    s.size.x = last.width();
                    s.center = pos2(last.center().x, last.max.y + s.size.y / 2.0);
                }
                None => {
                    let page = self.cur().size();
                    s.size.x = page.x - 96.0;
                    s.center = pos2(page.x / 2.0, 48.0 + s.size.y / 2.0);
                }
            }
            s.text = format!("Lane {}", lanes.len() + 1);
        }
        self.cur_mut().shapes.push(s);
        // Keep containers behind other shapes.
        if kind.is_container() {
            let page = self.cur_mut();
            let s = page.shapes.pop().unwrap();
            page.shapes.insert(0, s);
        }
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Added {}", kind.label().to_lowercase());
        self.cur_mut().fit_containers();
        id
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let shapes = self.selected_shapes();
        let conns = self.selected_conns();
        let page_idx = self.page;
        // Connectors glued to deleted shapes keep their position as free ends.
        let ends: Vec<(u64, Pos2, Pos2)> = {
            let page = &self.doc.pages[page_idx];
            page.connectors
                .iter()
                .map(|c| {
                    let ((a, _), (b, _)) = page.connector_ends(c);
                    (c.id, a, b)
                })
                .collect()
        };
        let page = &mut self.doc.pages[page_idx];
        for c in &mut page.connectors {
            let (_, a, b) = *ends.iter().find(|u| u.0 == c.id).unwrap();
            let glued = |e: &End| e.glued_shape().is_some_and(|s| shapes.contains(&s));
            if glued(&c.from) {
                c.from = End::Free(a);
            }
            if glued(&c.to) {
                c.to = End::Free(b);
            }
            // A line joined to a line that is being deleted stays where it ended.
            if c.from.glued_line().is_some_and(|h| conns.contains(&h)) {
                c.from = End::Free(a);
            }
            if c.to.glued_line().is_some_and(|h| conns.contains(&h)) {
                c.to = End::Free(b);
            }
        }
        page.shapes.retain(|s| !shapes.contains(&s.id));
        page.connectors.retain(|c| !conns.contains(&c.id));
        self.selection.clear();
        self.status = "Deleted".into();
    }

    pub fn copy_selection(&mut self) {
        let shapes = self.selected_shapes();
        let page = self.cur();
        let ss: Vec<Shape> = page.shapes.iter().filter(|s| shapes.contains(&s.id)).cloned().collect();
        let mut cs: Vec<Connector> = Vec::new();
        for c in &page.connectors {
            let glued_inside = |e: &End| e.glued_shape().is_some_and(|s| shapes.contains(&s));
            let selected = self.selection.contains(&Sel::Conn(c.id));
            if (glued_inside(&c.from) && glued_inside(&c.to)) || selected {
                let mut c = c.clone();
                let ((a, _), (b, _)) = page.connector_ends(&c);
                if !glued_inside(&c.from) && c.from.glued_line().is_none() {
                    c.from = End::Free(a);
                }
                if !glued_inside(&c.to) && c.to.glued_line().is_none() {
                    c.to = End::Free(b);
                }
                cs.push(c);
            }
        }
        // A junction on a line that is not being copied becomes a loose end where it was.
        let copied: std::collections::HashSet<u64> = cs.iter().map(|c| c.id).collect();
        for c in &mut cs {
            if let Some(orig) = page.connector(c.id) {
                let ((a, _), (b, _)) = page.connector_ends(orig);
                if c.from.glued_line().is_some_and(|h| !copied.contains(&h)) {
                    c.from = End::Free(a);
                }
                if c.to.glued_line().is_some_and(|h| !copied.contains(&h)) {
                    c.to = End::Free(b);
                }
            }
        }
        if ss.is_empty() && cs.is_empty() {
            return;
        }
        self.status = format!("Copied {} item(s)", ss.len() + cs.len());
        // The Mac's own clipboard gets the words of what was copied. Without something on it, the window toolkit sends no paste message at all when ⌘V is
        // pressed (it only reports a paste when the clipboard holds text or a picture), so the copied shapes could not be pasted; and a picture left on it
        // from earlier would be pasted instead of the shapes. (The shapes themselves stay in the program's own clipboard.)
        if !cfg!(test) {
            let words = words_of_copy(&ss);
            if let Ok(mut c) = arboard::Clipboard::new()
                && c.set_text(words.clone()).is_ok() {
                    self.clip_text_ours = Some(words);
                }
        }
        self.clipboard = (ss, cs);
        self.paste_count = 0;
    }

    pub fn paste(&mut self) {
        if self.clipboard.0.is_empty() && self.clipboard.1.is_empty() {
            return;
        }
        self.checkpoint();
        self.paste_count += 1;
        let off = vec2(24.0, 24.0) * self.paste_count as f32;
        let clip = self.clipboard.clone();
        self.selection = self.paste_clip(clip, off);
        self.status = "Pasted".into();
        self.cur_mut().fit_containers();
    }

    /// Put a copy of some shapes and lines on the page, moved by `off`, with new numbers (lines between the copied shapes join the copies). No undo step
    /// is made here; the new items are returned for the caller to select.
    pub fn paste_clip(&mut self, clip: (Vec<Shape>, Vec<Connector>), off: Vec2) -> Vec<Sel> {
        self.paste_clip_mapped(clip, off).0
    }

    /// As `paste_clip`, and also which new shape and which new line stands for each old one: (new items, old shape to new, old line to new).
    pub fn paste_clip_mapped(&mut self, clip: (Vec<Shape>, Vec<Connector>), off: Vec2) -> (Vec<Sel>, std::collections::HashMap<u64, u64>, std::collections::HashMap<u64, u64>) {
        let (ss, cs) = clip;
        let mut map = std::collections::HashMap::new();
        let mut group_map = std::collections::HashMap::new();
        let mut new_sel = Vec::new();
        let mut ovals: Vec<(u64, u64)> = Vec::new();
        for mut s in ss {
            let id = self.doc.alloc_id();
            map.insert(s.id, id);
            if let Some(lead) = s.bundle_of {
                ovals.push((id, lead));
            }
            s.id = id;
            s.center += off;
            if let Some(g) = s.group {
                let ng = *group_map.entry(g).or_insert_with(|| self.doc.alloc_id());
                s.group = Some(ng);
            }
            if let Some(g) = s.outer_group {
                s.outer_group = Some(*group_map.entry(g).or_insert_with(|| self.doc.alloc_id()));
            }
            new_sel.push(Sel::Shape(id));
            self.cur_mut().shapes.push(s);
        }
        let mut conn_map = std::collections::HashMap::new();
        for c in &cs {
            conn_map.insert(c.id, self.doc.alloc_id());
        }
        for mut c in cs {
            let id = conn_map[&c.id];
            c.parallel = c.parallel.and_then(|(lead, gap)| conn_map.get(&lead).map(|l| (*l, gap)));
            if let Some(g) = c.group {
                c.group = Some(*group_map.entry(g).or_insert_with(|| self.doc.alloc_id()));
            }
            c.bundle_of = c.bundle_of.and_then(|(lead, made)| conn_map.get(&lead).map(|n| (*n, made)));
            c.id = id;
            let remap = |e: End| match e {
                End::Point { shape, idx } => End::Point { shape: map[&shape], idx },
                End::Shape { shape } => End::Shape { shape: map[&shape] },
                End::Edge { shape, fx, fy } => End::Edge { shape: map[&shape], fx, fy },
                // Joined to a copied line: the copy joins the copy of that line (a line not copied was already turned into a loose end).
                End::Line { conn, t } => conn_map.get(&conn).map_or(End::Free(Pos2::ZERO + off), |n| End::Line { conn: *n, t }),
                End::Free(p) => End::Free(p + off),
            };
            c.from = remap(c.from);
            c.to = remap(c.to);
            for w in &mut c.waypoints {
                *w += off;
            }
            new_sel.push(Sel::Conn(id));
            self.cur_mut().connectors.push(c);
        }
        // A copied port-channel oval goes with the copy of its line (or, when the line was not copied, is just an oval).
        for (oval, lead) in ovals {
            let to = conn_map.get(&lead).copied();
            if let Some(s) = self.cur_mut().shape_mut(oval) {
                s.bundle_of = to;
            }
        }
        (new_sel, map, conn_map)
    }

    pub fn duplicate(&mut self) {
        let saved = (self.clipboard.clone(), self.paste_count);
        self.copy_selection();
        self.paste();
        self.clipboard = saved.0;
        self.paste_count = saved.1;
    }

    pub fn select_all(&mut self) {
        let page = self.cur();
        self.selection = page
            .shapes
            .iter()
            .map(|s| Sel::Shape(s.id))
            .chain(page.connectors.iter().map(|c| Sel::Conn(c.id)))
            .collect();
    }

    /// Whether any selected shape has been given its own shape with the yellow handle.
    pub fn selection_has_adjustment(&self) -> bool {
        self.selected_shapes().iter().any(|id| self.cur().shape(*id).is_some_and(|s| s.adjust.is_some()))
    }

    /// Put the selected shapes back to their kind's usual shape (undoes the yellow handle).
    pub fn reset_adjustment(&mut self) {
        if !self.selection_has_adjustment() {
            return;
        }
        let ids = self.selected_shapes();
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.adjust = None;
        }
        self.status = "Shape put back to its usual look".into();
    }

    /// Add to the selection every line that has an end on a selected shape (a line joined to a shape follows it, so this picks up everything that would move or break with it).
    pub fn select_attached_lines(&mut self) {
        let shapes = self.selected_shapes();
        let page = self.cur();
        let ids: Vec<u64> = page.connectors.iter().filter(|c| !page.layer_blocked(c.layer) && [c.from, c.to].iter().any(|e| e.glued_shape().is_some_and(|s| shapes.contains(&s)))).map(|c| c.id).collect();
        if shapes.is_empty() || ids.is_empty() {
            self.status = "No lines are attached to the selected shapes".into();
            return;
        }
        for id in ids {
            if !self.selection.contains(&Sel::Conn(id)) {
                self.selection.push(Sel::Conn(id));
            }
        }
        self.status = "Selected the lines attached to the selected shapes".into();
    }

    /// Draw the selected shapes in front of the lines (`true`), or behind them again (`false`, the usual).
    pub fn set_over_lines(&mut self, over: bool) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.over_lines = over;
        }
        self.status = if over { "In front of the lines".into() } else { "Behind the lines".into() };
    }

    pub fn bring_to_front(&mut self, front: bool) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        let (mut sel, rest): (Vec<Shape>, Vec<Shape>) = page.shapes.drain(..).partition(|s| ids.contains(&s.id));
        if front {
            page.shapes = rest;
            page.shapes.append(&mut sel);
        } else {
            page.shapes = sel;
            page.shapes.extend(rest);
        }
    }

    /// Group the selected shapes, and the lines selected with them (a line that is not joined to anything, or only to some of them, travels with the group too).
    pub fn group(&mut self) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            return;
        }
        let lines = self.selected_conns();
        self.checkpoint();
        let g = self.doc.alloc_id();
        // Grouping things that are already in groups (a stack of switches with its module) makes a group of groups: each keeps its own group inside.
        let nested = ids.iter().any(|id| self.cur().shape(*id).is_some_and(|s| s.group.is_some()));
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                if nested {
                    s.outer_group = Some(g);
                } else {
                    s.group = Some(g);
                }
            }
        }
        for c in self.cur_mut().connectors.iter_mut().filter(|c| lines.contains(&c.id)) {
            c.group = Some(g);
        }
        self.status = if nested { "Grouped (the groups inside it stay)".into() } else { "Grouped".into() };
    }

    pub fn ungroup(&mut self) {
        let ids = self.selected_shapes();
        let lines = self.selected_conns();
        self.checkpoint();
        // A group of groups comes apart one level at a time: the outer group first, the groups inside it staying.
        if ids.iter().any(|id| self.cur().shape(*id).is_some_and(|s| s.outer_group.is_some())) {
            for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
                s.outer_group = None;
            }
            self.status = "Ungrouped (the groups inside it stay)".into();
            return;
        }
        let mut groups: Vec<u64> = Vec::new();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                groups.extend(s.group);
                s.group = None;
            }
        }
        for c in self.cur_mut().connectors.iter_mut() {
            if lines.contains(&c.id) || c.group.is_some_and(|g| groups.contains(&g)) {
                c.group = None;
            }
        }
        self.status = "Ungrouped".into();
    }

    pub fn align(&mut self, how: &str) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            self.status = "Select two or more shapes to align".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        let first = page.shape(ids[0]).unwrap().bounds();
        for id in &ids[1..] {
            let s = page.shape_mut(*id).unwrap();
            let b = s.bounds();
            let d = match how {
                "left" => vec2(first.min.x - b.min.x, 0.0),
                "center" => vec2(first.center().x - b.center().x, 0.0),
                "right" => vec2(first.max.x - b.max.x, 0.0),
                "top" => vec2(0.0, first.min.y - b.min.y),
                "middle" => vec2(0.0, first.center().y - b.center().y),
                _ => vec2(0.0, first.max.y - b.max.y),
            };
            s.center += d;
        }
    }

    pub fn distribute(&mut self, horizontal: bool) {
        let ids = self.selected_shapes();
        if ids.len() < 3 {
            self.status = "Select three or more shapes to distribute".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        let mut items: Vec<(u64, f32)> = ids
            .iter()
            .map(|id| {
                let c = page.shape(*id).unwrap().center;
                (*id, if horizontal { c.x } else { c.y })
            })
            .collect();
        items.sort_by(|a, b| a.1.total_cmp(&b.1));
        let lo = items[0].1;
        let hi = items[items.len() - 1].1;
        let n = items.len() - 1;
        for (i, (id, _)) in items.iter().enumerate() {
            let v = lo + (hi - lo) * i as f32 / n as f32;
            let s = page.shape_mut(*id).unwrap();
            if horizontal {
                s.center.x = v;
            } else {
                s.center.y = v;
            }
        }
    }

    pub fn rotate_selection(&mut self, deg: f32) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.angle = (s.angle + deg).rem_euclid(360.0);
            }
        }
    }

    pub fn flip_selection(&mut self, horizontal: bool) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                if horizontal {
                    s.flip_x = !s.flip_x;
                } else {
                    s.flip_y = !s.flip_y;
                }
            }
        }
    }

    /// Apply a change to the style of every selected shape and connector.
    pub fn style_selection(&mut self, f: impl Fn(&mut Style)) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        self.apply_style(f);
    }

    /// `style_selection` for a change that comes as a stream (see `checkpoint_run`).
    pub fn style_selection_run(&mut self, now: f64, f: impl Fn(&mut Style)) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint_run(now);
        self.apply_style(f);
    }

    fn apply_style(&mut self, f: impl Fn(&mut Style)) {
        let shapes = self.selected_shapes();
        let conns = self.selected_conns();
        let page = self.cur_mut();
        for s in page.shapes.iter_mut().filter(|s| shapes.contains(&s.id)) {
            f(&mut s.style);
        }
        for c in page.connectors.iter_mut().filter(|c| conns.contains(&c.id)) {
            f(&mut c.style);
        }
    }

    /// Make the selected lines "direct links": a short straight line with a small dot on each end, for devices that connect straight to each other (the HA
    /// ports of a firewall pair), instead of a routed line with big arrowheads.
    pub fn make_direct_link(&mut self) {
        let conns = self.selected_conns();
        if conns.is_empty() {
            return;
        }
        self.checkpoint();
        for c in self.cur_mut().connectors.iter_mut().filter(|c| conns.contains(&c.id)) {
            c.waypoints.clear();
            apply_direct_look(c);
        }
        self.status = "Direct link: a short straight line with a small dot on each end".into();
    }

    pub fn set_routing(&mut self, r: Routing) {
        self.default_routing = r;
        let conns = self.selected_conns();
        self.checkpoint();
        let all = conns.is_empty();
        for c in &mut self.cur_mut().connectors {
            if all || conns.contains(&c.id) {
                if c.routing != r {
                    c.waypoints.clear();
                }
                c.routing = r;
            }
        }
    }
}
