// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Outlines: geometry sections as paths.

use super::*;

pub fn image_key(bytes: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("img-{:016x}", h.finish())
}

pub(super) fn f(row: &Row, n: &str) -> f32 {
    row.cells.get(n).and_then(|c| crate::limits::bounded_f32(&c.v)).unwrap_or(0.0)
}

/// Circle through three points, sampled from a to c passing through b.
pub(super) fn arc3(a: Pos2, b: Pos2, c: Pos2, out: &mut Vec<Pos2>) {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 {
        out.push(c);
        return;
    }
    let a2 = a.x * a.x + a.y * a.y;
    let b2 = b.x * b.x + b.y * b.y;
    let c2 = c.x * c.x + c.y * c.y;
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let ctr = pos2(ux, uy);
    let r = ctr.distance(a);
    let ang = |p: Pos2| (p.y - uy).atan2(p.x - ux);
    let (t0, tb, mut t1) = (ang(a), ang(b), ang(c));
    let tau = std::f32::consts::TAU;
    // Pick the direction that passes through b.
    let norm = |x: f32| x.rem_euclid(tau);
    let ccw = norm(tb - t0) < norm(t1 - t0);
    if ccw {
        t1 = t0 + norm(t1 - t0);
    } else {
        t1 = t0 - norm(t0 - t1);
    }
    let n = 20;
    for i in 1..=n {
        let t = t0 + (t1 - t0) * i as f32 / n as f32;
        out.push(pos2(ux + r * t.cos(), uy + r * t.sin()));
    }
}

pub(super) fn numbers_in(formula: &str) -> Vec<f32> {
    let inner = formula.find('(').map(|i| &formula[i + 1..]).unwrap_or(formula);
    inner.trim_end_matches(')').split(',').filter_map(crate::limits::bounded_f32).collect()
}

