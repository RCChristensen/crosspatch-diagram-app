// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Several shapes treated as one block: when two or more shapes (or a whole group) are selected, the box around them gets resize handles and a turn handle.
//! Dragging a handle scales or turns every selected shape together about the opposite side (or the middle of the box), and the bends and loose ends of the
//! lines between them go along. Also: clicking a shape of a group that is already selected picks that one shape, so it can be moved, restyled or edited
//! without ungrouping. The geometry is pure functions of numbers, so it is tested without a window.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// Smallest a shape is scaled down to, in page units.
const MIN_SIZE: f32 = 6.0;
/// Smallest scale one drag may reach (so a block is never flipped inside out or squashed to nothing).
const MIN_SCALE: f32 = 0.05;
/// Most shapes one block drag moves.
const MAX_BLOCK: usize = 3000;

/// The eight handle directions, in the same order as a single shape's (corners and sides, clockwise from the top left).
pub fn dirs() -> [(f32, f32); 8] {
    [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)]
}

/// The box around the selected shapes.
pub fn area_of(page: &Page, ids: &[u64]) -> Option<Rect> {
    let r = ids.iter().filter_map(|i| page.shape(*i)).fold(Rect::NOTHING, |r, s| r.union(s.bounds()));
    (r.is_positive() && r.width().is_finite() && r.height().is_finite()).then_some(r)
}

/// Where the eight resize handles of a box sit.
pub fn handle_points(area: Rect) -> [Pos2; 8] {
    dirs().map(|(x, y)| pos2(area.center().x + x * area.width() / 2.0, area.center().y + y * area.height() / 2.0))
}

/// Where the turn handle sits: diagonally outside the top right corner.
pub fn rotate_point(area: Rect, zoom: f32) -> Pos2 {
    let off = 16.0 / zoom.max(0.01);
    pos2(area.max.x + off, area.min.y - off)
}

/// The fixed point and the two scale factors for dragging handle `handle` of `area` to `p`. A corner dragged with Shift keeps the box's proportions.
pub fn scale_factors(area: Rect, handle: usize, p: Pos2, shift: bool) -> (Pos2, f32, f32) {
    let (hx, hy) = dirs()[handle.min(7)];
    let anchor = pos2(area.center().x - hx * area.width() / 2.0, area.center().y - hy * area.height() / 2.0);
    let mut sx = if hx != 0.0 { ((p.x - anchor.x) * hx / area.width().max(0.001)).max(MIN_SCALE) } else { 1.0 };
    let mut sy = if hy != 0.0 { ((p.y - anchor.y) * hy / area.height().max(0.001)).max(MIN_SCALE) } else { 1.0 };
    if shift && hx != 0.0 && hy != 0.0 {
        let s = if (sx - 1.0).abs() > (sy - 1.0).abs() { sx } else { sy };
        (sx, sy) = (s, s);
    }
    if !sx.is_finite() || !sy.is_finite() {
        (sx, sy) = (1.0, 1.0);
    }
    (anchor, sx, sy)
}

/// A point scaled about the fixed point.
pub fn scale_point(p: Pos2, anchor: Pos2, sx: f32, sy: f32) -> Pos2 {
    pos2(anchor.x + (p.x - anchor.x) * sx, anchor.y + (p.y - anchor.y) * sy)
}

/// A shape's middle and size after the block is scaled. A shape turned a quarter has its width and height swapped round; one turned some other way is
/// scaled evenly (so it is never sheared), by the geometric mean of the two factors.
pub fn scaled_shape(o: &Shape, anchor: Pos2, sx: f32, sy: f32) -> (Pos2, Vec2) {
    let a = o.angle.rem_euclid(180.0);
    let (fx, fy) = if a < 1.0 || a > 179.0 {
        (sx, sy)
    } else if (a - 90.0).abs() < 1.0 {
        (sy, sx)
    } else {
        let f = (sx * sy).sqrt();
        (f, f)
    };
    let size = vec2((o.size.x * fx).max(MIN_SIZE), (o.size.y * fy).max(MIN_SIZE));
    (scale_point(o.center, anchor, sx, sy), size)
}

