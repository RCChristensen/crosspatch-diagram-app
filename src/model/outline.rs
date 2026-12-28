// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The outlines of the built-in shape kinds (the points a kind is drawn and hit-tested with).

use super::*;

pub(super) fn ellipse_pts(c: Pos2, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f32 / n as f32;
            pos2(c.x + rx * t.cos(), c.y + ry * t.sin())
        })
        .collect()
}

pub(super) fn regular(n: usize, w: f32, h: f32, start: f32) -> Vec<Pos2> {
    (0..n)
        .map(|i| {
            let t = start + TAU * i as f32 / n as f32;
            pos2(w / 2.0 * t.cos(), h / 2.0 * t.sin())
        })
        .collect()
}

pub(super) fn rounded_rect(r: Rect, rad: f32) -> Vec<Pos2> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut v = Vec::new();
    v.extend(ellipse_pts(pos2(r.max.x - rad, r.min.y + rad), rad, rad, -PI / 2.0, 0.0, 6));
    v.extend(ellipse_pts(pos2(r.max.x - rad, r.max.y - rad), rad, rad, 0.0, PI / 2.0, 6));
    v.extend(ellipse_pts(pos2(r.min.x + rad, r.max.y - rad), rad, rad, PI / 2.0, PI, 6));
    v.extend(ellipse_pts(pos2(r.min.x + rad, r.min.y + rad), rad, rad, PI, 1.5 * PI, 6));
    v
}

/// A polygon with its corners rounded off to radius `r` (a corner never takes more than half of either side next to it, so neighbours don't overlap).
pub fn round_polygon(pts: &[Pos2], r: f32) -> Vec<Pos2> {
    let n = pts.len();
    if n < 3 || !r.is_finite() || r <= 0.0 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(n * 6);
    for i in 0..n {
        let (p, a, b) = (pts[i], pts[(i + n - 1) % n], pts[(i + 1) % n]);
        let (u, v) = ((a - p), (b - p));
        let (lu, lv) = (u.length(), v.length());
        if lu < 1e-3 || lv < 1e-3 {
            out.push(p);
            continue;
        }
        let (u, v) = (u / lu, v / lv);
        let cos = u.dot(v).clamp(-1.0, 1.0);
        let angle = cos.acos();
        // A corner that is almost straight (or folded back on itself) is left as it is.
        if angle > PI - 0.05 || angle < 0.05 {
            out.push(p);
            continue;
        }
        let tan = (angle / 2.0).tan();
        // How far back along each side the curve starts, held to half of each side.
        let d = (r / tan).min(lu / 2.0).min(lv / 2.0);
        let rad = d * tan;
        let (s, e) = (p + u * d, p + v * d);
        let bis = (u + v).normalized();
        let c = p + bis * (rad / (angle / 2.0).sin());
        let (a0, a1) = ((s.y - c.y).atan2(s.x - c.x), (e.y - c.y).atan2(e.x - c.x));
        let mut delta = a1 - a0;
        while delta > PI {
            delta -= TAU;
        }
        while delta < -PI {
            delta += TAU;
        }
        let steps = ((delta.abs() / 0.35).ceil() as usize).clamp(2, 10);
        for k in 0..=steps {
            let t = a0 + delta * k as f32 / steps as f32;
            out.push(pos2(c.x + rad * t.cos(), c.y + rad * t.sin()));
        }
    }
    out
}

/// The outline of a kind at its normal proportions.
pub fn outline_for(kind: ShapeKind, size: Vec2) -> (Vec<Pos2>, Vec<Vec<Pos2>>) {
    outline_adjusted(kind, size, None)
}

// ---- Adjust handles (the yellow diamond): one number a kind's outline can be drawn with ---------------------------------------------------
//
// The number is a fraction whose meaning depends on the kind: a rounded rectangle's corner radius as a fraction of half its shorter side, the slant of a
// parallelogram or trapezoid as a fraction of its width, how deep a chevron's point is, the size of a note's folded corner, an arrow's head length, a
// cross's arm thickness. `None` is the kind's usual look.

