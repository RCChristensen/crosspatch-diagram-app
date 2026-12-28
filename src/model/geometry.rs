// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Plain geometry used for lines: routing between two points, distances, line jumps and path helpers.

use super::*;

/// The route with its last straight stretch (the drop into the device at one end) moved sideways by
/// `delta`, so the horizontal runs before it stay on the same line and the paths separate only at the end.
pub fn split_last_stretch(path: &[Pos2], delta: f32, at_end: bool) -> Vec<Pos2> {
    let mut pts: Vec<Pos2> = if at_end { path.to_vec() } else { path.iter().rev().copied().collect() };
    pts.dedup_by(|a, b| a.distance(*b) < 0.01);
    let n = pts.len();
    if n >= 2 {
        let d = (pts[n - 1] - pts[n - 2]).normalized();
        // Where the final straight stretch starts.
        let mut m = n - 2;
        while m > 0 {
            let e = (pts[m] - pts[m - 1]).normalized();
            if (e.x * d.y - e.y * d.x).abs() < 0.01 {
                m -= 1;
            } else {
                break;
            }
        }
        let shift = if d.y.abs() > d.x.abs() { vec2(delta, 0.0) } else { vec2(0.0, delta) };
        for p in &mut pts[m..] {
            *p += shift;
        }
    }
    if at_end { pts } else { pts.into_iter().rev().collect() }
}

/// A polyline moved sideways by `gap`, to whichever side puts its start closest to `near`.
/// Corners are mitred, so a right-angle route keeps its shape.
pub fn offset_path(path: &[Pos2], gap: f32, near: Pos2) -> Option<Vec<Pos2>> {
    let pts: Vec<Pos2> = path.iter().copied().fold(Vec::new(), |mut v, p| {
        if v.last().is_none_or(|l: &Pos2| l.distance(p) > 0.01) {
            v.push(p);
        }
        v
    });
    if pts.len() < 2 {
        return None;
    }
    let normals: Vec<Vec2> = pts.windows(2).map(|w| {
        let d = (w[1] - w[0]).normalized();
        vec2(d.y, -d.x)
    }).collect();
    let shifted = |g: f32| -> Vec<Pos2> {
        (0..pts.len())
            .map(|i| {
                if i == 0 {
                    pts[0] + normals[0] * g
                } else if i == pts.len() - 1 {
                    pts[i] + normals[i - 1] * g
                } else {
                    let (n1, n2) = (normals[i - 1], normals[i]);
                    let k = (1.0 + n1.dot(n2)).max(0.35);
                    pts[i] + (n1 + n2) * (g / k)
                }
            })
            .collect()
    };
    let (up, down) = (shifted(gap), shifted(-gap));
    Some(if up[0].distance(near) <= down[0].distance(near) { up } else { down })
}

pub fn route(routing: Routing, a: Pos2, da: Vec2, b: Pos2, db: Vec2) -> Vec<Pos2> {
    match routing {
        Routing::Straight => vec![a, b],
        Routing::Curved => {
            let dist = a.distance(b).max(40.0) * 0.4;
            let c1 = a + da * dist;
            let c2 = b + db * dist;
            (0..=32)
                .map(|i| {
                    let t = i as f32 / 32.0;
                    let u = 1.0 - t;
                    let p = a.to_vec2() * u * u * u
                        + c1.to_vec2() * 3.0 * u * u * t
                        + c2.to_vec2() * 3.0 * u * t * t
                        + b.to_vec2() * t * t * t;
                    p.to_pos2()
                })
                .collect()
        }
        Routing::RightAngle => {
            let mut stub: f32 = 18.0;
            // Two devices facing each other with less than two stubs between them: the stubs meet halfway instead of
            // overshooting each other (which made the line run past the middle and fold back on itself).
            if da.dot(db) < -0.99 {
                let gap = (b - a).dot(da);
                if gap > 0.0 {
                    stub = stub.min(gap / 2.0);
                }
            }
            let a1 = a + da * stub;
            let b1 = b + db * stub;
            let mut pts = vec![a, a1];
            let horiz_a = da.x.abs() > da.y.abs();
            let horiz_b = db.x.abs() > db.y.abs();
            if horiz_a && horiz_b {
                let mx = (a1.x + b1.x) / 2.0;
                let forward = (b1.x - a1.x) * da.x >= 0.0 && (a1.x - b1.x) * db.x >= 0.0;
                if forward || da.x == db.x {
                    let x = if da.x == db.x {
                        if da.x > 0.0 { a1.x.max(b1.x) } else { a1.x.min(b1.x) }
                    } else {
                        mx
                    };
                    pts.push(pos2(x, a1.y));
                    pts.push(pos2(x, b1.y));
                } else {
                    let my = (a1.y + b1.y) / 2.0;
                    pts.push(pos2(a1.x, my));
                    pts.push(pos2(b1.x, my));
                }
            } else if !horiz_a && !horiz_b {
                let my = (a1.y + b1.y) / 2.0;
                let forward = (b1.y - a1.y) * da.y >= 0.0 && (a1.y - b1.y) * db.y >= 0.0;
                if forward || da.y == db.y {
                    let y = if da.y == db.y {
                        if da.y > 0.0 { a1.y.max(b1.y) } else { a1.y.min(b1.y) }
                    } else {
                        my
                    };
                    pts.push(pos2(a1.x, y));
                    pts.push(pos2(b1.x, y));
                } else {
                    let mx = (a1.x + b1.x) / 2.0;
                    pts.push(pos2(mx, a1.y));
                    pts.push(pos2(mx, b1.y));
                }
            } else if horiz_a {
                pts.push(pos2(b1.x, a1.y));
            } else {
                pts.push(pos2(a1.x, b1.y));
            }
            pts.push(b1);
            pts.push(b);
            simplify(pts)
        }
    }
}

