// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! SVG export of a page, and PNG pictures rendered from it at any resolution.
//!
//! The SVG shows everything the app shows: color-by-data, hidden layers, line jumps,
//! port labels, legend, title block and data graphics.

use crate::netdocs as net;
use crate::model::*;
use crate::pdf::{text_w, wrap};
use eframe::egui::{Color32, Pos2, Rect, pos2, vec2};
use std::collections::BTreeMap;
use std::fmt::Write;

fn color(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r},{g},{b},{:.3})", a as f32 / 255.0)
    }
}

fn pts(v: &[Pos2]) -> String {
    v.iter().map(|p| format!("{:.2},{:.2}", p.x, p.y)).collect::<Vec<_>>().join(" ")
}

fn esc(s: &str) -> String {
    crate::limits::xml_clean(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn dash(p: LinePattern, w: f32) -> String {
    match p.lengths() {
        None => String::new(),
        Some(l) => format!(" stroke-dasharray=\"{}\"", l.iter().map(|x| (x * w).to_string()).collect::<Vec<_>>().join(" ")),
    }
}

type Line = Option<(Color32, f32, LinePattern)>;

thread_local! {
    /// The line end and corner styles of the shape or line being written (set before each one is drawn).
    static LINE_STYLE: std::cell::Cell<(LineCap, LineJoin)> = const { std::cell::Cell::new((LineCap::Flat, LineJoin::Sharp)) };
}

fn set_line_style(st: &Style) {
    LINE_STYLE.with(|c| c.set((st.cap, st.join)));
}

/// The stroke-linecap and stroke-linejoin attributes for the style set last.
fn line_style_attrs() -> String {
    let (cap, join) = LINE_STYLE.with(|c| c.get());
    format!(
        " stroke-linecap=\"{}\" stroke-linejoin=\"{}\"",
        match cap {
            LineCap::Flat => "butt",
            LineCap::Round => "round",
            LineCap::Square => "square",
        },
        match join {
            LineJoin::Sharp => "miter",
            LineJoin::Round => "round",
            LineJoin::Bevel => "bevel",
        }
    )
}

/// A polygon or polyline with optional fill and line.
fn poly(out: &mut String, points: &[Pos2], closed: bool, fill: Option<Color32>, line: Line) {
    let fill = fill.filter(|f| f.a() > 0 && closed).map(color).unwrap_or_else(|| "none".into());
    poly_s(out, points, closed, fill, line);
}

fn poly_s(out: &mut String, points: &[Pos2], closed: bool, fill: String, line: Line) {
    if points.len() < 2 {
        return;
    }
    let (stroke, w, pat) = match line {
        Some((c, w, p)) => (color(c), w, p),
        None => ("none".into(), 0.0, LinePattern::Solid),
    };
    let tag = if closed { "polygon" } else { "polyline" };
    let _ = writeln!(out, "<{tag} points=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{w}\"{}{}/>", pts(points), line_style_attrs(), dash(pat, w.max(1.0)));
}

/// Lines of text; `x` is the anchor column, `first_y` the middle of the first line.
fn text_lines(out: &mut String, lines: &[String], x: f32, first_y: f32, st: &Style, angle: f32, rot: Pos2) {
    if lines.iter().all(|l| l.trim().is_empty()) {
        return;
    }
    let lh = st.font_size * 1.25;
    let anchor = match st.align {
        HAlign::Left => "start",
        HAlign::Center => "middle",
        HAlign::Right => "end",
    };
    let _ = write!(
        out,
        "<text font-family=\"{}\" font-size=\"{}\" fill=\"{}\" text-anchor=\"{}\" dominant-baseline=\"central\"{}{} transform=\"rotate({:.2} {:.2} {:.2})\">",
        crate::fonts::entry(st.font).css,
        st.font_size,
        color(st.text_color),
        anchor,
        if st.bold { " font-weight=\"bold\"" } else { "" },
        if st.italic { " font-style=\"italic\"" } else { "" },
        angle,
        rot.x,
        rot.y
    );
    for (i, l) in lines.iter().enumerate() {
        let _ = write!(out, "<tspan x=\"{:.2}\" y=\"{:.2}\">{}</tspan>", x, first_y + lh * i as f32, esc(l));
    }
    out.push_str("</text>\n");
}

fn centered_block(out: &mut String, text: &str, c: Pos2, wrap_w: f32, st: &Style) {
    let lines = wrap(text, st.font_size, st.bold, wrap_w.max(8.0));
    let lh = st.font_size * 1.25;
    text_lines(out, &lines, c.x, c.y - lh * (lines.len() as f32 - 1.0) / 2.0, st, 0.0, c);
}

/// A label with rich text: each wrapped line is a row of styled pieces.
fn rich_shape_text(out: &mut String, s: &Shape) {
    let framed = crate::render::text_frame(s);
    let s = &*framed;
    let st = &s.style;
    if crate::richtext::advanced(s) {
        advanced_shape_text(out, s);
        return;
    }
    let tr = crate::richtext::indent_rect(s, crate::render::text_rect_local(s));
    let lines = crate::richtext::wrap_lines(&s.text, &s.rich, st, crate::richtext::Marks::of(s), tr.width().max(8.0));
    let spacing = crate::richtext::spacing(s);
    // Each line is as tall as its biggest piece.
    let heights: Vec<f32> = lines.iter().map(|l| l.iter().map(|(_, c)| crate::richtext::run_size(st, c)).fold(st.font_size, f32::max) * 1.25 * spacing).collect();
    let total: f32 = heights.iter().sum();
    let ax = match st.align {
        HAlign::Left => tr.min.x,
        HAlign::Center => tr.center().x,
        HAlign::Right => tr.max.x,
    };
    let top = crate::render::block_top(s, tr, total);
    let angle = if s.label_below() { 0.0 } else { s.angle };
    let (sn, cs) = s.angle.to_radians().sin_cos();
    let rot_about = if angle == 0.0 && s.angle != 0.0 { None } else { Some(s.center) };
    let anchor = match st.align {
        HAlign::Left => "start",
        HAlign::Center => "middle",
        HAlign::Right => "end",
    };
    let mut y = top;
    for (line, h) in lines.iter().zip(&heights) {
        let local = pos2(ax, y + h / 2.0);
        let p = match rot_about {
            None => s.center + vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs),
            Some(c) => c + vec2(local.x, local.y),
        };
        let (rx, ry) = rot_about.map_or((p.x, p.y), |c| (c.x, c.y));
        let _ = write!(
            out,
            "<text font-family=\"{}\" font-size=\"{}\" fill=\"{}\" text-anchor=\"{}\" dominant-baseline=\"central\" xml:space=\"preserve\" transform=\"rotate({:.2} {:.2} {:.2})\">",
            crate::fonts::entry(st.font).css,
            st.font_size,
            color(st.text_color),
            anchor,
            if rot_about.is_none() { 0.0 } else { angle },
            rx,
            ry
        );
        let mut first = true;
        for (t, c) in line {
            let mut attrs = String::new();
            if first {
                let _ = write!(attrs, " x=\"{:.2}\" y=\"{:.2}\"", p.x, p.y);
                first = false;
            }
            if crate::richtext::run_bold(st, c) {
                attrs += " font-weight=\"bold\"";
            }
            if st.italic || c.italic {
                attrs += " font-style=\"italic\"";
            }
            let deco = match (c.underline, c.strike) {
                (true, true) => " text-decoration=\"underline line-through\"",
                (true, false) => " text-decoration=\"underline\"",
                (false, true) => " text-decoration=\"line-through\"",
                _ => "",
            };
            attrs += deco;
            if let Some(col) = c.color {
                let _ = write!(attrs, " fill=\"{}\"", color(col));
            }
            if c.size.is_some() || c.script != 0 {
                let _ = write!(attrs, " font-size=\"{}\"", crate::richtext::run_size(st, c));
            }
            if c.script != 0 {
                attrs += if c.script > 0 { " baseline-shift=\"super\"" } else { " baseline-shift=\"sub\"" };
            }
            if c.mono {
                attrs += " font-family=\"Menlo, Courier New, monospace\"";
            }
            let _ = write!(out, "<tspan{attrs}>{}</tspan>", esc(t));
        }
        out.push_str("</text>\n");
        y += h;
    }
}

/// A label with tab stops, columns, a hanging indent or a moved or turned text block: each run of each line is its own `<text>`, placed by the shared layout.
fn advanced_shape_text(out: &mut String, s: &Shape) {
    use crate::richtext as rt;
    let st = &s.style;
    let tr = rt::indent_rect(s, crate::render::text_rect_local(s));
    let measure = rt::export_measure(st);
    let adv = rt::layout_advanced(&s.text, &s.rich, st, rt::Marks::of(s), &s.tabs, s.columns, s.hang, rt::spacing(s), (s.space_before, s.space_after), tr.width().max(8.0), &measure);
    let top = crate::render::block_top(s, tr, adv.height);
    for line in &adv.lines {
        for seg in &line.segs {
            let local = pos2(tr.min.x + seg.x, top + line.y + line.h / 2.0);
            let (p, total) = rt::place(s, s.angle, tr, local);
            // A label under its shape stays upright, whatever the shape does.
            let angle = if s.label_below() { total - s.angle } else { total };
            let _ = write!(
                out,
                "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{}\" fill=\"{}\" text-anchor=\"start\" dominant-baseline=\"central\" xml:space=\"preserve\" transform=\"rotate({:.2} {:.2} {:.2})\">",
                p.x,
                p.y,
                crate::fonts::entry(st.font).css,
                st.font_size,
                color(st.text_color),
                angle,
                p.x,
                p.y
            );
            for (t, c) in &seg.pieces {
                let mut attrs = String::new();
                if rt::run_bold(st, c) {
                    attrs += " font-weight=\"bold\"";
                }
                if st.italic || c.italic {
                    attrs += " font-style=\"italic\"";
                }
                attrs += match (c.underline, c.strike) {
                    (true, true) => " text-decoration=\"underline line-through\"",
                    (true, false) => " text-decoration=\"underline\"",
                    (false, true) => " text-decoration=\"line-through\"",
                    _ => "",
                };
                if let Some(col) = c.color {
                    let _ = write!(attrs, " fill=\"{}\"", color(col));
                }
                if c.size.is_some() || c.script != 0 {
                    let _ = write!(attrs, " font-size=\"{}\"", rt::run_size(st, c));
                }
                if c.script != 0 {
                    attrs += if c.script > 0 { " baseline-shift=\"super\"" } else { " baseline-shift=\"sub\"" };
                }
                if c.mono {
                    attrs += " font-family=\"Menlo, Courier New, monospace\"";
                }
                let _ = write!(out, "<tspan{attrs}>{}</tspan>", esc(t));
            }
            out.push_str("</text>\n");
        }
    }
}

fn shape_text(out: &mut String, s: &Shape) {
    if s.text.trim().is_empty() {
        return;
    }
    if crate::richtext::is_rich(s) && s.kind != ShapeKind::Swimlane {
        rich_shape_text(out, s);
        return;
    }
    let st = &s.style;
    if s.kind == ShapeKind::Swimlane {
        // Lane title runs bottom-to-top in the left band.
        let r = s.local_rect();
        let c = s.to_page(pos2(r.min.x + SWIMLANE_HEADER / 2.0, r.center().y));
        let mut st2 = *st;
        st2.align = HAlign::Center;
        let lines = wrap(&s.text, st.font_size, st.bold, r.height() - 8.0);
        let lh = st.font_size * 1.25;
        text_lines(out, &lines, c.x, c.y - lh * (lines.len() as f32 - 1.0) / 2.0, &st2, s.angle - 90.0, c);
        return;
    }
    let framed = crate::render::text_frame(s);
    let s = &*framed;
    let st = &s.style;
    let tr = crate::render::text_rect_local(s);
    let lines = wrap(&s.text, st.font_size, st.bold, tr.width().max(8.0));
    let lh = st.font_size * 1.25;
    let (ax, first_local_y) = {
        let x = match st.align {
            HAlign::Left => tr.min.x,
            HAlign::Center => tr.center().x,
            HAlign::Right => tr.max.x,
        };
        let y = crate::render::block_top(s, tr, lines.len() as f32 * lh) + lh / 2.0;
        (x, y)
    };
    let angle = if s.label_below() { 0.0 } else { s.angle };
    // Position in the shape's rotated frame (text isn't mirrored by flips).
    let a = s.angle.to_radians();
    let (sn, cs) = a.sin_cos();
    let rotate = |p: Pos2| s.center + vec2(p.x * cs - p.y * sn, p.x * sn + p.y * cs);
    if angle == 0.0 && s.angle != 0.0 {
        let p = rotate(pos2(ax, first_local_y));
        text_lines(out, &lines, p.x, p.y, st, 0.0, p);
    } else {
        text_lines(out, &lines, s.center.x + ax, s.center.y + first_local_y, st, angle, s.center);
    }
}

fn custom_shape(out: &mut String, s: &Shape, images: &BTreeMap<String, String>) {
    let st = &s.style;
    let to_page = |q: &Pos2| s.to_page(pos2(q.x * s.size.x, q.y * s.size.y));
    for gp in &s.paths {
        let dp: Vec<Pos2> = gp.pts.iter().map(to_page).collect();
        let f = (gp.closed && gp.fill && !st.no_fill).then(|| gp.fill_color.unwrap_or(st.fill));
        let l = (gp.line && !st.no_line).then(|| (gp.line_color.unwrap_or(st.line), gp.line_width.unwrap_or(st.line_width), LinePattern::Solid));
        poly(out, &dp, gp.closed, f, l);
    }
    for img in &s.images {
        let Some(png) = picture_png(images, &img.key) else { continue };
        let [x0, y0, x1, y1] = img.rect;
        let (tl, tr, bl) = (to_page(&pos2(x0, y0)), to_page(&pos2(x1, y0)), to_page(&pos2(x0, y1)));
        let _ = writeln!(
            out,
            "<image x=\"0\" y=\"0\" width=\"1\" height=\"1\" preserveAspectRatio=\"none\" transform=\"matrix({:.4} {:.4} {:.4} {:.4} {:.2} {:.2})\" href=\"data:image/png;base64,{png}\"/>",
            tr.x - tl.x,
            tr.y - tl.y,
            bl.x - tl.x,
            bl.y - tl.y,
            tl.x,
            tl.y
        );
    }
}

fn draw_rect(out: &mut String, r: Rect, fill: Color32, line: Line) {
    poly(out, &[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true, Some(fill), line);
}

/// The picture inside a line-end marker (drawn for the end of a line; `start` mirrors it).
fn marker_shape(kind: ArrowHead, start: bool, c: &str) -> String {
    match (kind, start) {
        (ArrowHead::Diamond, _) => format!("<path d=\"M0,4 L5,0.5 L10,4 L5,7.5 z\" fill=\"{c}\"/>"),
        (ArrowHead::Dot, _) => format!("<circle cx=\"5\" cy=\"4\" r=\"3.6\" fill=\"{c}\"/>"),
        (ArrowHead::Bar, false) => format!("<path d=\"M9,0 L9,8\" stroke=\"{c}\" stroke-width=\"1.8\" fill=\"none\"/>"),
        (ArrowHead::Bar, true) => format!("<path d=\"M1,0 L1,8\" stroke=\"{c}\" stroke-width=\"1.8\" fill=\"none\"/>"),
        (ArrowHead::Triangle, false) => format!("<path d=\"M0.5,0.5 L9.5,4 L0.5,7.5 z\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/>"),
        (ArrowHead::Triangle, true) => format!("<path d=\"M9.5,0.5 L0.5,4 L9.5,7.5 z\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/>"),
        (ArrowHead::DiamondOpen, _) => format!("<path d=\"M0.5,4 L5,0.5 L9.5,4 L5,7.5 z\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/>"),
        (ArrowHead::CrowMany, false) => format!("<path d=\"M0,4 L10,0.5 M0,4 L10,4 M0,4 L10,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowMany, true) => format!("<path d=\"M10,4 L0,0.5 M10,4 L0,4 M10,4 L0,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowOne, false) => format!("<path d=\"M6,0.5 L6,7.5 M9,0.5 L9,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowOne, true) => format!("<path d=\"M4,0.5 L4,7.5 M1,0.5 L1,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowZeroMany, false) => format!("<circle cx=\"2\" cy=\"4\" r=\"1.8\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/><path d=\"M4,4 L10,0.5 M4,4 L10,4 M4,4 L10,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowZeroMany, true) => format!("<circle cx=\"8\" cy=\"4\" r=\"1.8\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/><path d=\"M6,4 L0,0.5 M6,4 L0,4 M6,4 L0,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowZeroOne, false) => format!("<circle cx=\"3\" cy=\"4\" r=\"1.8\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/><path d=\"M7,0.5 L7,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CrowZeroOne, true) => format!("<circle cx=\"7\" cy=\"4\" r=\"1.8\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/><path d=\"M3,0.5 L3,7.5\" stroke=\"{c}\" stroke-width=\"1.2\" fill=\"none\"/>"),
        (ArrowHead::CirclePlus, _) => format!("<circle cx=\"5\" cy=\"4\" r=\"3.6\" fill=\"#ffffff\" stroke=\"{c}\" stroke-width=\"1\"/><path d=\"M2.8,4 L7.2,4 M5,1.8 L5,6.2\" stroke=\"{c}\" stroke-width=\"1\" fill=\"none\"/>"),
        (ArrowHead::HalfCircle, false) => format!("<path d=\"M2,0.4 A3.6,3.6 0 0 1 2,7.6\" stroke=\"{c}\" stroke-width=\"1.4\" fill=\"none\"/>"),
        (ArrowHead::HalfCircle, true) => format!("<path d=\"M8,0.4 A3.6,3.6 0 0 0 8,7.6\" stroke=\"{c}\" stroke-width=\"1.4\" fill=\"none\"/>"),
        (ArrowHead::DoubleArrow, false) => format!("<path d=\"M0,0.5 L5,4 L0,7.5 z M5,0.5 L10,4 L5,7.5 z\" fill=\"{c}\"/>"),
        (ArrowHead::DoubleArrow, true) => format!("<path d=\"M10,0.5 L5,4 L10,7.5 z M5,0.5 L0,4 L5,7.5 z\" fill=\"{c}\"/>"),
        (ArrowHead::Cross, _) => format!("<path d=\"M2.5,0.8 L7.5,7.2 M2.5,7.2 L7.5,0.8\" stroke=\"{c}\" stroke-width=\"1.4\" fill=\"none\"/>"),
        (ArrowHead::HalfArrow, false) => format!("<path d=\"M0,0 L10,4 L0,4 z\" fill=\"{c}\"/>"),
        (ArrowHead::HalfArrow, true) => format!("<path d=\"M10,0 L0,4 L10,4 z\" fill=\"{c}\"/>"),
        (_, false) => format!("<path d=\"M0,0 L10,4 L0,8 z\" fill=\"{c}\"/>"),
        (_, true) => format!("<path d=\"M10,0 L0,4 L10,8 z\" fill=\"{c}\"/>"),
    }
}

/// The shapes of the page, as SVG: the ones behind the lines (`over` false) or the ones set to sit in front of them (`over` true).
fn draw_shapes_svg(out: &mut String, page: &Page, images: &BTreeMap<String, String>, over: bool) {
    for s0 in page.shapes.iter().filter(|s| s.over_lines == over && !page.layer_hidden(s.layer)) {
        // Color-by-data rules (pictures get a colored outline instead).
        let ruled = net::styled_for_rules(page, s0);
        if let Some((t, Some(c))) = &ruled {
            draw_rect(out, t.bounds().expand(4.0), c.gamma_multiply(0.18), Some((*c, 2.5, LinePattern::Solid)));
        }
        let s = ruled.as_ref().map(|r| &r.0).unwrap_or(s0);
        let st = &s.style;
        set_line_style(st);
        if s.kind == ShapeKind::Custom {
            let polys: Vec<Vec<Pos2>> = if crate::effects::any(st) { s.paths.iter().filter(|p| p.closed && p.fill && p.pts.len() >= 3).map(|p| p.pts.iter().map(|q| s.to_page(Pos2::new(q.x * s.size.x, q.y * s.size.y))).collect()).collect() } else { Vec::new() };
            for poly_pts in &polys {
                crate::effects::svg_behind(out, poly_pts, st, s.id);
            }
            custom_shape(out, s, images);
            for poly_pts in &polys {
                crate::effects::svg_after(out, poly_pts, st);
            }
            shape_text(out, s);
            continue;
        }
        let (main, deco) = s.outline();
        let p: Vec<Pos2> = main.iter().map(|q| s.to_page(*q)).collect();
        let fill = (!st.no_fill).then_some(st.fill);
        let line: Line = (!st.no_line).then_some((st.line, st.line_width, st.pattern));
        if st.shadow {
            let off = st.shadow_offset();
            let sp: Vec<Pos2> = p.iter().map(|q| *q + vec2(off, off)).collect();
            poly(out, &sp, true, Some(Color32::from_black_alpha(55)), None);
        }
        if crate::effects::any(st) {
            crate::effects::svg_behind(out, &p, st, s.id);
        }
        let soft = crate::effects::svg_soft_filter(out, st, s.id);
        match st.fill2 {
            _ if soft.is_some() => {
                let _ = writeln!(out, "<polygon points=\"{}\" fill=\"{}\" filter=\"{}\"/>", pts(&p), color(st.fill), soft.unwrap_or_default());
                poly(out, &p, true, None, line);
            }
            Some(c2) if !st.no_fill => {
                let (x2, y2) = if st.grad_vertical { (0, 1) } else { (1, 0) };
                let middle = st.fill_mid.map(|m| format!("<stop offset=\"0.5\" stop-color=\"{}\"/>", color(m))).unwrap_or_default();
                let _ = writeln!(out, "<defs><linearGradient id=\"g{id}\" x1=\"0\" y1=\"0\" x2=\"{x2}\" y2=\"{y2}\"><stop offset=\"0\" stop-color=\"{}\"/>{middle}<stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs>", color(st.fill), color(c2), id = s.id);
                poly_s(out, &p, true, format!("url(#g{})", s.id), line);
            }
            _ => poly(out, &p, true, fill, line),
        }
        if st.fill_pattern > 0 && !st.no_fill {
            let ink = color(st.fill2.unwrap_or(st.line));
            let d: String = crate::render::hatch(&p, st.fill_pattern, 6.0).iter().map(|[a, b]| format!("M{:.2},{:.2} L{:.2},{:.2} ", a.x, a.y, b.x, b.y)).collect();
            let _ = writeln!(out, "<path d=\"{d}\" stroke=\"{ink}\" stroke-width=\"{}\" fill=\"none\"/>", if st.fill_pattern == 7 { 1.8 } else { 0.8 });
        }
        for d in deco {
            let dp: Vec<Pos2> = d.iter().map(|q| s.to_page(*q)).collect();
            let closed = d.len() > 8 && d[0].distance(*d.last().unwrap()) < 30.0;
            let white = matches!(s.kind, ShapeKind::Switch | ShapeKind::Router);
            let l: Line = if white { Some((Color32::WHITE, st.line_width * 2.0, LinePattern::Solid)) } else { line.map(|(c, w, _)| (c, w, LinePattern::Solid)) };
            poly(out, &dp, closed, if s.kind == ShapeKind::Person && closed { fill } else { None }, l);
        }
        if crate::effects::any(st) {
            crate::effects::svg_after(out, &p, st);
        }
        shape_text(out, s);
    }
}

pub fn page_to_svg(page: &Page, images: &BTreeMap<String, String>) -> String {
    set_line_style(&Style::default());
    let size = page.size();
    let mut out = String::new();
    let _ = writeln!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">", w = size.x, h = size.y);
    let _ = writeln!(out, "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>", color(page.background));
    out.push_str(&crate::watermark::svg(page));

    draw_shapes_svg(&mut out, page, images, false);

    set_line_style(&Style::default());
    out.push_str(&crate::rack::svg(page));
    let port_spots = net::port_label_layout(page);
    // Port names are drawn after every line, as a top layer.
    let pairs = net::pair_ends(page, &port_spots);
    let mut top: Vec<(Pos2, String, Color32, Color32, Option<bool>)> = Vec::new();
    for (id, path) in page.connector_paths() {
        let Some(c) = page.connector(id) else { continue };
        if path.len() < 2 {
            continue;
        }
        let path = if c.rounded { crate::routing::rounded(&path, crate::routing::CORNER_RADIUS) } else { path };
        let st = &c.style;
        set_line_style(st);
        let marker_end = if c.end_arrow != ArrowHead::None { format!(" marker-end=\"url(#a{})\"", c.id) } else { String::new() };
        let marker_start = if c.start_arrow != ArrowHead::None { format!(" marker-start=\"url(#s{})\"", c.id) } else { String::new() };
        let _ = writeln!(
            out,
            "<defs><marker id=\"a{id}\" viewBox=\"0 0 10 8\" markerWidth=\"{mw}\" markerHeight=\"{mh}\" refX=\"{rend}\" refY=\"4\" orient=\"auto\" markerUnits=\"userSpaceOnUse\">{}</marker><marker id=\"s{id}\" viewBox=\"0 0 10 8\" markerWidth=\"{mw}\" markerHeight=\"{mh}\" refX=\"{rstart}\" refY=\"4\" orient=\"auto\" markerUnits=\"userSpaceOnUse\">{}</marker></defs>",
            marker_shape(c.end_arrow, false, &color(st.line)),
            marker_shape(c.start_arrow, true, &color(st.line)),
            id = c.id,
            // A dot on one of the device's own ports is centred on the port (the dot's middle is at 5 in the marker).
            rend = if c.dot_on_port(false) { 5 } else { 9 },
            rstart = if c.dot_on_port(true) { 5 } else { 1 },
            mw = 10.0 * c.arrow_scale(),
            mh = 8.0 * c.arrow_scale(),
        );
        let _ = writeln!(
            out,
            "<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"{}{}{}{}/>",
            pts(&path),
            color(st.line),
            st.line_width,
            line_style_attrs(),
            dash(st.pattern, st.line_width.max(1.0)),
            marker_end,
            marker_start
        );
        // A dot where this line joins another line.
        for (end, at) in [(c.from, path[0]), (c.to, path[path.len() - 1])] {
            if end.glued_line().is_some() {
                let _ = writeln!(out, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"{}\"/>", at.x, at.y, st.line_width * 0.9 + 1.5, color(st.line));
            }
        }
        let (sa, sb) = port_spots.get(&c.id).copied().unwrap_or_else(|| net::port_label_spots(&path));
        for (spot, label, is_start) in [(sa, &c.start_label, true), (sb, &c.end_label, false)] {
            if label.trim().is_empty() {
                continue;
            }
            top.push((spot, label.clone(), c.style.line, c.label_box_color(), pairs.get(&c.id).map(|start_up| is_start == *start_up)));
        }
        if !c.text.trim().is_empty() {
            let m = c.label_spot(&path);
            let lines: Vec<&str> = c.text.lines().collect();
            let tw = lines.iter().map(|l| text_w(l, st.font_size, st.bold)).fold(0.0, f32::max);
            let r = Rect::from_center_size(m, vec2(tw + 6.0, lines.len() as f32 * st.font_size * 1.25 + 2.0));
            draw_rect(&mut out, r, c.label_box_color(), None);
            let mut st2 = *st;
            st2.align = HAlign::Center;
            centered_block(&mut out, &c.text, m, f32::INFINITY, &st2);
        }
    }

    draw_shapes_svg(&mut out, page, images, true);
    for g in net::port_label_groups(page, &port_spots) {
        draw_rect(&mut out, g.rect, g.fill, Some((g.border, 0.75, LinePattern::Solid)));
    }
    for (spot, label, line, back, arrow) in &top {
        let ls = Style { font_size: 9.0, text_color: Color32::from_gray(30), align: HAlign::Center, bold: false, italic: false, ..Style::default() };
        let extra = if arrow.is_some() { net::ARROW_W } else { 0.0 };
        let r = Rect::from_center_size(*spot, vec2(text_w(label, ls.font_size, false) + 6.0 + extra, ls.font_size * 1.3));
        draw_rect(&mut out, r, *back, Some((line.gamma_multiply(back.a() as f32 / 255.0), 0.75, LinePattern::Solid)));
        centered_block(&mut out, label, *spot + vec2(extra / 2.0, 0.0), r.width() - extra, &ls);
        if let Some(up) = arrow {
            poly(&mut out, &net::arrow_in(r, *up, 1.0), true, Some(Color32::from_gray(70)), None);
        }
    }

    // Legend of link types and color rules.
    if let Some(r) = net::legend_rect(page) {
        draw_rect(&mut out, r, Color32::WHITE, Some((Color32::from_gray(150), 0.75, LinePattern::Solid)));
        let head = Style { font_size: 11.0, text_color: Color32::from_gray(25), align: HAlign::Left, bold: true, italic: false, ..Style::default() };
        text_lines(&mut out, &["Legend".to_string()], r.min.x + 8.0, r.min.y + 12.0, &head, 0.0, r.min);
        let body = Style { font_size: 10.0, text_color: Color32::from_gray(35), align: HAlign::Left, bold: false, italic: false, ..Style::default() };
        for (i, item) in net::legend_items(page).iter().enumerate() {
            let y = r.min.y + 24.0 + i as f32 * 18.0 + 9.0;
            let label = match item {
                net::LegendItem::Link(t) => {
                    let (c, w, pat) = t.look();
                    poly(&mut out, &[pos2(r.min.x + 10.0, y), pos2(r.min.x + 52.0, y)], false, None, Some((c, w, pat)));
                    t.label().to_string()
                }
                net::LegendItem::Rule(rule) => {
                    draw_rect(&mut out, Rect::from_center_size(pos2(r.min.x + 31.0, y), vec2(20.0, 11.0)), rule.color, Some((Color32::from_gray(90), 0.75, LinePattern::Solid)));
                    format!("{} = {}", rule.field, rule.equals)
                }
            };
            text_lines(&mut out, &[label], r.min.x + 62.0, y, &body, 0.0, r.min);
        }
    }
    // Title block.
    if let (Some(tb), Some(r)) = (page.title_block.as_ref(), net::title_rect(page)) {
        draw_rect(&mut out, r, Color32::WHITE, Some((Color32::from_gray(60), 1.0, LinePattern::Solid)));
        poly(&mut out, &[pos2(r.min.x + 70.0, r.min.y), pos2(r.min.x + 70.0, r.max.y)], false, None, Some((Color32::from_gray(170), 0.75, LinePattern::Solid)));
        for (i, (k, v)) in net::title_rows(tb, page).iter().enumerate() {
            let y0 = r.min.y + i as f32 * 20.0;
            if i > 0 {
                poly(&mut out, &[pos2(r.min.x, y0), pos2(r.max.x, y0)], false, None, Some((Color32::from_gray(170), 0.75, LinePattern::Solid)));
            }
            let key = Style { font_size: 9.0, text_color: Color32::from_gray(110), align: HAlign::Left, bold: false, italic: false, ..Style::default() };
            let val = Style { font_size: if i == 0 { 12.0 } else { 10.5 }, text_color: Color32::from_gray(20), align: HAlign::Left, bold: i == 0, italic: false, ..Style::default() };
            text_lines(&mut out, &[k.to_string()], r.min.x + 8.0, y0 + 10.0, &key, 0.0, r.min);
            text_lines(&mut out, std::slice::from_ref(v), r.min.x + 78.0, y0 + 10.0, &val, 0.0, r.min);
        }
    }
    // Data graphics: chosen shape data fields under each shape.
    for s in page.shapes.iter().filter(|s| !page.layer_hidden(s.layer)) {
        let lines = crate::datalink::data_lines(page, s);
        if lines.is_empty() {
            continue;
        }
        let (at, w) = crate::datalink::data_anchor_in(page, s);
        let st = Style { font_size: 9.5, text_color: Color32::from_gray(45), align: HAlign::Center, bold: false, italic: false, ..Style::default() };
        let tw = lines.iter().map(|l| text_w(l, st.font_size, false)).fold(0.0, f32::max);
        let th = lines.len() as f32 * st.font_size * 1.25 + 4.0;
        let r = Rect::from_min_size(pos2(at.x + (w - tw) / 2.0 - 4.0, at.y), vec2(tw + 8.0, th));
        draw_rect(&mut out, r, Color32::WHITE, Some((Color32::from_rgb(0xC9, 0xD3, 0xE0), 0.75, LinePattern::Solid)));
        text_lines(&mut out, &lines, r.center().x, r.min.y + 2.0 + st.font_size * 0.625, &st, 0.0, r.center());
    }
    // Data visuals: bars, icons and badges drawn from shape data.
    for s in crate::datavisuals::visible_shapes(page) {
        for m in crate::datavisuals::shape_marks(page, s) {
            match m {
                crate::datavisuals::Mark::Poly { pts, closed, fill, line } => poly(&mut out, &pts, closed, fill, line.map(|(c, w)| (c, w, LinePattern::Solid))),
                crate::datavisuals::Mark::Text { at, text, size, color } => {
                    // Bar values, badges and the warning mark are drawn bold in pictures.
                    let st = Style { font_size: size, text_color: color, align: HAlign::Center, bold: true, italic: false, ..Style::default() };
                    text_lines(&mut out, &[text], at.x, at.y, &st, 0.0, at);
                }
            }
        }
    }
    out.push_str("</svg>\n");
    out
}

/// A picture as base64 PNG (EMF and other formats are converted first).
fn picture_png(images: &BTreeMap<String, String>, key: &str) -> Option<String> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let bytes = b64.decode(images.get(key)?).ok()?;
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some(b64.encode(&bytes));
    }
    let img = if crate::emf::is_emf(&bytes) { crate::emf::render(&bytes, 1024)? } else { crate::limits::decode_picture(&bytes)?.to_rgba8() };
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(b64.encode(out.into_inner()))
}

