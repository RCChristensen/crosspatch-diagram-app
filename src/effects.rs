// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Shape effects: **glow** (a soft halo in the fill color), **soft edges** (the fill fades out at the edge),
//! **bevel** (light on the top-left edges, dark on the bottom-right, like a raised button), **reflection**
//! (a faint upside-down copy under the shape) and **3-D depth** (the shape extruded back and to the right like a
//! block). Each has three sizes. They are drawn on the page and in picture exports (PNG, SVG and the like); PDF
//! and Visio files show the plain shape (Crosspatch restores the effects when it reopens its own files).

use crate::model::*;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Shape as EShape, Stroke, epaint::PathShape, pos2, vec2};
use std::fmt::Write;

/// The size names, for menus.
pub const SIZES: [&str; 4] = ["None", "Small", "Medium", "Large"];

pub fn any(st: &Style) -> bool {
    st.glow > 0 || st.soft_edge > 0 || st.bevel > 0 || st.reflection || st.depth > 0
}

fn level(n: u8) -> usize {
    n.min(3) as usize
}

/// The color an effect is drawn in: the fill, or the line when there is no fill.
fn base(st: &Style) -> Color32 {
    if st.no_fill { st.line } else { Color32::from_rgb(st.fill.r(), st.fill.g(), st.fill.b()) }
}

fn darker(c: Color32, k: f32) -> Color32 {
    Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8)
}

fn centroid(pts: &[Pos2]) -> Pos2 {
    let n = pts.len().max(1) as f32;
    pos2(pts.iter().map(|p| p.x).sum::<f32>() / n, pts.iter().map(|p| p.y).sum::<f32>() / n)
}

fn signed_area(pts: &[Pos2]) -> f32 {
    let n = pts.len();
    (0..n).map(|i| pts[i].x * pts[(i + 1) % n].y - pts[(i + 1) % n].x * pts[i].y).sum::<f32>() / 2.0
}

/// How each edge of a polygon is lit: 1 light, -1 dark, 0 neither (light comes from the top left).
fn lighting(pts: &[Pos2]) -> Vec<f32> {
    let n = pts.len();
    // With y pointing down, a positive area means the points run clockwise on screen, so the outside is on the left of each edge.
    let cw = signed_area(pts) > 0.0;
    (0..n)
        .map(|i| {
            let d = pts[(i + 1) % n] - pts[i];
            let len = d.length();
            if len < 1e-3 {
                return 0.0;
            }
            let out = if cw { vec2(d.y, -d.x) } else { vec2(-d.y, d.x) } / len;
            let facing = out.x * -0.7 + out.y * -0.7;
            if facing > 0.25 {
                1.0
            } else if facing < -0.25 {
                -1.0
            } else {
                0.0
            }
        })
        .collect()
}

// ---------------------------------------------------------------- on screen

/// Glow, 3-D depth and reflection: drawn behind the shape. `pts` is the outline on screen.
pub fn behind(painter: &Painter, pts: &[Pos2], st: &Style, zoom: f32, alpha: f32) {
    if pts.len() < 3 {
        return;
    }
    let c = base(st);
    if st.glow > 0 {
        let r = [6.0, 11.0, 18.0][level(st.glow) - 1] * zoom;
        for (k, a) in [18u8, 26, 36, 50, 66].iter().enumerate() {
            let w = r * 2.0 * (5 - k) as f32 / 5.0;
            painter.add(PathShape::closed_line(pts.to_vec(), Stroke::new(w, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (*a as f32 * alpha) as u8))));
        }
    }
    if st.depth > 0 {
        let layers = level(st.depth) * 5;
        let shade = darker(c, 0.55);
        for i in (1..=layers).rev() {
            let o = vec2(i as f32, i as f32) * zoom * 0.9;
            let moved: Vec<Pos2> = pts.iter().map(|p| *p + o).collect();
            crate::render::fill_polygon(painter, &moved, Color32::from_rgba_unmultiplied(shade.r(), shade.g(), shade.b(), (255.0 * alpha) as u8));
        }
    }
    if st.reflection {
        let bottom = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let top = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let gap = 3.0 * zoom;
        let flipped: Vec<Pos2> = pts.iter().map(|p| pos2(p.x, 2.0 * bottom + gap - p.y)).collect();
        // Fades away downwards: a few bands, each cut off lower down.
        let h = (bottom - top).max(1.0);
        for (k, a) in [60u8, 42, 26, 12].iter().enumerate() {
            let cut = bottom + gap + h * (k + 1) as f32 / 4.0;
            let clipped = clip_above(&flipped, cut);
            if clipped.len() >= 3 {
                crate::render::fill_polygon(painter, &clipped, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (*a as f32 * alpha) as u8));
            }
        }
    }
}

