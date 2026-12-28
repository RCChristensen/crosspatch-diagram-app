// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Guide lines you pull out of the rulers: drag from the left ruler for a vertical line, from the top ruler for a horizontal one, let go on the page, and
//! shapes you move or resize snap to the line. Drag a line to move it; drag it back onto a ruler to take it away. Kept in the drawing (a `.diagram` file),
//! drawn only on screen (never printed or exported).

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2};
use serde::{Deserialize, Serialize};

/// Most guide lines on a page.
pub const MAX_GUIDES: usize = 100;
/// How close (screen points) the pointer must be to grab a line.
pub const GRAB_PX: f32 = 4.0;

/// A guide line: a vertical line at x = `pos`, or a horizontal line at y = `pos`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RulerGuide {
    pub vertical: bool,
    pub pos: f32,
}

/// The places of a page's guide lines, vertical ones (as x) or horizontal ones (as y).
pub fn positions(page: &Page, vertical: bool) -> Vec<f32> {
    page.ruler_guides.iter().filter(|g| g.vertical == vertical && g.pos.is_finite()).map(|g| g.pos).collect()
}

/// The guide line within `thr` page units of a point, nearest first.
pub fn near(page: &Page, p: Pos2, thr: f32) -> Option<usize> {
    page.ruler_guides
        .iter()
        .enumerate()
        .map(|(i, g)| (i, (if g.vertical { p.x } else { p.y } - g.pos).abs()))
        .filter(|(_, d)| *d <= thr)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Draw the guide lines across the drawing area.
pub fn draw(app: &App, painter: &Painter, view: &crate::render::View, rect: Rect) {
    let color = Color32::from_rgb(0x2E, 0x9C, 0xDB);
    for g in &app.cur().ruler_guides {
        if !g.pos.is_finite() {
            continue;
        }
        if g.vertical {
            let x = view.to_screen(pos2(g.pos, 0.0)).x;
            painter.line_segment([pos2(x, rect.min.y), pos2(x, rect.max.y)], Stroke::new(1.0, color));
        } else {
            let y = view.to_screen(pos2(0.0, g.pos)).y;
            painter.line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], Stroke::new(1.0, color));
        }
    }
}

/// Put guide `idx` where the pointer is (on the grid when snapping is on).
pub fn move_guide(app: &mut App, idx: usize, p: Pos2) {
    let step = app.snap_step();
    let snap = app.snap;
    let Some(g) = app.cur_mut().ruler_guides.get_mut(idx) else { return };
    let v = if g.vertical { p.x } else { p.y };
    if v.is_finite() {
        g.pos = if snap { (v / step).round() * step } else { v };
    }
}

/// Let go of a guide line: on a ruler (outside the drawing area) it is taken away.
pub fn finish_guide(app: &mut App, idx: usize, screen: Pos2) {
    if app.canvas_rect.contains(screen) {
        app.status = "Guide line placed: shapes you move snap to it; drag it back onto the ruler to remove it".into();
        return;
    }
    if idx < app.cur().ruler_guides.len() {
        app.cur_mut().ruler_guides.remove(idx);
        app.status = "Guide line removed".into();
    }
}

impl App {
    /// Take every guide line off the page.
    pub fn clear_ruler_guides(&mut self) {
        if self.cur().ruler_guides.is_empty() {
            self.status = "There are no guide lines on this page (drag from a ruler to make one)".into();
            return;
        }
        self.checkpoint();
        self.cur_mut().ruler_guides.clear();
        self.status = "Guide lines cleared".into();
    }
}

