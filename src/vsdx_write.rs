// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Writing Visio .vsdx drawings.
//!
//! Every shape is written with its own geometry (formulas relative to Width/Height so it
//! still resizes in Visio), colors, text, four connection points and a note of its
//! original type so files round-trip losslessly through this app.

use crate::model::*;
use base64::Engine;
use eframe::egui::{Color32, Pos2, Rect, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write;

const NS: &str = r#"xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xml:space="preserve""#;
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?>\n";

fn esc(s: &str) -> String {
    // A line break inside an attribute is written as a character reference: left as it is, the reader would turn it into a space and a
    // multi-line value (a routing table kept in shape data) would lose its lines.
    crate::limits::xml_clean(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\n', "&#10;").replace('\r', "&#13;")
}

fn n(v: f32) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.to_string() }
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn cell(out: &mut String, name: &str, v: impl AsRef<str>) {
    let _ = write!(out, "<Cell N=\"{}\" V=\"{}\"/>", name, esc(v.as_ref()));
}

fn cell_f(out: &mut String, name: &str, v: f32, f: &str) {
    let _ = write!(out, "<Cell N=\"{}\" V=\"{}\" F=\"{}\"/>", name, n(v), esc(f));
}

/// Visio's own fill pattern number for one of our hatches (see `FILL_PATTERNS`), or None for the dots, which stay a solid fill in
/// Visio. Visio's numbering is written from memory of its pattern list (2 horizontal, 3 vertical, 4 and 5 diagonal, 6 grid,
/// 7 diagonal cross): not checked against a copy of Visio, which is not available here.
fn visio_hatch(pattern: u8) -> Option<u8> {
    match pattern {
        1 => Some(2),
        2 => Some(3),
        3 => Some(5),
        4 => Some(4),
        5 => Some(7),
        6 => Some(6),
        _ => None,
    }
}

fn style_cells(out: &mut String, st: &Style, one_d: bool) {
    cell(out, "LineWeight", n(st.line_width / 72.0));
    cell(out, "LineColor", hex(st.line));
    let pat = if st.no_line {
        0
    } else {
        match st.pattern {
            LinePattern::Solid => 1,
            LinePattern::Dash => 2,
            LinePattern::Dot => 3,
            LinePattern::DashDot => 4,
            LinePattern::LongDash => 7,
        }
    };
    cell(out, "LinePattern", pat.to_string());
    if !one_d {
        if st.no_fill || visio_hatch(st.fill_pattern).is_none() {
            cell(out, "FillForegnd", hex(st.fill));
        }
        cell(out, "FillForegndTrans", n(1.0 - st.fill.a() as f32 / 255.0));
        // A gradient is Visio's linear gradient pattern (25 left to right, 27 top to bottom) with the second color as the background.
        match st.fill2 {
            // A hatch is Visio's own pattern: the lines are the foreground color, the space between them the background.
            _ if !st.no_fill && visio_hatch(st.fill_pattern).is_some() => {
                let ink = st.fill2.unwrap_or(st.line);
                cell(out, "FillForegnd", hex(ink));
                cell(out, "FillBkgnd", hex(st.fill));
                cell(out, "FillPattern", visio_hatch(st.fill_pattern).unwrap_or(1).to_string());
            }
            Some(c2) if !st.no_fill && st.fill_pattern > 0 => {
                cell(out, "FillBkgnd", hex(c2));
                cell(out, "FillPattern", "1");
            }
            Some(c2) if !st.no_fill => {
                cell(out, "FillBkgnd", hex(c2));
                cell(out, "FillPattern", if st.grad_vertical { "27" } else { "25" });
            }
            _ => cell(out, "FillPattern", if st.no_fill { "0" } else { "1" }),
        }
        if st.shadow {
            let off = n(st.shadow_offset() / PX_PER_INCH);
            cell(out, "ShdwPattern", "1");
            cell(out, "ShdwForegnd", "#808080");
            cell(out, "ShapeShdwOffsetX", off.clone());
            cell(out, "ShapeShdwOffsetY", format!("-{off}"));
        }
    }
}

/// Visio's own effect cells for glow, soft edges, reflection and bevel (the Visio 2013 and later shape effects), in the sizes of the three levels here.
/// Only written when the drawing asks for it (`Document::visio_effect_cells`): the names and units come from the ShapeSheet reference, not from a copy of
/// Visio, so they are not checked there. Lengths are in inches as every Visio length is stored (the points are for reading). 3-D depth has no cells here:
/// it needs the 3-D rotation cells too, and stays in the hidden row only.
fn effect_cells(out: &mut String, st: &Style) {
    let pt = |points: f32| n(points / 72.0);
    let level = |l: u8| (l.clamp(1, 3) - 1) as usize;
    if st.glow > 0 {
        let c = if st.no_fill { st.line } else { st.fill };
        cell(out, "GlowColor", hex(c));
        cell(out, "GlowColorTrans", "0.6");
        cell(out, "GlowSize", pt([4.0, 8.0, 14.0][level(st.glow)]));
    }
    if st.soft_edge > 0 {
        cell(out, "SoftEdgesSize", pt([3.0, 6.0, 10.0][level(st.soft_edge)]));
    }
    if st.reflection {
        cell(out, "ReflectionTrans", "0.5");
        cell(out, "ReflectionSize", "0.5");
        cell(out, "ReflectionDist", "0");
        cell(out, "ReflectionBlur", pt(0.5));
    }
    if st.bevel > 0 {
        let size = pt([3.0, 5.0, 8.0][level(st.bevel)]);
        cell(out, "BevelTopType", "1");
        cell(out, "BevelTopWidth", size.clone());
        cell(out, "BevelTopHeight", size);
    }
}

/// One shape-data ("Property") row with the full cell set Visio always writes.
fn property_row(out: &mut String, row_name: &str, label: &str, value: &str) {
    let _ = write!(
        out,
        "<Row N=\"{}\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"{l}\"/><Cell N=\"Label\" V=\"{l}\"/><Cell N=\"Format\" V=\"\"/><Cell N=\"SortKey\" V=\"\"/><Cell N=\"Type\" V=\"0\"/><Cell N=\"Invisible\" V=\"0\"/><Cell N=\"Verify\" V=\"0\"/><Cell N=\"DataLinked\" V=\"0\"/><Cell N=\"LangID\" V=\"en-US\"/><Cell N=\"Calendar\" V=\"0\"/></Row>",
        esc(row_name),
        esc(value),
        l = esc(label)
    );
}

fn text_sections(out: &mut String, st: &Style) {
    text_sections_for(out, st, None, None);
}

/// The font name Visio is told to use for a style: the font chosen here, else Visio's usual Calibri.
fn visio_font(st: &Style) -> &'static str {
    match st.font {
        0 => "Calibri",
        1 => "Courier New",
        id => crate::fonts::entry(id).name,
    }
}

/// A label's formatted runs, when Visio can be told about them: the label has per-letter formatting that lines up with its text,
/// no fields (whose shown text differs from the stored one), and not an unreasonable number of runs.
fn visio_runs(s: &Shape) -> Option<Vec<(String, CharStyle)>> {
    if s.rich.is_empty() || s.rich.len() != s.text.chars().count() || crate::fields::has_fields(&s.text) {
        return None;
    }
    let runs = crate::richtext::runs(&s.text, &s.rich);
    (runs.len() > 1 || runs.iter().any(|(_, c)| !c.is_plain())).then_some(runs).filter(|r| r.len() <= 400)
}

/// The label's text with a run marker (`<cp IX>`) in front of each formatted run: run `k` uses Character row `k + 1`.
fn runs_xml(runs: &[(String, CharStyle)]) -> String {
    runs.iter().enumerate().map(|(k, (t, _))| format!("<cp IX=\"{}\"/>{}", k + 1, esc(t))).collect()
}