/// A point turned about `c` by `rad` radians (clockwise on the page, as shape angles are).
pub fn turn_point(p: Pos2, c: Pos2, rad: f32) -> Pos2 {
    let (s, k) = rad.sin_cos();
    let d = p - c;
    c + vec2(d.x * k - d.y * s, d.x * s + d.y * k)
}

/// How far the pointer has turned about the middle of the box since the drag began, in degrees: to whole steps of 15 (single degrees with Shift).
pub fn turn_degrees(c: Pos2, start: Pos2, p: Pos2, fine: bool) -> f32 {
    let (a0, a1) = ((start.y - c.y).atan2(start.x - c.x), (p.y - c.y).atan2(p.x - c.x));
    let mut d = (a1 - a0).to_degrees();
    if !d.is_finite() {
        return 0.0;
    }
    while d > 180.0 {
        d -= 360.0;
    }
    while d < -180.0 {
        d += 360.0;
    }
    let step = if fine { 1.0 } else { 15.0 };
    (d / step).round() * step
}

/// What a block drag remembers: the shapes as they were and the lines that travel with them.
pub struct BlockStart {
    pub shapes: Vec<Shape>,
    pub conns: Vec<(u64, Vec<Pos2>, End, End)>,
}

impl App {
    /// Start scaling (a handle number) or turning (None) the selected shapes as a block. None if there is no block to move.
    pub fn begin_block(&mut self, handle: Option<usize>, start: Pos2) -> Drag {
        let ids: Vec<u64> = self.selected_shapes();
        if ids.len() < 2 || ids.len() > MAX_BLOCK {
            return Drag::None;
        }
        let Some(area) = area_of(self.cur(), &ids) else { return Drag::None };
        self.checkpoint();
        let page = self.cur();
        let shapes: Vec<Shape> = ids.iter().filter_map(|i| page.shape(*i)).filter(|s| !s.lock.pos).cloned().collect();
        let moving: std::collections::HashSet<u64> = shapes.iter().map(|s| s.id).collect();
        let selected: Vec<u64> = self.selected_conns();
        let conns = page
            .connectors
            .iter()
            .filter(|c| {
                let travels = |e: &End| e.glued_shape().is_some_and(|s| moving.contains(&s));
                selected.contains(&c.id) || (travels(&c.from) && travels(&c.to))
            })
            .map(|c| (c.id, c.waypoints.clone(), c.from, c.to))
            .collect();
        Drag::Block { handle, area, start, origin: BlockStart { shapes, conns } }
    }
}

/// How a block drag moves a point (a bend of a line), and a shape (its middle, size and angle).
type PointMap = Box<dyn Fn(Pos2) -> Pos2>;
type ShapeMap = Box<dyn Fn(&Shape) -> (Pos2, Vec2, f32)>;

