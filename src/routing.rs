// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Right-angle connector routing around shapes in the way.
//!
//! When the simple elbow route would cut through a shape, search a grid made of the
//! obstacles' edge lines (plus lanes between them) for the shortest path with the fewest
//! bends, then cache the result so repainting stays cheap.

use eframe::egui::{Pos2, Rect, Vec2, pos2};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

const MARGIN: f32 = 10.0;
const STUB: f32 = 18.0;
const BEND: f32 = 40.0;

#[cfg(test)]
thread_local! {
    /// How many routes were really searched for (not found in the cache) on this thread: for tests.
    static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

thread_local! {
    static CACHE: std::cell::RefCell<HashMap<u64, Option<Vec<Pos2>>>> = Default::default();
}

fn seg_hits(a: Pos2, b: Pos2, r: &Rect) -> bool {
    let eps = 0.5;
    if (a.y - b.y).abs() < 0.01 {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        a.y > r.min.y + eps && a.y < r.max.y - eps && x1 > r.min.x + eps && x0 < r.max.x - eps
    } else if (a.x - b.x).abs() < 0.01 {
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        a.x > r.min.x + eps && a.x < r.max.x - eps && y1 > r.min.y + eps && y0 < r.max.y - eps
    } else {
        false
    }
}

/// Does this right-angle path cut through any obstacle? The first and last legs (from the
/// shapes' edges out to the stub ends) are allowed inside their own shape's margin.
pub fn blocked(path: &[Pos2], obstacles: &[Rect]) -> bool {
    let boxes: Vec<Rect> = obstacles.iter().map(|r| r.expand(MARGIN - 2.0)).collect();
    let n = path.len();
    path.windows(2).enumerate().any(|(i, w)| {
        let (a, b) = (w[0], w[1]);
        boxes.iter().any(|r| {
            let own_end = (i == 0 && r.contains(a)) || (i + 2 == n && r.contains(b));
            !own_end && seg_hits(a, b, r)
        })
    })
}

fn key(a: Pos2, da: Vec2, b: Pos2, db: Vec2, obstacles: &[Rect]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for v in [a.x, a.y, da.x, da.y, b.x, b.y, db.x, db.y] {
        v.to_bits().hash(&mut h);
    }
    for r in obstacles {
        for v in [r.min.x, r.min.y, r.max.x, r.max.y] {
            v.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

#[derive(PartialEq)]
struct Item(f32, usize);
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0)
    }
}

fn dir_index(d: Vec2) -> usize {
    if d.x.abs() > d.y.abs() {
        if d.x > 0.0 { 0 } else { 1 }
    } else if d.y > 0.0 {
        2
    } else {
        3
    }
}

/// Route from `a` (leaving along `da`) to `b` (arriving against `db`) around `obstacles`.
pub fn route_around(a: Pos2, da: Vec2, b: Pos2, db: Vec2, obstacles: &[Rect]) -> Option<Vec<Pos2>> {
    // The search only looks at the shapes near the line (see `search`), so only those count for remembering a route: moving or adding a shape somewhere
    // else on the page leaves every route that was worked out as it was (before, any change anywhere searched every detouring line again).
    let region = Rect::from_two_pos(a + da * STUB, b + db * STUB).expand(420.0);
    let near: Vec<Rect> = obstacles.iter().filter(|r| r.intersects(region)).copied().collect();
    let obstacles = &near[..];
    let k = key(a, da, b, db, obstacles);
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&k).cloned()) {
        return hit;
    }
    #[cfg(test)]
    SEARCHES.with(|n| n.set(n.get() + 1));
    let result = search(a, da, b, db, obstacles);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 4000 {
            c.clear();
        }
        c.insert(k, result.clone());
    });
    result
}