/// Pixel size of a page picture at `scale` (1 = 96 dpi, 3 = 288 dpi).
pub fn png_size(page: &Page, scale: f32) -> (u32, u32) {
    let s = page.size() * scale;
    ((s.x.round() as u32).clamp(1, 16_000), (s.y.round() as u32).clamp(1, 16_000))
}

/// Draw a page as a picture. `scale` 1 is 96 dpi; the SVG is rendered directly at the
/// requested size, so the result is sharp rather than an enlarged screen grab.
/// How SVG pictures are read here: an image inside an SVG may only be one that is embedded in the SVG itself (a data
/// address). A link to a file on this Mac (`<image href="/Users/...">`) is ignored, so a stencil or drawing from someone
/// else can't pull your files into a picture.
pub fn svg_options() -> resvg::usvg::Options {
    resvg::usvg::Options::default()
}

/// The outside things an SVG may use while it is read (resvg 0.51 keeps them apart from the options): a picture only if it is embedded in the SVG itself
/// (a data address, whose own pictures are held to the same rule); every other address, a file or a web page, is refused. No fonts here (text in a stencil
/// is not drawn): see [`svg_resolvers_with_fonts`].
pub fn svg_resolvers() -> resvg::usvg::Resolvers<'static> {
    use resvg::usvg;
    usvg::Resolvers { image_href: usvg::ImageHrefResolver { resolve_data: usvg::ImageHrefResolver::default_data_resolver(), resolve_string: Box::new(|_, _, _| None) }, ..Default::default() }
}

