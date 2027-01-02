// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Painting shapes and connectors with egui's painter.

use crate::model::*;
use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape as EShape, Stroke,
    Vec2, epaint::PathShape, pos2, text::LayoutJob, vec2,
};

/// Page -> screen transform.
#[derive(Clone, Copy)]
pub struct View {
    pub origin: Pos2,
    pub zoom: f32,
}

impl View {
    pub fn to_screen(self, p: Pos2) -> Pos2 {
        self.origin + p.to_vec2() * self.zoom
    }
    pub fn to_page(self, p: Pos2) -> Pos2 {
        ((p - self.origin) / self.zoom).to_pos2()
    }
    pub fn rect_to_screen(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(r.min), self.to_screen(r.max))
    }
}

/// Triangulate a simple polygon with ear clipping.
pub fn triangulate(pts: &[Pos2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return vec![];
    }
    let area: f32 = (0..n)
        .map(|i| {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            a.x * b.y - b.x * a.y
        })
        .sum();
    let ccw = area > 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let ia = idx[(i + m - 1) % m];
            let ib = idx[i];
            let ic = idx[(i + 1) % m];
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let cr = cross(a, b, c);
            let convex = if ccw { cr > 1e-6 } else { cr < -1e-6 };
            if !convex {
                continue;
            }
            let mut inside = false;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                let p = pts[j];
                // A point sitting exactly on a corner (where a slit joins a hole to the outline) doesn't block the ear.
                if [a, b, c].iter().any(|q| q.distance(p) < 1e-4) {
                    continue;
                }
                let d1 = cross(a, b, p);
                let d2 = cross(b, c, p);
                let d3 = cross(c, a, p);
                let (s1, s2, s3) = if ccw { (d1 >= 0.0, d2 >= 0.0, d3 >= 0.0) } else { (d1 <= 0.0, d2 <= 0.0, d3 <= 0.0) };
                if s1 && s2 && s3 {
                    inside = true;
                    break;
                }
            }
            if inside {
                continue;
            }
            tris.push([ia, ib, ic]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // Degenerate: drop a vertex to make progress.
            idx.remove(0);
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

pub fn fill_polygon(painter: &Painter, pts: &[Pos2], color: Color32) {
    if color.a() == 0 || pts.len() < 3 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    for t in triangulate(pts) {
        mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
    }
    painter.add(EShape::mesh(mesh));
}

/// Hatch lines (or dots, as tiny dashes) inside a polygon, lined up on a grid of `spacing`.
pub fn hatch(poly: &[Pos2], pattern: u8, spacing: f32) -> Vec<[Pos2; 2]> {
    if poly.len() < 3 || pattern == 0 || spacing <= 0.0 {
        return Vec::new();
    }
    let diag_a = vec2(1.0, -1.0).normalized();
    let diag_b = vec2(1.0, 1.0).normalized();
    let dirs: Vec<Vec2> = match pattern {
        1 | 7 => vec![vec2(1.0, 0.0)],
        2 => vec![vec2(0.0, 1.0)],
        3 => vec![diag_a],
        4 => vec![diag_b],
        5 => vec![diag_a, diag_b],
        _ => vec![vec2(1.0, 0.0), vec2(0.0, 1.0)],
    };
    let mut out = Vec::new();
    for d in dirs {
        let n = vec2(-d.y, d.x);
        let cs: Vec<f32> = poly.iter().map(|p| p.to_vec2().dot(n)).collect();
        let (cmin, cmax) = (cs.iter().cloned().fold(f32::MAX, f32::min), cs.iter().cloned().fold(f32::MIN, f32::max));
        let mut c = (cmin / spacing).ceil() * spacing;
        while c < cmax {
            let mut ts: Vec<f32> = Vec::new();
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let (ca, cb) = (a.to_vec2().dot(n) - c, b.to_vec2().dot(n) - c);
                if (ca < 0.0) != (cb < 0.0) {
                    let q = a + (b - a) * (ca / (ca - cb));
                    ts.push(q.to_vec2().dot(d));
                }
            }
            ts.sort_by(f32::total_cmp);
            for pair in ts.as_chunks::<2>().0 {
                if pattern == 7 {
                    let mut t = (pair[0] / spacing).ceil() * spacing;
                    while t < pair[1] {
                        let p = (n * c + d * t).to_pos2();
                        out.push([p, p + d * 1.2]);
                        t += spacing;
                    }
                } else {
                    out.push([(n * c + d * pair[0]).to_pos2(), (n * c + d * pair[1]).to_pos2()]);
                }
            }
            c += spacing;
        }
    }
    out
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// A polygon filled with a two-color gradient (top to bottom, or left to right).
pub fn fill_gradient(painter: &Painter, pts: &[Pos2], c1: Color32, c2: Color32, vertical: bool) {
    if pts.len() < 3 {
        return;
    }
    let (mut lo, mut hi) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
    for p in pts {
        lo = Pos2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pos2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let span = if vertical { (hi.y - lo.y).max(0.001) } else { (hi.x - lo.x).max(0.001) };
    let mut mesh = Mesh::default();
    for p in pts {
        let t = if vertical { (p.y - lo.y) / span } else { (p.x - lo.x) / span };
        mesh.colored_vertex(*p, lerp_color(c1, c2, t));
    }
    for t in triangulate(pts) {
        mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
    }
    painter.add(EShape::mesh(mesh));
}

/// A gradient with a middle color: the polygon is cut into triangles, the triangles are cut where the middle stop falls, and every piece then runs
/// between two colors (so each vertex color is exact). With no middle color it is the plain two-color gradient.
pub fn fill_gradient_stops(painter: &Painter, pts: &[Pos2], c1: Color32, mid: Option<Color32>, c2: Color32, vertical: bool) {
    let Some(m) = mid else { return fill_gradient(painter, pts, c1, c2, vertical) };
    if pts.len() < 3 {
        return;
    }
    let (mut lo, mut hi) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
    for p in pts {
        lo = Pos2::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pos2::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let span = if vertical { (hi.y - lo.y).max(0.001) } else { (hi.x - lo.x).max(0.001) };
    let t_of = |p: Pos2| if vertical { (p.y - lo.y) / span } else { (p.x - lo.x) / span };
    let color = |t: f32| if t < 0.5 { lerp_color(c1, m, (t * 2.0).clamp(0.0, 1.0)) } else { lerp_color(m, c2, ((t - 0.5) * 2.0).clamp(0.0, 1.0)) };
    let mut mesh = Mesh::default();
    for tri in triangulate(pts) {
        let v = [pts[tri[0]], pts[tri[1]], pts[tri[2]]].map(|p| (p, t_of(p)));
        for piece in split_at_middle(v) {
            let base = mesh.vertices.len() as u32;
            for (p, t) in piece {
                mesh.colored_vertex(p, color(t));
            }
            mesh.add_triangle(base, base + 1, base + 2);
        }
    }
    painter.add(EShape::mesh(mesh));
}

/// A triangle whose corners carry a position along the gradient (0 to 1), split at one half so that no piece crosses the middle stop.
pub fn split_at_middle(tri: [(Pos2, f32); 3]) -> Vec<[(Pos2, f32); 3]> {
    // Keep the part of the triangle on one side of t = 0.5 (one pass of polygon clipping), then fan the result into triangles.
    fn side(tri: &[(Pos2, f32); 3], below: bool) -> Vec<(Pos2, f32)> {
        let inside = |t: f32| if below { t <= 0.5 } else { t >= 0.5 };
        let mut out = Vec::new();
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            if inside(a.1) {
                out.push(a);
            }
            if inside(a.1) != inside(b.1) && (b.1 - a.1).abs() > f32::EPSILON {
                let k = (0.5 - a.1) / (b.1 - a.1);
                out.push((a.0 + (b.0 - a.0) * k, 0.5));
            }
        }
        out
    }
    let mut pieces = Vec::new();
    for below in [true, false] {
        let poly = side(&tri, below);
        for i in 1..poly.len().saturating_sub(1) {
            pieces.push([poly[0], poly[i], poly[i + 1]]);
        }
    }
    pieces
}

/// A path drawn with the line's end and corner styles: round or square ends on an open line, round corners where it turns. (A cut-off corner has no
/// separate look on screen; the PDF and picture exports draw it.) Dashed lines get the ends of the whole line only.
pub fn stroke_path_styled(painter: &Painter, pts: &[Pos2], closed: bool, stroke: Stroke, pattern: LinePattern, cap: LineCap, join: LineJoin) {
    if pts.len() < 2 || !stroke.width.is_finite() || stroke.width <= 0.0 {
        return;
    }
    let mut v = pts.to_vec();
    let n = v.len();
    if !closed && cap == LineCap::Square && pattern == LinePattern::Solid {
        let half = stroke.width / 2.0;
        let d0 = (v[0] - v[1]).normalized();
        let d1 = (v[n - 1] - v[n - 2]).normalized();
        if d0.x.is_finite() && d1.x.is_finite() {
            v[0] += d0 * half;
            v[n - 1] += d1 * half;
        }
    }
    stroke_path(painter, &v, closed, stroke, pattern);
    let r = stroke.width / 2.0;
    if r < 0.7 {
        return;
    }
    if join == LineJoin::Round {
        let inner = if closed { pts } else { &pts[1..n - 1] };
        for p in inner.iter().take(2000) {
            painter.circle_filled(*p, r, stroke.color);
        }
    }
    if cap == LineCap::Round && !closed {
        painter.circle_filled(pts[0], r, stroke.color);
        painter.circle_filled(pts[n - 1], r, stroke.color);
    }
}

/// Most dashes one line may be cut into. A line far longer than that (a shape of millions of pixels, or a runaway number) is drawn solid:
/// cutting it into dashes made memory use climb into the tens of gigabytes.
pub const MAX_DASHES: f32 = 20_000.0;

/// Would dashing this path with dashes `period` pixels long (dash and gap together) make more than `MAX_DASHES` of them? Also true for
/// a path with a point that is not a finite number.
pub fn too_many_dashes(pts: &[Pos2], period: f32) -> bool {
    if !(period.is_finite() && period > 0.0) || pts.iter().any(|p| !(p.x.is_finite() && p.y.is_finite())) {
        return true;
    }
    let length: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    !length.is_finite() || length / period > MAX_DASHES
}

pub fn stroke_path(painter: &Painter, pts: &[Pos2], closed: bool, stroke: Stroke, pattern: LinePattern) {
    if pts.len() < 2 || stroke.width.is_nan() || stroke.width <= 0.0 || !stroke.width.is_finite() {
        return;
    }
    match pattern {
        LinePattern::Solid => {
            if closed {
                painter.add(PathShape::closed_line(pts.to_vec(), stroke));
            } else {
                painter.add(PathShape::line(pts.to_vec(), stroke));
            }
        }
        _ => {
            let mut v = pts.to_vec();
            if closed {
                v.push(pts[0]);
            }
            if let Some((dashes, gaps)) = pattern.dashes_and_gaps(stroke.width.max(1.0)) {
                let period: f32 = dashes.iter().chain(gaps.iter()).sum();
                if too_many_dashes(&v, period) {
                    painter.add(PathShape::line(v, stroke));
                } else {
                    painter.extend(EShape::dashed_line_with_offset(&v, stroke, &dashes, &gaps, 0.0));
                }
            }
        }
    }
}

pub fn lighten(c: Color32, f: f32) -> Color32 {
    let l = |v: u8| (v as f32 + (255.0 - v as f32) * f) as u8;
    Color32::from_rgba_unmultiplied(l(c.r()), l(c.g()), l(c.b()), c.a())
}

pub fn darken(c: Color32, f: f32) -> Color32 {
    let d = |v: u8| (v as f32 * (1.0 - f)) as u8;
    Color32::from_rgba_unmultiplied(d(c.r()), d(c.g()), d(c.b()), c.a())
}

pub fn text_job(text: &str, style: &Style, zoom: f32, wrap: f32, color: Color32) -> LayoutJob {
    let size = crate::limits::font_px(style.font_size, zoom);
    let mut job = LayoutJob::simple(
        text.to_owned(),
        FontId::new(size, crate::fonts::family(style.font)),
        color,
        wrap,
    );
    if style.italic {
        for s in &mut job.sections {
            s.format.italics = true;
        }
    }
    job.halign = match style.align {
        HAlign::Left => egui::Align::LEFT,
        HAlign::Center => egui::Align::Center,
        HAlign::Right => egui::Align::RIGHT,
    };
    job
}

/// Text area of a shape in local coordinates.
pub fn text_rect_local(s: &Shape) -> Rect {
    let r = s.local_rect();
    if s.label_below() {
        Rect::from_min_size(pos2(r.min.x - 40.0, r.max.y + 2.0), vec2(r.width() + 80.0, 40.0))
    } else if s.kind.label_top() {
        Rect::from_min_size(pos2(r.min.x + 6.0, r.min.y), vec2(r.width() - 12.0, 26.0))
    } else {
        let inset = match s.kind {
            ShapeKind::Decision | ShapeKind::Diamond => vec2(r.width() * 0.18, r.height() * 0.18),
            ShapeKind::Parallelogram | ShapeKind::Data | ShapeKind::Preparation => vec2(r.width() * 0.14, 4.0),
            ShapeKind::Triangle => vec2(r.width() * 0.2, r.height() * 0.25),
            _ => vec2(4.0, 3.0),
        };
        // The margin set for the label is kept clear on top of that (never so much that no room is left to write in).
        let m = f32::from(s.style.margin);
        let kept = r.shrink2(inset + vec2(m, m));
        if m > 0.0 && kept.width() >= 8.0 && kept.height() >= 6.0 { kept } else { r.shrink2(inset) }
    }
}

/// The top of a block of text `h` tall inside the text area `tr` of a shape: where the label's Top, Middle or Bottom setting puts it. (Labels under a shape,
/// and a heading that is too tall for its band, start at the top.)
pub fn block_top(s: &Shape, tr: Rect, h: f32) -> f32 {
    if s.label_below() || (s.kind.label_top() && h > tr.height()) {
        return tr.min.y;
    }
    match s.style.valign {
        VAlign::Top => tr.min.y,
        VAlign::Middle => tr.center().y - h / 2.0,
        VAlign::Bottom => tr.max.y - h,
    }
}

/// The shape as its label sees it: for text that runs down or up the shape, the same shape turned a quarter (so width and height trade places and the
/// text area, wrapping and placement all follow); otherwise the shape itself. Lane titles and labels under icons keep their own way of running.
pub fn text_frame(s: &Shape) -> std::borrow::Cow<'_, Shape> {
    if s.style.text_dir == TextDir::Across || s.label_below() || s.kind == ShapeKind::Swimlane {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut t = s.clone();
    t.size = vec2(s.size.y, s.size.x);
    t.angle = s.angle + if s.style.text_dir == TextDir::Down { 90.0 } else { -90.0 };
    std::borrow::Cow::Owned(t)
}

thread_local! {
    /// Draw outlines and lines with a hand-drawn wobble (a view setting; set for the drawing area only, never for exports).
    static SKETCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_sketch(on: bool) {
    SKETCH.with(|s| s.set(on));
}

pub fn sketching() -> bool {
    SKETCH.with(|s| s.get())
}

/// A steady pseudo-random number from 0 to 1 for a seed and a position (the same every frame, so the picture doesn't shimmer).
fn noise(seed: u64, i: usize, k: u64) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ k.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h & 0xFFFF) as f32 / 65535.0
}

/// The points of an outline or line made hand-drawn: long sides are broken into short pieces and every point nudged a little, the same way every time. An open
/// line keeps both its ends where they are, so it still meets the shapes it joins.
pub fn wobble(pts: &[Pos2], closed: bool, seed: u64, amp: f32) -> Vec<Pos2> {
    if pts.len() < 2 || !amp.is_finite() || amp <= 0.0 {
        return pts.to_vec();
    }
    let step = (amp * 9.0).max(10.0);
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len() * 3);
    let n = pts.len();
    let last = if closed { n } else { n - 1 };
    for i in 0..last {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let pieces = ((a.distance(b) / step).floor() as usize).clamp(1, 40);
        for k in 0..pieces {
            let t = k as f32 / pieces as f32;
            let p = a + (b - a) * t;
            // The start of an open line stays put; every other point moves.
            if !closed && i == 0 && k == 0 {
                out.push(p);
            } else {
                out.push(p + vec2(noise(seed, out.len(), 1) - 0.5, noise(seed, out.len(), 2) - 0.5) * 2.0 * amp);
            }
        }
    }
    if !closed {
        out.push(pts[n - 1]);
    }
    out
}

