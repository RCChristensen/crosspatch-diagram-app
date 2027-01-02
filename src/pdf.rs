// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Vector PDF export of every page (shapes, connectors, text, pictures).

use crate::model::*;
use base64::Engine;
use eframe::egui::{Color32, Pos2, pos2};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Helvetica widths (1/1000 em) for ASCII 32..=126.
const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015,
    667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556,
    556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

pub(crate) fn char_w(c: char, size: f32, bold: bool) -> f32 {
    let w = match c as u32 {
        32..=126 => HELV[(c as u32 - 32) as usize] as f32,
        _ => 556.0,
    };
    w / 1000.0 * size * if bold { 1.06 } else { 1.0 }
}

pub(crate) fn text_w(s: &str, size: f32, bold: bool) -> f32 {
    s.chars().map(|c| char_w(c, size, bold)).sum()
}

/// Word-wrap into lines no wider than `width`.
pub(crate) fn wrap(text: &str, size: f32, bold: bool, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && text_w(&candidate, size, bold) > width {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        out.push(line);
    }
    out
}

/// PDF string literal in WinAnsi (Latin-1 range kept, others become '?').
fn pdf_str(s: &str) -> String {
    let mut out = String::from("(");
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 32 => {}
            c if (c as u32) < 127 => out.push(c),
            c if (c as u32) < 256 => {
                let _ = write!(out, "\\{:03o}", c as u32);
            }
            '\u{2022}' => out.push_str("\\225"),
            '\u{203A}' => out.push_str("\\233"),
            '\u{2013}' => out.push_str("\\226"),
            '\u{2014}' => out.push_str("\\227"),
            '\u{2018}' => out.push_str("\\221"),
            '\u{2019}' => out.push_str("\\222"),
            '\u{201C}' => out.push_str("\\223"),
            '\u{201D}' => out.push_str("\\224"),
            _ => out.push('?'),
        }
    }
    out.push(')');
    out
}

fn rgb(c: Color32) -> String {
    format!("{:.3} {:.3} {:.3}", c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0)
}

struct Writer {
    objects: Vec<Vec<u8>>,
}

impl Writer {
    fn add(&mut self, body: Vec<u8>) -> usize {
        self.objects.push(body);
        self.objects.len()
    }
    fn reserve(&mut self) -> usize {
        self.add(Vec::new())
    }
    fn set(&mut self, id: usize, body: Vec<u8>) {
        self.objects[id - 1] = body;
    }
    fn stream(&mut self, dict: &str, data: &[u8]) -> usize {
        let z = miniz_oxide::deflate::compress_to_vec_zlib(data, 6);
        let mut b = format!("<< {dict} /Filter /FlateDecode /Length {} >>\nstream\n", z.len()).into_bytes();
        b.extend_from_slice(&z);
        b.extend_from_slice(b"\nendstream");
        self.add(b)
    }
}

/// Page drawing in PDF points (y up). `k` converts our page units (96/in) to points.
struct Canvas {
    out: String,
    k: f32,
    h: f32,
    alphas: BTreeMap<u8, String>,
    /// PDF line end (0 flat, 1 round, 2 square) and corner (0 sharp, 1 round, 2 cut off) codes for what is drawn next.
    cap: u8,
    join: u8,
}

impl Canvas {
    /// What is drawn from now on takes this style's line ends and corners.
    fn set_line_style(&mut self, st: &Style) {
        self.cap = match st.cap {
            LineCap::Flat => 0,
            LineCap::Round => 1,
            LineCap::Square => 2,
        };
        self.join = match st.join {
            LineJoin::Sharp => 0,
            LineJoin::Round => 1,
            LineJoin::Bevel => 2,
        };
    }
    fn p(&self, q: Pos2) -> (f32, f32) {
        (q.x * self.k, self.h - q.y * self.k)
    }
    fn path(&mut self, pts: &[Pos2], close: bool) {
        for (i, q) in pts.iter().enumerate() {
            let (x, y) = self.p(*q);
            let _ = write!(self.out, "{x:.2} {y:.2} {} ", if i == 0 { "m" } else { "l" });
        }
        if close {
            self.out.push_str("h ");
        }
    }
    fn alpha(&mut self, a: u8) {
        let n = self.alphas.len();
        let name = self.alphas.entry(a).or_insert_with(|| format!("GS{n}")).clone();
        let _ = write!(self.out, "/{name} gs ");
    }
    /// A gradient inside a polygon: thin bands of color, clipped to the shape.
    fn gradient(&mut self, pts: &[Pos2], c1: Color32, mid: Option<Color32>, c2: Color32, vertical: bool) {
        if pts.len() < 3 {
            return;
        }
        let (mut lo, mut hi) = (pos2(f32::MAX, f32::MAX), pos2(f32::MIN, f32::MIN));
        for p in pts {
            lo = pos2(lo.x.min(p.x), lo.y.min(p.y));
            hi = pos2(hi.x.max(p.x), hi.y.max(p.y));
        }
        self.out.push_str("q ");
        self.path(pts, true);
        self.out.push_str("W n ");
        const BANDS: usize = 32;
        for i in 0..BANDS {
            let (t0, t1) = (i as f32 / BANDS as f32, (i + 1) as f32 / BANDS as f32);
            let t = (t0 + t1) / 2.0;
            let col = match mid {
                Some(m) if t < 0.5 => crate::render::lerp_color(c1, m, t * 2.0),
                Some(m) => crate::render::lerp_color(m, c2, (t - 0.5) * 2.0),
                None => crate::render::lerp_color(c1, c2, t),
            };
            let (a, b) = if vertical {
                (pos2(lo.x - 1.0, lo.y + (hi.y - lo.y) * t0), pos2(hi.x + 1.0, lo.y + (hi.y - lo.y) * t1 + 0.6))
            } else {
                (pos2(lo.x + (hi.x - lo.x) * t0, lo.y - 1.0), pos2(lo.x + (hi.x - lo.x) * t1 + 0.6, hi.y + 1.0))
            };
            let (pa, pb) = (self.p(a), self.p(b));
            let _ = write!(self.out, "{} rg {:.2} {:.2} {:.2} {:.2} re f ", rgb(col), pa.0.min(pb.0), pa.1.min(pb.1), (pa.0 - pb.0).abs(), (pa.1 - pb.1).abs());
        }
        self.out.push_str("Q\n");
    }

