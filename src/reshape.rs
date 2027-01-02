// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reshaping a line by hand: a connector can carry its own route (a list of bends). Dragging a bend
//! moves it, dragging a straight stretch pushes it sideways (or adds a bend on a slanted line),
//! "Reset line path" goes back to the automatic route, and bends can be added while connecting.
//! The route is stored on the connector, saved in Visio files and follows the devices it joins.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, Vec2, pos2, vec2};

/// What the pointer is holding on a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    /// A bend (index into the line's bends).
    Vertex(usize),
    /// The stretch between bends k and k+1 (right-angle lines): pushed sideways.
    Segment(usize),
    /// The middle of stretch i of a line without right angles: dragging makes a new bend there.
    Insert(usize),
    /// Grabbing stretch k of a right-angle line anywhere along it: the grabbed spot splits the stretch, and the part
    /// after it is pulled out to a new level, making a new step in the line.
    Pull(usize),
}

const GRID: f32 = 6.0;
/// Stretches shorter than this get no handle of their own.
const MIN_HANDLE_SPAN: f32 = 16.0;

fn horizontal(d: Vec2) -> bool {
    d.x.abs() > d.y.abs()
}

/// The route of a line that has its own bends: from one end, through the bends, to the other.
/// Right-angle lines keep their corners square: where a stretch would be slanted (because a device
/// moved), an elbow is added next to the device.
pub fn custom_route(routing: Routing, a: Pos2, da: Vec2, b: Pos2, db: Vec2, bends: &[Pos2]) -> Vec<Pos2> {
    let mut pts = vec![a];
    if routing == Routing::Curved {
        // A curved line stays curved however many points it passes through.
        pts.extend(bends.iter().copied().take(crate::limits::MAX_BENDS).filter(|p| p.x.is_finite() && p.y.is_finite()));
        pts.push(b);
        return curve_through(&pts, da, db);
    }
    if routing != Routing::RightAngle {
        pts.extend(bends.iter().copied().take(crate::limits::MAX_BENDS).filter(|p| p.x.is_finite() && p.y.is_finite()));
        pts.push(b);
        return dedupe(pts);
    }
    let step = |pts: &mut Vec<Pos2>, to: Pos2, horizontal_first: bool| {
        let from = *pts.last().unwrap_or(&to);
        if (from.x - to.x).abs() > 0.5 && (from.y - to.y).abs() > 0.5 {
            pts.push(if horizontal_first { pos2(to.x, from.y) } else { pos2(from.x, to.y) });
        }
        pts.push(to);
    };
    for (i, p) in bends.iter().copied().take(crate::limits::MAX_BENDS).filter(|p| p.x.is_finite() && p.y.is_finite()).enumerate() {
        let first = if i == 0 {
            // leave the device along the way it faces
            horizontal(da)
        } else {
            // turn a corner at each bend
            let n = pts.len();
            !(n >= 2 && (pts[n - 1].y - pts[n - 2].y).abs() < 0.5 && (pts[n - 1].x - pts[n - 2].x).abs() >= 0.5)
        };
        step(&mut pts, p, first);
    }
    // arrive at the device along the way it faces
    step(&mut pts, b, !horizontal(db));
    drop_spurs(dedupe(pts))
}

/// A bend that sits beyond where the line has to go (a device made smaller or moved after the bend was made) would send the line out along a stretch
/// and straight back over itself. Such a turn-back is cut out, so the line goes straight to where it is heading.
fn drop_spurs(mut pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut k = 1;
    while k + 1 < pts.len() {
        let (a, b, c) = (pts[k - 1], pts[k], pts[k + 1]);
        let same_column = (a.x - b.x).abs() < 0.5 && (b.x - c.x).abs() < 0.5;
        let same_row = (a.y - b.y).abs() < 0.5 && (b.y - c.y).abs() < 0.5;
        let back = (same_column && (b.y - a.y) * (c.y - b.y) < 0.0) || (same_row && (b.x - a.x) * (c.x - b.x) < 0.0);
        if back {
            pts.remove(k);
            k = k.saturating_sub(1).max(1);
        } else {
            k += 1;
        }
    }
    dedupe(pts)
}

/// Points sampled along each stretch of a curve through the bends.
pub const CURVE_STEPS: usize = 16;

fn hermite(p0: Pos2, m0: Vec2, p1: Pos2, m1: Vec2, t: f32) -> Pos2 {
    let (t2, t3) = (t * t, t * t * t);
    let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
    (p0.to_vec2() * h00 + m0 * h10 + p1.to_vec2() * h01 + m1 * h11).to_pos2()
}

