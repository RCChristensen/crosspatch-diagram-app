// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Edit Points: pull the corners of a shape's outline into a new shape.
//!
//! Select one shape and choose Home > Operations > Edit Points (or search for it with Cmd-K). A shape that is not already a drawn outline (a rectangle,
//! a diamond, a stencil shape) is first turned into one with the same look, text and lines, so its corners can be moved. Then:
//!   - drag a corner (a white square) to move it;
//!   - double-click an edge to add a corner there;
//!   - click a corner to select it (it fills in) and press Delete to take it out (an outline keeps at least three);
//!   - Esc, or clicking anything else, finishes.
//!
//! Outlines here are straight stretches between corners (curves in an imported or drawn shape are already many short stretches), so a corner is all
//! there is to edit; a curved handle would need a curve in the shape's outline, which the format has no place for yet.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Ui, pos2, vec2};

/// The shape being edited and the corner selected in it (path number, corner number).
pub struct EditPoints {
    pub id: u64,
    pub selected: Option<(usize, usize)>,
}

/// How close (screen points) a click must be to a corner or an edge to count.
const GRAB: f32 = 7.0;
/// An outline keeps at least this many corners.
const MIN_CORNERS: usize = 3;

/// The page position of a point of a drawn outline.
fn page_of(s: &Shape, q: Pos2) -> Pos2 {
    s.to_page(pos2(q.x * s.size.x, q.y * s.size.y))
}

/// The outline's points with the turn and flip taken out: the shape is upright afterwards and its box fits its points exactly.
pub fn refit(s: &mut Shape) {
    let pages: Vec<Vec<Pos2>> = s.paths.iter().map(|p| p.pts.iter().map(|q| page_of(s, *q)).collect()).collect();
    let mut lo = pos2(f32::MAX, f32::MAX);
    let mut hi = pos2(f32::MIN, f32::MIN);
    for q in pages.iter().flatten() {
        lo = pos2(lo.x.min(q.x), lo.y.min(q.y));
        hi = pos2(hi.x.max(q.x), hi.y.max(q.y));
    }
    if lo.x > hi.x {
        return;
    }
    let size = vec2((hi.x - lo.x).max(2.0), (hi.y - lo.y).max(2.0));
    let mid = pos2((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    for (p, pg) in s.paths.iter_mut().zip(&pages) {
        p.pts = pg.iter().map(|q| pos2((q.x - mid.x) / size.x, (q.y - mid.y) / size.y)).collect();
    }
    s.center = mid;
    s.size = size;
    s.angle = 0.0;
    s.flip_x = false;
    s.flip_y = false;
}

/// The corner (path, number) under a page position, if any.
fn corner_at(s: &Shape, p: Pos2, zoom: f32) -> Option<(usize, usize)> {
    let reach = GRAB / zoom.max(0.01);
    let mut best: Option<(f32, (usize, usize))> = None;
    for (pi, path) in s.paths.iter().enumerate() {
        for (i, q) in path.pts.iter().enumerate() {
            let d = page_of(s, *q).distance(p);
            if d <= reach && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, (pi, i)));
            }
        }
    }
    best.map(|(_, k)| k)
}

/// The edge under a page position: the path, the corner it starts at, and where on it (as a point of the outline, in the shape's own units).
fn edge_at(s: &Shape, p: Pos2, zoom: f32) -> Option<(usize, usize, Pos2)> {
    let reach = GRAB / zoom.max(0.01);
    let mut best: Option<(f32, (usize, usize, Pos2))> = None;
    for (pi, path) in s.paths.iter().enumerate() {
        let n = path.pts.len();
        if n < 2 {
            continue;
        }
        let last = if path.closed { n } else { n - 1 };
        for i in 0..last {
            let a = page_of(s, path.pts[i]);
            let b = page_of(s, path.pts[(i + 1) % n]);
            let ab = b - a;
            let len2 = ab.length_sq();
            if len2 < 1e-6 {
                continue;
            }
            let t = (((p - a).dot(ab)) / len2).clamp(0.0, 1.0);
            let foot = a + ab * t;
            let d = foot.distance(p);
            if d <= reach && best.is_none_or(|(bd, _)| d < bd) {
                let (u, v) = (path.pts[i], path.pts[(i + 1) % n]);
                let q = pos2(u.x + (v.x - u.x) * t, u.y + (v.y - u.y) * t);
                best = Some((d, (pi, i, q)));
            }
        }
    }
    best.map(|(_, e)| e)
}

/// Start of a drag: a corner of the shape being edited is under the pointer.
pub fn begin_drag(app: &mut App, view: &crate::render::View, start: Pos2) -> Option<Drag> {
    let id = app.edit_pts.as_ref()?.id;
    let (path, idx) = corner_at(app.cur().shape(id)?, start, view.zoom)?;
    app.checkpoint();
    if let Some(e) = &mut app.edit_pts {
        e.selected = Some((path, idx));
    }
    Some(Drag::Vertex { id, path, idx })
}