    fn draw(&mut self, pts: &[Pos2], closed: bool, fill: Option<Color32>, line: Option<(Color32, f32, LinePattern)>) {
        if pts.len() < 2 || (fill.is_none() && line.is_none()) {
            return;
        }
        self.out.push_str("q ");
        let fill = fill.filter(|f| f.a() > 0 && closed);
        if let Some(f) = fill {
            let _ = write!(self.out, "{} rg ", rgb(f));
            if f.a() < 255 {
                self.alpha(f.a());
            }
        }
        if let Some((c, w, pat)) = line {
            let w = (w * 0.75).max(0.2);
            let _ = write!(self.out, "{} RG {w:.2} w {} J {} j ", rgb(c), self.cap, self.join);
            if let Some(l) = pat.lengths() {
                let list: Vec<String> = l.iter().map(|x| format!("{:.1}", x * w)).collect();
                let _ = write!(self.out, "[{}] 0 d ", list.join(" "));
            }
        }
        self.path(pts, closed);
        self.out.push_str(match (fill.is_some(), line.is_some()) {
            (true, true) => "B Q\n",
            (true, false) => "f Q\n",
            _ => "S Q\n",
        });
    }
    /// Lines of text: `anchor` is the page point of the block's reference (top line), `angle` in degrees clockwise.
    fn text(&mut self, lines: &[String], st: &Style, anchor: Pos2, width: f32, angle: f32) {
        let size = st.font_size * 0.75 * self.k / 0.75;
        let size = size.max(1.0);
        let font = match (st.bold, st.italic) {
            (false, false) => "F1",
            (true, false) => "F2",
            (false, true) => "F3",
            (true, true) => "F4",
        };
        let lead = size * 1.2;
        let a = -angle.to_radians();
        let (s, c) = a.sin_cos();
        let (ax, ay) = self.p(anchor);
        let _ = write!(self.out, "q BT /{font} {size:.2} Tf {} rg ", rgb(st.text_color));
        for (i, line) in lines.iter().enumerate() {
            let lw = text_w(line, size, st.bold);
            let dx = match st.align {
                HAlign::Left => 0.0,
                HAlign::Center => (width * self.k - lw) / 2.0,
                HAlign::Right => width * self.k - lw,
            };
            let dy = -(i as f32 + 0.8) * lead;
            let (x, y) = (ax + dx * c - dy * s, ay + dx * s + dy * c);
            let _ = write!(self.out, "{c:.4} {s:.4} {:.4} {c:.4} {x:.2} {y:.2} Tm {} Tj ", -s, pdf_str(line));
        }
        self.out.push_str("ET Q\n");
    }
}

/// A label with rich text (bold, italic, underline, strike-through, color, size, super and subscript, typewriter lettering, bullets, numbers, indent and
/// line spacing): laid out the way the picture exports lay it out, each styled piece drawn in its own font, size and color.
fn rich_shape_text(cv: &mut Canvas, s: &Shape) {
    use crate::richtext as rt;
    let framed = crate::render::text_frame(s);
    let s = &*framed;
    let st = &s.style;
    if rt::advanced(s) {
        advanced_shape_text(cv, s);
        return;
    }
    let tr = rt::indent_rect(s, crate::render::text_rect_local(s));
    let lines = rt::wrap_lines(&s.text, &s.rich, st, rt::Marks::of(s), tr.width().max(8.0));
    let spacing = rt::spacing(s);
    let heights: Vec<f32> = lines.iter().map(|l| l.iter().map(|(_, c)| rt::run_size(st, c)).fold(st.font_size, f32::max) * 1.25 * spacing).collect();
    let total: f32 = heights.iter().sum();
    let ax = match st.align {
        HAlign::Left => tr.min.x,
        HAlign::Center => tr.center().x,
        HAlign::Right => tr.max.x,
    };
    let top = crate::render::block_top(s, tr, total);
    // The text turns with the shape but never mirrors; a label under its shape stays upright.
    let angle = if s.label_below() { 0.0 } else { s.angle };
    let (sn, cs) = s.angle.to_radians().sin_cos();
    let (ts, tc) = angle.to_radians().sin_cos();
    let (ps, pc) = (-angle.to_radians()).sin_cos();
    let along = eframe::egui::vec2(tc, ts);
    let up = eframe::egui::vec2(ts, -tc);
    let mut y = top;
    for (line, h) in lines.iter().zip(&heights) {
        // (a tab arrives as wide spaces; the PDF font has no such space, so two ordinary ones stand in)
        let texts: Vec<String> = line.iter().map(|(t, _)| t.replace('\u{2003}', "  ")).collect();
        let widths: Vec<f32> = line.iter().zip(&texts).map(|((_, c), t)| text_w(t, rt::run_size(st, c), rt::run_bold(st, c)) * if c.mono { 1.1 } else { 1.0 }).collect();
        let lw: f32 = widths.iter().sum();
        let x0 = match st.align {
            HAlign::Left => ax,
            HAlign::Center => ax - lw / 2.0,
            HAlign::Right => ax - lw,
        };
        let local = pos2(x0, y + h * 0.8);
        let start = s.center + eframe::egui::vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
        let mut dx = 0.0;
        for (((_, c), t), w) in line.iter().zip(&texts).zip(&widths) {
            let size = rt::run_size(st, c);
            let lift = match c.script.signum() {
                1 => size * 0.6,
                -1 => -size * 0.25,
                _ => 0.0,
            };
            let at = start + along * dx + up * lift;
            let (x, yy) = cv.p(at);
            let bold = rt::run_bold(st, c);
            let italic = st.italic || c.italic;
            let font = if c.mono {
                "F5"
            } else {
                match (bold, italic) {
                    (false, false) => "F1",
                    (true, false) => "F2",
                    (false, true) => "F3",
                    (true, true) => "F4",
                }
            };
            let color = c.color.unwrap_or(st.text_color);
            let _ = write!(cv.out, "q BT /{font} {:.2} Tf {} rg {pc:.4} {ps:.4} {:.4} {pc:.4} {x:.2} {yy:.2} Tm {} Tj ET ", (size * cv.k).max(1.0), rgb(color), -ps, pdf_str(t));
            // Underline and strike-through are lines along the piece.
            let end = at + along * *w;
            for (on, offset) in [(c.underline, -size * 0.12), (c.strike, size * 0.3)] {
                if on {
                    let shift = up * offset;
                    let (x1, y1) = cv.p(at + shift);
                    let (x2, y2) = cv.p(end + shift);
                    let _ = write!(cv.out, "{} RG {:.2} w {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S ", rgb(color), (size * 0.06 * cv.k).max(0.3));
                }
            }
            cv.out.push_str("Q\n");
            dx += *w;
        }
        y += h;
    }
}