/// [`svg_resolvers`] plus the fonts installed on this Mac (looked up the first time text is drawn), for drawing a page as a picture.
pub(crate) fn svg_resolvers_with_fonts() -> resvg::usvg::Resolvers<'static> {
    static FONTS: std::sync::OnceLock<resvg::usvg::FontdbResolver> = std::sync::OnceLock::new();
    resvg::usvg::Resolvers { font: FONTS.get_or_init(resvg::usvg::FontdbResolver::system), ..svg_resolvers() }
}

pub fn render_page(page: &Page, images: &BTreeMap<String, String>, scale: f32) -> Result<image::RgbaImage, String> {
    use resvg::{tiny_skia, usvg};
    let svg = page_to_svg(page, images);
    let tree = usvg::Tree::from_str(&svg, &svg_options(), &svg_resolvers_with_fonts()).map_err(|e| format!("couldn't draw the page: {e}"))?;
    let (w, h) = png_size(page, scale);
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("the picture would be too large")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / page.size().x, h as f32 / page.size().y), &mut pix.as_mut());
    let mut img = image::RgbaImage::new(w, h);
    for (p, c) in img.pixels_mut().zip(pix.pixels()) {
        let d = c.demultiply();
        *p = image::Rgba([d.red(), d.green(), d.blue(), d.alpha()]);
    }
    Ok(img)
}