/// Turn geometry rows into polylines (shape-local inches, y up). Returns (points, closed, fill, line).
pub(super) fn geom_paths(secs: &[Sec], w: f32, h: f32) -> Vec<(Vec<Pos2>, bool, bool, bool)> {
    let mut out = Vec::new();
    for sec in secs {
        let no_fill = sec.cells.get("NoFill").is_some_and(|c| c.v.trim() == "1");
        let no_line = sec.cells.get("NoLine").is_some_and(|c| c.v.trim() == "1");
        if sec.cells.get("NoShow").is_some_and(|c| c.v.trim() == "1") {
            continue;
        }
        let mut cur: Vec<Pos2> = Vec::new();
        let flush = |cur: &mut Vec<Pos2>, out: &mut Vec<(Vec<Pos2>, bool, bool, bool)>| {
            if cur.len() >= 2 {
                let closed = cur.first().unwrap().distance(*cur.last().unwrap()) < 1e-4 * (w + h).max(1e-3) * 10.0;
                out.push((std::mem::take(cur), closed, !no_fill, !no_line));
            }
            cur.clear();
        };
        for row in &sec.rows {
            let x = f(row, "X");
            let y = f(row, "Y");
            let last = cur.last().copied().unwrap_or(pos2(0.0, 0.0));
            match row.t.as_str() {
                "MoveTo" => {
                    flush(&mut cur, &mut out);
                    cur.push(pos2(x, y));
                }
                "RelMoveTo" => {
                    flush(&mut cur, &mut out);
                    cur.push(pos2(x * w, y * h));
                }
                "LineTo" | "SplineStart" | "SplineKnot" => cur.push(pos2(x, y)),
                "RelLineTo" => cur.push(pos2(x * w, y * h)),
                "ArcTo" => {
                    let p1 = pos2(x, y);
                    let a = f(row, "A");
                    let d = p1 - last;
                    if a.abs() < 1e-6 || d.length() < 1e-6 {
                        cur.push(p1);
                    } else {
                        let n = vec2(d.y, -d.x) / d.length();
                        let mid = last + d * 0.5 + n * a;
                        arc3(last, mid, p1, &mut cur);
                    }
                }
                "EllipticalArcTo" | "RelEllipticalArcTo" => {
                    let rel = row.t.starts_with("Rel");
                    let sc = |px: f32, py: f32| if rel { pos2(px * w, py * h) } else { pos2(px, py) };
                    let p1 = sc(x, y);
                    let ctl = sc(f(row, "A"), f(row, "B"));
                    let ang = f(row, "C");
                    let ratio = f(row, "D");
                    let ratio = if ratio.abs() < 1e-6 { 1.0 } else { ratio };
                    // Map the ellipse to a circle, take the 3-point arc, map back.
                    let (s, c) = ang.sin_cos();
                    let fwd = |p: Pos2| {
                        let rx = p.x * c + p.y * s;
                        let ry = -p.x * s + p.y * c;
                        pos2(rx / ratio, ry)
                    };
                    let back = |p: Pos2| {
                        let rx = p.x * ratio;
                        pos2(rx * c - p.y * s, rx * s + p.y * c)
                    };
                    let mut tmp = Vec::new();
                    arc3(fwd(last), fwd(ctl), fwd(p1), &mut tmp);
                    cur.extend(tmp.into_iter().map(back));
                }
                "Ellipse" => {
                    flush(&mut cur, &mut out);
                    let ctr = pos2(x, y);
                    let a = pos2(f(row, "A"), f(row, "B")) - ctr;
                    let b = pos2(f(row, "C"), f(row, "D")) - ctr;
                    let mut pts: Vec<Pos2> = (0..=40)
                        .map(|i| {
                            let t = std::f32::consts::TAU * i as f32 / 40.0;
                            ctr + a * t.cos() + b * t.sin()
                        })
                        .collect();
                    pts.pop();
                    pts.push(pts[0]);
                    out.push((pts, true, !no_fill, !no_line));
                }
                "PolylineTo" => {
                    let formula = row.cells.get("A").map(|c| c.f.clone()).unwrap_or_default();
                    let nums = numbers_in(&formula);
                    if nums.len() >= 2 {
                        let (xt, yt) = (nums[0], nums[1]);
                        for p in nums[2..].chunks(2) {
                            if p.len() == 2 {
                                cur.push(pos2(if xt == 0.0 { p[0] * w } else { p[0] }, if yt == 0.0 { p[1] * h } else { p[1] }));
                            }
                        }
                    }
                    cur.push(pos2(x, y));
                }
                "NURBSTo" => {
                    // Approximate the spline through its control points.
                    let formula = row.cells.get("E").map(|c| c.f.clone()).unwrap_or_default();
                    let nums = numbers_in(&formula);
                    if nums.len() >= 4 {
                        let (xt, yt) = (nums[2], nums[3]);
                        for p in nums[4..].chunks(4) {
                            if p.len() >= 2 {
                                cur.push(pos2(if xt == 0.0 { p[0] * w } else { p[0] }, if yt == 0.0 { p[1] * h } else { p[1] }));
                            }
                        }
                    }
                    cur.push(pos2(x, y));
                }
                "RelCubBezTo" | "RelQuadBezTo" => {
                    let p1 = pos2(x * w, y * h);
                    let c1 = pos2(f(row, "A") * w, f(row, "B") * h);
                    let cubic = row.t == "RelCubBezTo";
                    let c2 = if cubic { pos2(f(row, "C") * w, f(row, "D") * h) } else { c1 };
                    for i in 1..=16 {
                        let t = i as f32 / 16.0;
                        let u = 1.0 - t;
                        let p = if cubic {
                            last.to_vec2() * u * u * u + c1.to_vec2() * 3.0 * u * u * t + c2.to_vec2() * 3.0 * u * t * t + p1.to_vec2() * t * t * t
                        } else {
                            last.to_vec2() * u * u + c1.to_vec2() * 2.0 * u * t + p1.to_vec2() * t * t
                        };
                        cur.push(p.to_pos2());
                    }
                }
                _ => {}
            }
        }
        flush(&mut cur, &mut out);
    }
    out
}
