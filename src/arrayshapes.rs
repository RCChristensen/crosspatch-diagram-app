// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Array: copy the selected shapes (and the lines between them) into a grid of rows and columns, with the gap you choose between the copies, in one step.

use crate::app::*;
use eframe::egui::{self, RichText, Vec2, vec2};

/// Most rows or columns, and most copies in all, that one Array makes.
pub const MAX_SIDE: usize = 100;
pub const MAX_COPIES: usize = 2000;
/// Most shapes and lines in the copies all together.
const MAX_ITEMS: usize = 20_000;

/// The Array window's choices.
pub struct ArrayState {
    pub open: bool,
    pub rows: usize,
    pub cols: usize,
    pub gap_x: f32,
    pub gap_y: f32,
}

impl Default for ArrayState {
    fn default() -> Self {
        ArrayState { open: false, rows: 2, cols: 3, gap_x: 24.0, gap_y: 24.0 }
    }
}

impl App {
    /// Copy the selection into a grid of `rows` by `cols` (the selection itself is the first cell). Returns the number of copies made.
    pub fn array_shapes(&mut self, rows: usize, cols: usize, gap_x: f32, gap_y: f32) -> usize {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|i| self.cur().shape(*i).is_some()).collect();
        if ids.is_empty() {
            self.status = "Array: select the shapes to copy first".into();
            return 0;
        }
        let (rows, cols) = (rows.clamp(1, MAX_SIDE), cols.clamp(1, MAX_SIDE));
        let copies = rows * cols - 1;
        if copies == 0 {
            self.status = "Array: one row and one column is the selection itself".into();
            return 0;
        }
        if copies > MAX_COPIES {
            self.status = format!("Array: up to {MAX_COPIES} copies at a time");
            return 0;
        }
        // The box around the selection sets the step: its size plus the gap.
        let bounds = ids.iter().filter_map(|i| self.cur().shape(*i)).fold(egui::Rect::NOTHING, |r, s| r.union(s.bounds()));
        let (gap_x, gap_y) = (if gap_x.is_finite() { gap_x.clamp(-5000.0, 5000.0) } else { 0.0 }, if gap_y.is_finite() { gap_y.clamp(-5000.0, 5000.0) } else { 0.0 });
        let step: Vec2 = vec2(bounds.width() + gap_x, bounds.height() + gap_y);
        // Take the copy through the clipboard code (lines between the selected shapes come along) without disturbing what is on the clipboard.
        let saved = (self.clipboard.clone(), self.paste_count);
        self.copy_selection();
        let clip = self.clipboard.clone();
        self.clipboard = saved.0;
        self.paste_count = saved.1;
        if (clip.0.len() + clip.1.len()) * copies > MAX_ITEMS {
            self.status = "Array: that would make too many shapes at once; select fewer or make fewer copies".into();
            return 0;
        }
        self.checkpoint();
        let mut selected = self.selection.clone();
        for r in 0..rows {
            for c in 0..cols {
                if r == 0 && c == 0 {
                    continue;
                }
                let made = self.paste_clip(clip.clone(), vec2(step.x * c as f32, step.y * r as f32));
                selected.extend(made);
            }
        }
        self.selection = selected;
        self.cur_mut().fit_containers();
        self.status = format!("Array: made {copies} cop{} in {rows} rows of {cols}", if copies == 1 { "y" } else { "ies" });
        copies
    }

    pub fn array_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.array.open;
        let mut go = false;
        let has = !self.selected_shapes().is_empty();
        crate::app::window("Array").open(&mut open).default_width(300.0).default_pos(egui::pos2(320.0, 160.0)).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Copy the selected shapes into a grid. The selection is the first cell; the other cells are copies, with the lines between selected shapes.")).size(11.0).weak());
            egui::Grid::new("array_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Rows"));
                ui.add(egui::DragValue::new(&mut self.feat.array.rows).range(1..=MAX_SIDE));
                ui.end_row();
                ui.label(&*crate::locale::t("Columns"));
                ui.add(egui::DragValue::new(&mut self.feat.array.cols).range(1..=MAX_SIDE));
                ui.end_row();
                ui.label(&*crate::locale::t("Gap across (pt)"));
                ui.add(egui::DragValue::new(&mut self.feat.array.gap_x).range(-500.0..=500.0).speed(1.0));
                ui.end_row();
                ui.label(&*crate::locale::t("Gap down (pt)"));
                ui.add(egui::DragValue::new(&mut self.feat.array.gap_y).range(-500.0..=500.0).speed(1.0));
                ui.end_row();
            });
            if !has {
                ui.label(RichText::new(&*crate::locale::t("Select the shapes to copy first.")).color(egui::Color32::from_rgb(0xB2, 0x6A, 0x00)));
            }
            if ui.add_enabled(has, crate::app::primary_button(&*crate::locale::t("Make the copies"))).clicked() {
                go = true;
            }
        });
        self.feat.array.open = open;
        if go {
            let a = &self.feat.array;
            let (r, c, gx, gy) = (a.rows, a.cols, a.gap_x, a.gap_y);
            self.array_shapes(r, c, gx, gy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use eframe::egui::pos2;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    #[test]
    fn a_selection_is_copied_into_a_grid_with_its_lines_and_the_clipboard_is_left_alone() {
        let mut a = app();
        let p = a.add_shape(ShapeKind::Process, pos2(100.0, 100.0));
        let q = a.add_shape(ShapeKind::Process, pos2(300.0, 100.0));
        for (id, x) in [(p, 100.0), (q, 300.0)] {
            let s = a.cur_mut().shape_mut(id).unwrap();
            s.size = vec2(80.0, 40.0);
            s.center = pos2(x, 100.0);
        }
        let cid = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: p }, End::Shape { shape: q }, Routing::Straight));
        a.clipboard = (vec![Shape::new(999, ShapeKind::Star, pos2(0.0, 0.0))], Vec::new());
        a.selection = vec![Sel::Shape(p), Sel::Shape(q), Sel::Conn(cid)];
        // 2 rows by 3 columns: the box is 280 wide (60..340) and 40 tall, so with gaps of 20 the steps are 300 and 60.
        assert_eq!(a.array_shapes(2, 3, 20.0, 20.0), 5);
        assert_eq!(a.cur().shapes.len(), 12);
        assert_eq!(a.cur().connectors.len(), 6, "every pair of copies has its own line");
        let xs: std::collections::BTreeSet<i32> = a.cur().shapes.iter().map(|s| s.center.x.round() as i32).collect();
        assert_eq!(xs.into_iter().collect::<Vec<_>>(), vec![100, 300, 400, 600, 700, 900]);
        let ys: std::collections::BTreeSet<i32> = a.cur().shapes.iter().map(|s| s.center.y.round() as i32).collect();
        assert_eq!(ys.into_iter().collect::<Vec<_>>(), vec![100, 160]);
        // Each copied line joins copies, not the originals.
        let ids: std::collections::HashSet<u64> = a.cur().shapes.iter().map(|s| s.id).collect();
        assert!(a.cur().connectors.iter().all(|c| ids.contains(&c.from.glued_shape().unwrap()) && ids.contains(&c.to.glued_shape().unwrap())));
        assert_eq!(a.selection.len(), 12 + 6, "everything is selected afterwards");
        assert_eq!(a.clipboard.0[0].id, 999, "the clipboard is as it was");
        // One undo step takes it all back.
        a.do_undo();
        assert_eq!(a.cur().shapes.len(), 2);
    }

    #[test]
    fn array_refuses_nothing_to_copy_one_cell_and_too_many_copies() {
        let mut a = app();
        assert_eq!(a.array_shapes(2, 2, 10.0, 10.0), 0);
        assert!(a.status.contains("select the shapes"));
        let p = a.add_shape(ShapeKind::Process, pos2(100.0, 100.0));
        a.selection = vec![Sel::Shape(p)];
        assert_eq!(a.array_shapes(1, 1, 10.0, 10.0), 0);
        assert_eq!(a.array_shapes(100, 100, 10.0, 10.0), 0, "10,000 copies is over the limit");
        assert_eq!(a.cur().shapes.len(), 1);
        // A silly gap is kept within bounds and does not panic.
        assert_eq!(a.array_shapes(1, 2, f32::NAN, f32::INFINITY), 1);
    }
}