/// Crop a page picture to a page-space rectangle (used for "copy selection as picture").
pub fn crop_to(img: &image::RgbaImage, page_rect: Rect, scale: f32) -> image::RgbaImage {
    let x0 = (page_rect.min.x * scale).floor().max(0.0) as u32;
    let y0 = (page_rect.min.y * scale).floor().max(0.0) as u32;
    let x1 = ((page_rect.max.x * scale).ceil() as u32).min(img.width());
    let y1 = ((page_rect.max.y * scale).ceil() as u32).min(img.height());
    if x1 <= x0 || y1 <= y0 {
        return img.clone();
    }
    image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image()
}

/// Encode a picture as PNG with the right resolution tag (pixels per meter).
/// The drawing's packed text (see `pngdoc`) is stored in a text chunk of the picture when given.
pub fn encode_png_with(img: &image::RgbaImage, dpi: f32, embedded_drawing: Option<&str>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width(), img.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let ppm = (dpi / 0.0254).round() as u32;
        enc.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
        if let Some(text) = embedded_drawing {
            enc.add_text_chunk(crate::pngdoc::KEYWORD.to_string(), text.to_string()).map_err(|e| e.to_string())?;
        }
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(img.as_raw()).map_err(|e| e.to_string())?;
    }
    Ok(out)
}