/// The smallest and largest value of the adjust number for a kind, or None when the kind has nothing to adjust.
pub fn adjust_range(kind: ShapeKind) -> Option<(f32, f32)> {
    use ShapeKind::*;
    Some(match kind {
        RoundedRect => (0.0, 1.0),
        Parallelogram | Data | Trapezoid | Preparation => (0.0, 0.45),
        Chevron | Pentagon5Arrow => (0.05, 0.9),
        Note => (0.05, 0.6),
        ArrowRight | ArrowLeft | ArrowUp | ArrowDown => (0.1, 0.9),
        Cross => (0.05, 0.45),
        PredefinedProcess => (0.03, 0.3),
        _ => return None,
    })
}

/// The adjust number that gives a kind its usual look at this size.
pub fn adjust_default(kind: ShapeKind, size: Vec2) -> f32 {
    use ShapeKind::*;
    let (w, h) = (size.x.max(1.0), size.y.max(1.0));
    match kind {
        RoundedRect => (12.0 / (w.min(h) / 2.0)).min(1.0),
        Parallelogram | Data | Preparation => 0.15,
        Trapezoid => 0.18,
        Chevron | Pentagon5Arrow => 0.3f32.min(h * 0.6 / w),
        Note => 0.18,
        ArrowRight | ArrowLeft => 0.4f32.min(h / w),
        ArrowUp | ArrowDown => 0.4f32.min(w / h),
        Cross => 1.0 / 6.0,
        PredefinedProcess => 0.1,
        _ => 0.0,
    }
}

/// Map a point of the right-pointing arrow (the shape every arrow kind is built from) to the kind's own direction, and back.
fn arrow_turn(kind: ShapeKind, p: Pos2, back: bool) -> Pos2 {
    use ShapeKind::*;
    match (kind, back) {
        (ArrowLeft, _) => pos2(-p.x, p.y),
        (ArrowDown, false) | (ArrowUp, true) => pos2(-p.y, p.x),
        (ArrowUp, false) | (ArrowDown, true) => pos2(p.y, -p.x),
        _ => p,
    }
}

/// Where the yellow handle sits (local coordinates, from the shape's middle) for an adjust value.
pub fn adjust_handle(kind: ShapeKind, size: Vec2, f: f32) -> Pos2 {
    use ShapeKind::*;
    let (w, h) = (size.x, size.y);
    let (l, t, rr, b) = (-w / 2.0, -h / 2.0, w / 2.0, h / 2.0);
    match kind {
        RoundedRect => pos2(l + f * w.min(h) / 2.0, t),
        Parallelogram | Data | Trapezoid | Preparation | PredefinedProcess => pos2(l + f * w, t),
        Chevron | Pentagon5Arrow => pos2(rr - f * w, t),
        Note => pos2(rr - f * w.min(h), b),
        Cross => pos2(f * w, t),
        ArrowRight | ArrowLeft | ArrowUp | ArrowDown => {
            let (aw, ah) = if matches!(kind, ArrowUp | ArrowDown) { (h, w) } else { (w, h) };
            arrow_turn(kind, pos2(aw / 2.0 - f * aw, -ah / 2.0), false)
        }
        _ => Pos2::ZERO,
    }
}

/// The adjust value a handle dragged to this local point means (kept inside the kind's range).
pub fn adjust_from_local(kind: ShapeKind, size: Vec2, p: Pos2) -> f32 {
    use ShapeKind::*;
    let (w, h) = (size.x.max(1.0), size.y.max(1.0));
    let (l, rr) = (-w / 2.0, w / 2.0);
    let f = match kind {
        RoundedRect => (p.x - l) / (w.min(h) / 2.0),
        Parallelogram | Data | Trapezoid | Preparation | PredefinedProcess => (p.x - l) / w,
        Chevron | Pentagon5Arrow => (rr - p.x) / w,
        Note => (rr - p.x) / w.min(h),
        Cross => p.x / w,
        ArrowRight | ArrowLeft | ArrowUp | ArrowDown => {
            let aw = if matches!(kind, ArrowUp | ArrowDown) { h } else { w };
            (aw / 2.0 - arrow_turn(kind, p, true).x) / aw
        }
        _ => 0.0,
    };
    match adjust_range(kind) {
        Some((lo, hi)) => f.clamp(lo, hi),
        None => f,
    }
}