fn search(a: Pos2, da: Vec2, b: Pos2, db: Vec2, obstacles: &[Rect]) -> Option<Vec<Pos2>> {
    let a1 = a + da * STUB;
    let b1 = b + db * STUB;
    // Only obstacles near the route matter.
    let region = Rect::from_two_pos(a1, b1).expand(420.0);
    let boxes: Vec<Rect> = obstacles.iter().filter(|r| r.intersects(region)).map(|r| r.expand(MARGIN)).collect();
    let mut xs = vec![a1.x, b1.x];
    let mut ys = vec![a1.y, b1.y];
    for r in &boxes {
        xs.extend([r.min.x, r.max.x]);
        ys.extend([r.min.y, r.max.y]);
    }
    let lanes = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.dedup_by(|p, q| (*p - *q).abs() < 0.5);
        let mids: Vec<f32> = v.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
        v.extend(mids);
        v.sort_by(f32::total_cmp);
    };
    lanes(&mut xs);
    lanes(&mut ys);
    let (nx, ny) = (xs.len(), ys.len());
    if nx * ny > 40_000 {
        return None;
    }
    let inside = |p: Pos2| boxes.iter().any(|r| p.x > r.min.x + 0.5 && p.x < r.max.x - 0.5 && p.y > r.min.y + 0.5 && p.y < r.max.y - 0.5);
    let free = |p: Pos2, q: Pos2| !boxes.iter().any(|r| seg_hits(p, q, r));
    let find = |v: &[f32], x: f32| v.iter().position(|&t| (t - x).abs() < 0.5);
    let (sx, sy, gx, gy) = (find(&xs, a1.x)?, find(&ys, a1.y)?, find(&xs, b1.x)?, find(&ys, b1.y)?);
    let id = |x: usize, y: usize, d: usize| (y * nx + x) * 4 + d;
    let mut best = vec![f32::INFINITY; nx * ny * 4];
    let mut prev = vec![usize::MAX; nx * ny * 4];
    let mut heap = BinaryHeap::new();
    let start = id(sx, sy, dir_index(da));
    best[start] = 0.0;
    heap.push(Item(0.0, start));
    let want_end = dir_index(-db);
    let mut goal = None;
    while let Some(Item(cost, s)) = heap.pop() {
        if cost > best[s] {
            continue;
        }
        let (cell, d) = (s / 4, s % 4);
        let (x, y) = (cell % nx, cell / nx);
        if x == gx && y == gy {
            let extra = if d == want_end { 0.0 } else { BEND };
            goal = Some((s, cost + extra));
            break;
        }
        let p = pos2(xs[x], ys[y]);
        let steps: [(isize, isize, usize); 4] = [(1, 0, 0), (-1, 0, 1), (0, 1, 2), (0, -1, 3)];
        for (dx, dy, nd) in steps {
            let (tx, ty) = (x as isize + dx, y as isize + dy);
            if tx < 0 || ty < 0 || tx >= nx as isize || ty >= ny as isize {
                continue;
            }
            let (tx, ty) = (tx as usize, ty as usize);
            let q = pos2(xs[tx], ys[ty]);
            if inside(q) && !(tx == gx && ty == gy) || !free(p, q) {
                continue;
            }
            // No U-turns.
            if (d ^ nd) == 1 && (d / 2 == nd / 2) {
                continue;
            }
            let c = cost + p.distance(q) + if nd == d { 0.0 } else { BEND };
            let t = id(tx, ty, nd);
            if c < best[t] {
                best[t] = c;
                prev[t] = s;
                heap.push(Item(c, t));
            }
        }
    }
    let (mut s, _) = goal?;
    let mut pts = vec![b, b1];
    while s != start && s != usize::MAX {
        let cell = s / 4;
        pts.push(pos2(xs[cell % nx], ys[cell / nx]));
        s = prev[s];
    }
    pts.push(a1);
    pts.push(a);
    pts.reverse();
    // Drop repeated and straight-through points.
    let mut out: Vec<Pos2> = Vec::new();
    for p in pts {
        if out.last().is_some_and(|l: &Pos2| l.distance(p) < 0.5) {
            continue;
        }
        if out.len() >= 2 {
            let (u, v) = (out[out.len() - 2], out[out.len() - 1]);
            let collinear = ((u.x - v.x).abs() < 0.5 && (v.x - p.x).abs() < 0.5) || ((u.y - v.y).abs() < 0.5 && (v.y - p.y).abs() < 0.5);
            if collinear {
                out.pop();
            }
        }
        out.push(p);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn goes_around_a_box_in_the_way() {
        // From the left shape's right side to the right shape's left side, with a box between.
        let wall = Rect::from_min_max(pos2(180.0, 0.0), pos2(220.0, 200.0));
        let a = pos2(100.0, 100.0);
        let b = pos2(300.0, 100.0);
        let p = route_around(a, vec2(1.0, 0.0), b, vec2(-1.0, 0.0), &[wall]).expect("a route");
        assert!(!blocked(&p, &[wall]), "{p:?}");
        assert_eq!(p.first(), Some(&a));
        assert_eq!(p.last(), Some(&b));
        // Every leg is horizontal or vertical.
        assert!(p.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.01 || (w[0].y - w[1].y).abs() < 0.01));
        // A straight line would have been blocked.
        assert!(blocked(&[a, b], &[wall]));
    }
}