/// The Character and Paragraph sections. Row 0 is the shape's own text style; a label with formatted runs adds one row per run
/// (the runs' own bold, italic, underline, strike-through, color, size, script and typewriter lettering).
fn text_sections_for(out: &mut String, st: &Style, shape: Option<&Shape>, runs: Option<&[(String, CharStyle)]>) {
    let font = visio_font(st);
    let row = |out: &mut String, ix: usize, font: &str, color: Color32, bold: bool, italic: bool, underline: bool, strike: bool, size: f32, script: i8| {
        let bits = (bold as u32) | ((italic as u32) << 1) | ((underline as u32) << 2);
        let _ = write!(out, "<Row IX=\"{ix}\"><Cell N=\"Font\" V=\"{}\"/><Cell N=\"Color\" V=\"{}\"/><Cell N=\"Style\" V=\"{bits}\"/><Cell N=\"Size\" V=\"{}\" U=\"PT\"/>", esc(font), hex(color), n(size / 72.0));
        if strike {
            out.push_str("<Cell N=\"Strikethru\" V=\"1\"/>");
        }
        if script != 0 {
            let _ = write!(out, "<Cell N=\"Pos\" V=\"{}\"/>", if script > 0 { 1 } else { 2 });
        }
        out.push_str("</Row>");
    };
    out.push_str("<Section N=\"Character\">");
    row(out, 0, font, st.text_color, st.bold, st.italic, false, false, st.font_size, 0);
    if let Some(runs) = runs {
        for (k, (_, c)) in runs.iter().enumerate() {
            let font = if c.mono { "Courier New" } else { font };
            row(out, k + 1, font, c.color.unwrap_or(st.text_color), crate::richtext::run_bold(st, c), st.italic || c.italic, c.underline, c.strike, crate::richtext::run_size(st, c), c.script);
        }
    }
    out.push_str("</Section>");
    let a = match st.align {
        HAlign::Left => 0,
        HAlign::Center => 1,
        HAlign::Right => 2,
    };
    let _ = write!(out, "<Section N=\"Paragraph\"><Row IX=\"0\"><Cell N=\"HorzAlign\" V=\"{a}\"/>");
    if let Some(s) = shape {
        // Line spacing as a multiple of the letter size (Visio writes it as a negative number), bullets with a hanging indent,
        // and the indent steps. Numbered lists stay plain text in Visio.
        if s.line_spacing > 0.0 {
            let _ = write!(out, "<Cell N=\"SpLine\" V=\"{}\"/>", n(-crate::richtext::spacing(s)));
        }
        let left = s.indent.min(crate::richtext::MAX_INDENT) as f32 * crate::richtext::INDENT_PX / PX_PER_INCH;
        // The hanging indent (the lines after the first start this many steps in) and the space above and below each paragraph, in Visio's own cells.
        // (The exact settings are also kept in a hidden cell, so reopening the file here brings back exactly what was set.)
        let hang_in = s.hang.min(crate::richtext::MAX_INDENT) as f32 * crate::richtext::INDENT_PX / PX_PER_INCH;
        for (name, px) in [("SpBefore", s.space_before), ("SpAfter", s.space_after)] {
            let px = crate::richtext::clean_para(px);
            if px > 0.0 {
                let _ = write!(out, "<Cell N=\"{name}\" V=\"{}\" U=\"PT\"/>", n(px / PX_PER_INCH));
            }
        }
        if s.bullets && !s.numbered {
            let hang = 14.0 / PX_PER_INCH;
            let _ = write!(out, "<Cell N=\"IndLeft\" V=\"{}\"/><Cell N=\"IndFirst\" V=\"{}\"/><Cell N=\"Bullet\" V=\"1\"/><Cell N=\"BulletStr\" V=\"{}\"/>", n(left + hang), n(-hang), crate::richtext::bullet_char(s.bullet_style));
        } else if left > 0.0 || hang_in > 0.0 {
            let _ = write!(out, "<Cell N=\"IndLeft\" V=\"{}\"/>", n(left + hang_in));
            if hang_in > 0.0 {
                let _ = write!(out, "<Cell N=\"IndFirst\" V=\"{}\"/>", n(-hang_in));
            }
        }
    }
    out.push_str("</Row></Section>");
}

/// One geometry section from a polyline in shape-local inches (y up).
#[allow(clippy::too_many_arguments)] // a plain list of numbers or flags; grouping them into a struct would only move the same list elsewhere
fn geometry(out: &mut String, ix: usize, pts: &[Pos2], closed: bool, fill: bool, line: bool, w: f32, h: f32) {
    if pts.len() < 2 {
        return;
    }
    let _ = write!(out, "<Section N=\"Geometry\" IX=\"{ix}\">");
    cell(out, "NoFill", if fill && closed { "0" } else { "1" });
    cell(out, "NoLine", if line { "0" } else { "1" });
    cell(out, "NoShow", "0");
    cell(out, "NoSnap", "0");
    cell(out, "NoQuickDrag", "0");
    let mut all: Vec<Pos2> = pts.to_vec();
    if closed && all.first().map(|a| a.distance(*all.last().unwrap()) > 1e-5).unwrap_or(false) {
        all.push(all[0]);
    }
    let fx = |x: f32| if w.abs() > 1e-6 { format!("Width*{}", n(x / w)) } else { n(x) };
    let fy = |y: f32| if h.abs() > 1e-6 { format!("Height*{}", n(y / h)) } else { n(y) };
    for (i, p) in all.iter().enumerate() {
        let t = if i == 0 { "MoveTo" } else { "LineTo" };
        let _ = write!(out, "<Row T=\"{t}\" IX=\"{}\">", i + 1);
        cell_f(out, "X", p.x, &fx(p.x));
        cell_f(out, "Y", p.y, &fy(p.y));
        out.push_str("</Row>");
    }
    out.push_str("</Section>");
}

#[allow(clippy::too_many_arguments)] // a plain list of numbers or flags; grouping them into a struct would only move the same list elsewhere
fn xform_cells(out: &mut String, cx: f32, cy: f32, w: f32, h: f32, angle: f32, flip_x: bool, flip_y: bool) {
    cell(out, "PinX", n(cx));
    cell(out, "PinY", n(cy));
    cell(out, "Width", n(w));
    cell(out, "Height", n(h));
    cell_f(out, "LocPinX", w / 2.0, "Width*0.5");
    cell_f(out, "LocPinY", h / 2.0, "Height*0.5");
    cell(out, "Angle", n(angle));
    cell(out, "FlipX", if flip_x { "1" } else { "0" });
    cell(out, "FlipY", if flip_y { "1" } else { "0" });
}

/// Page features Visio has no place for. They are stored in one hidden "User" cell on the page
/// (so reopening the file in Crosspatch restores them) and the visible ones are also drawn
/// as ordinary shapes so they show up in Visio too.
#[derive(Serialize, Deserialize, Default)]
pub struct PageExtras {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_block: Option<TitleBlock>,
    #[serde(default)]
    pub show_legend: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_rules: Vec<ColorRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_visuals: Vec<crate::datavisuals::DataVisual>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::validate::Rule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_graphics: Vec<String>,
    #[serde(default)]
    pub no_line_jumps: bool,
    #[serde(default)]
    pub no_smart_routing: bool,
    #[serde(default, skip_serializing_if = "crate::fields::HeaderFooter::is_empty")]
    pub header_footer: crate::fields::HeaderFooter,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<crate::scale::DrawingScale>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<crate::pagetheme::ThemeChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<crate::vlanview::GeneratedView>,
    /// The kind of network the page is (three tier, hub and spoke...), which the Resilience Map judges it by.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub design: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub watermark: String,
}

impl PageExtras {
    pub fn of(p: &Page) -> Option<PageExtras> {
        let ex = PageExtras {
            title_block: p.title_block.clone(),
            show_legend: p.show_legend,
            color_rules: p.color_rules.clone(),
            data_visuals: p.data_visuals.clone(),
            rules: p.rules.clone(),
            comments: p.comments.clone(),
            data_graphics: p.data_graphics.clone(),
            no_line_jumps: p.no_line_jumps,
            no_smart_routing: p.no_smart_routing,
            header_footer: p.header_footer.clone(),
            scale: p.scale.clone(),
            theme: p.theme.clone(),
            generated: p.generated.clone(),
            design: p.design.clone(),
            watermark: p.watermark.clone(),
        };
        let empty = ex.generated.is_none() && ex.scale.is_none() && ex.theme.is_none() && ex.header_footer.is_empty() && ex.title_block.is_none() && !ex.show_legend && ex.color_rules.is_empty() && ex.data_visuals.is_empty() && ex.rules.is_empty() && ex.comments.is_empty() && ex.data_graphics.is_empty() && !ex.no_line_jumps && !ex.no_smart_routing && ex.design.is_empty() && ex.watermark.is_empty();
        (!empty).then_some(ex)
    }

    pub fn apply(self, page: &mut Page, mut new_id: impl FnMut() -> u64) {
        page.title_block = self.title_block;
        page.show_legend = self.show_legend;
        page.color_rules = self.color_rules;
        page.data_visuals = self.data_visuals;
        page.rules = self.rules;
        page.comments = self.comments;
        for c in &mut page.comments {
            c.id = new_id();
        }
        page.data_graphics = self.data_graphics;
        page.no_line_jumps = self.no_line_jumps;
        page.no_smart_routing = self.no_smart_routing;
        page.header_footer = self.header_footer;
        page.scale = self.scale;
        page.theme = self.theme;
        page.generated = self.generated;
        page.design = self.design;
        page.watermark = self.watermark;
    }
}

