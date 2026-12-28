// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Small editing tools:
//!
//! * **Select related**: from the selected shapes, their parents (the shapes that have a line to them), children (the shapes they have a line to), siblings
//!   (the other children of their parents) or all their descendants. "Parent to child" is the way the lines point.
//! * **Swap**: two selected shapes change places.
//! * **Tidy Up**: the selected shapes are put in neat rows: each row's shapes level, the gaps in a row equal, and the gaps between rows equal.
//! * **Copy and Paste Size / Data**: take only the size, or only the shape data, of one shape and give it to others.
//! * **Copy as Text**: the words of the selected shapes and lines as plain text on the clipboard.

use crate::app::*;
use crate::model::*;
use eframe::egui::pos2;
use std::collections::{HashSet, VecDeque};

/// A shape being tidied: its id, centre x and y, width and height.
type Item = (u64, f32, f32, f32, f32);

/// Which shapes to add to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Related {
    Parents,
    Children,
    Siblings,
    Descendants,
}

impl App {
    fn lines_between(&self) -> Vec<(u64, u64)> {
        self.cur().connectors.iter().filter_map(|c| Some((c.from.glued_shape()?, c.to.glued_shape()?))).filter(|(a, b)| a != b).collect()
    }

    /// Select the shapes related to the selected ones by their lines (the selected ones stay selected). Returns how many were added.
    pub fn select_related(&mut self, kind: Related) -> usize {
        let start = self.selected_shapes();
        if start.is_empty() {
            self.status = "Select a shape first, then choose which related shapes to add".into();
            return 0;
        }
        let edges = self.lines_between();
        let page = self.cur();
        let mut found: Vec<u64> = Vec::new();
        match kind {
            Related::Parents => found.extend(edges.iter().filter(|(_, b)| start.contains(b)).map(|(a, _)| *a)),
            Related::Children => found.extend(edges.iter().filter(|(a, _)| start.contains(a)).map(|(_, b)| *b)),
            Related::Siblings => {
                let parents: HashSet<u64> = edges.iter().filter(|(_, b)| start.contains(b)).map(|(a, _)| *a).collect();
                found.extend(edges.iter().filter(|(a, _)| parents.contains(a)).map(|(_, b)| *b));
            }
            Related::Descendants => {
                let mut seen: HashSet<u64> = start.iter().copied().collect();
                let mut queue: VecDeque<u64> = start.iter().copied().collect();
                while let Some(v) = queue.pop_front() {
                    for (_, b) in edges.iter().filter(|(a, _)| *a == v) {
                        if seen.insert(*b) {
                            found.push(*b);
                            queue.push_back(*b);
                        }
                    }
                }
            }
        }
        let usable: Vec<u64> = found.into_iter().filter(|id| page.shape(*id).is_some_and(|s| !page.layer_blocked(s.layer))).collect();
        let mut added = 0;
        for id in usable {
            if !self.selection.contains(&Sel::Shape(id)) {
                self.selection.push(Sel::Shape(id));
                added += 1;
            }
        }
        let what = match kind {
            Related::Parents => "parent",
            Related::Children => "child",
            Related::Siblings => "sibling",
            Related::Descendants => "descendant",
        };
        self.status = if added == 0 { format!("No more {what}s found by the lines") } else { format!("Added {added} {what}{}", if added == 1 { "" } else if what == "child" { "ren" } else { "s" }) };
        added
    }

    /// Two selected shapes change places (their sizes stay; lines joined to them follow).
    pub fn swap_selected(&mut self) -> bool {
        let ids = self.selected_shapes();
        let [a, b] = ids[..] else {
            self.status = "Swap: select exactly two shapes".into();
            return false;
        };
        let (Some(ca), Some(cb)) = (self.cur().shape(a).map(|s| (s.center, s.lock.pos)), self.cur().shape(b).map(|s| (s.center, s.lock.pos))) else { return false };
        if ca.1 || cb.1 {
            self.status = "Swap: one of the shapes has its position locked".into();
            return false;
        }
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(a) {
            s.center = cb.0;
        }
        if let Some(s) = self.cur_mut().shape_mut(b) {
            s.center = ca.0;
        }
        self.status = "Swapped the two shapes".into();
        true
    }

