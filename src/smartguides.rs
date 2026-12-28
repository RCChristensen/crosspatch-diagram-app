// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Alignment hints while dragging: a moving shape (or a whole selection) snaps its edges and middle to the edges and middles of the other shapes, and
//! snaps to equal spacing (the gap to its neighbor equal to the gap between two others, or to the gaps on both sides of it); a shape being resized snaps the
//! edge it drags to the same lines. Pure functions of rectangles, so they are tested without a window.

use eframe::egui::{Pos2, Rect, pos2};

/// The nearest of `candidates` to `value` that is closer than `thr`: (how far to move, where the line is).
pub fn nearest(value: f32, candidates: impl IntoIterator<Item = f32>, thr: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for c in candidates {
        let d = c - value;
        if d.is_finite() && d.abs() < thr && best.is_none_or(|(bd, _)| d.abs() < bd.abs()) {
            best = Some((d, c));
        }
    }
    best
}

fn axis(r: &Rect, x: bool) -> (f32, f32) {
    if x { (r.min.x, r.max.x) } else { (r.min.y, r.max.y) }
}

/// The edges and middle of every other shape along one axis.
fn lines(others: &[Rect], x: bool) -> impl Iterator<Item = f32> + '_ {
    others.iter().flat_map(move |o| {
        let (a, b) = axis(o, x);
        [a, (a + b) / 2.0, b]
    })
}

/// What a move snaps to: how far to shift along each axis, the alignment lines to draw (vertical?, position), and the equal gaps to mark.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MoveSnap {
    pub dx: f32,
    pub dy: f32,
    pub guides: Vec<(bool, f32)>,
    pub gaps: Vec<(Pos2, Pos2)>,
    /// Whether the move was held to something along x and along y (an alignment line or an equal gap), even when it needed no shift.
    pub held: (bool, bool),
}

/// Along one axis: the move that makes the gap beside `b` equal to a gap between others, with the gaps (start, end) that are then equal.
fn spacing(b: Rect, others: &[Rect], x: bool, thr: f32) -> Option<(f32, Vec<(f32, f32)>)> {
    let (lo, hi) = axis(&b, x);
    let w = hi - lo;
    let (clo, chi) = axis(&b, !x);
    // Only the shapes that share some of the row (or column) with this one count as neighbors.
    let near: Vec<(f32, f32)> = others.iter().filter(|o| { let (a, c) = axis(o, !x); a < chi && c > clo }).map(|o| axis(o, x)).collect();
    let mut before: Vec<(f32, f32)> = near.iter().copied().filter(|(_, h)| *h <= lo).collect();
    let mut after: Vec<(f32, f32)> = near.iter().copied().filter(|(l, _)| *l >= hi).collect();
    before.sort_by(|a, b| b.1.total_cmp(&a.1));
    after.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f32, Vec<(f32, f32)>)> = None;
    let mut offer = |target: f32, gaps: Vec<(f32, f32)>| {
        let d = target - lo;
        if d.is_finite() && d.abs() < thr && best.as_ref().is_none_or(|(bd, _)| d.abs() < bd.abs()) {
            best = Some((d, gaps));
        }
    };
    // Between a neighbor on each side: the two gaps the same.
    if let (Some(l), Some(r)) = (before.first(), after.first())
        && r.0 - l.1 >= w
    {
        let t = l.1 + (r.0 - l.1 - w) / 2.0;
        offer(t, vec![(l.1, t), (t + w, r.0)]);
    }
    // Continuing a row: the gap after two shapes the same as the gap between them.
    if let (Some(l1), Some(l2)) = (before.first(), before.iter().find(|s| before.first().is_some_and(|f| s.1 <= f.0))) {
        let g = l1.0 - l2.1;
        if g >= 0.0 {
            offer(l1.1 + g, vec![(l2.1, l1.0), (l1.1, l1.1 + g)]);
        }
    }
    if let (Some(r1), Some(r2)) = (after.first(), after.iter().find(|s| after.first().is_some_and(|f| s.0 >= f.1))) {
        let g = r2.0 - r1.1;
        if g >= 0.0 {
            let t = r1.0 - g - w;
            offer(t, vec![(t + w, r1.0), (r1.1, r2.0)]);
        }
    }
    best
}

/// Where a moving rectangle (one shape, or the box around a whole selection) snaps among the other shapes. Alignment of an edge or the middle wins over
/// equal spacing on the same axis. `thr` is how close counts (in page units).
#[cfg(test)]
pub fn snap_move(b: Rect, others: &[Rect], thr: f32) -> MoveSnap {
    snap_move_with(b, others, &[], &[], thr)
}