thread_local! {
    static TEXTURES: std::cell::RefCell<std::collections::HashMap<String, egui::TextureId>> = Default::default();
}

/// Tell the renderer which picture keys are loaded as GPU textures.
pub fn set_textures(map: std::collections::HashMap<String, egui::TextureId>) {
    TEXTURES.with(|t| *t.borrow_mut() = map);
}

thread_local! {
    /// Pictures asked for this frame that aren't loaded yet.
    static WANTED: std::cell::RefCell<std::collections::BTreeSet<String>> = Default::default();
    /// Pictures that can't be decoded (drawn as placeholders, never re-requested).
    static FAILED: std::cell::RefCell<std::collections::HashSet<String>> = Default::default();
}

pub fn mark_failed(key: &str) {
    FAILED.with(|f| f.borrow_mut().insert(key.to_string()));
}

pub fn has_wanted() -> bool {
    WANTED.with(|w| !w.borrow().is_empty())
}

fn texture(key: &str) -> Option<egui::TextureId> {
    let t = TEXTURES.with(|t| t.borrow().get(key).copied());
    if t.is_none() && !FAILED.with(|f| f.borrow().contains(key)) {
        WANTED.with(|w| w.borrow_mut().insert(key.to_string()));
    }
    t
}

/// Picture keys drawn this frame without a texture yet.
pub fn take_wanted() -> Vec<String> {
    WANTED.with(|w| std::mem::take(&mut *w.borrow_mut()).into_iter().collect())
}