/// A plain rectangle with optional text, tagged so Crosspatch skips it when it reads the file back.
#[allow(clippy::too_many_arguments)] // a plain list of numbers and flags that belong together only in this one call; grouping them into a struct would only move the same list elsewhere
fn generated_shape(out: &mut String, next: &mut u32, page_h_in: f32, name: &str, r: Rect, fill: Option<Color32>, line: Option<Color32>, text: &str, size_pt: f32, left: bool, look: Option<&crate::fields::HfStyle>) {
    let vid = *next;
    *next += 1;
    let (w, h) = (r.width() / PX_PER_INCH, r.height() / PX_PER_INCH);
    let (cx, cy) = (r.center().x / PX_PER_INCH, page_h_in - r.center().y / PX_PER_INCH);
    let st = Style {
        fill: fill.unwrap_or(Color32::WHITE),
        no_fill: fill.is_none(),
        line: line.unwrap_or(Color32::BLACK),
        no_line: line.is_none(),
        line_width: 0.75,
        font_size: size_pt,
        text_color: Color32::from_gray(25),
        align: if left { HAlign::Left } else { HAlign::Center },
        shadow: false,
        ..Style::default()
    };
    let st = match look {
        Some(l) => Style { font: l.font, bold: l.bold, italic: l.italic, text_color: l.color, ..st },
        None => st,
    };
    let _ = write!(out, "<Shape ID=\"{vid}\" NameU=\"{0}.{vid}\" Name=\"{0}.{vid}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">", esc(name));
    xform_cells(out, cx, cy, w, h, 0.0, false, false);
    style_cells(out, &st, false);
    out.push_str("<Section N=\"User\"><Row N=\"dsGenerated\"><Cell N=\"Value\" V=\"1\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row></Section>");
    text_sections(out, &st);
    geometry(out, 0, &[pos2(0.0, 0.0), pos2(w, 0.0), pos2(w, h), pos2(0.0, h)], true, true, true, w, h);
    if !text.is_empty() {
        let _ = write!(out, "<Text>{}</Text>", esc(text));
    }
    out.push_str("</Shape>");
}

/// The title block, legend and comments as visible shapes.
fn write_extras_shapes(out: &mut String, next: &mut u32, page: &Page, fctx: &crate::fields::FieldCtx) {
    let ph = page.size().y / PX_PER_INCH;
    // Header and footer: plain text shapes (the settings themselves travel in the page's hidden cell).
    for (at, a, text) in crate::fields::hf_items(&page.header_footer, fctx, page.size()) {
        let hs = &page.header_footer.style;
        let w = text.chars().count() as f32 * 0.6 * hs.size_pt() + 14.0;
        let min_x = match a {
            HAlign::Left => at.x,
            HAlign::Center => at.x - w / 2.0,
            HAlign::Right => at.x - w,
        };
        generated_shape(out, next, ph, "Header or footer", Rect::from_min_size(pos2(min_x, at.y - hs.size_pt() * 0.9), vec2(w, hs.size_pt() * 1.8)), None, None, &text, hs.size_pt(), a == HAlign::Left, Some(hs));
    }
    if let (Some(tb), Some(r)) = (page.title_block.as_ref(), crate::netdocs::title_rect(page)) {
        let text: Vec<String> = crate::netdocs::title_rows(tb, page).into_iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| format!("{k}: {v}")).collect();
        generated_shape(out, next, ph, "Title block", r, Some(Color32::WHITE), Some(Color32::from_gray(60)), &text.join("\n"), 9.0, true, None);
    }
    if let Some(r) = crate::netdocs::legend_rect(page) {
        generated_shape(out, next, ph, "Legend", r, Some(Color32::WHITE), Some(Color32::from_gray(150)), "Legend", 8.0, true, None);
        for (i, item) in crate::netdocs::legend_items(page).iter().enumerate() {
            let y = r.min.y + 24.0 + i as f32 * 18.0 + 9.0;
            let (swatch, label, line) = match item {
                crate::netdocs::LegendItem::Link(t) => (t.look().0, t.label().to_string(), None),
                crate::netdocs::LegendItem::Rule(rule) => (rule.color, format!("{} = {}", rule.field, rule.equals), Some(Color32::from_gray(90))),
            };
            let sw = Rect::from_center_size(pos2(r.min.x + 31.0, y), vec2(42.0, if line.is_some() { 11.0 } else { 3.0 }));
            generated_shape(out, next, ph, "Legend swatch", sw, Some(swatch), line, "", 8.0, false, None);
            let lb = Rect::from_min_size(pos2(r.min.x + 58.0, y - 8.0), vec2(r.width() - 62.0, 16.0));
            generated_shape(out, next, ph, "Legend entry", lb, None, None, &label, 8.0, true, None);
        }
    }
    for rack in page.shapes.iter().filter(|s| crate::rack::rack_units(s).is_some()) {
        for t in crate::rack::ticks(rack) {
            generated_shape(out, next, ph, "Rack unit", t.ruler, None, None, &t.n.to_string(), 8.0, false, None);
        }
    }
    for c in &page.comments {
        let who = if c.author.is_empty() { String::new() } else { format!("{}: ", c.author) };
        let note = Rect::from_min_size(c.pos, vec2(150.0, 44.0));
        generated_shape(out, next, ph, "Comment", note, Some(Color32::from_rgb(0xFF, 0xF3, 0xB0)), Some(Color32::from_gray(150)), &format!("{who}{}{}", c.text, if c.resolved { " (resolved)" } else { "" }), 8.0, true, None);
    }
}

struct Media {
    files: Vec<(String, Vec<u8>)>,
    by_key: HashMap<String, String>,
}

impl Media {
    /// Media file name for a picture key, converting odd formats to PNG.
    fn file_for(&mut self, doc: &Document, key: &str) -> Option<(String, &'static str)> {
        let comp = |f: &str| if f.ends_with(".jpeg") { "JPEG" } else if f.ends_with(".emf") { "EMF" } else { "PNG" };
        if let Some(f) = self.by_key.get(key) {
            return Some((f.clone(), comp(f)));
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(doc.images.get(key)?).ok()?;
        let (bytes, ext) = if crate::emf::is_emf(&bytes) {
            // Visio understands EMF natively, so vendor artwork stays vector.
            (bytes, "emf")
        } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            (bytes, "png")
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            (bytes, "jpeg")
        } else {
            let img = crate::limits::decode_picture(&bytes)?;
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png).ok()?;
            (out.into_inner(), "png")
        };
        let name = format!("image{}.{}", self.files.len() + 1, ext);
        self.files.push((name.clone(), bytes));
        self.by_key.insert(key.to_string(), name.clone());
        let c = comp(&name);
        Some((name, c))
    }
}

struct PageOut {
    xml: String,
    rels: Vec<(String, String)>,
}

/// A page whose drawing instructions are bigger than this program will open again is refused when saving, rather than written as a file it cannot read back.
fn check_part_sizes(pages: &[PageOut], limit: u64) -> Result<(), String> {
    for (i, p) in pages.iter().enumerate() {
        if p.xml.len() as u64 > limit {
            return Err(format!(
                "page {} is too big to save as a Visio file ({} MB of drawing instructions; this program opens at most {} MB for one page). Split it over several pages, or save it as a .diagram file",
                i + 1,
                p.xml.len() / (1024 * 1024),
                limit / (1024 * 1024)
            ));
        }
    }
    Ok(())
}

/// Two outline spots (as fractions of the shape's size) that are the same point for Visio's purposes.
fn same_spot(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
}

/// For each shape, the distinct outline spots that line ends are glued to (in the order they are first used).
fn edge_spots_of(page: &Page) -> HashMap<u64, Vec<(f32, f32)>> {
    let mut spots: HashMap<u64, Vec<(f32, f32)>> = HashMap::new();
    for c in &page.connectors {
        for e in [&c.from, &c.to] {
            if let End::Edge { shape, fx, fy } = *e {
                if page.shape(shape).is_none() || !(fx.is_finite() && fy.is_finite()) {
                    continue;
                }
                let list = spots.entry(shape).or_default();
                if !list.iter().any(|s| same_spot(*s, (fx, fy))) && list.len() < crate::limits::MAX_CUSTOM_POINTS {
                    list.push((fx, fy));
                }
            }
        }
    }
    spots
}