/// Move a corner to a page position (while dragging).
pub fn move_vertex(app: &mut App, id: u64, path: usize, idx: usize, p: Pos2) {
    let snap = app.snap;
    if let Some(s) = app.cur_mut().shape_mut(id) {
        let mut p = p;
        if snap {
            p = pos2((p.x / 12.0).round() * 12.0, (p.y / 12.0).round() * 12.0);
        }
        let local = s.to_local(p);
        let (w, h) = (s.size.x.max(1.0), s.size.y.max(1.0));
        if let Some(q) = s.paths.get_mut(path).and_then(|pp| pp.pts.get_mut(idx)) {
            *q = pos2(local.x / w, local.y / h);
        }
    }
}

/// The drag is over: the shape's box is fitted to its new outline.
pub fn finish_vertex(app: &mut App, id: u64) {
    if let Some(s) = app.cur_mut().shape_mut(id) {
        refit(s);
    }
    // The selected corner keeps its number: refitting changes the numbers' positions, not their order.
}

impl App {
    /// Turn the one selected shape into an outline whose corners can be edited, and start editing them.
    pub fn start_edit_points(&mut self) {
        let ids = self.selected_shapes();
        if ids.len() != 1 || self.selection.len() != 1 {
            self.status = "Edit Points: select one shape first".into();
            return;
        }
        let id = ids[0];
        let Some(shape) = self.cur().shape(id).cloned() else { return };
        if shape.kind.is_container() || shape.lock.pos || shape.lock.size {
            self.status = "Edit Points: containers and locked shapes can't be edited (unlock them first)".into();
            return;
        }
        if !shape.images.is_empty() {
            self.status = "Edit Points: a shape that holds a picture can't have its corners edited".into();
            return;
        }
        self.commit_edit();
        if shape.kind == ShapeKind::Custom {
            if shape.angle != 0.0 || shape.flip_x || shape.flip_y {
                self.checkpoint();
                if let Some(s) = self.cur_mut().shape_mut(id) {
                    refit(s);
                }
            }
        } else {
            let converted = crate::shapeops::region_of_shape(&shape).ok().and_then(|r| crate::shapeops::paths_for(&r));
            let Some((paths, mid, size)) = converted else {
                self.status = "Edit Points: this shape has no outline that can be edited".into();
                return;
            };
            self.checkpoint();
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.kind = ShapeKind::Custom;
                s.paths = paths;
                s.center = mid;
                s.size = size;
                s.angle = 0.0;
                s.flip_x = false;
                s.flip_y = false;
            }
        }
        self.edit_pts = Some(EditPoints { id, selected: None });
        self.status = "Edit Points: drag a corner; double-click an edge to add one; click a corner and press Delete to remove it; Esc when done".into();
    }

    /// Delete pressed: take out the selected corner. False when no corner is being edited, so Delete deletes shapes as usual.
    pub fn delete_selected_vertex(&mut self) -> bool {
        let Some(e) = &self.edit_pts else { return false };
        let (id, sel) = (e.id, e.selected);
        let Some((pi, i)) = sel else { return false };
        let n = self.cur().shape(id).and_then(|s| s.paths.get(pi)).map(|p| p.pts.len()).unwrap_or(0);
        if n <= MIN_CORNERS {
            self.status = format!("An outline keeps at least {MIN_CORNERS} corners");
            return true;
        }
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.paths[pi].pts.remove(i);
            refit(s);
        }
        if let Some(e) = &mut self.edit_pts {
            e.selected = None;
        }
        true
    }

    /// Add a corner on the edge under a page position. True if there was an edge.
    pub fn add_vertex_at(&mut self, p: Pos2, zoom: f32) -> bool {
        let Some(id) = self.edit_pts.as_ref().map(|e| e.id) else { return false };
        let Some((pi, i, q)) = self.cur().shape(id).and_then(|s| edge_at(s, p, zoom)) else { return false };
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.paths[pi].pts.insert(i + 1, q);
            refit(s);
        }
        if let Some(e) = &mut self.edit_pts {
            e.selected = Some((pi, i + 1));
        }
        true
    }
}