/// A label with tab stops, columns, a hanging indent or a moved or turned text block: each run of each line is drawn where the shared layout puts it.
fn advanced_shape_text(cv: &mut Canvas, s: &Shape) {
    use crate::richtext as rt;
    let st = &s.style;
    let tr = rt::indent_rect(s, crate::render::text_rect_local(s));
    let measure = rt::export_measure(st);
    let adv = rt::layout_advanced(&s.text, &s.rich, st, rt::Marks::of(s), &s.tabs, s.columns, s.hang, rt::spacing(s), (s.space_before, s.space_after), tr.width().max(8.0), &measure);
    let top = crate::render::block_top(s, tr, adv.height);
    for line in &adv.lines {
        for seg in &line.segs {
            let local = pos2(tr.min.x + seg.x, top + line.y + line.h * 0.8);
            let (start, total) = rt::place(s, s.angle, tr, local);
            let angle = if s.label_below() { total - s.angle } else { total };
            let (ts, tc) = angle.to_radians().sin_cos();
            let (ps, pc) = (-angle.to_radians()).sin_cos();
            let along = eframe::egui::vec2(tc, ts);
            let up = eframe::egui::vec2(ts, -tc);
            let mut dx = 0.0;
            for (t, c) in &seg.pieces {
                // (the PDF font has no wide space, so two ordinary ones stand in)
                let t = t.replace('\u{2003}', "  ");
                let w = text_w(&t, rt::run_size(st, c), rt::run_bold(st, c)) * if c.mono { 1.1 } else { 1.0 };
                let size = rt::run_size(st, c);
                let lift = match c.script.signum() {
                    1 => size * 0.6,
                    -1 => -size * 0.25,
                    _ => 0.0,
                };
                let at = start + along * dx + up * lift;
                let (x, yy) = cv.p(at);
                let (bold, italic) = (rt::run_bold(st, c), st.italic || c.italic);
                let font = if c.mono {
                    "F5"
                } else {
                    match (bold, italic) {
                        (false, false) => "F1",
                        (true, false) => "F2",
                        (false, true) => "F3",
                        (true, true) => "F4",
                    }
                };
                let color = c.color.unwrap_or(st.text_color);
                let _ = write!(cv.out, "q BT /{font} {:.2} Tf {} rg {pc:.4} {ps:.4} {:.4} {pc:.4} {x:.2} {yy:.2} Tm {} Tj ET ", (size * cv.k).max(1.0), rgb(color), -ps, pdf_str(&t));
                let end = at + along * w;
                for (on, offset) in [(c.underline, -size * 0.12), (c.strike, size * 0.3)] {
                    if on {
                        let shift = up * offset;
                        let (x1, y1) = cv.p(at + shift);
                        let (x2, y2) = cv.p(end + shift);
                        let _ = write!(cv.out, "{} RG {:.2} w {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S ", rgb(color), (size * 0.06 * cv.k).max(0.3));
                    }
                }
                cv.out.push_str("Q\n");
                dx += w;
            }
        }
    }
}

fn shape_text(cv: &mut Canvas, s: &Shape) {
    if s.text.trim().is_empty() {
        return;
    }
    if crate::richtext::is_rich(s) && s.kind != ShapeKind::Swimlane {
        rich_shape_text(cv, s);
        return;
    }
    if s.kind == ShapeKind::Swimlane {
        // Lane title runs bottom-to-top in the left band.
        let r = s.local_rect();
        let lines = wrap(&s.text, s.style.font_size, s.style.bold, r.height() - 8.0);
        let block_h = lines.len() as f32 * s.style.font_size * 1.2;
        let local = pos2(r.min.x + SWIMLANE_HEADER / 2.0 - block_h / 2.0, r.max.y);
        let a = s.angle.to_radians();
        let (sn, cs) = a.sin_cos();
        let anchor = s.center + eframe::egui::vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
        let mut st = s.style;
        st.align = HAlign::Center;
        cv.text(&lines, &st, anchor, r.height(), s.angle - 90.0);
        return;
    }
    let framed = crate::render::text_frame(s);
    let s = &*framed;
    let tr = crate::render::text_rect_local(s);
    let size = s.style.font_size;
    let lines = wrap(&s.text, size, s.style.bold, tr.width().max(8.0));
    let block_h = lines.len() as f32 * size * 1.2;
    let top = crate::render::block_top(s, tr, block_h);
    // Rotate with the shape but never mirror the text.
    let a = s.angle.to_radians();
    let (sn, cs) = a.sin_cos();
    let local = pos2(tr.min.x, top);
    let anchor = s.center + eframe::egui::vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    let angle = if s.label_below() { 0.0 } else { s.angle };
    cv.text(&lines, &s.style, anchor, tr.width(), angle);
}

/// Picture bytes as (width, height, rgb, alpha).
fn picture(images: &BTreeMap<String, String>, key: &str) -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(images.get(key)?).ok()?;
    let img = if crate::emf::is_emf(&bytes) { crate::emf::render(&bytes, 1024)? } else { crate::limits::decode_picture(&bytes)?.to_rgba8() };
    let (w, h) = img.dimensions();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    let mut alpha = Vec::with_capacity((w * h) as usize);
    for p in img.pixels() {
        rgb.extend_from_slice(&p.0[..3]);
        alpha.push(p.0[3]);
    }
    Some((w, h, rgb, alpha))
}

/// The shapes of the page, into the PDF: the ones behind the lines (`over` false) or the ones set to sit in front of them (`over` true).
fn draw_shapes_pdf(cv: &mut Canvas, w: &mut Writer, image_ids: &mut BTreeMap<String, usize>, doc: &Document, page: &Page, used_images: &mut Vec<String>, over: bool) {
    for s0 in page.shapes.iter().filter(|s| s.over_lines == over && !page.layer_hidden(s.layer)) {
        // Color-by-data rules (pictures get a colored outline).
        let ruled = crate::netdocs::styled_for_rules(page, s0);
        if let Some((t, Some(c))) = &ruled {
            let b = t.bounds().expand(4.0);
            cv.draw(&[b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom()], true, Some(c.gamma_multiply(0.18)), Some((*c, 2.5, LinePattern::Solid)));
        }
        let s = ruled.as_ref().map(|r| &r.0).unwrap_or(s0);
        let st = &s.style;
        cv.set_line_style(st);
        let to_page = |q: Pos2| s.to_page(q);
        let line = if st.no_line { None } else { Some((st.line, st.line_width, st.pattern)) };
        let fill = if st.no_fill { None } else { Some(st.fill) };
        if s.kind == ShapeKind::Custom {
            let np = |q: &Pos2| to_page(pos2(q.x * s.size.x, q.y * s.size.y));
            for gp in &s.paths {
                let pts: Vec<Pos2> = gp.pts.iter().map(np).collect();
                let f = (gp.fill && !st.no_fill).then(|| gp.fill_color.unwrap_or(st.fill));
                let l = (gp.line && !st.no_line).then(|| (gp.line_color.unwrap_or(st.line), gp.line_width.unwrap_or(st.line_width), st.pattern));
                cv.draw(&pts, gp.closed, f, l);
            }
            for img in &s.images {
                if !image_ids.contains_key(&img.key)
                    && let Some((iw, ih, rgbd, alpha)) = picture(&doc.images, &img.key) {
                        let smask = w.stream(&format!("/Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceGray /BitsPerComponent 8"), &alpha);
                        let id = w.stream(&format!("/Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8 /SMask {smask} 0 R"), &rgbd);
                        image_ids.insert(img.key.clone(), id);
                    }
                if image_ids.contains_key(&img.key) {
                    let [x0, y0, x1, y1] = img.rect;
                    let (tl, tr, bl) = (cv.p(np(&pos2(x0, y0))), cv.p(np(&pos2(x1, y0))), cv.p(np(&pos2(x0, y1))));
                    let n = used_images.iter().position(|k| k == &img.key).unwrap_or_else(|| {
                        used_images.push(img.key.clone());
                        used_images.len() - 1
                    });
                    let _ = writeln!(cv.out, "q {:.3} {:.3} {:.3} {:.3} {:.2} {:.2} cm /Im{n} Do Q", tr.0 - tl.0, tr.1 - tl.1, tl.0 - bl.0, tl.1 - bl.1, bl.0, bl.1);
                }
            }
        } else {
            let (main, deco) = s.outline();
            if st.shadow {
                let off = st.shadow_offset();
                let sh: Vec<Pos2> = main.iter().map(|q| to_page(*q) + eframe::egui::vec2(off, off)).collect();
                cv.draw(&sh, true, Some(Color32::from_black_alpha(55)), None);
            }
            let pts: Vec<Pos2> = main.iter().map(|q| to_page(*q)).collect();
            match st.fill2 {
                Some(c2) if !st.no_fill => {
                    cv.gradient(&pts, st.fill, st.fill_mid, c2, st.grad_vertical);
                    cv.draw(&pts, true, None, line);
                }
                _ => cv.draw(&pts, true, fill, line),
            }
            if st.fill_pattern > 0 && !st.no_fill {
                let ink = st.fill2.unwrap_or(st.line);
                let width = if st.fill_pattern == 7 { 1.8 } else { 0.8 };
                for seg in crate::render::hatch(&pts, st.fill_pattern, 6.0) {
                    cv.draw(&seg, false, None, Some((ink, width, LinePattern::Solid)));
                }
            }
            for d in &deco {
                let dp: Vec<Pos2> = d.iter().map(|q| to_page(*q)).collect();
                let closed = d.len() > 8 && d[0].distance(*d.last().unwrap()) < 30.0;
                let white = matches!(s.kind, ShapeKind::Switch | ShapeKind::Router);
                let l = if white { Some((Color32::WHITE, st.line_width * 2.0, LinePattern::Solid)) } else { line };
                cv.draw(&dp, closed, if s.kind == ShapeKind::Person && closed { fill } else { None }, l);
            }
        }
        shape_text(cv, s);
    }
}