/// Carry out a block drag with the pointer at `p`.
pub fn update(app: &mut App, handle: Option<usize>, area: Rect, start: Pos2, origin: &BlockStart, p: Pos2, shift: bool) {
    let (map_point, map_shape): (PointMap, ShapeMap) = match handle {
        Some(h) => {
            let (anchor, sx, sy) = scale_factors(area, h, p, shift);
            app.status = format!("Scaling the selection: {:.0}% across, {:.0}% down (hold Shift on a corner to keep its proportions)", sx * 100.0, sy * 100.0);
            (
                Box::new(move |q| scale_point(q, anchor, sx, sy)),
                Box::new(move |o| {
                    let (c, size) = scaled_shape(o, anchor, sx, sy);
                    (c, if o.lock.size { o.size } else { size }, o.angle)
                }),
            )
        }
        None => {
            let c = area.center();
            let deg = turn_degrees(c, start, p, shift);
            app.status = format!("Turning the selection {deg:.0} degrees (hold Shift for single degrees)");
            (Box::new(move |q| turn_point(q, c, deg.to_radians())), Box::new(move |o| (turn_point(o.center, c, deg.to_radians()), o.size, (o.angle + deg).rem_euclid(360.0))))
        }
    };
    let page = app.cur_mut();
    for o in &origin.shapes {
        let (center, size, angle) = map_shape(o);
        if let Some(s) = page.shape_mut(o.id) {
            s.center = center;
            if !s.lock.size || handle.is_none() {
                s.size = size;
            }
            s.angle = angle;
        }
    }
    for (id, wps, from, to) in &origin.conns {
        if let Some(c) = page.connectors.iter_mut().find(|c| c.id == *id) {
            c.waypoints = wps.iter().map(|w| map_point(*w)).collect();
            if let End::Free(q) = from {
                c.from = End::Free(map_point(*q));
            }
            if let End::Free(q) = to {
                c.to = End::Free(map_point(*q));
            }
        }
    }
}

impl App {
    /// A click on a shape: a group is picked whole; but once a group (or one of its shapes) is selected, clicking a shape of it picks that one shape, so it
    /// can be moved, restyled or edited without ungrouping. Shift-click adds and removes as usual.
    pub fn click_select(&mut self, id: u64, additive: bool) {
        if !additive && self.picks_inside_group(id) {
            self.selection = vec![Sel::Shape(id)];
            self.status = "One shape of the group is selected (click outside the group, or press Esc, to leave it)".into();
            return;
        }
        self.select_shape(id, additive);
        if !additive
            && let Some(g) = self.cur().shape(id).and_then(|s| s.group)
            && self.cur().shapes.iter().filter(|s| s.group == Some(g)).count() > 1
        {
            self.status = "Group selected: click a shape of it again to pick just that shape".into();
        }
    }

    /// Is a shape of a group being clicked while that group (or part of it) is already the whole selection?
    pub fn picks_inside_group(&self, id: u64) -> bool {
        let Some(g) = self.cur().shape(id).and_then(|s| s.group) else { return false };
        let sel = self.selected_shapes();
        !sel.is_empty() && self.selection.len() == sel.len() && sel.iter().all(|i| self.cur().shape(*i).is_some_and(|s| s.group == Some(g)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }

    #[test]
    fn dragging_a_handle_scales_about_the_opposite_side() {
        let area = rect(100.0, 100.0, 300.0, 200.0);
        // The bottom right corner (4) dragged to double the width and height: the top left stays put.
        let (anchor, sx, sy) = scale_factors(area, 4, pos2(500.0, 300.0), false);
        assert_eq!((anchor, sx, sy), (pos2(100.0, 100.0), 2.0, 2.0));
        // A side handle (3, right) changes only the width.
        let (anchor, sx, sy) = scale_factors(area, 3, pos2(400.0, 999.0), false);
        assert_eq!((anchor, sx, sy), (pos2(100.0, 150.0), 1.5, 1.0));
        // The left side (7) dragged right past the opposite side is held at a small scale, never turned inside out.
        let (_, sx, _) = scale_factors(area, 7, pos2(900.0, 150.0), false);
        assert_eq!(sx, MIN_SCALE);
        // Shift on a corner keeps the proportions (the bigger change wins).
        let (_, sx, sy) = scale_factors(area, 4, pos2(500.0, 220.0), true);
        assert_eq!(sx, sy);
        assert_eq!(sx, 2.0);
        // Nonsense in, no nonsense out.
        let (_, sx, sy) = scale_factors(area, 4, pos2(f32::NAN, 1.0), false);
        assert!(sx.is_finite() && sy.is_finite());
    }

    #[test]
    fn shapes_scale_by_their_own_axes_and_turned_ones_are_not_sheared() {
        let anchor = pos2(100.0, 100.0);
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 150.0));
        s.size = vec2(80.0, 40.0);
        let (c, size) = scaled_shape(&s, anchor, 2.0, 3.0);
        assert_eq!((c, size), (pos2(300.0, 250.0), vec2(160.0, 120.0)));
        s.angle = 90.0;
        assert_eq!(scaled_shape(&s, anchor, 2.0, 3.0).1, vec2(240.0, 80.0), "a quarter turn swaps the factors");
        s.angle = 45.0;
        let f = 6.0f32.sqrt();
        let size = scaled_shape(&s, anchor, 2.0, 3.0).1;
        assert!((size.x - 80.0 * f).abs() < 0.01 && (size.y - 40.0 * f).abs() < 0.01, "{size:?}");
        s.angle = 0.0;
        assert_eq!(scaled_shape(&s, anchor, 0.01, 0.01).1, vec2(MIN_SIZE, MIN_SIZE), "never smaller than the minimum");
    }