/// Paint a picture into a (possibly rotated) quad: corners are top-left, top-right, bottom-right, bottom-left.
pub fn draw_image_quad(painter: &Painter, corners: [Pos2; 4], key: &str, alpha: f32) {
    match texture(key) {
        Some(tex) => {
            let mut mesh = Mesh::with_texture(tex);
            let tint = Color32::WHITE.gamma_multiply(alpha);
            let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
            for (p, uv) in corners.iter().zip(uvs) {
                mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv, color: tint });
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(EShape::mesh(mesh));
        }
        None => {
            fill_polygon(painter, &corners, Color32::from_gray(235));
            painter.add(PathShape::closed_line(corners.to_vec(), Stroke::new(1.0, Color32::from_gray(170))));
            painter.line_segment([corners[0], corners[2]], Stroke::new(1.0, Color32::from_gray(190)));
            painter.line_segment([corners[1], corners[3]], Stroke::new(1.0, Color32::from_gray(190)));
        }
    }
}

/// Imported shapes: their own outline paths and pictures.
fn draw_custom(painter: &Painter, view: &View, s: &Shape, alpha: f32) {
    let st = &s.style;
    let to_s = |p: Pos2| view.to_screen(s.to_page(pos2(p.x * s.size.x, p.y * s.size.y)));
    if s.paths.is_empty() && s.images.is_empty() {
        // Nothing imported: behave like a rectangle so the shape stays visible.
        let r = s.local_rect();
        let pts: Vec<Pos2> = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].iter().map(|p| view.to_screen(s.to_page(*p))).collect();
        if !st.no_fill {
            fill_polygon(painter, &pts, st.fill.gamma_multiply(alpha));
        }
        if !st.no_line {
            stroke_path(painter, &pts, true, Stroke::new((st.line_width * view.zoom).max(0.6), st.line.gamma_multiply(alpha)), st.pattern);
        }
    }
    let fx = crate::effects::any(st) && alpha >= 1.0;
    if fx {
        for path in s.paths.iter().filter(|p| p.closed && p.fill && p.pts.len() >= 3) {
            let pts: Vec<Pos2> = path.pts.iter().map(|p| to_s(*p)).collect();
            crate::effects::behind(painter, &pts, st, view.zoom, alpha);
        }
    }
    for path in &s.paths {
        let pts: Vec<Pos2> = path.pts.iter().map(|p| to_s(*p)).collect();
        if path.closed && path.fill && !st.no_fill {
            let c = path.fill_color.unwrap_or(st.fill);
            if !(fx && crate::effects::soft_fill(painter, &pts, c.gamma_multiply(alpha), st, view.zoom)) {
                fill_polygon(painter, &pts, c.gamma_multiply(alpha));
            }
        }
        if path.line && !st.no_line {
            let c = path.line_color.unwrap_or(st.line);
            let w = (path.line_width.unwrap_or(st.line_width) * view.zoom).max(0.5);
            stroke_path(painter, &pts, path.closed, Stroke::new(w, c.gamma_multiply(alpha)), st.pattern);
        }
    }
    if fx {
        for path in s.paths.iter().filter(|p| p.closed && p.fill && p.pts.len() >= 3) {
            let pts: Vec<Pos2> = path.pts.iter().map(|p| to_s(*p)).collect();
            crate::effects::bevel(painter, &pts, st, view.zoom);
        }
    }
    for img in &s.images {
        let [x0, y0, x1, y1] = img.rect;
        let corners = [to_s(pos2(x0, y0)), to_s(pos2(x1, y0)), to_s(pos2(x1, y1)), to_s(pos2(x0, y1))];
        draw_image_quad(painter, corners, &img.key, alpha);
    }
}