/// The two ruler strips: dragging out of one makes a guide line and carries it to where you let go.
pub fn ruler_strips(app: &mut App, ui: &mut Ui, full: Rect, rect: Rect, view: &crate::render::View) {
    if rect.min.x <= full.min.x + 1.0 {
        return;
    }
    let top = Rect::from_min_max(pos2(rect.min.x, full.min.y), pos2(full.max.x, rect.min.y));
    let left = Rect::from_min_max(pos2(full.min.x, rect.min.y), pos2(rect.min.x, full.max.y));
    // The left ruler makes vertical lines, the top ruler horizontal ones.
    for (vertical, strip) in [(true, left), (false, top)] {
        let r = ui.interact(strip, ui.scope_id().with(("ruler_guides", vertical)), Sense::drag());
        let at = ui.input(|i| i.pointer.interact_pos());
        if r.drag_started_by(egui::PointerButton::Primary) {
            if app.cur().ruler_guides.len() >= MAX_GUIDES {
                app.status = format!("A page holds up to {MAX_GUIDES} guide lines");
                continue;
            }
            app.checkpoint();
            app.cur_mut().ruler_guides.push(RulerGuide { vertical, pos: 0.0 });
            let idx = app.cur().ruler_guides.len() - 1;
            app.drag = Drag::Guide { idx };
            if let Some(cp) = at {
                move_guide(app, idx, view.to_page(cp));
            }
        }
        if let Drag::Guide { idx } = app.drag
            && r.dragged_by(egui::PointerButton::Primary)
            && let Some(cp) = at
        {
            move_guide(app, idx, view.to_page(cp));
        }
        if r.drag_stopped()
            && let Drag::Guide { idx } = app.drag
        {
            app.drag = Drag::None;
            match at {
                Some(cp) => finish_guide(app, idx, cp),
                None => finish_guide(app, idx, pos2(f32::MIN, f32::MIN)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a.snap = false;
        a.canvas_rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(800.0, 600.0));
        a
    }

    #[test]
    fn guides_are_found_moved_snapped_to_the_grid_and_removed_on_a_ruler() {
        let mut a = app();
        a.cur_mut().ruler_guides = vec![RulerGuide { vertical: true, pos: 200.0 }, RulerGuide { vertical: false, pos: 300.0 }];
        assert_eq!(positions(a.cur(), true), vec![200.0]);
        assert_eq!(positions(a.cur(), false), vec![300.0]);
        // Nearest within reach, and none when far.
        assert_eq!(near(a.cur(), pos2(203.0, 50.0), 4.0), Some(0));
        assert_eq!(near(a.cur(), pos2(50.0, 298.0), 4.0), Some(1));
        assert_eq!(near(a.cur(), pos2(50.0, 50.0), 4.0), None);
        // Moving takes the pointer's x for a vertical line and y for a horizontal one.
        move_guide(&mut a, 0, pos2(250.5, 999.0));
        move_guide(&mut a, 1, pos2(999.0, 120.0));
        assert_eq!((a.cur().ruler_guides[0].pos, a.cur().ruler_guides[1].pos), (250.5, 120.0));
        // With snapping on, to the grid.
        a.snap = true;
        let step = a.snap_step();
        move_guide(&mut a, 0, pos2(251.3, 0.0));
        assert!((a.cur().ruler_guides[0].pos / step).fract().abs() < 1e-3 || ((a.cur().ruler_guides[0].pos / step).fract() - 1.0).abs() < 1e-3);
        // A number that is not a number is ignored, and a bad index does nothing.
        move_guide(&mut a, 1, pos2(0.0, f32::NAN));
        assert_eq!(a.cur().ruler_guides[1].pos, 120.0);
        move_guide(&mut a, 9, pos2(1.0, 1.0));
        // Let go on the page: kept. On a ruler (outside the drawing area): removed.
        finish_guide(&mut a, 0, pos2(300.0, 300.0));
        assert_eq!(a.cur().ruler_guides.len(), 2);
        finish_guide(&mut a, 0, pos2(10.0, 300.0));
        assert_eq!(a.cur().ruler_guides.len(), 1);
        a.clear_ruler_guides();
        assert!(a.cur().ruler_guides.is_empty());
        a.clear_ruler_guides();
        assert!(a.status.contains("no guide lines"));
    }

    #[test]
    fn guide_lines_are_saved_and_a_moved_shape_snaps_to_them() {
        let mut a = app();
        a.cur_mut().ruler_guides = vec![RulerGuide { vertical: true, pos: 400.0 }];
        let json = serde_json::to_string(&a.doc).unwrap();
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pages[0].ruler_guides, a.cur().ruler_guides);
        // A drawing without any carries none and is as small as before.
        let plain = serde_json::to_string(&Document::blank()).unwrap();
        assert!(!plain.contains("ruler_guides"));
        // A box moved to within 6 of the line snaps its middle onto it.
        let s = crate::smartguides::snap_move_with(Rect::from_center_size(pos2(397.0, 100.0), egui::vec2(60.0, 40.0)), &[], &positions(a.cur(), true), &[], 6.0);
        assert!((s.dx - 3.0).abs() < 1e-4, "{s:?}");
        assert_eq!(s.guides, vec![(true, 400.0)]);
    }
}