/// The part of a polygon with y above `limit` (Sutherland-Hodgman against one horizontal line).
fn clip_above(pts: &[Pos2], limit: f32) -> Vec<Pos2> {
    let mut out = Vec::new();
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let (ina, inb) = (a.y <= limit, b.y <= limit);
        if ina {
            out.push(a);
        }
        if ina != inb {
            let t = (limit - a.y) / (b.y - a.y);
            out.push(pos2(a.x + (b.x - a.x) * t, limit));
        }
    }
    out
}

/// Soft edges: the fill fades to nothing at the outline. Returns true if it drew the fill (so the plain fill is skipped).
pub fn soft_fill(painter: &Painter, pts: &[Pos2], fill: Color32, st: &Style, zoom: f32) -> bool {
    if st.soft_edge == 0 || st.no_fill || pts.len() < 3 {
        return false;
    }
    let f = [4.0, 8.0, 13.0][level(st.soft_edge) - 1] * zoom;
    let c = centroid(pts);
    let mean_r = pts.iter().map(|p| p.distance(c)).sum::<f32>() / pts.len() as f32;
    let k = (1.0 - f / mean_r.max(1.0)).clamp(0.15, 0.97);
    let inner: Vec<Pos2> = pts.iter().map(|p| c + (*p - c) * k).collect();
    crate::render::fill_polygon(painter, &inner, fill);
    let clear = Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 0);
    let mut mesh = Mesh::default();
    let n = pts.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let base = mesh.vertices.len() as u32;
        for (p, col) in [(pts[i], clear), (pts[j], clear), (inner[j], fill), (inner[i], fill)] {
            mesh.colored_vertex(p, col);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(EShape::mesh(mesh));
    true
}

/// Bevel: bright and dark strips just inside the edges.
pub fn bevel(painter: &Painter, pts: &[Pos2], st: &Style, zoom: f32) {
    if st.bevel == 0 || pts.len() < 3 {
        return;
    }
    let w = [1.6, 3.0, 4.6][level(st.bevel) - 1] * zoom;
    let c = centroid(pts);
    let n = pts.len();
    for (i, lit) in lighting(pts).into_iter().enumerate() {
        if lit == 0.0 {
            continue;
        }
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        // Move the strip a little toward the middle so it sits inside the outline.
        let m = (a + b.to_vec2()) / 2.0;
        let inward = (c - m).normalized() * (w / 2.0);
        let col = if lit > 0.0 { Color32::from_rgba_unmultiplied(255, 255, 255, 150) } else { Color32::from_rgba_unmultiplied(0, 0, 0, 100) };
        painter.line_segment([a + inward, b + inward], Stroke::new(w, col));
    }
}

// ---------------------------------------------------------------- in pictures (SVG)

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn points(pts: &[Pos2]) -> String {
    pts.iter().map(|p| format!("{:.2},{:.2}", p.x, p.y)).collect::<Vec<_>>().join(" ")
}

