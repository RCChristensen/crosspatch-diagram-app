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

/// A polygon filled with a two-colour gradient (top to bottom, or left to right).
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
        r.shrink2(inset)
    }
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
        Some(c2) if !st.no_fill => fill_gradient(painter, &pts, st.fill.gamma_multiply(alpha), c2.gamma_multiply(alpha), st.grad_vertical),
        _ => fill_polygon(painter, &pts, fill),
    }
    }
    stroke_path(painter, &pts, true, line, st.pattern);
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

/// Swimlane titles read bottom-to-top, centred in the lane's left band.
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
    let ay = if s.label_below() || s.kind.label_top() && h > tr.height() {
        tr.min.y
    } else {
        tr.center().y - h / 2.0
    };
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

/// How far (in screen pixels) bold lettering is smeared sideways to fake a heavier weight: about 6% of the letter size, so it
/// is plainly bolder at any zoom (the fonts we ship have no bold weight of their own).
fn bold_thickness(font_px: f32) -> f32 {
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
    if matches!(c.end_arrow, ArrowHead::Filled | ArrowHead::Diamond | ArrowHead::Dot) || c.end_arrow.is_hollow() {
        let d = (pts[n - 1] - pts[n - 2]).normalized();
        line_pts[n - 1] = pts[n - 1] - d * head * 0.8;
    }
    if matches!(c.start_arrow, ArrowHead::Filled | ArrowHead::Diamond | ArrowHead::Dot) || c.start_arrow.is_hollow() {
        let d = (pts[0] - pts[1]).normalized();
        line_pts[0] = pts[0] - d * head * 0.8;
    }
    stroke_path(painter, &line_pts, false, Stroke::new(w, color), c.style.pattern);
    arrow_head(painter, pts[n - 1], pts[n - 1] - pts[n - 2], head, color, c.end_arrow);
    arrow_head(painter, pts[0], pts[0] - pts[1], head, color, c.start_arrow);

    if !c.text.is_empty() {
        let mid = view.to_screen(polyline_mid(path));
        let mut job = text_job(&c.text, &c.style, view.zoom, f32::INFINITY, c.style.text_color);
        job.halign = egui::Align::LEFT;
        let galley = painter.layout_job(job);
        let r = Rect::from_center_size(mid, galley.size() + vec2(6.0, 2.0));
        painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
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