/// Tangents of a smooth curve through `pts`: it leaves the first point along `da` and arrives at the last one
/// heading into the device (against `db`, the way that device faces).
fn curve_tangents(pts: &[Pos2], da: Vec2, db: Vec2) -> Vec<Vec2> {
    let n = pts.len();
    let mut m = vec![Vec2::ZERO; n];
    for i in 1..n.saturating_sub(1) {
        m[i] = (pts[i + 1] - pts[i - 1]) * 0.5;
    }
    if n >= 2 {
        m[0] = da * pts[0].distance(pts[1]);
        m[n - 1] = -db * pts[n - 2].distance(pts[n - 1]);
    }
    m
}

/// A smooth curve passing through every point, sampled `CURVE_STEPS` times per stretch.
pub fn curve_through(pts: &[Pos2], da: Vec2, db: Vec2) -> Vec<Pos2> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let m = curve_tangents(pts, da, db);
    let mut out = Vec::with_capacity((pts.len() - 1) * CURVE_STEPS + 1);
    for i in 0..pts.len() - 1 {
        for s in 0..CURVE_STEPS {
            out.push(hermite(pts[i], m[i], pts[i + 1], m[i + 1], s as f32 / CURVE_STEPS as f32));
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// The middle of stretch `k` of the curve through `pts`.
fn curve_mid(pts: &[Pos2], da: Vec2, db: Vec2, k: usize) -> Pos2 {
    let m = curve_tangents(pts, da, db);
    hermite(pts[k], m[k], pts[k + 1], m[k + 1], 0.5)
}

fn dedupe(mut pts: Vec<Pos2>) -> Vec<Pos2> {
    pts.dedup_by(|a, b| a.distance(*b) < 0.01);
    pts
}

impl Page {
    /// The line whose route is edited when `id` is reshaped: a line in a bundle of parallel links
    /// follows its lead, so reshaping any of them reshapes the lead and carries the others.
    pub fn reshape_lead(&self, id: u64) -> Option<u64> {
        let c = self.connector(id)?;
        Some(match c.parallel {
            Some((lead, _)) if lead != id && self.connector(lead).is_some_and(|l| l.parallel.is_none()) => lead,
            _ => id,
        })
    }

    /// The bends of a line: its own, or (for an automatic right-angle route) the corners of that route.
    pub fn bend_points(&self, c: &Connector) -> Vec<Pos2> {
        if !c.waypoints.is_empty() {
            return c.waypoints.clone();
        }
        if c.routing != Routing::RightAngle {
            return Vec::new();
        }
        let path = self.connector_path_alone(c);
        if path.len() > 2 { path[1..path.len() - 1].to_vec() } else { Vec::new() }
    }

    /// The whole route as the line is drawn: the device end, the bends, the other device end.
    pub fn route_points(&self, c: &Connector) -> Vec<Pos2> {
        let ((a, _), (b, _)) = self.connector_ends(c);
        let mut v = vec![a];
        v.extend(self.bend_points(c));
        v.push(b);
        v
    }

    /// Where the handles on a selected line sit: a square on every bend and a round one in the middle of
    /// every stretch (including the first and last stretch next to the devices).
    pub fn reshape_handles(&self, lead: u64) -> Vec<(Pos2, Handle)> {
        let Some(c) = self.connector(lead) else { return Vec::new() };
        let bends = self.bend_points(c);
        let route = self.route_points(c);
        let ((_, da), (_, db)) = self.connector_ends(c);
        let mut out: Vec<(Pos2, Handle)> = bends.iter().enumerate().map(|(k, p)| (*p, Handle::Vertex(k))).collect();
        for k in 0..route.len() - 1 {
            if route[k].distance(route[k + 1]) >= MIN_HANDLE_SPAN {
                // On a curve the handle sits on the curve, not on the straight line between two points.
                let mid = if c.routing == Routing::Curved { curve_mid(&route, da, db, k) } else { route[k].lerp(route[k + 1], 0.5) };
                out.push((mid, if c.routing == Routing::RightAngle { Handle::Segment(k) } else { Handle::Insert(k) }));
            }
        }
        out
    }

    /// The handle a drag that starts on the line itself (not on a handle) would take, if any.
    pub fn reshape_body_handle(&self, lead: u64, p: Pos2, tol: f32) -> Option<Handle> {
        let c = self.connector(lead)?;
        let route = self.route_points(c);
        let mut best: Option<(f32, Handle)> = None;
        if c.routing == Routing::Curved {
            // The line itself is the curve: find which stretch of it the pointer is on.
            let path = self.connector_path_alone(c);
            let steps = if c.waypoints.is_empty() { path.len().max(2) - 1 } else { CURVE_STEPS };
            for j in 0..path.len().saturating_sub(1) {
                let d = dist_to_segment(p, path[j], path[j + 1]);
                if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, Handle::Insert((j / steps).min(route.len() - 2))));
                }
            }
            return best.map(|b| b.1);
        }
        for k in 0..route.len() - 1 {
            let d = dist_to_segment(p, route[k], route[k + 1]);
            if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                // On a right-angle line, grabbing a long stretch away from its handle pulls out a new step;
                // a short stretch just moves.
                let long = route[k].distance(route[k + 1]) >= 4.0 * MIN_HANDLE_SPAN;
                best = Some((d, if c.routing != Routing::RightAngle { Handle::Insert(k) } else if long { Handle::Pull(k) } else { Handle::Segment(k) }));
            }
        }
        best.map(|b| b.1)
    }

    /// The bends at the start of a drag, with a new bend already made if the drag adds one.
    pub fn reshape_begin(&self, lead: u64, h: Handle, at: Pos2) -> Option<(Vec<Pos2>, Handle)> {
        let c = self.connector(lead)?;
        let mut bends = self.bend_points(c);
        match h {
            Handle::Insert(i) => {
                if bends.len() >= crate::limits::MAX_BENDS {
                    return None;
                }
                let i = i.min(bends.len());
                bends.insert(i, at);
                Some((bends, Handle::Vertex(i)))
            }
            Handle::Pull(k) => {
                if bends.len() + 1 > crate::limits::MAX_BENDS {
                    return None;
                }
                let route = self.route_points(c);
                let (s, e) = (*route.get(k)?, *route.get(k + 1)?);
                // Split where it was grabbed, but not right at a corner.
                let len = s.distance(e);
                let t = if len > 0.0 { ((at - s).dot(e - s) / (len * len)).clamp(0.0, 1.0) } else { 0.5 };
                let keep = (MIN_HANDLE_SPAN / len.max(1.0)).min(0.5);
                let split = s.lerp(e, t.clamp(keep, 1.0 - keep));
                // A line with a bend added is a Straight line through its bends (set Right angle to go back).
                bends.insert(k, split);
                Some((bends, Handle::Vertex(k)))
            }
            h => Some((bends, h)),
        }
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn snap(v: f32, on: bool) -> f32 {
    if on { (v / GRID).round() * GRID } else { v }
}

/// How far a new jog sits from the device it leaves.
const STUB: f32 = 18.0;

fn axis_dir(from: Pos2, to: Pos2) -> Vec2 {
    let d = to - from;
    if d.x.abs() >= d.y.abs() { vec2(if d.x >= 0.0 { 1.0 } else { -1.0 }, 0.0) } else { vec2(0.0, if d.y >= 0.0 { 1.0 } else { -1.0 }) }
}

fn is_diagonal(p: Pos2, q: Pos2) -> bool {
    (p.x - q.x).abs() > 0.5 && (p.y - q.y).abs() > 0.5
}

/// The bends after dragging `handle` by `delta`. A jog smaller than `unify_within` (page pixels; 0 turns this off) is
/// cut out so the line runs straight again. `ends` are the two device ends of the line (they never move);
/// `orig` are the bends before the drag. On right-angle lines every stretch stays horizontal or vertical: where
/// a stretch next to a device is pushed sideways, a short jog is added beside the device, so the line still
/// leaves and enters the device straight.
pub fn reshape(routing: Routing, ends: (Pos2, Pos2), orig: &[Pos2], handle: Handle, delta: Vec2, snap_on: bool, unify_within: f32) -> Vec<Pos2> {
    let (a, b) = ends;
    let ortho = routing == Routing::RightAngle;
    let mut route = vec![a];
    route.extend(orig.iter().copied());
    route.push(b);
    let n = route.len();
    let before = route.clone();
    match handle {
        Handle::Vertex(k) if k < orig.len() => {
            let i = k + 1;
            let old = before[i];
            let new = pos2(snap(old.x + delta.x, snap_on), snap(old.y + delta.y, snap_on));
            route[i] = new;
            if ortho {
                // Neighbors that shared a line with this corner stay on that line (the devices' ends can't move).
                for j in [i - 1, i + 1] {
                    if j >= 1 && j <= n - 2 {
                        if (before[j].x - old.x).abs() < 0.5 {
                            route[j].x = new.x;
                        }
                        if (before[j].y - old.y).abs() < 0.5 {
                            route[j].y = new.y;
                        }
                    }
                }
            }
        }
        Handle::Segment(k) if k + 1 < n => {
            let (p, q) = (before[k], before[k + 1]);
            let off = if (p.y - q.y).abs() < 0.5 {
                vec2(0.0, snap(p.y + delta.y, snap_on) - p.y)
            } else if (p.x - q.x).abs() < 0.5 {
                vec2(snap(p.x + delta.x, snap_on) - p.x, 0.0)
            } else {
                delta
            };
            route[k] = p + off;
            route[k + 1] = q + off;
            let len = p.distance(q);
            let stub = STUB.min(len / 2.0);
            // A stretch that starts or ends at a device keeps that end where it is and gets a jog beside the device.
            if k == 0 {
                route[0] = a + axis_dir(p, q) * stub + off;
            }
            if k + 1 == n - 1 {
                route[n - 1] = b - axis_dir(p, q) * stub + off;
            }
        }
        _ => return orig.to_vec(),
    }
    // Rebuild the bends: for an end stretch the moved end is a new bend, the device end stays.
    let mut out: Vec<Pos2> = Vec::new();
    for (i, pt) in route.iter().enumerate() {
        let is_end = i == 0 || i == n - 1;
        let moved_end = matches!(handle, Handle::Segment(k) if (i == 0 && k == 0) || (i == n - 1 && k + 1 == n - 1));
        if !is_end || moved_end {
            out.push(*pt);
        }
    }
    if ortho {
        square_ends(a, b, &before, &mut out);
        tidy(a, b, &mut out, unify_within);
    }
    out
}

/// A first or last stretch pushed off its device's line gets a jog beside the device, so it still starts straight.
fn square_ends(a: Pos2, b: Pos2, before: &[Pos2], bends: &mut Vec<Pos2>) {
    if bends.is_empty() || before.len() < 2 {
        return;
    }
    let first = bends[0];
    if is_diagonal(a, first) {
        let d = axis_dir(a, before[1]);
        let reach = if d.x != 0.0 { (before[1].x - a.x).abs() } else { (before[1].y - a.y).abs() };
        let s = STUB.min(reach.max(1.0));
        let jog = if d.x != 0.0 { pos2(a.x + d.x * s, first.y) } else { pos2(first.x, a.y + d.y * s) };
        // The corner where the line turns beside the device is written out, so a tiny step there can be seen and cut.
        let elbow = if d.x != 0.0 { pos2(jog.x, a.y) } else { pos2(a.x, jog.y) };
        bends.insert(0, jog);
        bends.insert(0, elbow);
    }
    let last = *bends.last().unwrap_or(&b);
    if is_diagonal(last, b) {
        let m = before.len();
        let d = axis_dir(b, before[m - 2]);
        let reach = if d.x != 0.0 { (before[m - 2].x - b.x).abs() } else { (before[m - 2].y - b.y).abs() };
        let s = STUB.min(reach.max(1.0));
        let jog = if d.x != 0.0 { pos2(b.x + d.x * s, last.y) } else { pos2(last.x, b.y + d.y * s) };
        let elbow = if d.x != 0.0 { pos2(jog.x, b.y) } else { pos2(b.x, jog.y) };
        bends.push(jog);
        bends.push(elbow);
    }
}

/// Drop bends that sit on top of each other or in the middle of a straight run, and cut out a very small jog
/// (a short step between two parallel runs) so the two runs become one straight line.
fn tidy(a: Pos2, b: Pos2, bends: &mut Vec<Pos2>, unify_within: f32) {
    let mut route = vec![a];
    route.extend(bends.iter().copied());
    route.push(b);
    route.dedup_by(|q, p| q.distance(*p) < 0.5);
    for _ in 0..bends.len() + 4 {
        remove_straight(&mut route);
        if unify_within <= 0.0 || !unify_small_jog(&mut route, unify_within) {
            break;
        }
    }
    remove_straight(&mut route);
    // (the dedup above can also have dropped the last point if it sat on b)
    if route.last().is_some_and(|l| l.distance(b) > 0.5) {
        route.push(b);
    }
    *bends = if route.len() >= 2 { route[1..route.len() - 1].to_vec() } else { Vec::new() };
}

fn remove_straight(route: &mut Vec<Pos2>) {
    let mut k = 1;
    while k + 1 < route.len() {
        let (p, c, q) = (route[k - 1], route[k], route[k + 1]);
        let straight = ((p.x - c.x).abs() < 0.5 && (c.x - q.x).abs() < 0.5) || ((p.y - c.y).abs() < 0.5 && (c.y - q.y).abs() < 0.5);
        if straight {
            route.remove(k);
        } else {
            k += 1;
        }
    }
}

/// A short step (no longer than `window`) between two parallel runs: move one run onto the other's line. The run
/// that ends at a device can't move, so the other one does; if both end at devices the step is real and stays.
fn unify_small_jog(route: &mut [Pos2], window: f32) -> bool {
    let n = route.len();
    if n < 4 {
        return false;
    }
    for k in 1..n - 2 {
        let (p, q) = (route[k], route[k + 1]);
        let (dx, dy) = ((q.x - p.x).abs(), (q.y - p.y).abs());
        let vertical = dx < 0.5 && dy >= 0.5 && dy <= window;
        let horizontal = dy < 0.5 && dx >= 0.5 && dx <= window;
        if !vertical && !horizontal {
            continue;
        }
        let (before, after) = (route[k - 1], route[k + 2]);
        let runs_join = if vertical { (before.y - p.y).abs() < 0.5 && (after.y - q.y).abs() < 0.5 } else { (before.x - p.x).abs() < 0.5 && (after.x - q.x).abs() < 0.5 };
        if !runs_join {
            continue;
        }
        let set = |pt: &mut Pos2, like: Pos2| {
            if vertical {
                pt.y = like.y;
            } else {
                pt.x = like.x;
            }
        };
        if k + 2 != n - 1 {
            // The run after the step joins the run before it.
            set(&mut route[k + 1], p);
            set(&mut route[k + 2], p);
            return true;
        } else if k - 1 != 0 {
            set(&mut route[k], q);
            set(&mut route[k - 1], q);
            return true;
        }
    }
    false
}

impl App {
    /// Right-click > Reset line path: the selected lines go back to their automatic route.
    pub fn reset_line_path(&mut self) {
        let leads: Vec<u64> = self.selected_conns().into_iter().filter_map(|id| self.cur().reshape_lead(id)).collect();
        if !leads.iter().any(|id| self.cur().connector(*id).is_some_and(|c| !c.waypoints.is_empty())) {
            self.status = "Those lines are already on their automatic route".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        for id in leads {
            if let Some(c) = page.connectors.iter_mut().find(|c| c.id == id) {
                c.waypoints.clear();
                c.snap_undo = None;
            }
        }
        self.status = "Line path reset to automatic".into();
    }

    /// Can a snap on the selected line be undone (it snapped, and nothing has changed its route since)?
    pub fn selection_can_undo_snap(&self) -> bool {
        self.selected_conns().iter().filter_map(|id| self.cur().reshape_lead(*id)).any(|id| self.cur().connector(id).is_some_and(|c| c.snap_undo.as_ref().is_some_and(|(snapped, _)| *snapped == c.waypoints)))
    }

    /// Right-click > Attach start / end to > Top, Right, Bottom or Left: the line attaches to the middle of that side
    /// of its device (side 0 top, 1 right, 2 bottom, 3 left).
    pub fn attach_end_to_side(&mut self, conn: u64, start: bool, side: usize) {
        let Some(c) = self.cur().connector(conn) else { return };
        let Some(shape) = (if start { c.from } else { c.to }).glued_shape() else { return };
        if side > 3 {
            return;
        }
        self.checkpoint();
        if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == conn) {
            let end = End::Point { shape, idx: side };
            if start {
                c.from = end;
            } else {
                c.to = end;
            }
            c.snap_undo = None;
        }
        let name = ["top", "right", "bottom", "left"][side];
        self.status = format!("The {} of the line now attaches to the {name} of its device", if start { "start" } else { "end" });
    }

    /// Right-click > Undo line snap: the line goes back to the route as it was dragged, narrow step and all.
    pub fn undo_line_snap(&mut self) {
        let leads: Vec<u64> = self.selected_conns().into_iter().filter_map(|id| self.cur().reshape_lead(id)).collect();
        if !self.selection_can_undo_snap() {
            self.status = "Nothing to undo: the line hasn't just snapped".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        for id in leads {
            if let Some(c) = page.connectors.iter_mut().find(|c| c.id == id)
                && let Some((snapped, dragged)) = c.snap_undo.take()
                    && snapped == c.waypoints {
                        c.waypoints = dragged;
                    }
        }
        self.status = "Line snap undone \u{2014} the narrow step is back".into();
    }

    /// Can the selected line be reset (does it, or the line it travels with, have its own route)?
    pub fn selection_has_custom_path(&self) -> bool {
        self.selected_conns().iter().filter_map(|id| self.cur().reshape_lead(*id)).any(|id| self.cur().connector(id).is_some_and(|c| !c.waypoints.is_empty()))
    }
}

#[cfg(test)]
#[path = "reshape_tests.rs"]
mod tests;