pub(super) fn simplify(pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(last) = out.last()
            && last.distance(p) < 0.5 {
                continue;
            }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let cross = (b - a).x * (p - b).y - (b - a).y * (p - b).x;
            if cross.abs() < 0.01 && (b - a).dot(p - b) >= 0.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

pub fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub fn dist_to_polyline(p: Pos2, pts: &[Pos2]) -> f32 {
    pts.windows(2)
        .map(|w| dist_to_segment(p, w[0], w[1]))
        .fold(f32::MAX, f32::min)
}

/// Midpoint along a polyline by length.
pub fn polyline_mid(pts: &[Pos2]) -> Pos2 {
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let d = w[0].distance(w[1]);
        if acc + d >= total / 2.0 && d > 0.0 {
            let t = (total / 2.0 - acc) / d;
            return w[0] + (w[1] - w[0]) * t;
        }
        acc += d;
    }
    pts.first().copied().unwrap_or(Pos2::ZERO)
}

/// The point a fraction (0 to 1) of the way along a polyline by length.
pub fn polyline_at(pts: &[Pos2], fraction: f32) -> Pos2 {
    let f = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.5 };
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let want = total * f;
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let d = w[0].distance(w[1]);
        if acc + d >= want && d > 0.0 {
            return w[0] + (w[1] - w[0]) * ((want - acc) / d);
        }
        acc += d;
    }
    pts.last().copied().or(pts.first().copied()).unwrap_or(Pos2::ZERO)
}

/// How far along a polyline (0 to 1, by length) the spot nearest a point is.
pub fn polyline_fraction(pts: &[Pos2], p: Pos2) -> f32 {
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if total <= f32::EPSILON {
        return 0.5;
    }
    let (mut best, mut at, mut acc) = (f32::MAX, 0.0, 0.0);
    for w in pts.windows(2) {
        let ab = w[1] - w[0];
        let len2 = ab.length_sq();
        let t = if len2 <= f32::EPSILON { 0.0 } else { ((p - w[0]).dot(ab) / len2).clamp(0.0, 1.0) };
        let d = p.distance(w[0] + ab * t);
        if d < best {
            best = d;
            at = acc + t * len2.sqrt();
        }
        acc += len2.sqrt();
    }
    (at / total).clamp(0.0, 1.0)
}

/// Insert semicircular hops on the horizontal runs of `path` wherever they cross a vertical
/// run of one of `others`.
#[cfg(test)]
pub fn with_jumps(path: &[Pos2], others: &[Vec<Pos2>], r: f32) -> Vec<Pos2> {
    with_jumps_except(path, others, None, r)
}

/// `with_jumps` over every line in `others` except the one at index `skip` (the line itself, when `others` is all the lines on the page).
pub fn with_jumps_except(path: &[Pos2], others: &[Vec<Pos2>], skip: Option<usize>, r: f32) -> Vec<Pos2> {
    if path.len() < 2 || others.is_empty() {
        return path.to_vec();
    }
    let mut out = vec![path[0]];
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y - b.y).abs() > 0.5 || (a.x - b.x).abs() < 4.0 * r {
            out.push(b);
            continue;
        }
        let dir = (b.x - a.x).signum();
        let (lo, hi) = (a.x.min(b.x) + 2.0 * r, a.x.max(b.x) - 2.0 * r);
        let mut xs: Vec<f32> = Vec::new();
        for (oi, o) in others.iter().enumerate() {
            if skip == Some(oi) {
                continue;
            }
            for s in o.windows(2) {
                let (p, q) = (s[0], s[1]);
                if (p.x - q.x).abs() > 0.5 {
                    continue;
                }
                let (y0, y1) = (p.y.min(q.y), p.y.max(q.y));
                if p.x > lo && p.x < hi && a.y > y0 + 1.0 && a.y < y1 - 1.0 && !xs.iter().any(|x| (x - p.x).abs() < 2.0 * r) {
                    xs.push(p.x);
                }
            }
        }
        xs.sort_by(|x, y| ((x - a.x) * dir).total_cmp(&((y - a.x) * dir)));
        for x in xs {
            for i in 0..=8 {
                let t = std::f32::consts::PI * i as f32 / 8.0;
                out.push(pos2(x - dir * r * t.cos(), a.y - r * t.sin()));
            }
        }
        out.push(b);
    }
    out
}

#[cfg(test)]
mod jump_tests {
    use super::*;

    #[test]
    fn horizontal_run_hops_over_vertical_line() {
        let h = vec![pos2(0.0, 50.0), pos2(200.0, 50.0)];
        let v = vec![pos2(100.0, 0.0), pos2(100.0, 100.0)];
        let j = with_jumps(&h, std::slice::from_ref(&v), 5.0);
        assert!(j.len() > 2);
        let top = j.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!((top - 45.0).abs() < 0.01, "hop rises by the radius");
        assert_eq!(*j.last().unwrap(), pos2(200.0, 50.0));
        // No crossing, no hop.
        assert_eq!(with_jumps(&h, &[vec![pos2(300.0, 0.0), pos2(300.0, 100.0)]], 5.0), h);
    }
}