/// Small preview of any shape fitted into a rect (stencil panel).
pub fn draw_shape_preview(painter: &Painter, rect: Rect, shape: &Shape) {
    let mut s = shape.clone();
    s.center = Pos2::ZERO;
    s.text.clear();
    let b = s.bounds();
    let zoom = (rect.width() / b.width().max(1.0)).min(rect.height() / b.height().max(1.0)) * 0.92;
    let view = View { origin: rect.center(), zoom };
    draw_shape(painter, &view, &s, false);
}

pub fn draw_shape(painter: &Painter, view: &View, s: &Shape, ghost: bool) {
    if s.kind == ShapeKind::Custom {
        let alpha = if ghost { 0.55 } else { 1.0 };
        draw_custom(painter, view, s, alpha);
        if !s.text.is_empty() {
            draw_shape_text(painter, view, s, alpha);
        }
        return;
    }
    let (main, deco) = s.outline();
    let to_s = |p: Pos2| view.to_screen(s.to_page(p));
    let pts: Vec<Pos2> = main.iter().map(|p| to_s(*p)).collect();
    // The hand-drawn view: the same outline, wobbled a little.
    let pts = if sketching() { wobble(&pts, true, s.id, (1.3 * view.zoom).clamp(0.7, 3.0)) } else { pts };
    let alpha = if ghost { 0.55 } else { 1.0 };
    let st = &s.style;
    let fill = if st.no_fill { Color32::TRANSPARENT } else { st.fill.gamma_multiply(alpha) };
    let line_w = (st.line_width * view.zoom).max(0.6);
    let line = if st.no_line { Stroke::NONE } else { Stroke::new(line_w, st.line.gamma_multiply(alpha)) };

    if st.shadow && !ghost {
        let off = vec2(st.shadow_offset(), st.shadow_offset()) * view.zoom;
        let sh: Vec<Pos2> = pts.iter().map(|p| *p + off).collect();
        fill_polygon(painter, &sh, Color32::from_black_alpha(55));
    }
    if crate::effects::any(st) && !ghost {
        crate::effects::behind(painter, &pts, st, view.zoom, alpha);
    }
    // Multi-document back sheets go behind the main page.
    if s.kind == ShapeKind::MultiDocument {
        for d in &deco {
            let mut back: Vec<Pos2> = d.iter().map(|p| to_s(*p)).collect();
            back.push(to_s(pos2(main[0].x + (d[0].x - main[0].x), main[0].y + (d[0].y - main[0].y) + 1.0)));
            fill_polygon(painter, &back, fill);
            stroke_path(painter, &back, false, line, st.pattern);
        }
    }
    let faded = !ghost && crate::effects::soft_fill(painter, &pts, fill, st, view.zoom);
    if faded {
        // (the fill was drawn with soft edges)
    } else if st.fill_pattern > 0 && !st.no_fill {
        fill_polygon(painter, &pts, fill);
        let ink = st.fill2.unwrap_or(st.line).gamma_multiply(alpha);
        let width = if st.fill_pattern == 7 { 1.8 } else { 0.8 };
        for seg in hatch(&pts, st.fill_pattern, (6.0 * view.zoom).max(3.0)) {
            painter.line_segment(seg, Stroke::new((width * view.zoom).max(0.6), ink));
        }
    } else {
    match st.fill2 {
        Some(c2) if !st.no_fill => fill_gradient_stops(painter, &pts, st.fill.gamma_multiply(alpha), st.fill_mid.map(|m| m.gamma_multiply(alpha)), c2.gamma_multiply(alpha), st.grad_vertical),
        _ => fill_polygon(painter, &pts, fill),
    }
    }
    stroke_path_styled(painter, &pts, true, line, st.pattern, LineCap::Flat, st.join);
    if !ghost {
        crate::effects::bevel(painter, &pts, st, view.zoom);
    }
    if s.kind != ShapeKind::MultiDocument {
        for d in &deco {
            let dp: Vec<Pos2> = d.iter().map(|p| to_s(*p)).collect();
            let closed = d.len() > 8 && d.first().map(|a| a.distance(*d.last().unwrap()) < 30.0).unwrap_or(false);
            if s.kind == ShapeKind::Person && closed {
                fill_polygon(painter, &dp, fill);
            }
            if matches!(s.kind, ShapeKind::Switch | ShapeKind::Router) {
                let c = if st.no_fill { st.line } else { lighten(st.fill, 0.92) };
                stroke_path(painter, &dp, false, Stroke::new((line_w * 2.2).max(1.2), c.gamma_multiply(alpha)), LinePattern::Solid);
                continue;
            }
            if s.kind == ShapeKind::Server && d.len() == 2 && (d[0].y - d[1].y).abs() < 0.1 && d[0].x > s.local_rect().min.x + 1.0 {
                // indicator bars
                stroke_path(painter, &dp, false, Stroke::new(line_w * 2.0, lighten(st.fill, 0.6)), LinePattern::Solid);
                continue;
            }
            if s.kind == ShapeKind::Monitor && d.len() == 5 {
                fill_polygon(painter, &dp[..4], lighten(st.fill, 0.55).gamma_multiply(alpha));
            }
            stroke_path(painter, &dp, closed, line, LinePattern::Solid);
        }
    }

    if !s.text.is_empty() {
        draw_shape_text(painter, view, s, alpha);
    }
}

/// Swimlane titles read bottom-to-top, centered in the lane's left band.
fn draw_lane_title(painter: &Painter, view: &View, s: &Shape, alpha: f32) {
    let r = s.local_rect();
    let color = s.style.text_color.gamma_multiply(alpha);
    let mut job = text_job(&s.text, &s.style, view.zoom, (r.height() * view.zoom - 8.0).max(4.0), color);
    job.halign = egui::Align::LEFT;
    let galley = painter.layout_job(job);
    let (gw, gh) = (galley.size().x / view.zoom, galley.size().y / view.zoom);
    let c = pos2(r.min.x + SWIMLANE_HEADER / 2.0, r.center().y);
    let local = vec2(c.x - gh / 2.0, c.y + gw / 2.0);
    let a = s.angle.to_radians();
    let (sn, cs) = a.sin_cos();
    let page = s.center + vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    let angle = (s.angle - 90.0).to_radians();
    painter.add(egui::epaint::TextShape::new(view.to_screen(page), galley, color).with_angle(angle));
}