    #[test]
    fn turning_moves_each_shape_about_the_middle_and_adds_to_its_angle() {
        let c = pos2(0.0, 0.0);
        let p = turn_point(pos2(10.0, 0.0), c, std::f32::consts::FRAC_PI_2);
        assert!((p.x).abs() < 1e-4 && (p.y - 10.0).abs() < 1e-4, "clockwise on the page (y down): {p:?}");
        // The pointer moving a quarter of the way round gives 90 degrees, to whole steps of 15; Shift gives single degrees.
        assert_eq!(turn_degrees(c, pos2(10.0, 0.0), pos2(0.0, 10.0), false), 90.0);
        assert_eq!(turn_degrees(c, pos2(10.0, 0.0), pos2(10.0, 1.0), false), 0.0);
        assert_eq!(turn_degrees(c, pos2(10.0, 0.0), pos2(10.0, 1.0), true), 6.0);
        assert_eq!(turn_degrees(c, pos2(10.0, 0.0), pos2(-10.0, -1.0), false), -180.0, "nearly half way round, to the nearest step");
        assert_eq!(turn_degrees(c, pos2(10.0, 0.0), pos2(10.0, -10.0), false), -45.0, "anticlockwise is negative");
        assert_eq!(turn_degrees(c, pos2(0.0, 0.0), pos2(f32::NAN, 0.0), false), 0.0);
    }

    fn app_with(n: usize) -> (App, Vec<u64>) {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a.snap = false;
        let mut ids = Vec::new();
        for i in 0..n {
            let id = a.add_shape(ShapeKind::Process, pos2(200.0 + i as f32 * 200.0, 200.0));
            let s = a.cur_mut().shape_mut(id).unwrap();
            s.center = pos2(200.0 + i as f32 * 200.0, 200.0);
            s.size = vec2(100.0, 50.0);
            ids.push(id);
        }
        (a, ids)
    }