    /// Put the selected shapes in tidy rows. Returns how many moved.
    pub fn tidy_up(&mut self) -> usize {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.lock.pos && !s.kind.is_container())).collect();
        if ids.len() < 3 {
            self.status = "Tidy Up: select three or more shapes".into();
            return 0;
        }
        let page = self.cur();
        let mut items: Vec<Item> = ids.iter().filter_map(|id| page.shape(*id)).map(|s| (s.id, s.center.x, s.center.y, s.bounds().width(), s.bounds().height())).collect();
        items.sort_by(|a, b| a.2.total_cmp(&b.2));
        // Rows: a shape joins the row whose middle it is within half a shape's height of.
        let mut rows: Vec<Vec<Item>> = Vec::new();
        for it in items {
            match rows.iter_mut().find(|r| {
                let mid = r.iter().map(|x| x.2).sum::<f32>() / r.len() as f32;
                let h = r.iter().map(|x| x.4).fold(it.4, f32::max);
                (it.2 - mid).abs() <= h * 0.6
            }) {
                Some(r) => r.push(it),
                None => rows.push(vec![it]),
            }
        }
        rows.sort_by(|a, b| (a.iter().map(|x| x.2).sum::<f32>() / a.len() as f32).total_cmp(&(b.iter().map(|x| x.2).sum::<f32>() / b.len() as f32)));
        for r in &mut rows {
            r.sort_by(|a, b| a.1.total_cmp(&b.1));
        }
        // Gaps: the average gap now in the rows (at least a little), and the average between rows.
        let mut gaps = Vec::new();
        for r in &rows {
            for w in r.windows(2) {
                gaps.push((w[1].1 - w[1].3 / 2.0) - (w[0].1 + w[0].3 / 2.0));
            }
        }
        let gap = if gaps.is_empty() { 40.0 } else { (gaps.iter().sum::<f32>() / gaps.len() as f32).max(8.0) };
        let row_mid: Vec<f32> = rows.iter().map(|r| r.iter().map(|x| x.2).sum::<f32>() / r.len() as f32).collect();
        let row_h: Vec<f32> = rows.iter().map(|r| r.iter().map(|x| x.4).fold(0.0, f32::max)).collect();
        let between: Vec<f32> = (1..rows.len()).map(|i| (row_mid[i] - row_h[i] / 2.0) - (row_mid[i - 1] + row_h[i - 1] / 2.0)).collect();
        let row_gap = if between.is_empty() { 0.0 } else { (between.iter().sum::<f32>() / between.len() as f32).max(8.0) };
        let mut y_top = row_mid[0] - row_h[0] / 2.0;
        let mut moves: Vec<(u64, f32, f32)> = Vec::new();
        for (ri, r) in rows.iter().enumerate() {
            let mid = y_top + row_h[ri] / 2.0;
            let mut x = r[0].1 - r[0].3 / 2.0;
            for it in r {
                moves.push((it.0, x + it.3 / 2.0, mid));
                x += it.3 + gap;
            }
            y_top += row_h[ri] + row_gap;
        }
        let changed: Vec<(u64, f32, f32)> = moves.into_iter().filter(|(id, x, y)| page.shape(*id).is_some_and(|s| (s.center.x - x).abs() > 0.01 || (s.center.y - y).abs() > 0.01)).collect();
        if changed.is_empty() {
            self.status = "Tidy Up: the shapes are tidy already".into();
            return 0;
        }
        self.checkpoint();
        for (id, x, y) in &changed {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                s.center = pos2(*x, *y);
            }
        }
        self.status = format!("Tidied {} shapes into {} row{}", ids.len(), rows.len(), if rows.len() == 1 { "" } else { "s" });
        changed.len()
    }

    fn first_selected_shape(&self) -> Option<&Shape> {
        self.selected_shapes().first().and_then(|id| self.cur().shape(*id))
    }

    pub fn copy_size(&mut self) -> bool {
        let Some(size) = self.first_selected_shape().map(|s| s.size) else {
            self.status = "Copy Size: select a shape first".into();
            return false;
        };
        self.feat.copied_size = Some(size);
        self.status = format!("Copied the size {:.0} \u{D7} {:.0}: select shapes and Paste Size", size.x, size.y);
        true
    }

    /// Give the selected shapes the copied size. Returns how many changed.
    pub fn paste_size(&mut self) -> usize {
        let Some(size) = self.feat.copied_size else {
            self.status = "Paste Size: copy a size first".into();
            return 0;
        };
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.lock.size && s.size != size)).collect();
        if ids.is_empty() {
            self.status = "Paste Size: nothing to change (select shapes of another size that are not locked)".into();
            return 0;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.size = size;
        }
        self.status = format!("Gave {} shape{} the copied size", ids.len(), if ids.len() == 1 { "" } else { "s" });
        ids.len()
    }

    pub fn copy_data(&mut self) -> bool {
        let Some(data) = self.first_selected_shape().map(|s| s.data.clone()).filter(|d| !d.is_empty()) else {
            self.status = "Copy Data: select a shape that has shape data".into();
            return false;
        };
        let n = data.len();
        self.feat.copied_data = Some(data);
        self.status = format!("Copied {n} data field{}: select shapes and Paste Data", if n == 1 { "" } else { "s" });
        true
    }

    /// Give the selected shapes the copied data fields: a field with the same name takes the new value, the others are added. Returns how many shapes changed.
    pub fn paste_data(&mut self) -> usize {
        let Some(data) = self.feat.copied_data.clone() else {
            self.status = "Paste Data: copy some shape data first".into();
            return 0;
        };
        let ids = self.selected_shapes();
        if ids.is_empty() {
            self.status = "Paste Data: select the shapes to give it to".into();
            return 0;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            for d in &data {
                match s.data.iter_mut().find(|x| x.label == d.label) {
                    Some(x) => x.value = d.value.clone(),
                    None => s.data.push(d.clone()),
                }
            }
        }
        self.status = format!("Pasted {} field{} onto {} shape{}", data.len(), if data.len() == 1 { "" } else { "s" }, ids.len(), if ids.len() == 1 { "" } else { "s" });
        ids.len()
    }

    /// The words of the selected shapes and lines (everything on the page when nothing is selected), in reading order, one label per line.
    pub fn selected_text(&self) -> String {
        let page = self.cur();
        let sel = &self.selection;
        let all = sel.is_empty();
        let mut items: Vec<(f32, f32, String)> = Vec::new();
        for s in page.shapes.iter().filter(|s| (all || sel.contains(&Sel::Shape(s.id))) && !s.text.trim().is_empty()) {
            items.push(((s.center.y / 40.0).round(), s.center.x, crate::fields::resolve(&s.text, &self.field_ctx(self.page))));
        }
        for c in page.connectors.iter().filter(|c| (all || sel.contains(&Sel::Conn(c.id))) && !c.text.trim().is_empty()) {
            let mid = page.connector_path(c).get(1).copied().unwrap_or_default();
            items.push(((mid.y / 40.0).round(), mid.x, c.text.clone()));
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        items.into_iter().map(|i| i.2).collect::<Vec<_>>().join("\n")
    }

    pub fn copy_as_text(&mut self) -> usize {
        let text = self.selected_text();
        let lines = text.lines().count();
        if text.is_empty() {
            self.status = "Copy as Text: there is no text to copy".into();
            return 0;
        }
        // (Tests never touch the real clipboard.)
        if !cfg!(test) && arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).is_err() {
            self.status = "Copy as Text: the clipboard could not be used".into();
            return 0;
        }
        self.status = format!("Copied the text of {lines} label{} to the clipboard", if lines == 1 { "" } else { "s" });
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn shape(a: &mut App, text: &str, at: (f32, f32)) -> u64 {
        let id = a.add_shape(ShapeKind::Rectangle, pos2(at.0, at.1));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.size = eframe::egui::vec2(100.0, 50.0);
        s.center = pos2(at.0, at.1);
        s.text = text.into();
        id
    }

    fn line(a: &mut App, x: u64, y: u64) {
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: x }, End::Shape { shape: y }, Routing::Straight));
    }

    #[test]
    fn related_shapes_are_found_by_the_way_the_lines_point() {
        let mut a = app();
        let (root, a1, a2, b1) = (shape(&mut a, "root", (300.0, 100.0)), shape(&mut a, "a1", (200.0, 300.0)), shape(&mut a, "a2", (400.0, 300.0)), shape(&mut a, "b1", (200.0, 500.0)));
        for (x, y) in [(root, a1), (root, a2), (a1, b1)] {
            line(&mut a, x, y);
        }
        a.selection = vec![Sel::Shape(a1)];
        assert_eq!(a.select_related(Related::Parents), 1);
        assert!(a.selection.contains(&Sel::Shape(root)));
        a.selection = vec![Sel::Shape(a1)];
        assert_eq!(a.select_related(Related::Children), 1);
        assert!(a.selection.contains(&Sel::Shape(b1)));
        a.selection = vec![Sel::Shape(a1)];
        assert_eq!(a.select_related(Related::Siblings), 1, "the parent's other child");
        assert!(a.selection.contains(&Sel::Shape(a2)));
        a.selection = vec![Sel::Shape(root)];
        assert_eq!(a.select_related(Related::Descendants), 3, "everything below, through the lines");
        assert_eq!(a.select_related(Related::Descendants), 0);
        assert!(a.status.contains("No more"));
        a.selection.clear();
        assert_eq!(a.select_related(Related::Children), 0);
        assert!(a.status.contains("Select a shape first"));
        // A loop of lines doesn't hang.
        line(&mut a, b1, root);
        a.selection = vec![Sel::Shape(root)];
        assert_eq!(a.select_related(Related::Descendants), 3);
    }

    #[test]
    fn two_shapes_swap_places_and_nothing_else_does() {
        let mut a = app();
        let (x, y, z) = (shape(&mut a, "x", (100.0, 100.0)), shape(&mut a, "y", (400.0, 300.0)), shape(&mut a, "z", (700.0, 100.0)));
        a.selection = vec![Sel::Shape(x), Sel::Shape(y), Sel::Shape(z)];
        assert!(!a.swap_selected());
        a.selection = vec![Sel::Shape(x), Sel::Shape(y)];
        let (cx, cy) = (a.cur().shape(x).unwrap().center, a.cur().shape(y).unwrap().center);
        assert!(a.swap_selected());
        assert_eq!((a.cur().shape(x).unwrap().center, a.cur().shape(y).unwrap().center), (cy, cx));
        a.do_undo();
        assert_eq!(a.cur().shape(x).unwrap().center, cx);
        a.cur_mut().shape_mut(y).unwrap().lock.pos = true;
        assert!(!a.swap_selected() && a.status.contains("locked"));
    }

    #[test]
    fn tidy_up_levels_rows_and_evens_the_gaps_and_does_nothing_to_a_tidy_set() {
        let mut a = app();
        // Two rows, a little crooked, with uneven gaps.
        let top: Vec<u64> = [(100.0, 100.0), (260.0, 110.0), (470.0, 95.0)].iter().map(|p| shape(&mut a, "t", *p)).collect();
        let low: Vec<u64> = [(100.0, 300.0), (330.0, 310.0)].iter().map(|p| shape(&mut a, "l", *p)).collect();
        a.selection = top.iter().chain(&low).map(|i| Sel::Shape(*i)).collect();
        assert!(a.tidy_up() > 0);
        let c = |a: &App, i: u64| a.cur().shape(i).unwrap().center;
        assert!((c(&a, top[0]).y - c(&a, top[1]).y).abs() < 0.01 && (c(&a, top[1]).y - c(&a, top[2]).y).abs() < 0.01, "a row is level");
        assert!((c(&a, low[0]).y - c(&a, low[1]).y).abs() < 0.01);
        let gap1 = (c(&a, top[1]).x - 50.0) - (c(&a, top[0]).x + 50.0);
        let gap2 = (c(&a, top[2]).x - 50.0) - (c(&a, top[1]).x + 50.0);
        assert!((gap1 - gap2).abs() < 0.01, "the gaps in a row are equal: {gap1} {gap2}");
        assert!(c(&a, low[0]).y > c(&a, top[0]).y + 50.0, "the rows keep their order");
        assert!((c(&a, top[0]).x - 100.0).abs() < 0.01, "the row starts where it started");
        assert_eq!(a.tidy_up(), 0, "tidy already");
        assert!(a.status.contains("tidy already"));
        a.selection.truncate(2);
        assert_eq!(a.tidy_up(), 0);
        assert!(a.status.contains("three or more"));
    }

    #[test]
    fn size_and_data_are_copied_and_pasted_apart_from_the_rest_of_the_shape() {
        let mut a = app();
        let src = shape(&mut a, "src", (100.0, 100.0));
        let (d1, d2) = (shape(&mut a, "d1", (400.0, 100.0)), shape(&mut a, "d2", (700.0, 100.0)));
        {
            let s = a.cur_mut().shape_mut(src).unwrap();
            s.size = eframe::egui::vec2(180.0, 70.0);
            s.data.push(DataField { label: "IP".into(), value: "10.0.0.1".into() });
            s.data.push(DataField { label: "Site".into(), value: "HQ".into() });
        }
        a.cur_mut().shape_mut(d1).unwrap().data.push(DataField { label: "IP".into(), value: "old".into() });
        a.selection = vec![Sel::Shape(src)];
        assert!(a.copy_size() && a.copy_data());
        a.selection = vec![Sel::Shape(d1), Sel::Shape(d2)];
        assert_eq!(a.paste_size(), 2);
        assert_eq!(a.cur().shape(d1).unwrap().size, eframe::egui::vec2(180.0, 70.0));
        assert_eq!(a.cur().shape(d1).unwrap().text, "d1", "only the size came across");
        assert_eq!(a.paste_size(), 0, "already that size");
        assert_eq!(a.paste_data(), 2);
        let ip = |a: &App, id: u64| a.cur().shape(id).unwrap().data.iter().filter(|d| d.label == "IP").map(|d| d.value.clone()).collect::<Vec<_>>();
        assert_eq!(ip(&a, d1), ["10.0.0.1"], "a field of the same name takes the new value, once");
        assert_eq!(ip(&a, d2), ["10.0.0.1"]);
        assert!(a.cur().shape(d2).unwrap().data.iter().any(|d| d.label == "Site" && d.value == "HQ"));
        // Nothing copied, nothing pasted; a shape without data can't be copied from.
        let mut b = app();
        let lone = shape(&mut b, "x", (100.0, 100.0));
        b.selection = vec![Sel::Shape(lone)];
        assert_eq!(b.paste_size(), 0);
        assert_eq!(b.paste_data(), 0);
        assert!(!b.copy_data());
        // A locked size is left alone.
        a.cur_mut().shape_mut(d1).unwrap().size = eframe::egui::vec2(50.0, 50.0);
        a.cur_mut().shape_mut(d1).unwrap().lock.size = true;
        a.selection = vec![Sel::Shape(d1)];
        assert_eq!(a.paste_size(), 0);
    }

    #[test]
    fn the_text_of_the_selection_comes_in_reading_order_with_line_labels() {
        let mut a = app();
        let (b, c, d) = (shape(&mut a, "second", (400.0, 100.0)), shape(&mut a, "first", (100.0, 100.0)), shape(&mut a, "below", (100.0, 400.0)));
        shape(&mut a, "   ", (700.0, 100.0));
        line(&mut a, c, b);
        a.cur_mut().connectors[0].text = "link".into();
        a.selection.clear();
        assert_eq!(a.selected_text(), "first\nlink\nsecond\nbelow");
        a.selection = vec![Sel::Shape(d), Sel::Shape(c)];
        assert_eq!(a.selected_text(), "first\nbelow");
        assert_eq!(a.copy_as_text(), 2);
        assert!(a.status.contains("2 labels"));
        let mut empty = app();
        assert_eq!(empty.copy_as_text(), 0);
    }
}
