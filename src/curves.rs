// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The Arc and Curve tools. Arc: drag corner to corner and a quarter of an ellipse is drawn between them
//! (hold Shift to bulge the other way). Curve: click points one after another and a smooth curve is drawn
//! through all of them; double-click or press Return to finish, click near the first point to close the
//! loop, Esc to throw it away. Both become ordinary editable shapes, like a freehand stroke.

use crate::app::*;
use crate::limits::MAX_CURVE_POINTS;
use crate::model::*;
use eframe::egui::{Color32, Pos2, Vec2, pos2, vec2};

/// Clicking this close (screen pixels) to the first point closes the curve.
pub const CLOSE_PX: f32 = 10.0;
/// Steps along each stretch of a curve, and along a quarter arc.
const CURVE_STEPS: usize = 14;
const ARC_STEPS: usize = 32;

/// A quarter of an ellipse from `a` to `b` (the corners of a box); `flip` bulges the other way.
pub fn arc_points(a: Pos2, b: Pos2, flip: bool) -> Vec<Pos2> {
    let (rx, ry) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    let (sx, sy) = (if b.x >= a.x { 1.0 } else { -1.0 }, if b.y >= a.y { 1.0 } else { -1.0 });
    (0..=ARC_STEPS)
        .map(|i| {
            let t = i as f32 / ARC_STEPS as f32 * std::f32::consts::FRAC_PI_2;
            if flip {
                // Center at (b.x, a.y): leaves `a` sideways and arrives at `b` vertically.
                pos2(b.x - sx * rx * t.cos(), a.y + sy * ry * t.sin())
            } else {
                // Center at (a.x, b.y): leaves `a` vertically and arrives at `b` sideways.
                pos2(a.x + sx * rx * t.sin(), b.y - sy * ry * t.cos())
            }
        })
        .collect()
}

/// A smooth curve through every point (Catmull-Rom), closed into a loop if asked.
pub fn curve_points(pts: &[Pos2], closed: bool) -> Vec<Pos2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let at = |i: isize| -> Pos2 {
        if closed {
            pts[i.rem_euclid(n as isize) as usize]
        } else {
            pts[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let stretches = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(stretches * CURVE_STEPS + 1);
    for i in 0..stretches as isize {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..CURVE_STEPS {
            let t = k as f32 / CURVE_STEPS as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - 3.0 * c + d - a) * t3);
            out.push(pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y)));
        }
    }
    if !closed {
        out.push(pts[n - 1]);
    }
    out
}