pub fn draw_shape_text(painter: &Painter, view: &View, s: &Shape, alpha: f32) {
    if s.kind == ShapeKind::Swimlane {
        draw_lane_title(painter, view, s, alpha);
        return;
    }
    let framed = text_frame(s);
    let s = &*framed;
    if crate::richtext::advanced(s) {
        draw_advanced_text(painter, view, s, alpha);
        return;
    }
    let tr = crate::richtext::indent_rect(s, text_rect_local(s));
    let wrap = (tr.width() * view.zoom).max(4.0);
    let color = s.style.text_color.gamma_multiply(alpha);
    let rich = crate::richtext::is_rich(s);
    let galley = if rich {
        painter.layout_job(crate::richtext::layout_job(&s.text, &s.rich, &s.style, crate::richtext::spacing(s), crate::richtext::Marks::of(s), view.zoom, wrap, color, crate::richtext::Pass::All))
    } else {
        painter.layout_job(text_job(&s.text, &s.style, view.zoom, wrap, color))
    };
    let h = galley.size().y / view.zoom;
    let ax = match s.style.align {
        HAlign::Left => tr.min.x,
        HAlign::Center => tr.center().x,
        HAlign::Right => tr.max.x,
    };
    let ay = block_top(s, tr, h);
    // Rotate with the shape but ignore flips so text never reads mirrored.
    let a = s.angle.to_radians();
    let (sn, cs) = (a.sin(), a.cos());
    let local = vec2(ax, ay);
    let page = s.center + vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    let pos = view.to_screen(page);
    let thick = bold_thickness(s.style.font_size * view.zoom);
    let passes: &[f32] = if s.style.bold { &[0.0, 0.5, 1.0] } else { &[0.0] };
    for k in passes {
        let ts = egui::epaint::TextShape::new(pos + vec2(thick * k, 0.0), galley.clone(), color).with_angle(a);
        painter.add(ts);
    }
    // Bold on part of a label: those runs are drawn once more a hair to the side.
    if rich && !s.style.bold && s.rich.iter().any(|c| c.bold) {
        let bold = painter.layout_job(crate::richtext::layout_job(&s.text, &s.rich, &s.style, crate::richtext::spacing(s), crate::richtext::Marks::of(s), view.zoom, wrap, color, crate::richtext::Pass::BoldOnly));
        for k in [0.5, 1.0] {
            painter.add(egui::epaint::TextShape::new(pos + vec2(thick * k, 0.0), bold.clone(), color).with_angle(a));
        }
    }
}

/// A label with tab stops, columns, a hanging indent or a text block moved or turned: every run of every line is placed by the layout in `richtext` (the same
/// layout the picture exports and the PDF use) and drawn as a piece of text of its own.
fn draw_advanced_text(painter: &Painter, view: &View, s: &Shape, alpha: f32) {
    use crate::richtext as rt;
    let tr = rt::indent_rect(s, text_rect_local(s));
    let color = s.style.text_color.gamma_multiply(alpha);
    let measure = rt::export_measure(&s.style);
    let adv = rt::layout_advanced(&s.text, &s.rich, &s.style, rt::Marks::of(s), &s.tabs, s.columns, s.hang, rt::spacing(s), (s.space_before, s.space_after), tr.width().max(8.0), &measure);
    let top = block_top(s, tr, adv.height);
    let thick = bold_thickness(s.style.font_size * view.zoom);
    let all_bold = s.style.bold;
    for line in &adv.lines {
        for seg in &line.segs {
            let (mut text, mut rich) = (String::new(), Vec::new());
            for (t, st) in &seg.pieces {
                for ch in t.chars() {
                    text.push(ch);
                    rich.push(*st);
                }
            }
            let job_for = |pass: rt::Pass| {
                let mut job = rt::layout_job(&text, &rich, &s.style, 1.0, rt::Marks::default(), view.zoom, 1.0e6, color, pass);
                job.halign = egui::Align::LEFT;
                job
            };
            let galley = painter.layout_job(job_for(rt::Pass::All));
            let gh = galley.size().y / view.zoom;
            let local = pos2(tr.min.x + seg.x, top + line.y + (line.h - gh) / 2.0);
            let (page, angle) = rt::place(s, s.angle, tr, local);
            let pos = view.to_screen(page);
            let a = angle.to_radians();
            let along = vec2(a.cos(), a.sin());
            let passes: &[f32] = if all_bold { &[0.0, 0.5, 1.0] } else { &[0.0] };
            for k in passes {
                painter.add(egui::epaint::TextShape::new(pos + along * (thick * k), galley.clone(), color).with_angle(a));
            }
            if !all_bold && rich.iter().any(|c| c.bold) {
                let bold = painter.layout_job(job_for(rt::Pass::BoldOnly));
                for k in [0.5, 1.0] {
                    painter.add(egui::epaint::TextShape::new(pos + along * (thick * k), bold.clone(), color).with_angle(a));
                }
            }
        }
    }
}

/// How far (in screen pixels) bold lettering is smeared sideways to fake a heavier weight: about 6% of the letter size, so it
/// is plainly bolder at any zoom (the fonts we ship have no bold weight of their own).
pub(crate) fn bold_thickness(font_px: f32) -> f32 {
    (font_px * 0.06).clamp(0.8, 3.0)
}

fn arrow_head(painter: &Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32, kind: ArrowHead) {
    if kind == ArrowHead::None {
        return;
    }
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    let base = tip - d * size;
    let p1 = base + n * size * 0.45;
    let p2 = base - n * size * 0.45;
    match kind {
        ArrowHead::Filled => {
            painter.add(EShape::convex_polygon(vec![tip, p1, p2], color, Stroke::NONE));
        }
        ArrowHead::Open => {
            painter.add(PathShape::line(vec![p1, tip, p2], Stroke::new(size * 0.15, color)));
        }
        ArrowHead::Diamond => {
            let mid = tip - d * size * 0.5;
            painter.add(EShape::convex_polygon(vec![tip, mid + n * size * 0.4, tip - d * size, mid - n * size * 0.4], color, Stroke::NONE));
        }
        ArrowHead::Dot => {
            painter.circle_filled(tip - d * size * 0.4, size * 0.4, color);
        }
        ArrowHead::Bar => {
            painter.add(PathShape::line(vec![tip + n * size * 0.5, tip - n * size * 0.5], Stroke::new(size * 0.2, color)));
        }
        ArrowHead::Triangle => {
            painter.add(EShape::convex_polygon(vec![tip, p1, p2], Color32::WHITE, Stroke::new((size * 0.14).max(1.0), color)));
        }
        ArrowHead::DiamondOpen => {
            let mid = tip - d * size * 0.5;
            painter.add(EShape::convex_polygon(vec![tip, mid + n * size * 0.4, tip - d * size, mid - n * size * 0.4], Color32::WHITE, Stroke::new((size * 0.14).max(1.0), color)));
        }
        ArrowHead::DoubleArrow => {
            painter.add(EShape::convex_polygon(vec![tip, p1, p2], color, Stroke::NONE));
            let back = tip - d * size * 0.8;
            painter.add(EShape::convex_polygon(vec![back, p1 - d * size * 0.8, p2 - d * size * 0.8], color, Stroke::NONE));
        }
        ArrowHead::HalfArrow => {
            painter.add(EShape::convex_polygon(vec![tip, p1, base], color, Stroke::NONE));
        }
        ArrowHead::Cross => {
            let c = tip - d * size * 0.5;
            let st = Stroke::new((size * 0.16).max(1.2), color);
            painter.add(PathShape::line(vec![c + (n + d) * size * 0.3, c - (n + d) * size * 0.3], st));
            painter.add(PathShape::line(vec![c + (n - d) * size * 0.3, c - (n - d) * size * 0.3], st));
        }
        ArrowHead::CirclePlus => {
            let c = tip - d * size * 0.5;
            let st = Stroke::new((size * 0.14).max(1.0), color);
            painter.circle(c, size * 0.45, Color32::WHITE, st);
            painter.add(PathShape::line(vec![c + d * size * 0.3, c - d * size * 0.3], st));
            painter.add(PathShape::line(vec![c + n * size * 0.3, c - n * size * 0.3], st));
        }
        ArrowHead::HalfCircle => {
            let c = tip - d * size * 0.5;
            let pts: Vec<Pos2> = (0..=10).map(|i| { let a = (i as f32 / 10.0 - 0.5) * std::f32::consts::PI; c + (d * a.cos() + n * a.sin()) * size * 0.45 }).collect();
            painter.add(PathShape::line(pts, Stroke::new((size * 0.16).max(1.2), color)));
        }
        ArrowHead::CrowMany | ArrowHead::CrowZeroMany | ArrowHead::CrowZeroOne | ArrowHead::CrowOne => {
            let st = Stroke::new((size * 0.13).max(1.0), color);
            let foot = matches!(kind, ArrowHead::CrowMany | ArrowHead::CrowZeroMany);
            // The foot: three prongs from a point on the line out to the entity's edge.
            if foot {
                let b = tip - d * size;
                for side in [1.0f32, 0.0, -1.0] {
                    painter.add(PathShape::line(vec![b, tip + n * size * 0.5 * side], st));
                }
            }
            // Bars (exactly one, zero or one): across the line near the entity.
            if matches!(kind, ArrowHead::CrowOne) {
                for k in [0.3f32, 0.6] {
                    painter.add(PathShape::line(vec![tip - d * size * k + n * size * 0.5, tip - d * size * k - n * size * 0.5], st));
                }
            }
            if matches!(kind, ArrowHead::CrowZeroOne) {
                painter.add(PathShape::line(vec![tip - d * size * 0.3 + n * size * 0.5, tip - d * size * 0.3 - n * size * 0.5], st));
            }
            // A ring for "zero".
            if matches!(kind, ArrowHead::CrowZeroMany | ArrowHead::CrowZeroOne) {
                let at = tip - d * size * if foot { 1.4 } else { 0.75 };
                painter.circle(at, size * 0.28, Color32::WHITE, st);
            }
        }
        ArrowHead::None => {}
    }
}

