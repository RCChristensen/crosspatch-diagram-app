// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The freehand (pencil) tool: drag to draw a line by hand. The stroke is tidied (extra points taken
//! out, corners rounded off) and becomes an ordinary shape you can select, move, resize, recolor and
//! save. Finish a stroke near where it began and it closes into a loop.

use crate::app::*;
use crate::limits::MAX_FREEHAND_POINTS;
use crate::model::*;
use eframe::egui::{Color32, Pos2, pos2, vec2};

/// Points closer than this (page pixels) to the line between their neighbors are dropped.
const TOLERANCE: f32 = 1.4;
/// A stroke that ends this close to where it began is closed.
const CLOSE_WITHIN: f32 = 14.0;
/// Strokes shorter than this are taps, not lines.
const MIN_LENGTH: f32 = 6.0;

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-9 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Ramer–Douglas–Peucker: keep the points that matter to the shape of the stroke.
pub fn simplify(pts: &[Pos2], tolerance: f32) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let mut worst = (0.0f32, a);
        for i in a + 1..b {
            let d = dist_to_segment(pts[i], pts[a], pts[b]);
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.0 > tolerance {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Round off the corners (Chaikin's corner cutting), keeping the two ends where they are.
pub fn smooth(pts: &[Pos2], rounds: usize, closed: bool) -> Vec<Pos2> {
    let mut v = pts.to_vec();
    for _ in 0..rounds {
        if v.len() < 3 {
            break;
        }
        let n = v.len();
        let mut out = Vec::with_capacity(n * 2);
        if !closed {
            out.push(v[0]);
        }
        let last = if closed { n } else { n - 1 };
        for i in 0..last {
            let (a, b) = (v[i], v[(i + 1) % n]);
            out.push(a + (b - a) * 0.25);
            out.push(a + (b - a) * 0.75);
        }
        if !closed {
            out.push(v[n - 1]);
        }
        v = out;
    }
    v
}

/// What a stroke becomes: its outline (normalized to the box), the box's middle and size, and whether it closed.
pub fn stroke_to_outline(points: &[Pos2]) -> Option<(Vec<Pos2>, Pos2, eframe::egui::Vec2, bool)> {
    let pts: Vec<Pos2> = points.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite()).take(MAX_FREEHAND_POINTS).collect();
    let length: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if pts.len() < 2 || length < MIN_LENGTH {
        return None;
    }
    let closed = pts.len() > 8 && pts[0].distance(pts[pts.len() - 1]) <= CLOSE_WITHIN && length > CLOSE_WITHIN * 3.0;
    let mut line = simplify(&pts, TOLERANCE);
    if closed {
        line.pop();
    }
    // (A stroke that is still very busy after tidying is left unsmoothed so it stays a sane size.)
    let line = smooth(&line, if line.len() <= 1500 { 2 } else { 0 }, closed);
    let (mut lo, mut hi) = (pos2(f32::MAX, f32::MAX), pos2(f32::MIN, f32::MIN));
    for p in &line {
        lo = pos2(lo.x.min(p.x), lo.y.min(p.y));
        hi = pos2(hi.x.max(p.x), hi.y.max(p.y));
    }
    // A perfectly flat stroke still gets a box to live in.
    let size = vec2((hi.x - lo.x).max(2.0), (hi.y - lo.y).max(2.0));
    let mid = pos2((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let outline = line.iter().map(|p| pos2((p.x - mid.x) / size.x, (p.y - mid.y) / size.y)).collect();
    Some((outline, mid, size, closed))
}

impl App {
    /// Turn a finished stroke into a shape on the page.
    pub fn finish_freehand(&mut self, points: &[Pos2]) {
        let Some((outline, mid, size, closed)) = stroke_to_outline(points) else { return };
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
        self.status = if closed { "Freehand loop drawn".into() } else { "Freehand line drawn".into() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wobbly_line() -> Vec<Pos2> {
        (0..200).map(|i| pos2(100.0 + i as f32 * 2.0, 200.0 + (i as f32 * 0.3).sin() * 0.4)).collect()
    }

    #[test]
    fn a_noisy_line_is_tidied_to_few_points_and_keeps_its_ends() {
        let raw = wobbly_line();
        let (outline, mid, size, closed) = stroke_to_outline(&raw).expect("a line");
        assert!(!closed && outline.len() < 40, "{} points left", outline.len());
        assert!((size.x - 398.0).abs() < 1.0 && size.y >= 2.0, "{size:?}");
        let first = pos2(mid.x + outline[0].x * size.x, mid.y + outline[0].y * size.y);
        let last = pos2(mid.x + outline.last().unwrap().x * size.x, mid.y + outline.last().unwrap().y * size.y);
        assert!(first.distance(raw[0]) < 0.5 && last.distance(*raw.last().unwrap()) < 0.5);
        assert!(outline.iter().all(|p| p.x.abs() <= 0.5 + 1e-4 && p.y.abs() <= 0.5 + 1e-4));
    }

    #[test]
    fn a_curve_stays_curved_and_a_stroke_that_returns_to_its_start_closes() {
        let circle: Vec<Pos2> = (0..=60).map(|i| {
            let a = i as f32 / 60.0 * std::f32::consts::TAU;
            pos2(300.0 + 80.0 * a.cos(), 300.0 + 80.0 * a.sin())
        }).collect();
        let (outline, _, size, closed) = stroke_to_outline(&circle).unwrap();
        assert!(closed, "a loop closes");
        assert!((size.x - 160.0).abs() < 4.0 && (size.y - 160.0).abs() < 4.0);
        assert!(outline.len() >= 12, "still round: {} points", outline.len());
        // An open arc does not close.
        let arc: Vec<Pos2> = circle[..30].to_vec();
        assert!(!stroke_to_outline(&arc).unwrap().3);
    }

    #[test]
    fn taps_and_odd_input_make_nothing_and_never_crash() {
        assert!(stroke_to_outline(&[]).is_none());
        assert!(stroke_to_outline(&[pos2(5.0, 5.0)]).is_none());
        assert!(stroke_to_outline(&[pos2(5.0, 5.0), pos2(6.0, 6.0), pos2(5.5, 5.0)]).is_none(), "a tap");
        assert!(stroke_to_outline(&[pos2(f32::NAN, 1.0), pos2(f32::INFINITY, 2.0)]).is_none());
        // A perfectly horizontal line and a huge stroke are fine.
        let flat: Vec<Pos2> = (0..50).map(|i| pos2(i as f32 * 3.0, 10.0)).collect();
        let (_, _, size, _) = stroke_to_outline(&flat).unwrap();
        assert!(size.y >= 2.0 && size.x > 100.0);
        let huge: Vec<Pos2> = (0..100_000).map(|i| pos2(i as f32 * 0.01, (i % 7) as f32)).collect();
        let (o, _, _, _) = stroke_to_outline(&huge).unwrap();
        assert!(o.len() < 20_000);
    }

    #[test]
    fn a_stroke_becomes_a_selectable_shape_that_saves_in_visio_and_reopens() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app.finish_freehand(&wobbly_line());
        assert_eq!(app.cur().shapes.len(), 1);
        assert_eq!(app.selection.len(), 1);
        let s = app.cur().shapes[0].clone();
        assert!(s.kind == ShapeKind::Custom && s.style.no_fill && !s.paths[0].closed && s.paths[0].line && !s.paths[0].fill);
        // A tap draws nothing and costs no undo step.
        let undo = app.undo.len();
        app.finish_freehand(&[pos2(1.0, 1.0), pos2(2.0, 2.0)]);
        assert_eq!((app.cur().shapes.len(), app.undo.len()), (1, undo));
        // Move it, undo, save, reopen.
        let path = std::env::temp_dir().join("ds_freehand.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let b = &back.pages[0].shapes[0];
        assert_eq!(b.paths.len(), 1);
        assert!(!b.paths[0].closed && b.paths[0].pts.len() == s.paths[0].pts.len(), "{} vs {}", b.paths[0].pts.len(), s.paths[0].pts.len());
        assert!((b.size.x - s.size.x).abs() < 1.0);
        app.do_undo();
        assert!(app.cur().shapes.is_empty());
    }
}