/// A polyline on the page as an outline normalized to its box: (outline, middle, size).
fn outline_of(line: &[Pos2]) -> Option<(Vec<Pos2>, Pos2, Vec2)> {
    let line: Vec<Pos2> = line.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite()).collect();
    if line.len() < 2 {
        return None;
    }
    let (mut lo, mut hi) = (pos2(f32::MAX, f32::MAX), pos2(f32::MIN, f32::MIN));
    for p in &line {
        lo = pos2(lo.x.min(p.x), lo.y.min(p.y));
        hi = pos2(hi.x.max(p.x), hi.y.max(p.y));
    }
    let size = vec2((hi.x - lo.x).max(2.0), (hi.y - lo.y).max(2.0));
    let mid = pos2((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    Some((line.iter().map(|p| pos2((p.x - mid.x) / size.x, (p.y - mid.y) / size.y)).collect(), mid, size))
}

impl App {
    /// Add a line made of page points as an editable shape (no fill unless it is a closed loop you fill later).
    fn add_line_shape(&mut self, line: &[Pos2], closed: bool) -> bool {
        let Some((outline, mid, size)) = outline_of(line) else { return false };
        self.checkpoint();
        let id = self.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Custom, mid);
        s.size = size;
        s.text.clear();
        s.paths = vec![GeomPath { pts: outline, closed, fill: false, line: true, fill_color: None, line_color: None, line_width: None }];
        s.style.no_fill = true;
        s.style.line = Color32::from_gray(40);
        s.style.line_width = 2.0;
        self.theme_new_shape(&mut s);
        s.style.no_fill = true;
        self.cur_mut().shapes.push(s);
        self.selection = vec![Sel::Shape(id)];
        true
    }

    /// Finish an Arc drag from `a` to `b`.
    pub fn finish_arc(&mut self, a: Pos2, b: Pos2, flip: bool) {
        if (b.x - a.x).abs() < 3.0 || (b.y - a.y).abs() < 3.0 {
            self.status = "Drag diagonally to draw an arc (a straight drag makes no curve)".into();
            return;
        }
        if self.add_line_shape(&arc_points(a, b, flip), false) {
            self.status = "Arc drawn \u{2014} Shift while dragging bulges it the other way".into();
        }
    }

    /// Add a point to the curve being drawn; a click on the first point closes it.
    pub fn curve_click(&mut self, p: Pos2, zoom: f32) {
        if let Some(first) = self.curve_pts.first().copied() {
            if self.curve_pts.len() >= 3 && first.distance(p) * zoom <= CLOSE_PX {
                self.finish_curve(true);
                return;
            }
            // The second click of a double-click lands on the same spot: not a new point.
            if self.curve_pts.last().is_some_and(|l| l.distance(p) * zoom < 3.0) {
                return;
            }
        }
        if self.curve_pts.len() >= MAX_CURVE_POINTS {
            self.status = format!("A curve can have up to {MAX_CURVE_POINTS} points: press Return to finish it");
            return;
        }
        self.curve_pts.push(p);
        self.status = match self.curve_pts.len() {
            1 => "Curve: click the next points; double-click or press Return to finish, Esc to cancel".into(),
            n => format!("Curve: {n} points; double-click or press Return to finish, click the first point to close it"),
        };
    }

    /// Turn the points clicked so far into a curve (needs at least two).
    pub fn finish_curve(&mut self, closed: bool) {
        let pts = std::mem::take(&mut self.curve_pts);
        if pts.len() < 2 {
            return;
        }
        let closed = closed && pts.len() >= 3;
        if self.add_line_shape(&curve_points(&pts, closed), closed) {
            self.status = if closed { "Curve loop drawn".into() } else { "Curve drawn".into() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_runs_from_the_first_corner_to_the_second_and_bulges_out() {
        let (a, b) = (pos2(100.0, 100.0), pos2(200.0, 160.0));
        for flip in [false, true] {
            let v = arc_points(a, b, flip);
            assert!(v[0].distance(a) < 0.01 && v.last().unwrap().distance(b) < 0.01, "flip {flip}");
            assert!(v.iter().all(|p| p.x >= 99.9 && p.x <= 200.1 && p.y >= 99.9 && p.y <= 160.1));
        }
        // Not flipped: it leaves `a` straight up-and-over, so its middle sits above the chord's middle; flipped, below.
        assert!(arc_points(a, b, false)[ARC_STEPS / 2].y < 130.0);
        assert!(arc_points(a, b, true)[ARC_STEPS / 2].y > 130.0);
        let (m0, m1) = (arc_points(a, b, false)[ARC_STEPS / 2], arc_points(a, b, true)[ARC_STEPS / 2]);
        assert!(m0.distance(m1) > 10.0, "flip changes the bulge");
    }

    #[test]
    fn an_arc_drawn_backwards_still_joins_its_corners() {
        let (a, b) = (pos2(300.0, 300.0), pos2(220.0, 240.0));
        let v = arc_points(a, b, false);
        assert!(v[0].distance(a) < 0.01 && v.last().unwrap().distance(b) < 0.01);
    }

    #[test]
    fn a_curve_passes_through_every_clicked_point() {
        let pts = [pos2(0.0, 0.0), pos2(50.0, 40.0), pos2(100.0, 0.0), pos2(150.0, 40.0)];
        let v = curve_points(&pts, false);
        for p in pts {
            assert!(v.iter().any(|q| q.distance(p) < 0.01), "{p:?} is on the curve");
        }
        assert!(v.len() > pts.len() * 4, "it is sampled finely, not a polyline of the clicks");
    }

    #[test]
    fn a_closed_curve_returns_to_its_start_without_repeating_it() {
        let pts = [pos2(0.0, 0.0), pos2(80.0, 0.0), pos2(80.0, 80.0), pos2(0.0, 80.0)];
        let v = curve_points(&pts, true);
        assert!(v[0].distance(pts[0]) < 0.01);
        assert!(v.last().unwrap().distance(pts[0]) > 1.0, "the loop's closing is the shape's job");
        assert_eq!(v.len(), pts.len() * CURVE_STEPS);
    }

    #[test]
    fn two_points_make_a_straight_line() {
        assert_eq!(curve_points(&[pos2(0.0, 0.0), pos2(10.0, 10.0)], false).len(), 2);
    }
}