pub fn draw_connector(painter: &Painter, view: &View, page: &Page, c: &Connector, highlight: bool) {
    let path = page.connector_path(c);
    draw_connector_path(painter, view, &path, c, highlight);
}

/// How far the straight stretch a-b is from the nearest other line running along it (page units), or `None` when no line does.
/// Lines that only cross it do not count.
pub(crate) fn clearance_of(a: Pos2, b: Pos2, own: u64, paths: &[(u64, Vec<Pos2>)]) -> Option<f32> {
    let len = a.distance(b);
    if len < 1.0 {
        return None;
    }
    let u = (b - a) / len;
    let near = Rect::from_two_pos(a, b).expand(40.0);
    let mut best: Option<f32> = None;
    for (id, path) in paths {
        if *id == own {
            continue;
        }
        for w in path.windows(2) {
            if !near.intersects(Rect::from_two_pos(w[0], w[1])) {
                continue;
            }
            let v = w[1] - w[0];
            let vl = v.length();
            if vl < 0.5 || (u.x * v.y - u.y * v.x).abs() / vl > 0.2 {
                continue;
            }
            // Side by side: the stretches must overlap along the line, not just be in line with each other.
            let (t0, t1) = ((w[0] - a).dot(u), (w[1] - a).dot(u));
            if t0.max(t1).min(len) - t0.min(t1).max(0.0) < 2.0 {
                continue;
            }
            let gap = ((w[0] - a).x * u.y - (w[0] - a).y * u.x).abs().max(0.5);
            best = Some(best.map_or(gap, |g| g.min(gap)));
        }
    }
    best
}

/// A red glow under a line that ends on the selected shape: wide and faint at the outside, stronger toward the line, so it can be followed across
/// other lines. Where other lines run close beside it the glow is narrower and a little stronger, so it stays on its own line.
/// `others` are the lines on the screen (with their ids), to measure that from.
pub fn draw_link_glow(painter: &Painter, view: &View, path: &[Pos2], c: &Connector, others: &[(u64, Vec<Pos2>)]) {
    if path.len() < 2 {
        return;
    }
    let w = (c.style.line_width * view.zoom).max(0.8);
    const LAYERS: [(f32, u8); 3] = [(13.0, 28), (9.0, 55), (5.0, 95)];
    // How much of the usual width each stretch may use (in steps of a quarter, so stretches next to each other join in one stroke).
    let fraction: Vec<f32> = path
        .windows(2)
        .map(|s| match clearance_of(s[0], s[1], c.id, others) {
            Some(gap) => (((gap * view.zoom - 1.0 - w) / LAYERS[0].0).clamp(0.15, 1.0) * 4.0).round() / 4.0,
            None => 1.0,
        })
        .collect();
    let mut start = 0;
    while start < fraction.len() {
        let mut end = start;
        while end + 1 < fraction.len() && fraction[end + 1] == fraction[start] {
            end += 1;
        }
        let f = fraction[start].max(0.15);
        let boost = 1.0 + (1.0 - f) * 0.7;
        let pts: Vec<Pos2> = path[start..=end + 1].iter().map(|p| view.to_screen(*p)).collect();
        for (extra, alpha) in LAYERS {
            let a = (alpha as f32 * boost).min(255.0) as u8;
            painter.add(PathShape::line(pts.clone(), Stroke::new(w + (extra * f).max(1.5), Color32::from_rgba_unmultiplied(0xE0, 0x30, 0x30, a))));
        }
        start = end + 1;
    }
}