/// How far from a bend a rounded corner starts, in page pixels.
pub const CORNER_RADIUS: f32 = 12.0;

/// The line with every bend replaced by a smooth corner: each corner starts up to `radius` before the bend (never more than half
/// of either neighboring stretch) and curves to the same distance after it. The ends stay where they are.
pub fn rounded(pts: &[Pos2], radius: f32) -> Vec<Pos2> {
    if pts.len() < 3 || radius.is_nan() || radius <= 0.0 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let (la, lc) = (a.distance(b), c.distance(b));
        let r = radius.min(la / 2.0).min(lc / 2.0);
        if r < 0.5 || la < 1e-3 || lc < 1e-3 {
            out.push(b);
            continue;
        }
        let (p, q) = (b + (a - b) / la * r, b + (c - b) / lc * r);
        // A quadratic curve from p to q with the bend as its control point.
        for k in 0..=6 {
            let t = k as f32 / 6.0;
            let u = 1.0 - t;
            out.push(pos2(u * u * p.x + 2.0 * u * t * b.x + t * t * q.x, u * u * p.y + 2.0 * u * t * b.y + t * t * q.y));
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

#[cfg(test)]
mod rounded_tests {
    use super::*;

    #[test]
    fn a_right_angle_gets_a_smooth_corner_and_keeps_its_ends() {
        let pts = [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 100.0)];
        let r = rounded(&pts, 12.0);
        assert_eq!((r[0], *r.last().unwrap()), (pts[0], pts[2]));
        assert!(r.len() > 5, "the corner is made of several points");
        // No point comes closer than the corner's curve allows: the bend itself is cut off.
        assert!(r.iter().all(|p| p.distance(pos2(100.0, 0.0)) > 2.0));
        // The curve starts 12 px before the bend and ends 12 px after it.
        assert!(r.iter().any(|p| (p.x - 88.0).abs() < 0.01 && p.y.abs() < 0.01) && r.iter().any(|p| (p.x - 100.0).abs() < 0.01 && (p.y - 12.0).abs() < 0.01));
        // A short stretch limits the corner to half its length.
        let tight = rounded(&[pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 10.0)], 12.0);
        assert!(tight.iter().any(|p| (p.y - 5.0).abs() < 0.01 && (p.x - 100.0).abs() < 0.01));
        // Straight lines and bad radii are left alone.
        assert_eq!(rounded(&pts[..2], 12.0), pts[..2].to_vec());
        assert_eq!(rounded(&pts, 0.0), pts.to_vec());
        assert_eq!(rounded(&pts, f32::NAN), pts.to_vec());
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use eframe::egui::vec2;

    fn searches() -> usize {
        SEARCHES.with(|n| n.get())
    }

    #[test]
    fn a_route_is_not_searched_for_again_when_a_far_shape_changes_but_is_when_a_near_one_does() {
        // A line from the left of a wall to its right must detour round the wall. (Odd coordinates, so no other test's routes are in this thread's cache.)
        let (a, da, b, db) = (pos2(1013.5, 5200.5), vec2(1.0, 0.0), pos2(1413.5, 5200.5), vec2(-1.0, 0.0));
        let wall = Rect::from_min_max(pos2(1163.5, 5100.5), pos2(1263.5, 5300.5));
        let before = searches();
        let first = route_around(a, da, b, db, &[wall]);
        assert!(first.is_some_and(|p| p.len() > 3), "a detour was found");
        assert_eq!(searches(), before + 1);
        // Same again: remembered.
        route_around(a, da, b, db, &[wall]);
        assert_eq!(searches(), before + 1);
        // A shape far away appears, another one moves: still remembered (they are nowhere near this line).
        let far = Rect::from_min_max(pos2(9000.5, 9000.5), pos2(9100.5, 9100.5));
        route_around(a, da, b, db, &[wall, far]);
        route_around(a, da, b, db, &[wall, far.translate(vec2(50.0, 0.0))]);
        assert_eq!(searches(), before + 1, "far shapes do not make it search again");
        // A shape near the line appears: searched again, and the new answer goes round it too.
        let near = Rect::from_min_max(pos2(1100.5, 5250.5), pos2(1140.5, 5400.5));
        let again = route_around(a, da, b, db, &[wall, far, near]);
        assert_eq!(searches(), before + 2);
        assert!(again.is_some(), "{again:?}");
        // The answer is the same whether or not the far shape is in the list.
        assert_eq!(route_around(a, da, b, db, &[wall, near]), again);
    }
}