fn write_page(doc: &Document, page: &Page, media: &mut Media, fctx: &crate::fields::FieldCtx) -> PageOut {
    let size = page.size();
    let ph = size.y / PX_PER_INCH;
    let to_in = |p: Pos2| pos2(p.x / PX_PER_INCH, ph - p.y / PX_PER_INCH);
    let mut out = String::new();
    let mut rels: Vec<(String, String)> = Vec::new();
    let mut ids: HashMap<u64, u32> = HashMap::new();
    let mut next = 1u32;
    let _ = write!(out, "{HEAD}<PageContents {NS}><Shapes>");

    // A line end dropped on a spot of a shape's side has no connection point in Visio. Each such spot is written as an extra
    // connection point of its own (after the usual ones), so the line stays glued exactly there.
    let edge_spots = edge_spots_of(page);

    for s in &page.shapes {
        let vid = next;
        next += 1;
        ids.insert(s.id, vid);
        let c = to_in(s.center);
        let (w, h) = (s.size.x / PX_PER_INCH, s.size.y / PX_PER_INCH);
        let local = |p: Pos2| pos2(p.x + w / 2.0, h / 2.0 - p.y);
        // A color rule that applies is drawn into the file; the original fill is kept in a hidden cell.
        let ruled = crate::netdocs::styled_for_rules(page, s).filter(|(_, halo)| halo.is_none()).filter(|_| s.paths.iter().all(|p| p.fill_color.is_none())).map(|(t, _)| t);
        let sv: &Shape = ruled.as_ref().unwrap_or(s);
        let needs_group = s.kind == ShapeKind::Custom && (!s.images.is_empty() || s.paths.iter().any(|p| p.fill_color.is_some() || p.line_color.is_some()));
        let typ = if needs_group { "Group" } else { "Shape" };
        let _ = write!(out, "<Shape ID=\"{vid}\" NameU=\"{0}.{vid}\" Name=\"{0}.{vid}\" Type=\"{typ}\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">", esc(s.kind.label()));
        xform_cells(&mut out, c.x, c.y, w, h, -s.angle.to_radians(), s.flip_x, s.flip_y);
        style_cells(&mut out, &sv.style, false);
        if doc.visio_effect_cells {
            effect_cells(&mut out, &sv.style);
        }
        if s.lock.pos {
            cell(&mut out, "LockMoveX", "1");
            cell(&mut out, "LockMoveY", "1");
        }
        if s.lock.size {
            cell(&mut out, "LockWidth", "1");
            cell(&mut out, "LockHeight", "1");
        }
        if s.lock.text {
            cell(&mut out, "LockTextEdit", "1");
        }
        if let Some(ix) = s.layer.and_then(|id| page.layers.iter().position(|l| l.id == id)) {
            cell(&mut out, "LayerMember", ix.to_string());
        }
        if s.label_below() {
            cell_f(&mut out, "TxtPinX", w / 2.0, "Width*0.5");
            cell(&mut out, "TxtPinY", n(-0.2));
            cell_f(&mut out, "TxtWidth", w * 2.0, "Width*2");
            cell(&mut out, "TxtHeight", "0.4");
            cell_f(&mut out, "TxtLocPinX", w, "TxtWidth*0.5");
            cell_f(&mut out, "TxtLocPinY", 0.2, "TxtHeight*0.5");
        } else if s.kind.label_top() {
            cell_f(&mut out, "TxtPinX", w / 2.0, "Width*0.5");
            cell_f(&mut out, "TxtPinY", h - 0.14, "Height-0.14");
            cell_f(&mut out, "TxtWidth", w, "Width*1");
            cell(&mut out, "TxtHeight", "0.28");
            cell_f(&mut out, "TxtLocPinX", w / 2.0, "TxtWidth*0.5");
            cell_f(&mut out, "TxtLocPinY", 0.14, "TxtHeight*0.5");
        } else if let Some(b) = s.block.map(TextBlock::sane).filter(|b| !b.is_none()) {
            // A text block moved or turned apart from its shape: Visio's own text-block cells (the shape's middle, moved by dx and dy, turned by the angle).
            cell(&mut out, "TxtPinX", n(w / 2.0 + b.dx / PX_PER_INCH));
            cell(&mut out, "TxtPinY", n(h / 2.0 - b.dy / PX_PER_INCH));
            cell_f(&mut out, "TxtWidth", w, "Width*1");
            cell_f(&mut out, "TxtHeight", h, "Height*1");
            cell_f(&mut out, "TxtLocPinX", w / 2.0, "TxtWidth*0.5");
            cell_f(&mut out, "TxtLocPinY", h / 2.0, "TxtHeight*0.5");
            if b.angle != 0.0 {
                cell(&mut out, "TxtAngle", n(-b.angle.to_radians()));
            }
        }
        let kind = serde_json::to_string(&s.kind).unwrap_or_default();
        let kind = kind.trim_matches('"');
        let base_fill = if ruled.is_some() || visio_hatch(s.style.fill_pattern).is_some() { format!("<Row N=\"dsBaseFill\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", hex(s.style.fill)) } else { String::new() };
        // A label with fields shows its value in Visio; the fields themselves are kept for when it's reopened here.
        let ds_pattern = if s.style.fill_pattern > 0 { format!("<Row N=\"dsPattern\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", s.style.fill_pattern) } else { String::new() };
        let ds_points = if s.custom_points.is_empty() { String::new() } else { format!("<Row N=\"dsPoints\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", s.custom_points.iter().take(crate::limits::MAX_CUSTOM_POINTS).map(|p| format!("{:.4},{:.4}", p.x, p.y)).collect::<Vec<_>>().join(";")) };
        let ds_point_names = if s.custom_point_names.iter().all(|n| n.trim().is_empty()) { String::new() } else { format!("<Row N=\"dsPointNames\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&s.custom_point_names.iter().take(crate::limits::MAX_CUSTOM_POINTS).map(|n| n.replace(';', ",")).collect::<Vec<_>>().join(";"))) };
        // Rich text: Visio shows the label plain; the formatting is kept here for when it's reopened in Crosspatch.
        let ds_rich = if crate::richtext::is_rich(s) {
            serde_json::to_string(&(&s.rich, s.bullets, s.line_spacing, s.numbered, s.indent)).map(|j| format!("<Row N=\"dsRich\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&j))).unwrap_or_default()
        } else {
            String::new()
        };
        let ds_bullet = if s.bullet_style == 0 || !crate::richtext::is_rich(s) { String::new() } else { format!("<Row N=\"dsBullet\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", s.bullet_style) };
        let ds_rich = ds_rich + &ds_bullet;
        let ds_formulas = if s.formulas.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&s.formulas).map(|j| format!("<Row N=\"dsFormulas\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&j))).unwrap_or_default()
        };
        let ds_flags = if s.keep_ratio || s.autosize {
            format!("<Row N=\"dsFlags\"><Cell N=\"Value\" V=\"{}{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", if s.keep_ratio { "ratio;" } else { "" }, if s.autosize { "autosize;" } else { "" })
        } else {
            String::new()
        };
        // Visio shows its own default font; the font chosen here is kept (by name only, no font data) for reopening in Crosspatch.
        let ds_font = if s.style.font != 0 { format!("<Row N=\"dsFont\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(crate::fonts::entry(s.style.font).name)) } else { String::new() };
        let ds_fx = if crate::effects::any(&s.style) { format!("<Row N=\"dsEffects\"><Cell N=\"Value\" V=\"{},{},{},{},{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", s.style.glow, s.style.soft_edge, s.style.bevel, s.style.depth, u8::from(s.style.reflection)) } else { String::new() };
        let ds_text = if crate::fields::has_fields(&s.text) { format!("<Row N=\"dsText\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&s.text)) } else { String::new() };
        let ds_types = if s.data_types.is_empty() { String::new() } else { format!("<Row N=\"dsDataTypes\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&crate::datatypes::to_cell(&s.data_types))) };
        let ds_round = if s.round > 0.5 { format!("<Row N=\"dsRound\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", s.round) } else { String::new() };
        let ds_master = s.master.as_ref().and_then(|m| serde_json::to_string(&(&m.stencil, &m.item)).ok()).map(|j| format!("<Row N=\"dsMaster\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&j))).unwrap_or_default();
        let ds_layout = if !s.tabs.is_empty() || s.columns > 0 || s.hang > 0 || s.block.is_some() || s.space_before > 0.0 || s.space_after > 0.0 { serde_json::to_string(&(&s.tabs, s.columns, s.hang, s.block, crate::richtext::clean_para(s.space_before), crate::richtext::clean_para(s.space_after))).map(|j| format!("<Row N=\"dsLayout\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", esc(&j))).unwrap_or_default() } else { String::new() };
        let _ = write!(out, "<Section N=\"User\"><Row N=\"dsKind\"><Cell N=\"Value\" V=\"{kind}\" U=\"STR\" F=\"&quot;{kind}&quot;\"/><Cell N=\"Prompt\" V=\"\"/></Row>{base_fill}{ds_text}{ds_rich}{ds_layout}{ds_types}{ds_round}{ds_master}{ds_formulas}{ds_flags}{ds_font}{ds_fx}{ds_pattern}{ds_points}{ds_point_names}</Section>");
        if !s.data.is_empty() {
            // Shape data -> Visio "Property" rows (row names must be plain identifiers).
            out.push_str("<Section N=\"Property\">");
            let mut used: Vec<String> = Vec::new();
            for (i, d) in s.data.iter().enumerate() {
                let mut rn: String = d.label.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if rn.is_empty() || rn.starts_with(|c: char| c.is_ascii_digit()) || used.contains(&rn) {
                    rn = format!("Prop{}", i + 1);
                }
                used.push(rn.clone());
                property_row(&mut out, &rn, &d.label, &d.value);
            }
            out.push_str("</Section>");
        }
        let link_url = s.link_url.as_ref().filter(|u| crate::pagelinks::allowed_url(u));
        let more_links: Vec<&String> = s.more_links.iter().filter(|u| crate::pagelinks::allowed_url(u)).take(crate::pagelinks::MAX_MORE_LINKS).collect();
        if s.page_link.is_some() || link_url.is_some() || !more_links.is_empty() {
            // Visio hyperlinks: Ctrl+click on the shape in Visio opens a page or a web/SSH address.
            out.push_str("<Section N=\"Hyperlink\">");
            let mut n = 0;
            if let Some(target) = &s.page_link {
                n += 1;
                let _ = write!(out, "<Row N=\"Row_{n}\"><Cell N=\"Description\" V=\"Go to {0}\"/><Cell N=\"Address\" V=\"\"/><Cell N=\"SubAddress\" V=\"{0}\"/><Cell N=\"ExtraInfo\" V=\"\"/><Cell N=\"Frame\" V=\"\"/><Cell N=\"SortKey\" V=\"\"/><Cell N=\"NewWindow\" V=\"0\"/><Cell N=\"Default\" V=\"1\"/><Cell N=\"Invisible\" V=\"0\"/></Row>", esc(target));
            }
            if let Some(url) = link_url {
                n += 1;
                let _ = write!(out, "<Row N=\"Row_{n}\"><Cell N=\"Description\" V=\"{0}\"/><Cell N=\"Address\" V=\"{0}\"/><Cell N=\"SubAddress\" V=\"\"/><Cell N=\"ExtraInfo\" V=\"\"/><Cell N=\"Frame\" V=\"\"/><Cell N=\"SortKey\" V=\"\"/><Cell N=\"NewWindow\" V=\"0\"/><Cell N=\"Default\" V=\"{1}\"/><Cell N=\"Invisible\" V=\"0\"/></Row>", esc(url), u8::from(n == 1));
            }
            // The further links, one more Hyperlink row each (Visio lists them all on right-click).
            for url in more_links {
                n += 1;
                let _ = write!(out, "<Row N=\"Row_{n}\"><Cell N=\"Description\" V=\"{0}\"/><Cell N=\"Address\" V=\"{0}\"/><Cell N=\"SubAddress\" V=\"\"/><Cell N=\"ExtraInfo\" V=\"\"/><Cell N=\"Frame\" V=\"\"/><Cell N=\"SortKey\" V=\"\"/><Cell N=\"NewWindow\" V=\"0\"/><Cell N=\"Default\" V=\"0\"/><Cell N=\"Invisible\" V=\"0\"/></Row>", esc(url));
            }
            out.push_str("</Section>");
        }
        let runs = visio_runs(s);
        text_sections_for(&mut out, &s.style, Some(s), runs.as_deref());
        out.push_str("<Section N=\"Connection\">");
        for (i, p) in s.local_connection_points().iter().enumerate() {
            let l = local(pos2(p.x / PX_PER_INCH, p.y / PX_PER_INCH));
            let _ = write!(out, "<Row T=\"Connection\" IX=\"{i}\">");
            cell_f(&mut out, "X", l.x, &format!("Width*{}", n(l.x / w.max(1e-6))));
            cell_f(&mut out, "Y", l.y, &format!("Height*{}", n(l.y / h.max(1e-6))));
            out.push_str("<Cell N=\"DirX\" V=\"0\" U=\"IN\"/><Cell N=\"DirY\" V=\"0\" U=\"IN\"/><Cell N=\"Type\" V=\"0\"/><Cell N=\"AutoGen\" V=\"0\"/><Cell N=\"Prompt\" V=\"\" F=\"No Formula\"/>");
            out.push_str("</Row>");
        }
        let first_extra = s.local_connection_points().len();
        for (k, (fx, fy)) in edge_spots.get(&s.id).into_iter().flatten().enumerate() {
            let l = local(pos2(fx * s.size.x / PX_PER_INCH, fy * s.size.y / PX_PER_INCH));
            let _ = write!(out, "<Row T=\"Connection\" IX=\"{}\">", first_extra + k);
            cell_f(&mut out, "X", l.x, &format!("Width*{}", n(l.x / w.max(1e-6))));
            cell_f(&mut out, "Y", l.y, &format!("Height*{}", n(l.y / h.max(1e-6))));
            out.push_str("<Cell N=\"DirX\" V=\"0\" U=\"IN\"/><Cell N=\"DirY\" V=\"0\" U=\"IN\"/><Cell N=\"Type\" V=\"0\"/><Cell N=\"AutoGen\" V=\"0\"/><Cell N=\"Prompt\" V=\"Crosspatch edge spot\" F=\"No Formula\"/>");
            out.push_str("</Row>");
        }
        out.push_str("</Section>");

        let norm_local = |p: Pos2| pos2((p.x + 0.5) * w, (0.5 - p.y) * h);
        if s.kind != ShapeKind::Custom {
            let (main, deco) = s.outline();
            let to_l = |p: &Pos2| local(pos2(p.x / PX_PER_INCH, p.y / PX_PER_INCH));
            let main: Vec<Pos2> = main.iter().map(to_l).collect();
            geometry(&mut out, 0, &main, true, true, true, w, h);
            for (i, d) in deco.iter().enumerate() {
                let pts: Vec<Pos2> = d.iter().map(to_l).collect();
                let closed = d.len() > 8 && d[0].distance(*d.last().unwrap()) < 30.0;
                geometry(&mut out, i + 1, &pts, closed, s.kind == ShapeKind::Person, true, w, h);
            }
        } else if !needs_group {
            for (i, p) in s.paths.iter().enumerate() {
                let pts: Vec<Pos2> = p.pts.iter().map(|q| norm_local(*q)).collect();
                geometry(&mut out, i, &pts, p.closed, p.fill, p.line, w, h);
            }
        }
        if let Some(runs) = &runs {
            let _ = write!(out, "<Text>{}</Text>", runs_xml(runs));
        } else if !s.text.is_empty() {
            let _ = write!(out, "<Text>{}</Text>", esc(&crate::fields::resolve(&s.text, fctx)));
        }
        if needs_group {
            out.push_str("<Shapes>");
            for p in &s.paths {
                let sid = next;
                next += 1;
                let _ = write!(out, "<Shape ID=\"{sid}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
                xform_cells(&mut out, w / 2.0, h / 2.0, w, h, 0.0, false, false);
                let mut st = s.style;
                st.fill = p.fill_color.unwrap_or(st.fill);
                st.line = p.line_color.unwrap_or(st.line);
                st.line_width = p.line_width.unwrap_or(st.line_width);
                st.no_fill |= !p.fill;
                st.no_line |= !p.line;
                st.shadow = false;
                style_cells(&mut out, &st, false);
                let pts: Vec<Pos2> = p.pts.iter().map(|q| norm_local(*q)).collect();
                geometry(&mut out, 0, &pts, p.closed, p.fill, p.line, w, h);
                out.push_str("</Shape>");
            }
            for img in &s.images {
                let Some((file, comp)) = media.file_for(doc, &img.key) else { continue };
                let rid = format!("rId{}", rels.len() + 1);
                rels.push((rid.clone(), file));
                let [x0, y0, x1, y1] = img.rect;
                let (a, b) = (norm_local(pos2(x0, y1)), norm_local(pos2(x1, y0)));
                let (iw, ih) = ((b.x - a.x).abs().max(1e-4), (b.y - a.y).abs().max(1e-4));
                let sid = next;
                next += 1;
                let _ = write!(out, "<Shape ID=\"{sid}\" Type=\"Foreign\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
                xform_cells(&mut out, (a.x + b.x) / 2.0, (a.y + b.y) / 2.0, iw, ih, 0.0, false, false);
                cell(&mut out, "ImgOffsetX", "0");
                cell(&mut out, "ImgOffsetY", "0");
                cell_f(&mut out, "ImgWidth", iw, "Width*1");
                cell_f(&mut out, "ImgHeight", ih, "Height*1");
                cell(&mut out, "LinePattern", "0");
                cell(&mut out, "FillPattern", "0");
                if comp == "EMF" {
                    let _ = write!(out, "<ForeignData ForeignType=\"EnhMetaFile\"><Rel r:id=\"{rid}\"/></ForeignData>");
                } else {
                    let _ = write!(out, "<ForeignData ForeignType=\"Bitmap\" CompressionType=\"{comp}\"><Rel r:id=\"{rid}\"/></ForeignData>");
                }
                out.push_str("</Shape>");
            }
            out.push_str("</Shapes>");
        }
        out.push_str("</Shape>");
    }

    // Connectors as 1-D shapes glued with Connects.
    let mut connects = String::new();
    for c in &page.connectors {
        let vid = next;
        next += 1;
        let ((a, _), (b, _)) = page.connector_ends(c);
        let path: Vec<Pos2> = page.connector_path(c).into_iter().map(to_in).collect();
        let (bi, ei) = (to_in(a), to_in(b));
        let d = ei - bi;
        let len = d.length().max(1e-4);
        let ang = d.y.atan2(d.x);
        let (sn, cs) = ang.sin_cos();
        let pin = bi + d * 0.5;
        let _ = write!(out, "<Shape ID=\"{vid}\" NameU=\"Dynamic connector.{vid}\" Name=\"Dynamic connector.{vid}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">");
        cell(&mut out, "PinX", n(pin.x));
        cell(&mut out, "PinY", n(pin.y));
        cell(&mut out, "Width", n(len));
        cell(&mut out, "Height", "0");
        cell_f(&mut out, "LocPinX", len / 2.0, "Width*0.5");
        cell(&mut out, "LocPinY", "0");
        cell(&mut out, "Angle", n(ang));
        let glue = |e: &End, at: Pos2| -> Option<(u32, usize)> {
            let sid = match e {
                End::Point { shape, .. } | End::Shape { shape } | End::Edge { shape, .. } => *shape,
                End::Free(_) | End::Line { .. } => return None,
            };
            let s = page.shape(sid)?;
            if let End::Edge { fx, fy, .. } = e {
                let k = edge_spots.get(&sid)?.iter().position(|(x, y)| same_spot((*x, *y), (*fx, *fy)))?;
                return Some((*ids.get(&sid)?, s.local_connection_points().len() + k));
            }
            let idx = s.connection_points().iter().enumerate().min_by(|x, y| x.1.distance(at).total_cmp(&y.1.distance(at)))?.0;
            Some((*ids.get(&sid)?, idx))
        };
        for (name, val, end, at) in [("BeginX", bi.x, &c.from, a), ("BeginY", bi.y, &c.from, a), ("EndX", ei.x, &c.to, b), ("EndY", ei.y, &c.to, b)] {
            match glue(end, at) {
                Some((sid, idx)) => {
                    let f = format!("PAR(PNT(Sheet.{sid}!Connections.X{0},Sheet.{sid}!Connections.Y{0}))", idx + 1);
                    cell_f(&mut out, name, val, &f);
                }
                None => cell(&mut out, name, n(val)),
            }
        }
        cell(&mut out, "ObjType", "2");
        if c.rounded {
            cell(&mut out, "Rounding", n(crate::routing::CORNER_RADIUS / PX_PER_INCH));
        }
        if c.routing == Routing::Curved {
            cell(&mut out, "ConLineRouteExt", "2");
        }
        // The new line ends use the nearest Visio arrow; the exact one is kept for reopening here.
        let arrow = |h: ArrowHead| match h {
            ArrowHead::None => "0",
            ArrowHead::Filled | ArrowHead::Diamond | ArrowHead::Dot | ArrowHead::Triangle | ArrowHead::DiamondOpen | ArrowHead::DoubleArrow | ArrowHead::HalfArrow => "4",
            ArrowHead::Open | ArrowHead::Bar | ArrowHead::CrowMany | ArrowHead::CrowOne | ArrowHead::CrowZeroMany | ArrowHead::CrowZeroOne | ArrowHead::CirclePlus | ArrowHead::HalfCircle | ArrowHead::Cross => "1",
        };
        let special = |h: ArrowHead| matches!(h, ArrowHead::Diamond | ArrowHead::Dot | ArrowHead::Bar | ArrowHead::Triangle | ArrowHead::DiamondOpen | ArrowHead::CrowMany | ArrowHead::CrowOne | ArrowHead::CrowZeroMany | ArrowHead::CrowZeroOne | ArrowHead::CirclePlus | ArrowHead::HalfCircle | ArrowHead::DoubleArrow | ArrowHead::Cross | ArrowHead::HalfArrow);
        let arrow_rows = [("dsArrowStart", c.start_arrow), ("dsArrowEnd", c.end_arrow)].into_iter().filter(|(_, h)| special(*h)).map(|(n, h)| format!("<Row N=\"{n}\"><Cell N=\"Value\" V=\"{h:?}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>")).collect::<String>() + if c.dimension { "<Row N=\"dsDimension\"><Cell N=\"Value\" V=\"1\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>" } else { "" }
            + &if c.waypoints.is_empty() { String::new() } else { format!("<Row N=\"dsWaypoints\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row>", c.waypoints.iter().map(|p| format!("{:.2},{:.2}", p.x, p.y)).collect::<Vec<_>>().join(";")) };
        cell(&mut out, "BeginArrow", arrow(c.start_arrow));
        cell(&mut out, "EndArrow", arrow(c.end_arrow));
        cell(&mut out, "BeginArrowSize", VISIO_ARROW_SIZES[(c.arrow_size as usize).min(3)].to_string());
        cell(&mut out, "EndArrowSize", VISIO_ARROW_SIZES[(c.arrow_size as usize).min(3)].to_string());
        style_cells(&mut out, &c.style, true);
        if let Some(ix) = c.layer.and_then(|id| page.layers.iter().position(|l| l.id == id)) {
            cell(&mut out, "LayerMember", ix.to_string());
        }
        if !arrow_rows.is_empty() {
            let _ = write!(out, "<Section N=\"User\">{arrow_rows}</Section>");
        }
        text_sections(&mut out, &c.style);
        {
            let mut rows: Vec<(String, String)> = Vec::new();
            if !c.start_label.is_empty() {
                rows.push(("Port A".into(), c.start_label.clone()));
            }
            if !c.end_label.is_empty() {
                rows.push(("Port B".into(), c.end_label.clone()));
            }
            if let Some(t) = c.link_type {
                rows.push(("Link type".into(), t.label().into()));
            }
            rows.extend(c.data.iter().map(|d| (d.label.clone(), d.value.clone())));
            if !rows.is_empty() {
                out.push_str("<Section N=\"Property\">");
                for (i, (label, value)) in rows.iter().enumerate() {
                    property_row(&mut out, &format!("Link{}", i + 1), label, value);
                }
                out.push_str("</Section>");
            }
        }
        // Path in the connector's local frame (origin at the begin point, x along the line).
        let local: Vec<Pos2> = path
            .iter()
            .map(|p| {
                let v = *p - bi;
                pos2(v.x * cs + v.y * sn, -v.x * sn + v.y * cs)
            })
            .collect();
        let _ = write!(out, "<Section N=\"Geometry\" IX=\"0\">");
        cell(&mut out, "NoFill", "1");
        cell(&mut out, "NoLine", "0");
        cell(&mut out, "NoShow", "0");
        cell(&mut out, "NoSnap", "0");
        cell(&mut out, "NoQuickDrag", "0");
        for (i, p) in local.iter().enumerate() {
            let t = if i == 0 { "MoveTo" } else { "LineTo" };
            let _ = write!(out, "<Row T=\"{t}\" IX=\"{}\">", i + 1);
            cell(&mut out, "X", n(p.x));
            cell(&mut out, "Y", n(p.y));
            out.push_str("</Row>");
        }
        out.push_str("</Section>");
        if !c.text.is_empty() {
            let _ = write!(out, "<Text>{}</Text>", esc(&c.text));
        }
        out.push_str("</Shape>");
        for (cellname, part, end, at) in [("BeginX", 9, &c.from, a), ("EndX", 12, &c.to, b)] {
            if let Some((sid, idx)) = glue(end, at) {
                let _ = write!(
                    connects,
                    "<Connect FromSheet=\"{vid}\" FromCell=\"{cellname}\" FromPart=\"{part}\" ToSheet=\"{sid}\" ToCell=\"Connections.X{}\" ToPart=\"{}\"/>",
                    idx + 1,
                    100 + idx
                );
            }
        }
    }
    write_extras_shapes(&mut out, &mut next, page, fctx);
    out.push_str("</Shapes>");
    if !connects.is_empty() {
        let _ = write!(out, "<Connects>{connects}</Connects>");
    }
    out.push_str("</PageContents>");
    PageOut { xml: out, rels }
}

/// Visio's own default document part: complete style table, font list, document sheet.
const FRAME: &str = include_str!("visio_frame.xml");

/// A fresh id for the document (Visio stores one per file).
fn new_guid() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
    let mut x = t as u64 ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let (a, b) = (next(), next());
    format!("{:08X}-{:04X}-4{:03X}-A{:03X}-{:012X}", (a >> 32) as u32, (a >> 16) as u16, (a & 0xFFF) as u16, (b & 0xFFF) as u16, b >> 16 & 0xFFFF_FFFF_FFFF)
}

fn document_xml() -> String {
    FRAME.replace("{DOC_GUID}", &new_guid())
}

/// Visio's empty windows part (Visio opens its own window).
const WINDOWS_XML: &str = "<?xml version='1.0' encoding='utf-8' ?>\n<Windows ClientWidth='0' ClientHeight='0' xmlns='http://schemas.microsoft.com/office/visio/2012/main' xmlns:r='http://schemas.openxmlformats.org/officeDocument/2006/relationships' xml:space='preserve'/>";

pub fn write(doc: &Document, path: &std::path::Path) -> Result<(), String> {
    let mut media = Media { files: Vec::new(), by_key: HashMap::new() };
    let file = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let pages: Vec<PageOut> = doc
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let fctx = crate::fields::FieldCtx { page_no: i + 1, pages: doc.pages.len(), date: crate::findlayers::today(), file: file.clone(), page_name: p.name.clone(), scale: p.scale.as_ref().map(|s| s.label()).unwrap_or_else(|| "no scale".into()), bates: doc.bates.clone() };
            write_page(doc, p, &mut media, &fctx)
        })
        .collect();
    check_part_sizes(&pages, crate::limits::MAX_PART_BYTES)?;

    let mut ct = format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">");
    ct.push_str("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"emf\" ContentType=\"image/x-emf\"/>");
    ct.push_str("<Override PartName=\"/visio/document.xml\" ContentType=\"application/vnd.ms-visio.drawing.main+xml\"/><Override PartName=\"/visio/pages/pages.xml\" ContentType=\"application/vnd.ms-visio.pages+xml\"/><Override PartName=\"/visio/windows.xml\" ContentType=\"application/vnd.ms-visio.windows+xml\"/>");
    for i in 0..pages.len() {
        let _ = write!(ct, "<Override PartName=\"/visio/pages/page{}.xml\" ContentType=\"application/vnd.ms-visio.page+xml\"/>", i + 1);
    }
    ct.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/></Types>");

    let root_rels = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/document\" Target=\"visio/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    );
    let doc_rels = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/windows\" Target=\"windows.xml\"/></Relationships>"
    );
    let info = doc.info.cleaned();
    let opt = |tag: &str, v: &str| if v.is_empty() { String::new() } else { format!("<{tag}>{}</{tag}>", esc(v)) };
    let core = format!(
        "{HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{}<dc:creator>{}</dc:creator>{}{}</cp:coreProperties>",
        opt("dc:title", &info.title),
        esc(if info.author.is_empty() { "Crosspatch" } else { &info.author }),
        opt("cp:keywords", &info.keywords),
        opt("dc:description", &info.description)
    );
    let app = format!("{HEAD}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Crosspatch</Application>{}</Properties>", opt("Company", &info.company));

    let mut pages_xml = format!("{HEAD}<Pages {NS}>");
    let mut pages_rels = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (i, p) in doc.pages.iter().enumerate() {
        let size = p.size() / PX_PER_INCH;
        // Visio's own background-page settings: a background page says so, and a page names its background by id.
        let back = if p.is_background { " Background=\"1\"".to_string() } else { String::new() }
            + &p.background_page.as_deref().and_then(|n| doc.pages.iter().position(|b| b.is_background && b.name == n)).filter(|b| !p.is_background && *b != i).map(|b| format!(" BackPage=\"{b}\"")).unwrap_or_default();
        let _ = write!(
            pages_xml,
            "<Page ID=\"{i}\" NameU=\"{0}\" Name=\"{0}\" ViewScale=\"-1\" ViewCenterX=\"{1}\" ViewCenterY=\"{2}\"{back}><PageSheet LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">",
            esc(&p.name),
            n(size.x / 2.0),
            n(size.y / 2.0)
        );
        cell(&mut pages_xml, "PageWidth", n(size.x));
        cell(&mut pages_xml, "PageHeight", n(size.y));
        cell(&mut pages_xml, "ShdwOffsetX", "0.125");
        cell(&mut pages_xml, "ShdwOffsetY", "-0.125");
        pages_xml.push_str("<Cell N=\"PageScale\" V=\"1\" U=\"IN_F\"/><Cell N=\"DrawingScale\" V=\"1\" U=\"IN_F\"/>");
        cell(&mut pages_xml, "DrawingSizeType", "0");
        cell(&mut pages_xml, "DrawingScaleType", "0");
        cell(&mut pages_xml, "InhibitSnap", "0");
        cell(&mut pages_xml, "PrintPageOrientation", if size.x > size.y { "2" } else { "1" });
        pages_xml.push_str("<Cell N=\"PageLockReplace\" V=\"0\" U=\"BOOL\"/><Cell N=\"PageLockDuplicate\" V=\"0\" U=\"BOOL\"/>");
        cell(&mut pages_xml, "ShdwType", "0");
        cell(&mut pages_xml, "DrawingResizeType", "0");
        if !p.layers.is_empty() {
            pages_xml.push_str("<Section N=\"Layer\">");
            for (ix, l) in p.layers.iter().enumerate() {
                let _ = write!(
                    pages_xml,
                    "<Row IX=\"{ix}\"><Cell N=\"Name\" V=\"{0}\"/><Cell N=\"NameUniv\" V=\"{0}\"/><Cell N=\"Visible\" V=\"{1}\"/><Cell N=\"Print\" V=\"{1}\"/><Cell N=\"Lock\" V=\"{2}\"/><Cell N=\"Active\" V=\"0\"/><Cell N=\"Glue\" V=\"1\"/><Cell N=\"Snap\" V=\"1\"/><Cell N=\"Color\" V=\"255\"/><Cell N=\"ColorTrans\" V=\"0\"/></Row>",
                    esc(&l.name),
                    l.visible as u8,
                    l.locked as u8
                );
            }
            pages_xml.push_str("</Section>");
        }
        if let Some(json) = PageExtras::of(p).and_then(|ex| serde_json::to_string(&ex).ok()) {
            let _ = write!(pages_xml, "<Section N=\"User\"><Row N=\"dsExtras\"><Cell N=\"Value\" V=\"{}\" U=\"STR\"/><Cell N=\"Prompt\" V=\"\"/></Row></Section>", esc(&json));
        }
        let _ = write!(pages_xml, "</PageSheet><Rel r:id=\"rId{}\"/></Page>", i + 1);
        let _ = write!(pages_rels, "<Relationship Id=\"rId{0}\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/page\" Target=\"page{0}.xml\"/>", i + 1);
    }
    pages_xml.push_str("</Pages>");
    pages_rels.push_str("</Relationships>");

    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::<u8>::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let put = |z: &mut zip::ZipWriter<std::io::Cursor<Vec<u8>>>, name: &str, data: &[u8]| -> Result<(), String> {
        z.start_file(name, opts).map_err(|e| e.to_string())?;
        z.write_all(data).map_err(|e| e.to_string())
    };
    put(&mut z, "[Content_Types].xml", ct.as_bytes())?;
    put(&mut z, "_rels/.rels", root_rels.as_bytes())?;
    put(&mut z, "docProps/core.xml", core.as_bytes())?;
    put(&mut z, "docProps/app.xml", app.as_bytes())?;
    put(&mut z, "visio/document.xml", document_xml().as_bytes())?;
    put(&mut z, "visio/windows.xml", WINDOWS_XML.as_bytes())?;
    put(&mut z, "visio/_rels/document.xml.rels", doc_rels.as_bytes())?;
    put(&mut z, "visio/pages/pages.xml", pages_xml.as_bytes())?;
    put(&mut z, "visio/pages/_rels/pages.xml.rels", pages_rels.as_bytes())?;
    for (i, p) in pages.iter().enumerate() {
        put(&mut z, &format!("visio/pages/page{}.xml", i + 1), p.xml.as_bytes())?;
        if !p.rels.is_empty() {
            let mut r = format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
            for (id, file) in &p.rels {
                let _ = write!(r, "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{file}\"/>");
            }
            r.push_str("</Relationships>");
            put(&mut z, &format!("visio/pages/_rels/page{}.xml.rels", i + 1), r.as_bytes())?;
        }
    }
    for (name, bytes) in &media.files {
        put(&mut z, &format!("visio/media/{name}"), bytes)?;
    }
    let bytes = z.finish().map_err(|e| e.to_string())?.into_inner();
    // Everything is made before the file is touched, and what was made is checked to be a readable archive.
    zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(|e| format!("the drawing could not be put together: {e}"))?;
    crate::privacy::write_replacing(path, &bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn sample_round_trips_and_parts_are_valid_xml() {
        let dir = std::env::temp_dir().join("ds_vsdx_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("sample.vsdx");
        let doc = Document::sample();
        write(&doc, &path).unwrap();

        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        for i in 0..z.len() {
            let mut e = z.by_index(i).unwrap();
            let name = e.name().unwrap().to_string();
            if name.ends_with(".xml") || name.ends_with(".rels") {
                let mut s = String::new();
                e.read_to_string(&mut s).unwrap();
                roxmltree::Document::parse(&s).unwrap_or_else(|err| panic!("{name}: {err}"));
            }
        }

        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let (a, b) = (&doc.pages[0], &back.pages[0]);
        assert_eq!(a.shapes.len(), b.shapes.len());
        assert_eq!(a.connectors.len(), b.connectors.len());
        for (x, y) in a.shapes.iter().zip(&b.shapes) {
            assert_eq!(x.kind, y.kind, "kind");
            assert_eq!(x.text, y.text);
            assert!((x.center - y.center).length() < 0.5, "{:?} vs {:?}", x.center, y.center);
            assert!((x.size - y.size).length() < 0.5);
            assert_eq!(x.style.fill.to_srgba_unmultiplied()[..3], y.style.fill.to_srgba_unmultiplied()[..3]);
        }
        let glued = b.connectors.iter().filter(|c| !matches!(c.from, End::Free(_)) && !matches!(c.to, End::Free(_))).count();
        assert_eq!(glued, a.connectors.len(), "all connectors stay glued");
        assert_eq!(b.connectors.iter().filter(|c| c.text == "Yes").count(), 1);
    }

    fn put(z: &mut zip::ZipWriter<std::fs::File>, name: &str, data: &str) {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }

    /// A Visio-style file: an instance of a grouped master, a rectangle with a style, and a glued connector.
    #[test]
    fn reads_masters_groups_and_connects() {
        let dir = std::env::temp_dir().join("ds_vsdx_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("masters.vssx");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let rel = |id: &str, t: &str, target: &str| format!("<Relationship Id=\"{id}\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/{t}\" Target=\"{target}\"/>");
        let rels = |inner: String| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{inner}</Relationships>");
        put(&mut z, "_rels/.rels", &rels(rel("rId1", "document", "visio/document.xml")));
        put(&mut z, "visio/document.xml", &format!("<VisioDocument {NS}><StyleSheets><StyleSheet ID=\"3\"><Cell N=\"FillForegnd\" V=\"#00ff00\"/><Cell N=\"LineColor\" V=\"2\"/></StyleSheet></StyleSheets></VisioDocument>"));
        put(&mut z, "visio/_rels/document.xml.rels", &rels(format!("{}{}", rel("rId1", "pages", "pages/pages.xml"), rel("rId2", "masters", "masters/masters.xml"))));
        put(&mut z, "visio/masters/masters.xml", &format!("<Masters {NS}><Master ID=\"2\" NameU=\"Router\"><Rel r:id=\"rId1\"/></Master></Masters>"));
        put(&mut z, "visio/masters/_rels/masters.xml.rels", &rels(rel("rId1", "master", "master1.xml")));
        put(
            &mut z,
            "visio/masters/master1.xml",
            &format!(
                "<MasterContents {NS}><Shapes><Shape ID=\"5\" Type=\"Group\"><Cell N=\"PinX\" V=\"0.5\"/><Cell N=\"PinY\" V=\"0.5\"/><Cell N=\"Width\" V=\"1\"/><Cell N=\"Height\" V=\"1\"/><Shapes>\
                 <Shape ID=\"6\" Type=\"Shape\"><Cell N=\"PinX\" V=\"0.5\"/><Cell N=\"PinY\" V=\"0.5\"/><Cell N=\"Width\" V=\"1\"/><Cell N=\"Height\" V=\"1\"/><Cell N=\"FillForegnd\" V=\"#0000ff\"/>\
                 <Section N=\"Geometry\" IX=\"0\"><Row T=\"Ellipse\" IX=\"1\"><Cell N=\"X\" V=\"0.5\"/><Cell N=\"Y\" V=\"0.5\"/><Cell N=\"A\" V=\"1\"/><Cell N=\"B\" V=\"0.5\"/><Cell N=\"C\" V=\"0.5\"/><Cell N=\"D\" V=\"1\"/></Row></Section></Shape>\
                 <Shape ID=\"7\" Type=\"Shape\"><Cell N=\"PinX\" V=\"0.5\"/><Cell N=\"PinY\" V=\"0.5\"/><Cell N=\"Width\" V=\"0.4\"/><Cell N=\"Height\" V=\"0.4\"/><Cell N=\"FillForegnd\" V=\"#ffffff\"/>\
                 <Section N=\"Geometry\" IX=\"0\"><Row T=\"MoveTo\" IX=\"1\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"0\"/></Row><Row T=\"LineTo\" IX=\"2\"><Cell N=\"X\" V=\"0.4\"/><Cell N=\"Y\" V=\"0.2\"/></Row><Row T=\"LineTo\" IX=\"3\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"0.4\"/></Row><Row T=\"LineTo\" IX=\"4\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"0\"/></Row></Section></Shape>\
                 </Shapes></Shape></Shapes></MasterContents>"
            ),
        );
        put(&mut z, "visio/pages/pages.xml", &format!("<Pages {NS}><Page ID=\"0\" Name=\"Network\"><PageSheet><Cell N=\"PageWidth\" V=\"8.5\"/><Cell N=\"PageHeight\" V=\"11\"/></PageSheet><Rel r:id=\"rId1\"/></Page></Pages>"));
        put(&mut z, "visio/pages/_rels/pages.xml.rels", &rels(rel("rId1", "page", "page1.xml")));
        put(
            &mut z,
            "visio/pages/page1.xml",
            &format!(
                "<PageContents {NS}><Shapes>\
                 <Shape ID=\"1\" Master=\"2\"><Cell N=\"PinX\" V=\"2\"/><Cell N=\"PinY\" V=\"9\"/><Text>Core router</Text></Shape>\
                 <Shape ID=\"2\" FillStyle=\"3\" LineStyle=\"3\"><Cell N=\"PinX\" V=\"2\"/><Cell N=\"PinY\" V=\"6\"/><Cell N=\"Width\" V=\"2\"/><Cell N=\"Height\" V=\"1\"/>\
                 <Section N=\"Geometry\" IX=\"0\"><Row T=\"RelMoveTo\" IX=\"1\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"0\"/></Row><Row T=\"RelLineTo\" IX=\"2\"><Cell N=\"X\" V=\"1\"/><Cell N=\"Y\" V=\"0\"/></Row><Row T=\"RelLineTo\" IX=\"3\"><Cell N=\"X\" V=\"1\"/><Cell N=\"Y\" V=\"1\"/></Row><Row T=\"RelLineTo\" IX=\"4\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"1\"/></Row><Row T=\"RelLineTo\" IX=\"5\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"0\"/></Row></Section>\
                 <Text>Switch <cp IX=\"0\"/>A</Text></Shape>\
                 <Shape ID=\"3\"><Cell N=\"BeginX\" V=\"2\"/><Cell N=\"BeginY\" V=\"8.5\"/><Cell N=\"EndX\" V=\"2\"/><Cell N=\"EndY\" V=\"6.5\"/><Cell N=\"EndArrow\" V=\"4\"/></Shape>\
                 </Shapes><Connects><Connect FromSheet=\"3\" FromCell=\"BeginX\" ToSheet=\"1\" ToCell=\"PinX\"/><Connect FromSheet=\"3\" FromCell=\"EndX\" ToSheet=\"2\" ToCell=\"Connections.X1\"/></Connects></PageContents>"
            ),
        );
        z.finish().unwrap();

        let v = crate::vsdx_read::read(&path).unwrap();
        let page = &v.doc.pages[0];
        assert_eq!(page.name, "Network");
        assert_eq!(page.shapes.len(), 2);
        let router = &page.shapes[0];
        assert_eq!(router.kind, ShapeKind::Custom);
        assert_eq!(router.paths.len(), 2, "group flattened into two colored paths");
        assert_eq!(router.paths[0].fill_color, Some(Color32::from_rgb(0, 0, 255)));
        assert_eq!(router.text, "Core router");
        assert!((router.size.x - 96.0).abs() < 0.1);
        assert!((router.center.x - 192.0).abs() < 0.1 && (router.center.y - 192.0).abs() < 0.1, "{:?}", router.center);
        let sw = &page.shapes[1];
        assert_eq!(sw.kind, ShapeKind::Rectangle, "plain box becomes a rectangle");
        assert_eq!(sw.text, "Switch A");
        assert_eq!(sw.style.fill, Color32::from_rgb(0, 255, 0), "fill from style sheet");
        assert_eq!(sw.style.line, Color32::from_rgb(255, 0, 0), "palette color index");
        assert_eq!(page.connectors.len(), 1);
        let c = &page.connectors[0];
        assert!(matches!(c.from, End::Shape { .. }) && matches!(c.to, End::Point { idx: 0, .. }), "{:?} {:?}", c.from, c.to);
        assert_eq!(c.end_arrow, ArrowHead::Filled);
        assert_eq!(v.masters.len(), 1);
        assert_eq!(v.masters[0].name, "Router");
        assert_eq!(v.masters[0].shape.paths.len(), 2);
    }
}

#[cfg(test)]
mod data_tests {
    use super::*;

    #[test]
    fn shape_data_and_layers_round_trip() {
        let mut doc = Document::sample();
        let page = &mut doc.pages[0];
        page.layers.push(Layer { id: 1, name: "Core".into(), visible: true, locked: false });
        page.layers.push(Layer { id: 2, name: "Hidden notes".into(), visible: false, locked: true });
        page.shapes[0].data = vec![DataField { label: "IP Address".into(), value: "10.0.0.1".into() }, DataField { label: "Hostname".into(), value: "core-sw1".into() }];
        page.shapes[0].layer = Some(1);
        page.shapes[1].layer = Some(2);
        page.connectors[0].layer = Some(2);
        let path = std::env::temp_dir().join("ds_data_test.vsdx");
        write(&doc, &path).unwrap();
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let p = &back.pages[0];
        assert_eq!(p.layers.len(), 2);
        assert_eq!(p.layers[1].name, "Hidden notes");
        assert!(!p.layers[1].visible && p.layers[1].locked);
        assert_eq!(p.shapes[0].data, doc.pages[0].shapes[0].data);
        assert_eq!(p.shapes[0].layer, Some(1));
        assert_eq!(p.shapes[1].layer, Some(2));
        assert_eq!(p.connectors[0].layer, Some(2));
    }

    #[test]
    fn a_page_too_big_to_open_again_is_refused_when_saving() {
        let big = PageOut { xml: "x".repeat(2_000_000), rels: Vec::new() };
        let small = PageOut { xml: "x".repeat(10), rels: Vec::new() };
        assert!(check_part_sizes(&[small, big], 1024 * 1024).unwrap_err().contains("page 2 is too big to save as a Visio file"));
        assert!(check_part_sizes(&[PageOut { xml: "x".repeat(10), rels: Vec::new() }], 1024 * 1024).is_ok());
    }
}