pub fn draw_connector_path(painter: &Painter, view: &View, path: &[Pos2], c: &Connector, highlight: bool) {
    if path.len() < 2 {
        return;
    }
    let rounded_path;
    let path = if c.rounded {
        rounded_path = crate::routing::rounded(path, crate::routing::CORNER_RADIUS);
        &rounded_path[..]
    } else {
        path
    };
    let pts: Vec<Pos2> = path.iter().map(|p| view.to_screen(*p)).collect();
    let w = (c.style.line_width * view.zoom).max(0.8);
    let head = (7.0 + c.style.line_width * 2.0) * view.zoom * c.arrow_scale();
    let color = c.style.line;
    if highlight {
        painter.add(PathShape::line(pts.clone(), Stroke::new(w + 5.0, Color32::from_rgba_unmultiplied(0x2B, 0x7C, 0xE0, 60))));
    }
    // Shorten line ends so arrow heads look crisp.
    let mut line_pts = pts.clone();
    let n = line_pts.len();
    if (matches!(c.end_arrow, ArrowHead::Filled | ArrowHead::Diamond | ArrowHead::Dot | ArrowHead::DoubleArrow | ArrowHead::HalfArrow) || c.end_arrow.is_hollow()) && !c.dot_on_port(false) {
        let d = (pts[n - 1] - pts[n - 2]).normalized();
        line_pts[n - 1] = pts[n - 1] - d * head * 0.8;
    }
    if (matches!(c.start_arrow, ArrowHead::Filled | ArrowHead::Diamond | ArrowHead::Dot | ArrowHead::DoubleArrow | ArrowHead::HalfArrow) || c.start_arrow.is_hollow()) && !c.dot_on_port(true) {
        let d = (pts[0] - pts[1]).normalized();
        line_pts[0] = pts[0] - d * head * 0.8;
    }
    if sketching() {
        line_pts = wobble(&line_pts, false, c.id, (1.3 * view.zoom).clamp(0.7, 3.0));
    }
    stroke_path_styled(painter, &line_pts, false, Stroke::new(w, color), c.style.pattern, c.style.cap, c.style.join);
    // Where this line joins another line, a dot marks the junction.
    for (end, at) in [(c.from, pts[0]), (c.to, pts[n - 1])] {
        if end.glued_line().is_some() {
            painter.circle_filled(at, (w * 0.9 + 1.5).max(2.0), color);
        }
    }
    // A dot on one of the device's own ports is centred on the port (an arrowhead's dot sits just short of its tip).
    let tip_for = |at: Pos2, dir: Vec2, on_port: bool| if on_port { at + dir.normalized() * head * 0.4 } else { at };
    let (end_dir, start_dir) = (pts[n - 1] - pts[n - 2], pts[0] - pts[1]);
    arrow_head(painter, tip_for(pts[n - 1], end_dir, c.dot_on_port(false)), end_dir, head, color, c.end_arrow);
    arrow_head(painter, tip_for(pts[0], start_dir, c.dot_on_port(true)), start_dir, head, color, c.start_arrow);

    if !c.text.is_empty() {
        let mid = view.to_screen(c.label_spot(path));
        let mut job = text_job(&c.text, &c.style, view.zoom, f32::INFINITY, c.style.text_color);
        job.halign = egui::Align::LEFT;
        let galley = painter.layout_job(job);
        let r = Rect::from_center_size(mid, galley.size() + vec2(6.0, 2.0));
        painter.rect_filled(r, 2.0, c.label_box_color());
        painter.galley(r.min + vec2(3.0, 1.0), galley.clone(), c.style.text_color);
        if c.style.bold {
            let thick = bold_thickness(c.style.font_size * view.zoom);
            painter.galley(r.min + vec2(3.0 + thick * 0.5, 1.0), galley.clone(), c.style.text_color);
            painter.galley(r.min + vec2(3.0 + thick, 1.0), galley, c.style.text_color);
        }
    }
}

/// Small icon of a shape kind for the stencil panel.
pub fn draw_stencil_icon(painter: &Painter, rect: Rect, kind: ShapeKind, fill: Color32, line: Color32) {
    let ds = kind.default_size();
    let scale = (rect.width() / ds.x).min(rect.height() / ds.y) * 0.9;
    let center = rect.center();
    let (main, deco) = outline_for(kind, ds);
    let tf = |p: Pos2| center + p.to_vec2() * scale;
    let pts: Vec<Pos2> = main.iter().map(|p| tf(*p)).collect();
    if kind == ShapeKind::Text {
        painter.text(center, Align2::CENTER_CENTER, "A", FontId::proportional(rect.height() * 0.7), Color32::from_gray(60));
        return;
    }
    let (fill, line) = match kind {
        ShapeKind::Container => (Color32::from_rgb(0xF3, 0xF6, 0xFA), Color32::from_rgb(0x8E, 0xA9, 0xC9)),
        ShapeKind::Note => (Color32::from_rgb(0xFF, 0xF2, 0x9E), Color32::from_rgb(0xC9, 0xB0, 0x3A)),
        _ => (fill, line),
    };
    fill_polygon(painter, &pts, fill);
    painter.add(PathShape::closed_line(pts, Stroke::new(1.0, line)));
    for d in deco {
        let dp: Vec<Pos2> = d.iter().map(|p| tf(*p)).collect();
        if kind == ShapeKind::Person {
            fill_polygon(painter, &dp, fill);
            painter.add(PathShape::closed_line(dp, Stroke::new(1.0, line)));
        } else if matches!(kind, ShapeKind::Switch | ShapeKind::Router) {
            painter.add(PathShape::line(dp, Stroke::new(1.4, Color32::WHITE)));
        } else {
            painter.add(PathShape::line(dp, Stroke::new(1.0, line)));
        }
    }
}

#[cfg(test)]
mod text_position_tests {
    use super::*;

    fn boxed() -> Shape {
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 200.0));
        s.size = vec2(200.0, 100.0);
        s.text = "Hello".into();
        s
    }

    /// The y of the first line of text in the picture (SVG) of a page holding the shape.
    fn first_line_y(s: &Shape) -> f32 {
        let mut page = Page::new("p".into());
        page.shapes.push(s.clone());
        let svg = crate::export::page_to_svg(&page, &Default::default());
        let at = svg.find("<tspan").expect("a line of text");
        let y = svg[at..].split("y=\"").nth(1).unwrap().split('"').next().unwrap();
        y.parse().unwrap()
    }

    #[test]
    fn the_label_sits_at_the_top_middle_or_bottom_of_its_shape_and_in_every_export() {
        let mut s = boxed();
        let tr = text_rect_local(&s);
        let h = 15.0;
        s.style.valign = VAlign::Top;
        assert_eq!(block_top(&s, tr, h), tr.min.y);
        s.style.valign = VAlign::Middle;
        assert_eq!(block_top(&s, tr, h), tr.center().y - h / 2.0);
        s.style.valign = VAlign::Bottom;
        assert_eq!(block_top(&s, tr, h), tr.max.y - h);
        // A label under an icon always starts at the top of its box.
        let mut icon = boxed();
        icon.kind = ShapeKind::Server;
        icon.style.valign = VAlign::Bottom;
        let itr = text_rect_local(&icon);
        assert_eq!(block_top(&icon, itr, 10.0), itr.min.y);
        // The picture export puts the text where the screen does: top above middle above bottom.
        let ys: Vec<f32> = [VAlign::Top, VAlign::Middle, VAlign::Bottom].into_iter().map(|v| { let mut t = boxed(); t.style.valign = v; first_line_y(&t) }).collect();
        assert!(ys[0] < ys[1] && ys[1] < ys[2], "{ys:?}");
        assert!(ys[0] > 150.0 && ys[2] < 250.0, "all inside the shape (150 to 250): {ys:?}");
    }

    #[test]
    fn a_margin_keeps_the_text_clear_of_the_edge_but_never_squeezes_it_out() {
        let mut s = boxed();
        let plain = text_rect_local(&s);
        s.style.margin = 10;
        let kept = text_rect_local(&s);
        assert!((kept.width() - (plain.width() - 20.0)).abs() < 0.01 && (kept.height() - (plain.height() - 20.0)).abs() < 0.01);
        s.style.margin = 60;
        assert_eq!(text_rect_local(&s), plain, "a margin that leaves no room is ignored");
        // Top-aligned text starts below the margin.
        s.style.margin = 12;
        s.style.valign = VAlign::Top;
        assert_eq!(block_top(&s, text_rect_local(&s), 15.0), plain.min.y + 12.0);
    }

    #[test]
    fn text_that_runs_down_or_up_sees_the_shape_turned_a_quarter() {
        let s = boxed();
        assert!(matches!(text_frame(&s), std::borrow::Cow::Borrowed(_)));
        let mut d = boxed();
        d.style.text_dir = TextDir::Down;
        let f = text_frame(&d);
        assert_eq!((f.size, f.angle, f.center), (vec2(100.0, 200.0), 90.0, d.center));
        d.style.text_dir = TextDir::Up;
        d.angle = 30.0;
        assert_eq!(text_frame(&d).angle, -60.0);
        // Its text area is tall and narrow in the turned frame, so the wrapping follows the shape's height.
        let tr = text_rect_local(&text_frame(&d));
        assert!(tr.width() < 100.0 && tr.height() > 150.0);
        // Icons and lane titles keep their own way.
        let mut lane = boxed();
        lane.kind = ShapeKind::Swimlane;
        lane.style.text_dir = TextDir::Down;
        assert!(matches!(text_frame(&lane), std::borrow::Cow::Borrowed(_)));
        // The picture export of a vertical label is turned: its first line carries a 90 degree rotation.
        let mut v = boxed();
        v.style.text_dir = TextDir::Down;
        let mut page = Page::new("p".into());
        page.shapes.push(v);
        let svg = crate::export::page_to_svg(&page, &Default::default());
        assert!(svg.contains("rotate(90.00"), "{svg}");
        // Old files with none of these settings read as before, and the settings are saved only when used.
        let plain = serde_json::to_string(&boxed()).unwrap();
        assert!(!plain.contains("valign") && !plain.contains("text_dir") && !plain.contains("\"margin\""));
        let mut t = boxed();
        t.style.valign = VAlign::Bottom;
        t.style.text_dir = TextDir::Up;
        t.style.margin = 7;
        let back: Shape = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!((back.style.valign, back.style.text_dir, back.style.margin), (VAlign::Bottom, TextDir::Up, 7));
    }
}