pub fn write(doc: &Document, path: &std::path::Path) -> Result<(), String> {
    write_inner(doc, path, None)
}

/// A PDF laid out for printing: every page on sheets of the chosen paper, fitted or scaled, and tiled when asked.
pub fn write_print(doc: &Document, path: &std::path::Path, setup: &crate::printing::PrintSetup) -> Result<(), String> {
    write_inner(doc, path, Some(setup))
}

fn write_inner(doc: &Document, path: &std::path::Path, print: Option<&crate::printing::PrintSetup>) -> Result<(), String> {
    let mut w = Writer { objects: Vec::new() };
    let catalog = w.reserve();
    let pages_id = w.reserve();
    let fonts: Vec<usize> = ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique", "Courier"]
        .iter()
        .map(|f| w.add(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>").into_bytes()))
        .collect();
    let mut image_ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut kids = Vec::new();
    // For a booklet: each drawing page as a form (with its own resources) and its size in points, laid two to a sheet once all are drawn.
    let mut forms: Vec<(usize, (f32, f32))> = Vec::new();
    let booklet = print.is_some_and(|s| s.booklet);

    for page in &doc.pages {
        let size = page.size();
        let k = 0.75;
        let mut cv = Canvas { out: String::new(), k, h: size.y * k, alphas: BTreeMap::new(), cap: 0, join: 0 };
        if page.background != Color32::WHITE {
            let _ = writeln!(cv.out, "q {} rg 0 0 {:.2} {:.2} re f Q", rgb(page.background), size.x * k, size.y * k);
        }
        if !page.watermark.is_empty() {
            let (anchor, px, width) = crate::watermark::pdf_anchor(page);
            let st = Style { font_size: px, text_color: Color32::from_gray(205), align: HAlign::Left, bold: true, italic: false, ..Style::default() };
            cv.text(std::slice::from_ref(&page.watermark), &st, anchor, width, crate::watermark::ANGLE);
        }
        let mut used_images: Vec<String> = Vec::new();
        draw_shapes_pdf(&mut cv, &mut w, &mut image_ids, doc, page, &mut used_images, false);
        for rack in page.shapes.iter().filter(|s| crate::rack::rack_units(s).is_some()) {
            let ticks = crate::rack::ticks(rack);
            for t in &ticks {
                cv.draw(&[t.slot.left_top(), t.slot.right_top()], false, None, Some((Color32::from_gray(205), 0.7, LinePattern::Solid)));
                let ls = Style { font_size: 9.0, text_color: Color32::from_gray(80), align: HAlign::Center, bold: false, italic: false, ..Style::default() };
                cv.text(&[t.n.to_string()], &ls, pos2(t.ruler.min.x, t.ruler.center().y - 5.5), t.ruler.width(), 0.0);
            }
            if let Some(first) = ticks.first() {
                cv.draw(&[first.slot.left_bottom(), first.slot.right_bottom()], false, None, Some((Color32::from_gray(205), 0.7, LinePattern::Solid)));
            }
        }
        let port_spots = crate::netdocs::port_label_layout(page);
        // Port names are drawn after every line, as a top layer.
        let pairs = crate::netdocs::pair_ends(page, &port_spots);
        let mut top: Vec<(Pos2, String, Color32, Color32, Option<bool>)> = Vec::new();
        for (id, path) in page.connector_paths() {
            let Some(c) = page.connector(id) else { continue };
            if path.len() < 2 {
                continue;
            }
            let path = if c.rounded { crate::routing::rounded(&path, crate::routing::CORNER_RADIUS) } else { path };
            let st = &c.style;
            cv.set_line_style(st);
            cv.draw(&path, false, None, Some((st.line, st.line_width, st.pattern)));
            // A dot where this line joins another line.
            for (end, at) in [(c.from, path[0]), (c.to, path[path.len() - 1])] {
                if end.glued_line().is_some() {
                    let r = st.line_width * 0.9 + 1.5;
                    let dot: Vec<Pos2> = (0..12).map(|i| { let a = i as f32 / 12.0 * std::f32::consts::TAU; at + eframe::egui::vec2(a.cos(), a.sin()) * r }).collect();
                    cv.draw(&dot, true, Some(st.line), None);
                }
            }
            let head = (7.0 + st.line_width * 2.0) * c.arrow_scale();
            for (tip, prev, kind, on_port) in [(path[path.len() - 1], path[path.len() - 2], c.end_arrow, c.dot_on_port(false)), (path[0], path[1], c.start_arrow, c.dot_on_port(true))] {
                if kind == ArrowHead::None {
                    continue;
                }
                let d = (tip - prev).normalized();
                // A dot on one of the device's own ports is centred on the port.
                let tip = if on_port { tip + d * head * 0.4 } else { tip };
                let n = eframe::egui::vec2(-d.y, d.x);
                let base = tip - d * head;
                let tri = [base + n * head * 0.45, tip, base - n * head * 0.45];
                match kind {
                    ArrowHead::Filled => cv.draw(&tri, true, Some(st.line), None),
                    ArrowHead::Diamond => {
                        let mid = tip - d * head * 0.5;
                        cv.draw(&[tip, mid + n * head * 0.4, tip - d * head, mid - n * head * 0.4], true, Some(st.line), None);
                    }
                    ArrowHead::Dot => {
                        let c = tip - d * head * 0.4;
                        let ring: Vec<Pos2> = (0..16).map(|i| c + eframe::egui::vec2((i as f32 / 16.0 * std::f32::consts::TAU).cos(), (i as f32 / 16.0 * std::f32::consts::TAU).sin()) * head * 0.4).collect();
                        cv.draw(&ring, true, Some(st.line), None);
                    }
                    ArrowHead::Bar => cv.draw(&[tip + n * head * 0.5, tip - n * head * 0.5], false, None, Some((st.line, st.line_width * 1.8, LinePattern::Solid))),
                    ArrowHead::Triangle => cv.draw(&[tip, base + n * head * 0.45, base - n * head * 0.45], true, Some(Color32::WHITE), Some((st.line, st.line_width, LinePattern::Solid))),
                    ArrowHead::DiamondOpen => {
                        let mid = tip - d * head * 0.5;
                        cv.draw(&[tip, mid + n * head * 0.4, tip - d * head, mid - n * head * 0.4], true, Some(Color32::WHITE), Some((st.line, st.line_width, LinePattern::Solid)));
                    }
                    ArrowHead::DoubleArrow => {
                        cv.draw(&tri, true, Some(st.line), None);
                        let back = [base + n * head * 0.45 - d * head * 0.8, base - d * head * 0.2, base - n * head * 0.45 - d * head * 0.8];
                        cv.draw(&back, true, Some(st.line), None);
                    }
                    ArrowHead::HalfArrow => cv.draw(&[tip, base + n * head * 0.45, base], true, Some(st.line), None),
                    ArrowHead::Cross => {
                        let c = tip - d * head * 0.5;
                        let ln = Some((st.line, st.line_width * 1.3, LinePattern::Solid));
                        cv.draw(&[c + (n + d) * head * 0.3, c - (n + d) * head * 0.3], false, None, ln);
                        cv.draw(&[c + (n - d) * head * 0.3, c - (n - d) * head * 0.3], false, None, ln);
                    }
                    ArrowHead::CirclePlus => {
                        let c = tip - d * head * 0.5;
                        let ring: Vec<Pos2> = (0..16).map(|i| c + eframe::egui::vec2((i as f32 / 16.0 * std::f32::consts::TAU).cos(), (i as f32 / 16.0 * std::f32::consts::TAU).sin()) * head * 0.45).collect();
                        let ln = Some((st.line, st.line_width, LinePattern::Solid));
                        cv.draw(&ring, true, Some(Color32::WHITE), ln);
                        cv.draw(&[c + d * head * 0.3, c - d * head * 0.3], false, None, ln);
                        cv.draw(&[c + n * head * 0.3, c - n * head * 0.3], false, None, ln);
                    }
                    ArrowHead::HalfCircle => {
                        let c = tip - d * head * 0.5;
                        let arc: Vec<Pos2> = (0..=10).map(|i| { let a = (i as f32 / 10.0 - 0.5) * std::f32::consts::PI; c + (d * a.cos() + n * a.sin()) * head * 0.45 }).collect();
                        cv.draw(&arc, false, None, Some((st.line, st.line_width * 1.3, LinePattern::Solid)));
                    }
                    ArrowHead::CrowMany | ArrowHead::CrowOne | ArrowHead::CrowZeroMany | ArrowHead::CrowZeroOne => {
                        let ln = Some((st.line, st.line_width, LinePattern::Solid));
                        let foot = matches!(kind, ArrowHead::CrowMany | ArrowHead::CrowZeroMany);
                        if foot {
                            for side in [1.0f32, 0.0, -1.0] {
                                cv.draw(&[base, tip + n * head * 0.5 * side], false, None, ln);
                            }
                        }
                        let bars: &[f32] = match kind {
                            ArrowHead::CrowOne => &[0.3, 0.6],
                            ArrowHead::CrowZeroOne => &[0.3],
                            _ => &[],
                        };
                        for k in bars {
                            cv.draw(&[tip - d * head * *k + n * head * 0.5, tip - d * head * *k - n * head * 0.5], false, None, ln);
                        }
                        if matches!(kind, ArrowHead::CrowZeroMany | ArrowHead::CrowZeroOne) {
                            let c = tip - d * head * if foot { 1.4 } else { 0.75 };
                            let ring: Vec<Pos2> = (0..16).map(|i| c + eframe::egui::vec2((i as f32 / 16.0 * std::f32::consts::TAU).cos(), (i as f32 / 16.0 * std::f32::consts::TAU).sin()) * head * 0.28).collect();
                            cv.draw(&ring, true, Some(Color32::WHITE), ln);
                        }
                    }
                    _ => cv.draw(&tri, false, None, Some((st.line, st.line_width, LinePattern::Solid))),
                }
            }
            if !c.start_label.trim().is_empty() || !c.end_label.trim().is_empty() {
                let (sa, sb) = port_spots.get(&c.id).copied().unwrap_or_else(|| crate::netdocs::port_label_spots(&path));
                for (spot, label, is_start) in [(sa, &c.start_label, true), (sb, &c.end_label, false)] {
                    if label.trim().is_empty() {
                        continue;
                    }
                    top.push((spot, label.clone(), c.style.line, c.label_box_color(), pairs.get(&c.id).map(|start_up| is_start == *start_up)));
                }
            }
            if !c.text.trim().is_empty() {
                let mid = c.label_spot(&path);
                let lines: Vec<String> = c.text.split('\n').map(String::from).collect();
                let tw = lines.iter().map(|l| text_w(l, st.font_size, st.bold)).fold(0.0, f32::max);
                let th = lines.len() as f32 * st.font_size * 1.2;
                let r = eframe::egui::Rect::from_center_size(mid, eframe::egui::vec2(tw + 6.0, th + 2.0));
                cv.draw(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true, Some(c.label_box_color()), None);
                let mut s2 = *st;
                s2.align = HAlign::Center;
                cv.text(&lines, &s2, pos2(r.min.x, r.min.y + 1.0), r.width(), 0.0);
            }
        }

        draw_shapes_pdf(&mut cv, &mut w, &mut image_ids, doc, page, &mut used_images, true);
        for g in crate::netdocs::port_label_groups(page, &port_spots) {
            cv.draw(&[g.rect.left_top(), g.rect.right_top(), g.rect.right_bottom(), g.rect.left_bottom()], true, Some(g.fill), Some((g.border, 0.75, LinePattern::Solid)));
        }
        for (spot, label, line, back, arrow) in &top {
            let ls = Style { font_size: 9.0, text_color: Color32::from_gray(30), align: HAlign::Center, bold: false, italic: false, ..Style::default() };
            let tw = text_w(label, ls.font_size, false);
            let extra = if arrow.is_some() { crate::netdocs::ARROW_W } else { 0.0 };
            let r = eframe::egui::Rect::from_center_size(*spot, eframe::egui::vec2(tw + 6.0 + extra, ls.font_size * 1.3));
            cv.draw(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true, Some(*back), Some((line.gamma_multiply(back.a() as f32 / 255.0), 0.75, LinePattern::Solid)));
            cv.text(std::slice::from_ref(label), &ls, pos2(r.min.x + extra, r.min.y + 0.5), r.width() - extra, 0.0);
            if let Some(up) = arrow {
                cv.draw(&crate::netdocs::arrow_in(r, *up, 1.0), true, Some(Color32::from_gray(70)), None);
            }
        }

        // Legend of link types and color rules.
        if let Some(r) = crate::netdocs::legend_rect(page) {
            cv.draw(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true, Some(Color32::WHITE), Some((Color32::from_gray(150), 0.75, LinePattern::Solid)));
            let head = Style { font_size: 11.0, text_color: Color32::from_gray(25), align: HAlign::Left, bold: true, italic: false, ..Style::default() };
            cv.text(&["Legend".to_string()], &head, pos2(r.min.x + 8.0, r.min.y + 4.0), 100.0, 0.0);
            let body = Style { font_size: 10.0, text_color: Color32::from_gray(35), align: HAlign::Left, bold: false, italic: false, ..Style::default() };
            for (i, item) in crate::netdocs::legend_items(page).iter().enumerate() {
                let y = r.min.y + 24.0 + i as f32 * 18.0 + 9.0;
                let label = match item {
                    crate::netdocs::LegendItem::Link(t) => {
                        let (c, w, pat) = t.look();
                        cv.draw(&[pos2(r.min.x + 10.0, y), pos2(r.min.x + 52.0, y)], false, None, Some((c, w, pat)));
                        t.label().to_string()
                    }
                    crate::netdocs::LegendItem::Rule(rule) => {
                        let sw = eframe::egui::Rect::from_center_size(pos2(r.min.x + 31.0, y), eframe::egui::vec2(20.0, 11.0));
                        cv.draw(&[sw.left_top(), sw.right_top(), sw.right_bottom(), sw.left_bottom()], true, Some(rule.color), Some((Color32::from_gray(90), 0.75, LinePattern::Solid)));
                        format!("{} = {}", rule.field, rule.equals)
                    }
                };
                cv.text(&[label], &body, pos2(r.min.x + 62.0, y - 6.0), 120.0, 0.0);
            }
        }
        // Title block.
        if let (Some(tb), Some(r)) = (page.title_block.as_ref(), crate::netdocs::title_rect(page)) {
            cv.draw(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true, Some(Color32::WHITE), Some((Color32::from_gray(60), 1.0, LinePattern::Solid)));
            cv.draw(&[pos2(r.min.x + 70.0, r.min.y), pos2(r.min.x + 70.0, r.max.y)], false, None, Some((Color32::from_gray(170), 0.75, LinePattern::Solid)));
            for (i, (k, v)) in crate::netdocs::title_rows(tb, page).iter().enumerate() {
                let y0 = r.min.y + i as f32 * 20.0;
                if i > 0 {
                    cv.draw(&[pos2(r.min.x, y0), pos2(r.max.x, y0)], false, None, Some((Color32::from_gray(170), 0.75, LinePattern::Solid)));
                }
                let key = Style { font_size: 9.0, text_color: Color32::from_gray(110), align: HAlign::Left, bold: false, italic: false, ..Style::default() };
                let val = Style { font_size: if i == 0 { 12.0 } else { 10.5 }, text_color: Color32::from_gray(20), align: HAlign::Left, bold: i == 0, italic: false, ..Style::default() };
                cv.text(&[k.to_string()], &key, pos2(r.min.x + 8.0, y0 + 4.0), 60.0, 0.0);
                cv.text(std::slice::from_ref(v), &val, pos2(r.min.x + 78.0, y0 + 3.0), 215.0, 0.0);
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
            let th = lines.len() as f32 * st.font_size * 1.2 + 4.0;
            let r = eframe::egui::Rect::from_min_size(pos2(at.x + (w - tw) / 2.0 - 4.0, at.y), eframe::egui::vec2(tw + 8.0, th));
            cv.draw(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true, Some(Color32::WHITE), Some((Color32::from_rgb(0xC9, 0xD3, 0xE0), 0.75, LinePattern::Solid)));
            cv.text(&lines, &st, pos2(r.min.x, r.min.y + 2.0), r.width(), 0.0);
        }
        // Data visuals: bars, icons and badges drawn from shape data.
        for s in crate::datavisuals::visible_shapes(page) {
            for m in crate::datavisuals::shape_marks(page, s) {
                match m {
                    crate::datavisuals::Mark::Poly { pts, closed, fill, line } => cv.draw(&pts, closed, fill, line.map(|(c, w)| (c, w, LinePattern::Solid))),
                    crate::datavisuals::Mark::Text { at, text, size, color } => {
                        // Bar values, badges and the warning mark are drawn bold in the PDF.
                        let st = Style { font_size: size, text_color: color, align: HAlign::Center, bold: true, italic: false, ..Style::default() };
                        cv.text(&[text], &st, pos2(at.x - 30.0, at.y - size * 0.6), 60.0, 0.0);
                    }
                }
            }
        }
        let content = if booklet { 0 } else { w.stream("", cv.out.as_bytes()) };
        let mut res = format!("<< /Font << /F1 {} 0 R /F2 {} 0 R /F3 {} 0 R /F4 {} 0 R /F5 {} 0 R >>", fonts[0], fonts[1], fonts[2], fonts[3], fonts[4]);
        if !used_images.is_empty() {
            res.push_str(" /XObject <<");
            for (n, key) in used_images.iter().enumerate() {
                let _ = write!(res, " /Im{n} {} 0 R", image_ids[key]);
            }
            res.push_str(" >>");
        }
        if !cv.alphas.is_empty() {
            res.push_str(" /ExtGState <<");
            for (a, name) in &cv.alphas {
                let v = *a as f32 / 255.0;
                let _ = write!(res, " /{name} << /ca {v:.3} /CA {v:.3} >>");
            }
            res.push_str(" >>");
        }
        res.push_str(" >>");
        if booklet {
            let (pw, ph) = (size.x * 0.75, size.y * 0.75);
            let form = w.stream(&format!("/Type /XObject /Subtype /Form /BBox [0 0 {pw:.2} {ph:.2}] /Resources {res}"), cv.out.as_bytes());
            forms.push((form, (pw, ph)));
            continue;
        }
        match print {
            None => {
                let page_id = w.add(format!("<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources {res} /Contents {content} 0 R >>", size.x * 0.75, size.y * 0.75).into_bytes());
                kids.push(page_id);
            }
            Some(setup) => {
                // One sheet per tile: the same drawing, shifted and scaled, clipped to the printable area.
                let lay = crate::printing::layout(size, setup);
                let total = lay.sheets();
                for row in 0..lay.rows {
                    for col in 0..lay.cols {
                        let (s, tx, ty) = lay.transform(row, col);
                        let m = lay.margin;
                        let pre = w.stream("", format!("q {m:.2} {m:.2} {:.2} {:.2} re W n {s:.5} 0 0 {s:.5} {tx:.2} {ty:.2} cm\n", lay.area.0, lay.area.1).as_bytes());
                        let tag = if setup.labels && total > 1 { format!("Q\nBT /F1 8 Tf {m:.2} {:.2} Td (Sheet {}-{} of {total}) Tj ET\n", (m / 2.0 - 3.0).max(4.0), row + 1, col + 1) } else { "Q\n".to_string() };
                        let post = w.stream("", tag.as_bytes());
                        let page_id = w.add(format!("<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources {res} /Contents [{pre} 0 R {content} 0 R {post} 0 R] >>", lay.sheet.0, lay.sheet.1).into_bytes());
                        kids.push(page_id);
                    }
                }
            }
        }
    }

    if let (true, Some(setup)) = (booklet, print) {
        impose_booklet(&mut w, pages_id, &forms, setup, &mut kids);
    }

    let kid_refs: Vec<String> = kids.iter().map(|k| format!("{k} 0 R")).collect();
    w.set(pages_id, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kid_refs.join(" "), kids.len()).into_bytes());
    w.set(catalog, format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").into_bytes());
    let info = w.add(b"<< /Producer (Crosspatch) /Creator (Crosspatch) >>".to_vec());

    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in w.objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f \n", w.objects.len() + 1);
    for o in offsets {
        let _ = writeln!(x, "{o:010} 00000 n ");
    }
    let _ = write!(x, "trailer\n<< /Size {} /Root {catalog} 0 R /Info {info} 0 R >>\nstartxref\n{xref}\n%%EOF\n", w.objects.len() + 1);
    out.extend_from_slice(x.as_bytes());
    std::fs::write(path, out).map_err(|e| e.to_string())
}

/// The order the pages go on the sides of the sheets of a booklet: pairs (left, right) of page numbers counting from 0, `None` for a blank page.
/// The pages are made up to a multiple of four with blanks at the end. Sheet 1's front holds the last page and the first, its back the second and the
/// last but one, and so on in towards the middle; printed on both sides, folded and nested, the pages read in order.
pub fn booklet_order(pages: usize) -> Vec<(Option<usize>, Option<usize>)> {
    let total = pages.div_ceil(4) * 4;
    let page = |i: usize| (i < pages).then_some(i);
    let mut sides = Vec::new();
    for sheet in 0..total / 4 {
        sides.push((page(total - 1 - 2 * sheet), page(2 * sheet)));
        sides.push((page(2 * sheet + 1), page(total - 2 - 2 * sheet)));
    }
    sides
}

/// Lay the drawing pages two to a side on sheets of sideways paper, in booklet order.
fn impose_booklet(w: &mut Writer, pages_id: usize, forms: &[(usize, (f32, f32))], setup: &crate::printing::PrintSetup, kids: &mut Vec<usize>) {
    let inches = setup.paper.inches();
    let (sw, sh) = (inches.x.max(inches.y) * 72.0, inches.x.min(inches.y) * 72.0);
    let m = (setup.margin_in * 72.0).clamp(0.0, sh / 4.0);
    let (aw, ah) = ((sw / 2.0 - 2.0 * m).max(36.0), (sh - 2.0 * m).max(36.0));
    for (left, right) in booklet_order(forms.len()) {
        let mut content = String::new();
        let mut used = String::new();
        for (slot, idx) in [(0usize, left), (1, right)] {
            let Some(i) = idx else { continue };
            let (form, (pw, ph)) = forms[i];
            let s = (aw / pw).min(ah / ph).clamp(0.05, 4.0);
            let (tx, ty) = (slot as f32 * sw / 2.0 + m + (aw - pw * s) / 2.0, m + (ah - ph * s) / 2.0);
            let _ = writeln!(content, "q {s:.5} 0 0 {s:.5} {tx:.2} {ty:.2} cm /Pg{i} Do Q");
            let _ = write!(used, " /Pg{i} {form} 0 R");
        }
        let c = w.stream("", content.as_bytes());
        kids.push(w.add(format!("<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {sw:.2} {sh:.2}] /Resources << /XObject <<{used} >> >> /Contents {c} 0 R >>").into_bytes()));
    }
}

#[cfg(test)]
mod tests {
    /// The page drawing instructions of a PDF made here: every compressed stream, unpacked, as text.
    fn drawing(bytes: &[u8]) -> String {
        let mut out = String::new();
        let mut at = 0;
        while let Some(i) = bytes[at..].windows(7).position(|w| w == b"stream\n") {
            let start = at + i + 7;
            let Some(len) = bytes[start..].windows(10).position(|w| w == b"\nendstream") else { break };
            if let Ok(raw) = miniz_oxide::inflate::decompress_to_vec_zlib(&bytes[start..start + len]) {
                out.push_str(&String::from_utf8_lossy(&raw));
            }
            at = start + len;
        }
        out
    }

    #[test]
    fn sample_makes_a_valid_looking_pdf() {
        let path = std::env::temp_dir().join("ds_test.pdf");
        super::write(&crate::model::Document::sample(), &path).unwrap();
        let b = std::fs::read(&path).unwrap();
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with("%PDF-1.4") && s.trim_end().ends_with("%%EOF"));
        assert!(s.contains("/Type /Page ") && s.contains("/BaseFont /Helvetica"));
        // xref offsets point at the objects.
        let xref = s.rfind("startxref").unwrap();
        let off: usize = s[xref + 10..].lines().next().unwrap().trim().parse().unwrap();
        assert_eq!(&b[off..off + 4], b"xref");
    }

    /// Line ends and corners reach the PDF: a cut-off corner on a shape, round corners and square ends on a line.
    #[test]
    fn line_ends_and_corners_are_written_to_the_pdf() {
        use crate::model::*;
        use eframe::egui::pos2;
        let mut doc = Document::blank();
        let mut a = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
        a.style.join = LineJoin::Bevel;
        let b = Shape::new(2, ShapeKind::Rectangle, pos2(500.0, 200.0));
        doc.pages[0].shapes.push(a);
        doc.pages[0].shapes.push(b);
        let mut c = Connector::new(3, End::Shape { shape: 1 }, End::Shape { shape: 2 }, Routing::Straight);
        c.style.cap = LineCap::Square;
        c.style.join = LineJoin::Round;
        doc.pages[0].connectors.push(c);
        let path = std::env::temp_dir().join("ds_linestyle.pdf");
        super::write(&doc, &path).unwrap();
        let out = drawing(&std::fs::read(&path).unwrap());
        assert!(out.contains(" 0 J 2 j "), "a cut-off corner");
        assert!(out.contains(" 0 J 0 j "), "a plain shape: flat ends, sharp corners");
        assert!(out.contains(" 2 J 1 j "), "square ends and round corners on the line");
    }

    /// A label with rich text is drawn in pieces: bold in the bold font, a colored word in its color, an underline as a line, typewriter lettering in Courier.
    #[test]
    fn rich_text_is_drawn_in_styled_pieces() {
        use crate::model::*;
        use eframe::egui::{Color32, pos2, vec2};
        let mut doc = Document::blank();
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 200.0));
        s.size = vec2(240.0, 80.0);
        s.text = "Hello red code".into();
        let n = s.text.chars().count();
        crate::richtext::apply(&mut s.rich, n, 0, 5, |c| c.bold = true);
        crate::richtext::apply(&mut s.rich, n, 6, 9, |c| {
            c.color = Some(Color32::from_rgb(255, 0, 0));
            c.underline = true;
        });
        crate::richtext::apply(&mut s.rich, n, 10, 14, |c| c.mono = true);
        doc.pages[0].shapes.push(s);
        let path = std::env::temp_dir().join("ds_rich.pdf");
        super::write(&doc, &path).unwrap();
        let out = drawing(&std::fs::read(&path).unwrap());
        assert!(out.contains("/F2 ") && out.contains("(Hello"), "bold piece");
        assert!(out.contains("1.000 0.000 0.000 rg") && out.contains("(red"), "colored piece");
        assert!(out.contains(" l S "), "underline");
        assert!(out.contains("/F5 ") && out.contains("(code"), "typewriter piece");
        assert!(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("/BaseFont /Courier"));
        // A plain label is still drawn the old way: one piece.
        let mut plain = Document::blank();
        let mut p = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 200.0));
        p.text = "Plain".into();
        plain.pages[0].shapes.push(p);
        super::write(&plain, &path).unwrap();
        assert!(drawing(&std::fs::read(&path).unwrap()).contains("(Plain)"));
    }

    /// Bullets, numbers and indent reach the PDF too (a bullet is the WinAnsi bullet character).
    #[test]
    fn bullets_and_numbers_reach_the_pdf() {
        use crate::model::*;
        use eframe::egui::{pos2, vec2};
        let mut doc = Document::blank();
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 200.0));
        s.size = vec2(240.0, 120.0);
        s.text = "one\ntwo".into();
        s.bullets = true;
        doc.pages[0].shapes.push(s);
        let mut t = Shape::new(2, ShapeKind::Rectangle, pos2(300.0, 400.0));
        t.size = vec2(240.0, 120.0);
        t.text = "first\nsecond".into();
        t.numbered = true;
        doc.pages[0].shapes.push(t);
        let path = std::env::temp_dir().join("ds_rich_lists.pdf");
        super::write(&doc, &path).unwrap();
        let out = drawing(&std::fs::read(&path).unwrap());
        assert!(out.contains("\\225"), "a bullet");
        // The chevron look is the WinAnsi chevron.
        doc.pages[0].shapes[0].bullet_style = 2;
        super::write(&doc, &path).unwrap();
        assert!(drawing(&std::fs::read(&path).unwrap()).contains("\\233"), "a chevron bullet");
        assert!(out.contains("(2. "), "a number");
    }

    /// Tab stops put the second run where the stop is, and a turned text block turns the text matrix.
    #[test]
    fn tab_stops_and_a_turned_text_block_reach_the_pdf() {
        use crate::model::*;
        use eframe::egui::{pos2, vec2};
        let mut doc = Document::blank();
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 200.0));
        s.size = vec2(360.0, 100.0);
        s.text = "Alice\tAdmin".into();
        s.tabs = vec![150.0];
        s.style.align = HAlign::Left;
        let mut t = Shape::new(2, ShapeKind::Rectangle, pos2(300.0, 400.0));
        t.size = vec2(160.0, 60.0);
        t.text = "Turned".into();
        t.block = Some(TextBlock { dx: 0.0, dy: 0.0, angle: 90.0 });
        doc.pages[0].shapes.extend([s, t]);
        let path = std::env::temp_dir().join("ds_layout_tabs.pdf");
        super::write(&doc, &path).unwrap();
        let out = drawing(&std::fs::read(&path).unwrap());
        let at = |word: &str| -> (f32, f32) {
            let before = out.split(&format!("Tm ({word}) Tj")).next().unwrap();
            let n: Vec<f32> = before.split_whitespace().rev().take(2).map(|t| t.parse().unwrap()).collect();
            (n[1], n[0])
        };
        let (a, b) = (at("Alice"), at("Admin"));
        assert!(b.0 - a.0 > 100.0 && (b.1 - a.1).abs() < 0.5, "Admin is on the same line, a tab stop to the right: {a:?} {b:?}");
        // The turned text has a rotated text matrix: its first number (cos) is about zero and the second (sin) about one.
        let before = out.split("Tm (Turned) Tj").next().unwrap();
        let m: Vec<f32> = before.split_whitespace().rev().take(6).map(|t| t.parse().unwrap()).collect();
        assert!(m[5].abs() < 0.01 && (m[4].abs() - 1.0).abs() < 0.01, "a quarter turn: {m:?}");
    }
}