/// SVG for glow, depth and reflection, to go before the shape. `id` makes the blur's name unique.
pub fn svg_behind(out: &mut String, pts: &[Pos2], st: &Style, id: u64) {
    if pts.len() < 3 {
        return;
    }
    let c = base(st);
    if st.glow > 0 {
        let r = [6.0, 11.0, 18.0][level(st.glow) - 1];
        let _ = writeln!(out, "<defs><filter id=\"glow{id}\" x=\"-60%\" y=\"-60%\" width=\"220%\" height=\"220%\"><feGaussianBlur stdDeviation=\"{:.1}\"/></filter></defs>", r / 2.0);
        let _ = writeln!(out, "<polygon points=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\" opacity=\"0.7\" filter=\"url(#glow{id})\"/>", points(pts), hex(c), hex(c), r * 1.6);
    }
    if st.depth > 0 {
        let shade = hex(darker(c, 0.55));
        for i in (1..=level(st.depth) * 5).rev() {
            let moved: Vec<Pos2> = pts.iter().map(|p| *p + vec2(i as f32 * 0.9, i as f32 * 0.9)).collect();
            let _ = writeln!(out, "<polygon points=\"{}\" fill=\"{shade}\"/>", points(&moved));
        }
    }
    if st.reflection {
        let bottom = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let top = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let h = (bottom - top).max(1.0);
        let _ = writeln!(out, "<defs><linearGradient id=\"refl{id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{c}\" stop-opacity=\"0.3\"/><stop offset=\"1\" stop-color=\"{c}\" stop-opacity=\"0\"/></linearGradient></defs>", c = hex(c));
        let flipped: Vec<Pos2> = pts.iter().map(|p| pos2(p.x, 2.0 * bottom + 3.0 - p.y)).collect();
        let _ = h;
        let _ = writeln!(out, "<polygon points=\"{}\" fill=\"url(#refl{id})\"/>", points(&flipped));
    }
}

/// SVG for the bevel, to go after the shape.
pub fn svg_after(out: &mut String, pts: &[Pos2], st: &Style) {
    if st.bevel == 0 || pts.len() < 3 {
        return;
    }
    let w = [1.6, 3.0, 4.6][level(st.bevel) - 1];
    let c = centroid(pts);
    let n = pts.len();
    for (i, lit) in lighting(pts).into_iter().enumerate() {
        if lit == 0.0 {
            continue;
        }
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let m = (a + b.to_vec2()) / 2.0;
        let inward = (c - m).normalized() * (w / 2.0);
        let (a, b) = (a + inward, b + inward);
        let (col, op) = if lit > 0.0 { ("#ffffff", 0.6) } else { ("#000000", 0.4) };
        let _ = writeln!(out, "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{col}\" stroke-opacity=\"{op}\" stroke-width=\"{w}\"/>", a.x, a.y, b.x, b.y);
    }
}