/// As `snap_move`, and also snapping to guide lines pulled out of the rulers: `guides_x` are the x of vertical lines, `guides_y` the y of horizontal ones.
pub fn snap_move_with(b: Rect, others: &[Rect], guides_x: &[f32], guides_y: &[f32], thr: f32) -> MoveSnap {
    let mut out = MoveSnap::default();
    let mine = |x: bool| { let (a, c) = axis(&b, x); [a, (a + c) / 2.0, c] };
    let mut done = [false, false];
    for (i, x) in [true, false].into_iter().enumerate() {
        let mut best: Option<(f32, f32)> = None;
        for m in mine(x) {
            if let Some((d, line)) = nearest(m, lines(others, x).chain(if x { guides_x } else { guides_y }.iter().copied()), thr)
                && best.is_none_or(|(bd, _)| d.abs() < bd.abs())
            {
                best = Some((d, line));
            }
        }
        if let Some((d, _)) = best {
            if x { out.dx = d } else { out.dy = d }
            // Every line the moved shape now lines up with is drawn: its edges and also its middle (two shapes of one size line up on all three at once, and the
            // middle is the one that shows it is centred).
            let mut shown: Vec<f32> = Vec::new();
            for m in mine(x) {
                for cand in lines(others, x).chain(if x { guides_x } else { guides_y }.iter().copied()) {
                    if (cand - (m + d)).abs() < 0.5 && !shown.iter().any(|s| (s - cand).abs() < 0.01) {
                        shown.push(cand);
                    }
                }
            }
            out.guides.extend(shown.into_iter().map(|l| (x, l)));
            done[i] = true;
            if x { out.held.0 = true } else { out.held.1 = true }
        }
    }
    let mut gaps: Vec<(bool, Vec<(f32, f32)>)> = Vec::new();
    for (i, x) in [true, false].into_iter().enumerate() {
        if !done[i]
            && let Some((d, g)) = spacing(b, others, x, thr)
        {
            if x { out.dx = d } else { out.dy = d }
            gaps.push((x, g));
            if x { out.held.0 = true } else { out.held.1 = true }
        }
    }
    let end = b.translate(eframe::egui::vec2(out.dx, out.dy));
    for (x, list) in gaps {
        for (a, c) in list.into_iter().filter(|(a, c)| c - a > 1.0) {
            out.gaps.push(if x { (pos2(a, end.center().y), pos2(c, end.center().y)) } else { (pos2(end.center().x, a), pos2(end.center().x, c)) });
        }
    }
    out
}

/// Where the edge being dragged in a resize snaps: along x or y, to an edge or middle of another shape.
pub fn snap_edge(edge: f32, others: &[Rect], guides: &[f32], x: bool, thr: f32) -> Option<(f32, f32)> {
    nearest(edge, lines(others, x).chain(guides.iter().copied()), thr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    #[test]
    fn a_moving_box_snaps_its_edges_and_middle_to_the_others() {
        let others = [r(100.0, 100.0, 80.0, 40.0), r(300.0, 300.0, 40.0, 40.0)];
        // Left edge 3 away from another's left edge; the top is nowhere near anything.
        let s = snap_move(r(103.0, 220.0, 50.0, 30.0), &others, 6.0);
        assert!((s.dx + 3.0).abs() < 1e-4, "{s:?}");
        assert_eq!(s.dy, 0.0);
        assert_eq!(s.guides, vec![(true, 100.0)]);
        // The middle snaps too: the middle of a 60-wide box is 3 left of the middle of the first shape (140).
        let s = snap_move(r(113.0, 220.0, 60.0, 30.0), &others, 6.0);
        assert!((s.dx + 3.0).abs() < 1e-4 && s.guides.contains(&(true, 140.0)), "{s:?}");
        // Far from everything: no change, no lines.
        assert_eq!(snap_move(r(500.0, 500.0, 50.0, 30.0), &others, 6.0), MoveSnap::default());
    }

    #[test]
    fn equal_spacing_between_two_neighbors_and_along_a_row() {
        // A at 0..50, C at 200..250: the shape in between (width 50) is centered when its left edge is at 100.
        let others = [r(0.0, 0.0, 50.0, 40.0), r(200.0, 0.0, 50.0, 40.0)];
        let s = snap_move(r(103.0, 100.0, 50.0, 40.0), &others, 6.0);
        // (not aligned in y with anything, so spacing applies on x; the shapes share no rows, so it must not apply)
        assert_eq!(s.dx, 0.0, "shapes in another row are not neighbors: {s:?}");
        let s = snap_move(r(103.0, 6.0, 50.0, 28.0), &others, 6.0);
        assert!((s.dx + 3.0).abs() < 1e-3, "between: {s:?}");
        assert_eq!(s.gaps.len(), 2);
        // Continuing a row: shapes at 0..50 and 100..150 (gap 50): the next one's left edge goes at 200.
        let row = [r(0.0, 0.0, 50.0, 40.0), r(100.0, 0.0, 50.0, 40.0)];
        let s = snap_move(r(203.0, 4.0, 50.0, 30.0), &row, 6.0);
        assert!((s.dx + 3.0).abs() < 1e-3, "row: {s:?}");
        assert!(s.gaps.len() == 2 && s.gaps.iter().all(|(a, b)| (b.x - a.x - 50.0).abs() < 1e-3), "{:?}", s.gaps);
        // Also to the left of a row.
        let s = snap_move(r(-102.0, 4.0, 50.0, 30.0), &row, 6.0);
        assert!((s.dx - 2.0).abs() < 1e-3, "left of the row: {s:?}");
        // Down a column.
        let col = [r(0.0, 0.0, 40.0, 50.0), r(0.0, 100.0, 40.0, 50.0)];
        let s = snap_move(r(5.0, 204.0, 30.0, 50.0), &col, 6.0);
        assert!((s.dy + 4.0).abs() < 1e-3, "column: {s:?}");
    }

    #[test]
    fn a_dragged_edge_snaps_to_the_lines_of_the_others() {
        let others = [r(100.0, 100.0, 80.0, 40.0)];
        assert_eq!(snap_edge(177.0, &others, &[], true, 6.0), Some((3.0, 180.0)));
        assert_eq!(snap_edge(143.0, &others, &[], true, 6.0), Some((-3.0, 140.0)), "the middle");
        assert_eq!(snap_edge(160.0, &others, &[], true, 6.0), None);
        assert_eq!(snap_edge(f32::NAN, &others, &[], true, 6.0), None);
        assert_eq!(snap_edge(160.0, &others, &[163.0], true, 6.0), Some((3.0, 163.0)), "a guide line from the ruler");
    }
}