/// The outline of a kind with its adjust number (None: the usual look).
pub fn outline_adjusted(kind: ShapeKind, size: Vec2, adj: Option<f32>) -> (Vec<Pos2>, Vec<Vec<Pos2>>) {
    use ShapeKind::*;
    // A number from a damaged file can't push an outline outside its range.
    let adj = adj.filter(|f| f.is_finite()).map(|f| match adjust_range(kind) {
        Some((lo, hi)) => f.clamp(lo, hi),
        None => f,
    });
    let r = Rect::from_center_size(Pos2::ZERO, size);
    let (w, h) = (size.x, size.y);
    let (l, t, rr, b) = (r.min.x, r.min.y, r.max.x, r.max.y);
    let rect = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let mut deco: Vec<Vec<Pos2>> = Vec::new();
    let main = match kind {
        Rectangle | Square | Process | Text | Position | Custom => rect,
        Container => {
            deco.push(vec![pos2(l, t + 26.0), pos2(rr, t + 26.0)]);
            rect
        }
        Swimlane => {
            deco.push(vec![pos2(l + SWIMLANE_HEADER, t), pos2(l + SWIMLANE_HEADER, b)]);
            rect
        }
        RoundedRect => rounded_rect(r, adj.map_or(12.0, |f| f * w.min(h) / 2.0)),
        Ellipse | Circle | OnPageRef => {
            let mut v = ellipse_pts(Pos2::ZERO, w / 2.0, h / 2.0, 0.0, TAU, 48);
            v.pop();
            v
        }
        Triangle => vec![pos2(0.0, t), pos2(rr, b), pos2(l, b)],
        RightTriangle => vec![pos2(l, t), pos2(rr, b), pos2(l, b)],
        Diamond | Decision => vec![pos2(0.0, t), pos2(rr, 0.0), pos2(0.0, b), pos2(l, 0.0)],
        Pentagon => regular(5, w, h, -PI / 2.0),
        Hexagon => regular(6, w, h, 0.0),
        Octagon => regular(8, w, h, PI / 8.0),
        Star => (0..10)
            .map(|i| {
                let t = -PI / 2.0 + TAU * i as f32 / 10.0;
                let k = if i % 2 == 0 { 0.5 } else { 0.2 };
                pos2(w * k * t.cos(), h * k * t.sin() + h * 0.05)
            })
            .collect(),
        Cross => {
            let (ax, ay) = adj.map_or((w / 6.0, h / 6.0), |f| (w * f, h * f));
            vec![
                pos2(-ax, t),
                pos2(ax, t),
                pos2(ax, -ay),
                pos2(rr, -ay),
                pos2(rr, ay),
                pos2(ax, ay),
                pos2(ax, b),
                pos2(-ax, b),
                pos2(-ax, ay),
                pos2(l, ay),
                pos2(l, -ay),
                pos2(-ax, -ay),
            ]
        }
        Parallelogram | Data => {
            let o = w * adj.unwrap_or(0.15);
            vec![pos2(l + o, t), pos2(rr, t), pos2(rr - o, b), pos2(l, b)]
        }
        Trapezoid => {
            let o = w * adj.unwrap_or(0.18);
            vec![pos2(l + o, t), pos2(rr - o, t), pos2(rr, b), pos2(l, b)]
        }
        Terminator => {
            let rad = h / 2.0;
            let mut v = ellipse_pts(pos2(rr - rad, 0.0), rad, rad, -PI / 2.0, PI / 2.0, 16);
            v.extend(ellipse_pts(pos2(l + rad, 0.0), rad, rad, PI / 2.0, 1.5 * PI, 16));
            v
        }
        Document | MultiDocument => {
            let wave = h * 0.1;
            let mut v = vec![pos2(l, t), pos2(rr, t)];
            for i in 0..=24 {
                let f = i as f32 / 24.0;
                let x = rr - f * w;
                let y = b - wave - wave * (f * TAU).sin();
                v.push(pos2(x, y));
            }
            if kind == MultiDocument {
                deco.push(vec![pos2(l + 6.0, t - 6.0), pos2(rr + 6.0, t - 6.0), pos2(rr + 6.0, b - 2.0 * wave)]);
                deco.push(vec![pos2(l + 12.0, t - 12.0), pos2(rr + 12.0, t - 12.0), pos2(rr + 12.0, b - 2.5 * wave)]);
            }
            v
        }
        PredefinedProcess => {
            let o = w * adj.unwrap_or(0.1);
            deco.push(vec![pos2(l + o, t), pos2(l + o, b)]);
            deco.push(vec![pos2(rr - o, t), pos2(rr - o, b)]);
            rect
        }
        ManualInput => vec![pos2(l, t + h * 0.25), pos2(rr, t), pos2(rr, b), pos2(l, b)],
        Preparation => {
            let o = w * adj.unwrap_or(0.15);
            vec![pos2(l + o, t), pos2(rr - o, t), pos2(rr, 0.0), pos2(rr - o, b), pos2(l + o, b), pos2(l, 0.0)]
        }
        Database => {
            let ry = h * 0.12;
            let mut v = ellipse_pts(pos2(0.0, t + ry), w / 2.0, ry, PI, TAU, 20);
            v.extend(ellipse_pts(pos2(0.0, b - ry), w / 2.0, ry, 0.0, PI, 20));
            deco.push(ellipse_pts(pos2(0.0, t + ry), w / 2.0, ry, 0.0, PI, 20));
            v
        }
        OffPageRef => vec![pos2(l, t), pos2(rr, t), pos2(rr, b - h * 0.3), pos2(0.0, b), pos2(l, b - h * 0.3)],
        Delay => {
            let rad = h / 2.0;
            let mut v = vec![pos2(l, t)];
            v.extend(ellipse_pts(pos2(rr - rad, 0.0), rad, rad, -PI / 2.0, PI / 2.0, 20));
            v.push(pos2(l, b));
            v
        }
        Display => {
            let rad = h / 2.0;
            let mut v = vec![pos2(l, 0.0), pos2(l + w * 0.18, t)];
            v.extend(ellipse_pts(pos2(rr - rad * 0.6, 0.0), rad * 0.6, rad, -PI / 2.0, PI / 2.0, 20));
            v.push(pos2(l + w * 0.18, b));
            v
        }
        ArrowRight | ArrowLeft | ArrowUp | ArrowDown => {
            // Build a right arrow in a w x h box, then rotate for other directions.
            let (aw, ah) = if matches!(kind, ArrowUp | ArrowDown) { (h, w) } else { (w, h) };
            let head = adj.map_or((aw * 0.4).min(ah), |f| f * aw);
            let shaft = ah * 0.25;
            let al = -aw / 2.0;
            let ar = aw / 2.0;
            let base = vec![
                pos2(al, -shaft),
                pos2(ar - head, -shaft),
                pos2(ar - head, -ah / 2.0),
                pos2(ar, 0.0),
                pos2(ar - head, ah / 2.0),
                pos2(ar - head, shaft),
                pos2(al, shaft),
            ];
            base.into_iter()
                .map(|p| match kind {
                    ArrowLeft => pos2(-p.x, p.y),
                    ArrowDown => pos2(-p.y, p.x),
                    ArrowUp => pos2(p.y, -p.x),
                    _ => p,
                })
                .collect()
        }
        ArrowLeftRight => {
            let head = (w * 0.25).min(h);
            let shaft = h * 0.25;
            vec![
                pos2(l, 0.0),
                pos2(l + head, t),
                pos2(l + head, -shaft),
                pos2(rr - head, -shaft),
                pos2(rr - head, t),
                pos2(rr, 0.0),
                pos2(rr - head, b),
                pos2(rr - head, shaft),
                pos2(l + head, shaft),
                pos2(l + head, b),
            ]
        }
        Chevron => {
            let o = adj.map_or((w * 0.3).min(h * 0.6), |f| f * w);
            vec![pos2(l, t), pos2(rr - o, t), pos2(rr, 0.0), pos2(rr - o, b), pos2(l, b), pos2(l + o, 0.0)]
        }
        Pentagon5Arrow => {
            let o = adj.map_or((w * 0.3).min(h * 0.6), |f| f * w);
            vec![pos2(l, t), pos2(rr - o, t), pos2(rr, 0.0), pos2(rr - o, b), pos2(l, b)]
        }
        Person => {
            // Head circle as decoration; body as main outline.
            let head_r = w.min(h) * 0.22;
            let hc = pos2(0.0, t + head_r);
            let mut head = ellipse_pts(hc, head_r, head_r, 0.0, TAU, 28);
            head.pop();
            deco.push(head);
            let bt = t + head_r * 2.0 + 3.0;
            let mut v = ellipse_pts(pos2(0.0, bt + w * 0.4), w / 2.0, w * 0.4, PI, TAU, 20);
            v.push(pos2(rr, b));
            v.push(pos2(l, b));
            v
        }
        Note => {
            let f = w.min(h) * adj.unwrap_or(0.18);
            deco.push(vec![pos2(rr - f, b), pos2(rr - f, b - f), pos2(rr, b - f)]);
            vec![pos2(l, t), pos2(rr, t), pos2(rr, b - f), pos2(rr - f, b), pos2(l, b)]
        }
        Callout => {
            let bh = h * 0.75;
            vec![
                pos2(l, t),
                pos2(rr, t),
                pos2(rr, t + bh),
                pos2(l + w * 0.4, t + bh),
                pos2(l + w * 0.2, b),
                pos2(l + w * 0.25, t + bh),
                pos2(l, t + bh),
            ]
        }
        Cloud => {
            let bumps = [
                (pos2(-0.25, 0.15), 0.28, 0.32),
                (pos2(-0.33, -0.05), 0.18, 0.25),
                (pos2(-0.12, -0.22), 0.22, 0.28),
                (pos2(0.15, -0.2), 0.22, 0.3),
                (pos2(0.33, 0.0), 0.18, 0.28),
                (pos2(0.22, 0.2), 0.25, 0.28),
            ];
            // Sample a union outline by marching rays from the center.
            (0..72)
                .map(|i| {
                    let a = TAU * i as f32 / 72.0;
                    let d = vec2(a.cos(), a.sin());
                    let mut best = 0.0f32;
                    for (c, rx, ry) in bumps {
                        // Solve |c + t d| in ellipse (rx, ry) for largest t.
                        let (cx, cy) = (c.x, c.y);
                        let aa = (d.x / rx).powi(2) + (d.y / ry).powi(2);
                        let bb = 2.0 * (cx * d.x / rx / rx + cy * d.y / ry / ry);
                        let cc = (cx / rx).powi(2) + (cy / ry).powi(2) - 1.0;
                        let disc = bb * bb - 4.0 * aa * cc;
                        if disc >= 0.0 {
                            let tt = (-bb + disc.sqrt()) / (2.0 * aa);
                            best = best.max(tt);
                        }
                    }
                    let best = best.min(0.5);
                    pos2(d.x * best * w, d.y * best * h)
                })
                .collect()
        }
        Switch => {
            // Generic switch: a flat box with traffic arrows running both ways.
            let arrow = |y: f32, right: bool, deco: &mut Vec<Vec<Pos2>>| {
                let (x0, x1) = (l + w * 0.2, rr - w * 0.2);
                let ah = h * 0.12;
                if right {
                    deco.push(vec![pos2(x0, y), pos2(x1, y)]);
                    deco.push(vec![pos2(x1 - ah * 1.3, y - ah), pos2(x1, y), pos2(x1 - ah * 1.3, y + ah)]);
                } else {
                    deco.push(vec![pos2(x1, y), pos2(x0, y)]);
                    deco.push(vec![pos2(x0 + ah * 1.3, y - ah), pos2(x0, y), pos2(x0 + ah * 1.3, y + ah)]);
                }
            };
            arrow(-h * 0.2, true, &mut deco);
            arrow(h * 0.2, false, &mut deco);
            rounded_rect(r, 5.0)
        }
        Router => {
            // Generic router: a round body with arrows in and out on both axes.
            let a = h * 0.1;
            let (cx, cy) = (w * 0.3, h * 0.3);
            deco.push(vec![pos2(-cx, 0.0), pos2(cx, 0.0)]);
            deco.push(vec![pos2(cx - a * 1.3, -a), pos2(cx, 0.0), pos2(cx - a * 1.3, a)]);
            deco.push(vec![pos2(-cx + a * 1.3, -a), pos2(-cx, 0.0), pos2(-cx + a * 1.3, a)]);
            deco.push(vec![pos2(0.0, -cy), pos2(0.0, cy)]);
            deco.push(vec![pos2(-a, -cy + a * 1.3), pos2(0.0, -cy), pos2(a, -cy + a * 1.3)]);
            deco.push(vec![pos2(-a, cy - a * 1.3), pos2(0.0, cy), pos2(a, cy - a * 1.3)]);
            let mut v = ellipse_pts(Pos2::ZERO, w / 2.0, h / 2.0, 0.0, TAU, 48);
            v.pop();
            v
        }
        Server => {
            for i in 1..4 {
                let y = t + h * i as f32 / 4.0;
                deco.push(vec![pos2(l, y), pos2(rr, y)]);
            }
            for i in 0..4 {
                let y = t + h * (i as f32 + 0.5) / 4.0;
                deco.push(vec![pos2(l + w * 0.15, y), pos2(l + w * 0.45, y)]);
            }
            rounded_rect(r, 4.0)
        }
        Monitor => {
            let sh = h * 0.72;
            deco.push(vec![pos2(-w * 0.08, t + sh), pos2(-w * 0.12, b - 6.0), pos2(w * 0.12, b - 6.0), pos2(w * 0.08, t + sh)]);
            deco.push(vec![pos2(-w * 0.25, b), pos2(w * 0.25, b)]);
            deco.push(vec![pos2(l + 6.0, t + 6.0), pos2(rr - 6.0, t + 6.0), pos2(rr - 6.0, t + sh - 6.0), pos2(l + 6.0, t + sh - 6.0), pos2(l + 6.0, t + 6.0)]);
            vec![pos2(l, t), pos2(rr, t), pos2(rr, t + sh), pos2(l, t + sh)]
        }
        Firewall => {
            let rows = 4;
            for i in 1..rows {
                let y = t + h * i as f32 / rows as f32;
                deco.push(vec![pos2(l, y), pos2(rr, y)]);
            }
            for i in 0..rows {
                let y0 = t + h * i as f32 / rows as f32;
                let y1 = t + h * (i + 1) as f32 / rows as f32;
                let off = if i % 2 == 0 { 0.0 } else { w / 6.0 };
                let mut x = l + off + w / 3.0;
                while x < rr - 1.0 {
                    deco.push(vec![pos2(x, y0), pos2(x, y1)]);
                    x += w / 3.0;
                }
            }
            rect
        }
    };
    (main, deco)
}