    #[test]
    fn a_block_is_scaled_and_turned_together_with_the_lines_between_its_shapes() {
        let (mut a, ids) = app_with(2);
        let cid = a.doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: ids[0] }, End::Shape { shape: ids[1] }, Routing::Straight);
        c.waypoints = vec![pos2(300.0, 260.0)];
        a.cur_mut().connectors.push(c);
        a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        let area = area_of(a.cur(), &ids).unwrap();
        assert_eq!(area, rect(150.0, 175.0, 450.0, 225.0));
        // Scale: the right middle handle (3) dragged out to double the width.
        let Drag::Block { handle, area: ar, start, origin } = a.begin_block(Some(3), pos2(450.0, 200.0)) else { panic!("no block") };
        update(&mut a, handle, ar, start, &origin, pos2(750.0, 200.0), false);
        let (s0, s1) = (a.cur().shape(ids[0]).unwrap().clone(), a.cur().shape(ids[1]).unwrap().clone());
        assert_eq!((s0.center.x, s0.size.x), (250.0, 200.0));
        assert_eq!((s1.center.x, s1.size.x), (650.0, 200.0));
        assert_eq!(s0.size.y, 50.0, "the height did not change");
        assert_eq!(a.cur().connectors[0].waypoints[0], pos2(450.0, 260.0), "the line's bend scaled with them");
        // The drag is redone from the start each time, not piled up: pulling back to the box's own edge restores it.
        update(&mut a, handle, ar, start, &origin, pos2(450.0, 200.0), false);
        assert_eq!(a.cur().shape(ids[1]).unwrap().center, pos2(400.0, 200.0));
        // Turn by 90 degrees about the middle of the box (300, 200): the two shapes end up one above the other.
        a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        let Drag::Block { handle, area: ar, start, origin } = a.begin_block(None, pos2(450.0, 150.0)) else { panic!("no block") };
        update(&mut a, handle, ar, start, &origin, pos2(300.0 + 50.0, 200.0 + 150.0), false);
        let (t0, t1) = (a.cur().shape(ids[0]).unwrap().clone(), a.cur().shape(ids[1]).unwrap().clone());
        assert!((t0.center.x - t1.center.x).abs() < 0.01 && (t0.center.y - t1.center.y).abs() > 100.0, "{:?} {:?}", t0.center, t1.center);
        assert_eq!(t0.angle, t1.angle, "every shape turns by the same amount");
        // One undo step restores the lot.
        a.do_undo();
        assert_eq!(a.cur().shape(ids[0]).unwrap().angle, 0.0);
    }

    #[test]
    fn locked_shapes_stay_and_one_shape_is_not_a_block() {
        let (mut a, ids) = app_with(3);
        a.cur_mut().shape_mut(ids[2]).unwrap().lock.pos = true;
        a.cur_mut().shape_mut(ids[0]).unwrap().lock.size = true;
        a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        let Drag::Block { handle, area, start, origin } = a.begin_block(Some(3), pos2(600.0, 200.0)) else { panic!("no block") };
        update(&mut a, handle, area, start, &origin, pos2(1000.0, 200.0), false);
        assert_eq!(a.cur().shape(ids[2]).unwrap().center.x, 600.0, "a position lock holds");
        assert_eq!(a.cur().shape(ids[0]).unwrap().size, vec2(100.0, 50.0), "a size lock holds");
        assert!(a.cur().shape(ids[1]).unwrap().center.x > 200.0);
        a.selection = vec![Sel::Shape(ids[0])];
        assert!(matches!(a.begin_block(Some(3), pos2(0.0, 0.0)), Drag::None));
    }

    #[test]
    fn clicking_a_grouped_shape_again_picks_just_that_shape() {
        let (mut a, ids) = app_with(3);
        let g = a.doc.alloc_id();
        for i in &ids[..2] {
            a.cur_mut().shape_mut(*i).unwrap().group = Some(g);
        }
        // First click: the whole group. Second click on a member: that member alone. Click on its partner: the partner alone.
        a.click_select(ids[0], false);
        assert_eq!(a.selected_shapes(), vec![ids[0], ids[1]]);
        assert!(a.status.contains("click a shape of it again"));
        a.click_select(ids[1], false);
        assert_eq!(a.selected_shapes(), vec![ids[1]]);
        a.click_select(ids[0], false);
        assert_eq!(a.selected_shapes(), vec![ids[0]]);
        // A shape outside the group, or nothing selected, picks the whole group as ever; Shift adds as ever.
        a.click_select(ids[2], false);
        assert_eq!(a.selected_shapes(), vec![ids[2]]);
        a.click_select(ids[1], false);
        assert_eq!(a.selected_shapes(), vec![ids[0], ids[1]], "from outside the group it is picked whole again");
        a.click_select(ids[2], true);
        assert_eq!(a.selected_shapes().len(), 3);
    }
}