#[cfg(test)]
mod line_style_tests {
    use super::*;

    fn tri_area(t: &[(Pos2, f32); 3]) -> f32 {
        ((t[1].0 - t[0].0).x * (t[2].0 - t[0].0).y - (t[1].0 - t[0].0).y * (t[2].0 - t[0].0).x).abs() / 2.0
    }

    #[test]
    fn a_triangle_is_split_at_the_middle_stop_without_losing_any_area() {
        let t = [(pos2(0.0, 0.0), 0.0), (pos2(100.0, 0.0), 1.0), (pos2(0.0, 100.0), 0.2)];
        let pieces = split_at_middle(t);
        assert!(pieces.len() >= 2);
        let total: f32 = pieces.iter().map(tri_area).sum();
        assert!((total - tri_area(&t)).abs() < 0.01, "{total} vs {}", tri_area(&t));
        // No piece reaches across the middle: each lies wholly at or below it, or wholly at or above it.
        for p in &pieces {
            assert!(p.iter().all(|v| v.1 <= 0.5 + 1e-4) || p.iter().all(|v| v.1 >= 0.5 - 1e-4), "{p:?}");
        }
        // A triangle wholly on one side is not cut.
        assert_eq!(split_at_middle([(pos2(0.0, 0.0), 0.1), (pos2(1.0, 0.0), 0.2), (pos2(0.0, 1.0), 0.3)]).len(), 1);
    }

    fn shapes_drawn(f: impl Fn(&Painter)) -> usize {
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            f(&ui.ctx().layer_painter(egui::LayerId::background()));
        });
        out.textures_delta.clear();
        out.shapes.len()
    }

    #[test]
    fn round_ends_and_corners_add_to_the_drawing_and_flat_sharp_adds_nothing() {
        let pts = [pos2(10.0, 10.0), pos2(100.0, 10.0), pos2(100.0, 80.0)];
        let stroke = Stroke::new(6.0, Color32::BLACK);
        let plain = shapes_drawn(|p| stroke_path_styled(p, &pts, false, stroke, LinePattern::Solid, LineCap::Flat, LineJoin::Sharp));
        let same = shapes_drawn(|p| stroke_path(p, &pts, false, stroke, LinePattern::Solid));
        assert_eq!(plain, same, "the default style draws exactly what it always did");
        let capped = shapes_drawn(|p| stroke_path_styled(p, &pts, false, stroke, LinePattern::Solid, LineCap::Round, LineJoin::Sharp));
        assert_eq!(capped, plain + 2, "a round end at each end");
        let joined = shapes_drawn(|p| stroke_path_styled(p, &pts, false, stroke, LinePattern::Solid, LineCap::Flat, LineJoin::Round));
        assert_eq!(joined, plain + 1, "a round corner at the one bend");
        let closed = shapes_drawn(|p| stroke_path_styled(p, &pts, true, stroke, LinePattern::Solid, LineCap::Round, LineJoin::Round));
        assert_eq!(closed, 1 + 3, "a closed outline has corners and no ends");
        // A hairline gets no extras (they would only blur it), and odd widths are ignored.
        assert_eq!(shapes_drawn(|p| stroke_path_styled(p, &pts, false, Stroke::new(1.0, Color32::BLACK), LinePattern::Solid, LineCap::Round, LineJoin::Round)), 1);
        assert_eq!(shapes_drawn(|p| stroke_path_styled(p, &pts, false, Stroke::new(f32::NAN, Color32::BLACK), LinePattern::Solid, LineCap::Round, LineJoin::Round)), 0);
    }

    #[test]
    fn exports_carry_the_line_ends_corners_and_middle_color() {
        let mut page = Page::new("p".into());
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
        s.style.join = LineJoin::Bevel;
        s.style.fill2 = Some(Color32::from_rgb(0, 0, 255));
        s.style.fill_mid = Some(Color32::from_rgb(255, 255, 0));
        page.shapes.push(s);
        let mut t = Shape::new(2, ShapeKind::Rectangle, pos2(500.0, 200.0));
        t.style.fill2 = None;
        page.shapes.push(t);
        let mut c = Connector::new(3, End::Shape { shape: 1 }, End::Shape { shape: 2 }, Routing::Straight);
        c.style.cap = LineCap::Square;
        c.style.join = LineJoin::Round;
        page.connectors.push(c);
        let svg = crate::export::page_to_svg(&page, &Default::default());
        assert!(svg.contains("stroke-linejoin=\"bevel\""), "a cut-off corner on the first shape");
        assert!(svg.contains("stroke-linecap=\"square\" stroke-linejoin=\"round\""), "the line's ends and corners");
        assert!(svg.contains("stroke-linejoin=\"miter\""), "a plain shape has sharp corners");
        assert!(svg.contains("<stop offset=\"0.5\" stop-color=\"#ffff00\"/>"), "the middle color");
    }

    #[test]
    fn old_style_settings_read_as_flat_sharp_and_two_colors() {
        let plain = serde_json::to_string(&Style::default()).unwrap();
        assert!(!plain.contains("cap") && !plain.contains("join") && !plain.contains("fill_mid"));
        let st = Style { cap: LineCap::Round, join: LineJoin::Bevel, fill_mid: Some(Color32::from_rgb(1, 2, 3)), ..Style::default() };
        let back: Style = serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
        assert_eq!((back.cap, back.join, back.fill_mid), (LineCap::Round, LineJoin::Bevel, Some(Color32::from_rgb(1, 2, 3))));
        let old: Style = serde_json::from_str(&plain).unwrap();
        assert_eq!((old.cap, old.join, old.fill_mid), (LineCap::Flat, LineJoin::Sharp, None));
    }
}