#[cfg(test)]
mod lane_demo {
    use crate::model::*;
    use eframe::egui::{pos2, vec2};

    /// Writes a small cross-functional flowchart for visual checks.
    #[test]
    fn swimlane_demo() {
        let mut doc = Document::blank();
        let names = ["Customer", "Sales", "Warehouse"];
        for (i, n) in names.iter().enumerate() {
            let id = doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Swimlane, pos2(528.0, 48.0 + 72.0 + i as f32 * 144.0));
            s.size = vec2(960.0, 144.0);
            s.text = n.to_string();
            doc.pages[0].shapes.push(s);
        }
        let add = |doc: &mut Document, k, x: f32, y: f32, t: &str| {
            let id = doc.alloc_id();
            let mut s = Shape::new(id, k, pos2(x, y));
            s.text = t.into();
            doc.pages[0].shapes.push(s);
            id
        };
        let a = add(&mut doc, ShapeKind::Terminator, 200.0, 120.0, "Place order");
        let b = add(&mut doc, ShapeKind::Process, 420.0, 264.0, "Check stock");
        let c = add(&mut doc, ShapeKind::Process, 640.0, 408.0, "Ship");
        for (f, t) in [(a, b), (b, c)] {
            let id = doc.alloc_id();
            doc.pages[0].connectors.push(Connector::new(id, End::Shape { shape: f }, End::Shape { shape: t }, Routing::RightAngle));
        }
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("ds_lanes.diagram"), serde_json::to_string(&doc).unwrap()).unwrap();
        super::write(&doc, &dir.join("ds_lanes.pdf")).unwrap();
        // Shapes inside a lane stay clickable: the lane is only grabbed by its band/border.
        assert!(!doc.pages[0].shapes[1].contains(pos2(420.0, 264.0)));
        assert!(doc.pages[0].shapes[1].contains(pos2(48.0 + 10.0, 264.0)));
    }
}