/// The blur to put on a fill for soft edges, as a filter name (defined here), or None.
pub fn svg_soft_filter(out: &mut String, st: &Style, id: u64) -> Option<String> {
    if st.soft_edge == 0 || st.no_fill {
        return None;
    }
    let f = [4.0, 8.0, 13.0][level(st.soft_edge) - 1];
    let _ = writeln!(out, "<defs><filter id=\"soft{id}\" x=\"-30%\" y=\"-30%\" width=\"160%\" height=\"160%\"><feGaussianBlur stdDeviation=\"{:.1}\"/></filter></defs>", f / 2.5);
    Some(format!("url(#soft{id})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<Pos2> {
        vec![pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 60.0), pos2(0.0, 60.0)]
    }

    #[test]
    fn the_top_left_edges_are_light_and_the_bottom_right_dark_whichever_way_round_the_points_run() {
        let sq = square();
        let l = lighting(&sq);
        // Edges: top, right, bottom, left.
        assert_eq!(l, vec![1.0, -1.0, -1.0, 1.0]);
        let mut rev = sq;
        rev.reverse();
        let lr = lighting(&rev);
        // Reversed order: bottom(0), right(1), top(2), left(3) => dark, dark, light, light.
        assert_eq!(lr, vec![-1.0, -1.0, 1.0, 1.0]);
    }

    #[test]
    fn effects_report_when_a_style_has_any_and_reach_the_svg() {
        let mut st = Style::default();
        assert!(!any(&st));
        st.glow = 2;
        st.bevel = 1;
        st.reflection = true;
        st.depth = 1;
        st.soft_edge = 3;
        assert!(any(&st));
        let mut out = String::new();
        svg_behind(&mut out, &square(), &st, 7);
        assert!(out.contains("feGaussianBlur") && out.contains("glow7") && out.contains("refl7"));
        assert_eq!(out.matches("<polygon").count(), 1 + 5 + 1, "glow, five depth layers, reflection");
        let mut after = String::new();
        svg_after(&mut after, &square(), &st);
        assert_eq!(after.matches("<line").count(), 4);
        assert!(svg_soft_filter(&mut String::new(), &st, 7).is_some());
        st.soft_edge = 0;
        assert!(svg_soft_filter(&mut String::new(), &st, 7).is_none());
    }

    #[test]
    fn clipping_a_polygon_at_a_line_keeps_what_is_above_it() {
        let c = clip_above(&square(), 30.0);
        assert!(c.iter().all(|p| p.y <= 30.0) && c.len() == 4);
        assert!(clip_above(&square(), -5.0).is_empty());
        assert_eq!(clip_above(&square(), 100.0).len(), 4);
    }

    #[test]
    fn effects_draw_export_and_survive_every_save() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let a = h.app.add_shape(ShapeKind::Rectangle, pos2(300.0, 300.0));
        let b = h.app.add_shape(ShapeKind::Ellipse, pos2(600.0, 300.0));
        let c = h.app.add_shape(ShapeKind::Custom, pos2(900.0, 300.0));
        {
            let s = h.app.cur_mut().shape_mut(c).unwrap();
            s.paths = vec![GeomPath { pts: vec![pos2(-0.5, -0.5), pos2(0.5, -0.5), pos2(0.5, 0.5), pos2(-0.5, 0.5)], closed: true, fill: true, line: true, fill_color: None, line_color: None, line_width: None }];
        }
        for (id, fx) in [(a, (2, 0, 2, 0, true)), (b, (0, 3, 0, 2, false)), (c, (3, 0, 1, 1, true))] {
            let st = &mut h.app.cur_mut().shape_mut(id).unwrap().style;
            (st.glow, st.soft_edge, st.bevel, st.depth, st.reflection) = fx;
        }
        // Drawn on the page without trouble.
        h.frame();
        h.frame();
        // In pictures: the rectangle has a blurred halo, a reflection and bevel strokes; the ellipse a blurred fill.
        let svg = crate::export::page_to_svg(h.app.cur(), &Default::default());
        assert!(svg.contains("glow") && svg.contains("refl") && svg.contains("soft") && svg.contains("<line "), "{}", &svg[..svg.len().min(600)]);
        assert!(crate::export::render_page(h.app.cur(), &Default::default(), 1.0).is_ok());
        // A plain shape's picture has none of that.
        let plain = crate::export::page_to_svg(&Document::blank().pages[0], &Default::default());
        assert!(!plain.contains("glow") && !plain.contains("soft"));
        // The .diagram file and the .vsdx file (hidden cell) keep the settings; the Visio file stays valid.
        let json = serde_json::to_string(&h.app.doc).unwrap();
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pages[0].shapes[0].style.glow, 2);
        let path = std::env::temp_dir().join("ds_effects.vsdx");
        crate::vsdx_write::write(&h.app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let again = crate::vsdx_read::read(&path).unwrap().doc;
        let st = |i: usize| again.pages[0].shapes[i].style;
        assert_eq!((st(0).glow, st(0).bevel, st(0).reflection), (2, 2, true));
        assert_eq!((st(1).soft_edge, st(1).depth), (3, 2));
        assert_eq!((st(2).glow, st(2).bevel, st(2).depth, st(2).reflection), (3, 1, 1, true));
        // PDF has no trouble with them either (it draws the plain shape).
        assert!(crate::pdf::write(&h.app.doc, &std::env::temp_dir().join("ds_effects.pdf")).is_ok());
        // An old file without effects opens with none.
        let old: Style = serde_json::from_str(&serde_json::to_string(&Style::default()).unwrap().replace(",\"glow\":0", "")).unwrap();
        assert_eq!(old.glow, 0);
    }
}