/// Each frame while editing: stop when the shape is no longer the one selected, handle clicks, and draw the corners.
pub fn overlay(app: &mut App, ui: &Ui, resp: &egui::Response, view: &crate::render::View, painter: &egui::Painter) {
    let Some(id) = app.edit_pts.as_ref().map(|e| e.id) else { return };
    if app.selection != [Sel::Shape(id)] || app.cur().shape(id).is_none() || app.presenting {
        app.edit_pts = None;
        return;
    }
    let pointer = ui.input(|i| i.pointer.interact_pos());
    if let Some(at) = pointer.map(|p| view.to_page(p)) {
        if resp.double_clicked() {
            app.add_vertex_at(at, view.zoom);
        } else if resp.clicked() {
            let hit = app.cur().shape(id).and_then(|s| corner_at(s, at, view.zoom));
            if let Some(e) = &mut app.edit_pts {
                e.selected = hit;
            }
        }
    }
    let Some(s) = app.cur().shape(id) else { return };
    let selected = app.edit_pts.as_ref().and_then(|e| e.selected);
    let line = Stroke::new(1.5, SELECT);
    for (pi, path) in s.paths.iter().enumerate() {
        let n = path.pts.len();
        for (i, q) in path.pts.iter().enumerate() {
            let c = view.to_screen(page_of(s, *q));
            let chosen = selected == Some((pi, i));
            let r = Rect::from_center_size(c, vec2(9.0, 9.0));
            painter.rect(r, 1.0, if chosen { SELECT } else { Color32::WHITE }, line, egui::StrokeKind::Middle);
            // A faint dot half way along each edge shows where double-clicking adds a corner.
            if n >= 2 && (path.closed || i + 1 < n) {
                let m = view.to_screen(page_of(s, pos2((q.x + path.pts[(i + 1) % n].x) / 2.0, (q.y + path.pts[(i + 1) % n].y) / 2.0)));
                painter.circle_filled(m, 2.5, SELECT.gamma_multiply(0.45));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_selected_rectangle() -> (App, u64) {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(300.0, 300.0));
        s.size = vec2(100.0, 60.0);
        s.text = "box".into();
        a.cur_mut().shapes.push(s);
        a.selection = vec![Sel::Shape(id)];
        (a, id)
    }

    #[test]
    fn a_rectangle_becomes_an_outline_with_four_corners_and_keeps_its_look() {
        let (mut a, id) = app_with_selected_rectangle();
        a.start_edit_points();
        let s = a.cur().shape(id).unwrap();
        assert_eq!(s.kind, ShapeKind::Custom);
        assert_eq!(s.text, "box");
        assert!(a.edit_pts.is_some());
        assert_eq!(s.paths[0].pts.len(), 4, "{:?}", s.paths[0].pts);
        assert!((s.size.x - 100.0).abs() < 0.5 && (s.size.y - 60.0).abs() < 0.5);
    }

    #[test]
    fn moving_adding_and_removing_corners() {
        let (mut a, id) = app_with_selected_rectangle();
        a.start_edit_points();
        // Pull the first corner out past the old box: the box grows to fit, upright.
        let first = page_of(a.cur().shape(id).unwrap(), a.cur().shape(id).unwrap().paths[0].pts[0]);
        move_vertex(&mut a, id, 0, 0, first - vec2(40.0, 40.0));
        finish_vertex(&mut a, id);
        let s = a.cur().shape(id).unwrap();
        assert!(s.size.x > 100.0 && s.size.y > 60.0, "{:?}", s.size);
        // Add a corner on the top edge, then take it out again.
        let n = s.paths[0].pts.len();
        let a0 = page_of(s, s.paths[0].pts[0]);
        let a1 = page_of(s, s.paths[0].pts[1]);
        let mid = pos2((a0.x + a1.x) / 2.0, (a0.y + a1.y) / 2.0);
        assert!(a.add_vertex_at(mid, 1.0));
        assert_eq!(a.cur().shape(id).unwrap().paths[0].pts.len(), n + 1);
        assert!(a.delete_selected_vertex());
        assert_eq!(a.cur().shape(id).unwrap().paths[0].pts.len(), n);
        // A triangle is the least an outline keeps.
        for _ in 0..4 {
            if let Some(e) = &mut a.edit_pts {
                e.selected = Some((0, 0));
            }
            a.delete_selected_vertex();
        }
        assert_eq!(a.cur().shape(id).unwrap().paths[0].pts.len(), MIN_CORNERS);
        // The whole editing session undoes step by step.
        let u = a.undo.len();
        a.do_undo();
        assert_eq!(a.undo.len(), u - 1);
    }

    #[test]
    fn a_turned_outline_is_made_upright_without_moving_on_the_page() {
        let (mut a, id) = app_with_selected_rectangle();
        a.start_edit_points();
        a.cur_mut().shape_mut(id).unwrap().angle = 30.0;
        let before: Vec<Pos2> = {
            let s = a.cur().shape(id).unwrap();
            s.paths[0].pts.iter().map(|q| page_of(s, *q)).collect()
        };
        a.edit_pts = None;
        a.selection = vec![Sel::Shape(id)];
        a.start_edit_points();
        let s = a.cur().shape(id).unwrap();
        assert_eq!(s.angle, 0.0);
        let after: Vec<Pos2> = s.paths[0].pts.iter().map(|q| page_of(s, *q)).collect();
        for (x, y) in before.iter().zip(&after) {
            assert!(x.distance(*y) < 0.01, "{x:?} {y:?}");
        }
    }

    #[test]
    fn several_shapes_or_none_are_refused() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.selection.clear();
        a.start_edit_points();
        assert!(a.edit_pts.is_none());
        assert!(a.status.contains("select one shape"));
    }
}
