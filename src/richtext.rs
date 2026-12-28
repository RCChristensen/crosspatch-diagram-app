// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Rich text in labels: bold, italic, underline, strike-through, typewriter lettering, color and size on
//! any part of a label, plus bullets and line spacing for the whole label. Each shape keeps one `CharStyle`
//! per character of its text. Editing keeps them lined up (characters typed take the look of the one before
//! them), and the screen, the picture exports (PNG, SVG), PDF, draw.io and the .diagram file show them (the PDF draws each styled piece in the
//! Helvetica family or Courier, with its color, size, underline and strike-through). Visio files get the runs as Character rows (bold, italic, underline,
//! strike-through, color, size, script, typewriter lettering), line spacing, bullets and indent; numbered lists
//! stay plain there. The exact formatting is also kept hidden so Crosspatch restores it when the file is reopened here.

use crate::model::*;
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, text::{LayoutJob, TextFormat}};

/// Most characters a label keeps formatting for (a longer label is shown plain).
pub const MAX_RICH_CHARS: usize = 20_000;

/// The styles after the text changed from `old` to `new` (the changed stretch is found from both ends). Characters
/// that were typed take the style of the character before them.
pub fn reconcile(old: &str, new: &str, rich: &[CharStyle]) -> Vec<CharStyle> {
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let styles: Vec<CharStyle> = if rich.len() == o.len() { rich.to_vec() } else { vec![CharStyle::default(); o.len()] };
    let mut p = 0;
    while p < o.len() && p < n.len() && o[p] == n[p] {
        p += 1;
    }
    let mut s = 0;
    while s < o.len() - p && s < n.len() - p && o[o.len() - 1 - s] == n[n.len() - 1 - s] {
        s += 1;
    }
    let inherit = if p > 0 { styles[p - 1] } else { styles.get(p).copied().unwrap_or_default() };
    let mut out: Vec<CharStyle> = styles[..p].to_vec();
    out.extend(std::iter::repeat_n(inherit, n.len() - p - s));
    out.extend_from_slice(&styles[o.len() - s..]);
    normalize(out)
}

/// Plain labels keep no styles at all.
pub fn normalize(v: Vec<CharStyle>) -> Vec<CharStyle> {
    if v.iter().all(CharStyle::is_plain) { Vec::new() } else { v }
}

/// Change the style of characters `from..to` (character positions). `text_len` is the label's length in characters.
pub fn apply(rich: &mut Vec<CharStyle>, text_len: usize, from: usize, to: usize, f: impl Fn(&mut CharStyle)) {
    if text_len > MAX_RICH_CHARS {
        return;
    }
    if rich.len() != text_len {
        *rich = vec![CharStyle::default(); text_len];
    }
    for st in rich.iter_mut().take(to.min(text_len)).skip(from.min(text_len)) {
        f(st);
    }
    *rich = normalize(std::mem::take(rich));
}

/// Is every character in `from..to` styled so that `get` is true? (For showing a button as pressed.)
pub fn all(rich: &[CharStyle], text_len: usize, from: usize, to: usize, get: impl Fn(&CharStyle) -> bool) -> bool {
    if from >= to || rich.len() != text_len {
        return false;
    }
    rich[from.min(text_len)..to.min(text_len)].iter().all(get)
}

/// Consecutive characters with the same style, as (text, style). A label whose styles don't fit is one plain run.
pub fn runs(text: &str, rich: &[CharStyle]) -> Vec<(String, CharStyle)> {
    let chars: Vec<char> = text.chars().collect();
    if rich.len() != chars.len() {
        return vec![(text.to_string(), CharStyle::default())];
    }
    let mut out: Vec<(String, CharStyle)> = Vec::new();
    for (c, st) in chars.into_iter().zip(rich) {
        match out.last_mut() {
            Some((t, s)) if s == st => t.push(c),
            _ => out.push((c.to_string(), *st)),
        }
    }
    out
}

/// Does this shape's label have any formatting beyond the shape's own style?
pub fn is_rich(s: &Shape) -> bool {
    (s.rich.len() == s.text.chars().count() && s.rich.iter().any(|c| !c.is_plain())) || s.bullets || s.numbered || s.indent > 0 || s.line_spacing > 0.0 || advanced(s)
}

pub fn spacing(s: &Shape) -> f32 {
    if s.line_spacing > 0.0 { s.line_spacing.clamp(0.5, 4.0) } else { 1.0 }
}

pub fn run_bold(base: &Style, c: &CharStyle) -> bool {
    base.bold || c.bold
}

pub fn run_size(base: &Style, c: &CharStyle) -> f32 {
    let size = c.size.filter(|s| s.is_finite() && *s >= 1.0).unwrap_or(base.font_size).min(400.0);
    if c.script != 0 { size * 0.65 } else { size }
}

/// Which runs a pass draws: all of them, or only the bold ones (drawn a second time, a hair to the side, to fake bold).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    All,
    BoldOnly,
}

/// The bullets a label can have: a dot, a dash, a chevron, a star. (All four are in the PDF fonts' own character set.)
pub const BULLETS: [char; 4] = ['\u{2022}', '\u{2013}', '\u{203A}', '*'];

pub fn bullet_char(style: u8) -> char {
    BULLETS.get(style as usize).copied().unwrap_or(BULLETS[0])
}

/// Lists and margins of a whole label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub bullets: bool,
    /// Which bullet (an index into `BULLETS`).
    pub style: u8,
    pub numbered: bool,
    pub indent: u8,
}

/// How far one indent step moves a label in, in page pixels.
pub const INDENT_PX: f32 = 14.0;
/// Most indent steps.
pub const MAX_INDENT: u8 = 8;

impl Marks {
    pub fn of(s: &Shape) -> Marks {
        Marks { bullets: s.bullets && !s.numbered, style: s.bullet_style, numbered: s.numbered, indent: s.indent.min(MAX_INDENT) }
    }

    /// What goes in front of the `n`th (counting from 1) non-empty line: "\u{2022} " or "3. ".
    pub fn lead(&self, n: usize) -> Option<String> {
        if self.numbered {
            Some(format!("{n}. "))
        } else if self.bullets {
            Some(format!("{} ", bullet_char(self.style)))
        } else {
            None
        }
    }
}

/// The text area of a label moved in from the left by its indent.
pub fn indent_rect(s: &Shape, tr: eframe::egui::Rect) -> eframe::egui::Rect {
    let by = (s.indent.min(MAX_INDENT) as f32 * INDENT_PX).min((tr.width() - 8.0).max(0.0));
    eframe::egui::Rect::from_min_max(eframe::egui::pos2(tr.min.x + by, tr.min.y), tr.max)
}

/// A tab is a wide space (four em spaces); the characters of a label keep their styles one to one.
const TAB: &str = "\u{2003}\u{2003}\u{2003}\u{2003}";

/// The label as an egui layout job, with a bullet or number in front of every non-empty line when `marks` says so.
#[allow(clippy::too_many_arguments)] // a plain list of numbers and flags that belong together only in this one call; grouping them into a struct would only move the same list elsewhere
pub fn layout_job(text: &str, rich: &[CharStyle], base: &Style, spacing: f32, marks: Marks, zoom: f32, wrap: f32, color: Color32, pass: Pass) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    job.halign = match base.align {
        HAlign::Left => egui::Align::LEFT,
        HAlign::Center => egui::Align::Center,
        HAlign::Right => egui::Align::RIGHT,
    };
    let fits = rich.len() == text.chars().count();
    let push = |job: &mut LayoutJob, piece: &str, st: &CharStyle| {
        if piece.is_empty() {
            return;
        }
        let size = crate::limits::font_px(run_size(base, st), zoom);
        let visible = pass == Pass::All || run_bold(base, st);
        let ink = if visible { st.color.map(|c| c.gamma_multiply(color.a() as f32 / 255.0)).unwrap_or(color) } else { Color32::TRANSPARENT };
        let mut f = TextFormat::simple(FontId::new(size, if st.mono { FontFamily::Monospace } else { crate::fonts::family(base.font) }), ink);
        f.italics = base.italic || st.italic;
        // Superscript sits at the top of the line, subscript at the bottom.
        if st.script > 0 {
            f.valign = egui::Align::TOP;
        }
        if st.underline && visible {
            f.underline = Stroke::new((size / 14.0).max(0.8), ink);
        }
        if st.strike && visible {
            f.strikethrough = Stroke::new((size / 14.0).max(0.8), ink);
        }
        if spacing != 1.0 {
            f.line_height = Some(size * 1.2 * spacing);
        }
        job.append(piece, 0.0, f);
    };
    // Pieces of one style, with the bullet or number in front of each non-empty line.
    let mut pieces: Vec<(String, CharStyle, bool)> = Vec::new();
    let mut first_in_line = true;
    let mut line_no = 0;
    for (c, ch) in text.chars().enumerate() {
        let st = if fits { rich[c] } else { CharStyle::default() };
        if first_in_line && ch != '\n' {
            line_no += 1;
            if let Some(lead) = marks.lead(line_no) {
                pieces.push((lead, CharStyle { color: st.color, size: st.size, ..CharStyle::default() }, true));
            }
        }
        first_in_line = ch == '\n';
        let add = if ch == '\t' { TAB.to_string() } else { ch.to_string() };
        match pieces.last_mut() {
            Some((t, s, lead)) if *s == st && !*lead => t.push_str(&add),
            _ => pieces.push((add, st, false)),
        }
    }
    for (t, st, _) in &pieces {
        push(&mut job, t, st);
    }
    job
}

/// A piece of a wrapped line for the picture exports.
pub type Piece = (String, CharStyle);

/// The label wrapped to `width` page pixels, as lines of styled pieces (metrics are the exporters' own, per run).
pub fn wrap_lines(text: &str, rich: &[CharStyle], base: &Style, marks: Marks, width: f32) -> Vec<Vec<Piece>> {
    // The characters with their styles, a tab being four wide spaces.
    let raw: Vec<char> = text.chars().collect();
    let fits = rich.len() == raw.len();
    let mut chars: Vec<(char, CharStyle)> = Vec::new();
    for (i, c) in raw.iter().enumerate() {
        let st = if fits { rich[i] } else { CharStyle::default() };
        if *c == '\t' {
            chars.extend(std::iter::repeat_n(('\u{2003}', st), 4));
        } else {
            chars.push((*c, st));
        }
    }
    let measure = |c: char, st: &CharStyle| crate::pdf::text_w(&c.to_string(), run_size(base, st), run_bold(base, st)) * if st.mono { 1.1 } else { 1.0 } * if c == '\u{2003}' { 1.6 } else { 1.0 };
    let mut lines: Vec<Vec<(char, CharStyle)>> = Vec::new();
    let mut i = 0;
    let mut line_no = 0;
    while i <= chars.len() {
        // One paragraph: up to the next newline.
        let end = chars[i..].iter().position(|(c, _)| *c == '\n').map_or(chars.len(), |p| i + p);
        let para: Vec<(char, CharStyle)> = chars[i..end].to_vec();
        let mut line: Vec<(char, CharStyle)> = Vec::new();
        let mut w = 0.0f32;
        let mut lead_len = 0;
        if !para.is_empty() {
            line_no += 1;
            if let Some(lead) = marks.lead(line_no) {
                let b = CharStyle { color: para[0].1.color, size: para[0].1.size, ..CharStyle::default() };
                for ch in lead.chars() {
                    w += measure(ch, &b);
                    line.push((ch, b));
                    lead_len += 1;
                }
            }
        }
        // Words, each with the space that follows it.
        let mut k = 0;
        while k < para.len() {
            let stop = para[k..].iter().position(|(c, _)| *c == ' ').map_or(para.len(), |p| k + p + 1);
            let word = &para[k..stop];
            let ww: f32 = word.iter().map(|(c, s)| measure(*c, s)).sum();
            let visible_w = ww - word.last().filter(|(c, _)| *c == ' ').map_or(0.0, |(c, s)| measure(*c, s));
            if !line.is_empty() && w + visible_w > width && line.iter().any(|(c, _)| *c != ' ') && line.len() > lead_len {
                lines.push(std::mem::take(&mut line));
                w = 0.0;
                lead_len = 0;
            }
            line.extend_from_slice(word);
            w += ww;
            k = stop;
        }
        lines.push(line);
        if end >= chars.len() {
            break;
        }
        i = end + 1;
    }
    lines
        .into_iter()
        .map(|l| {
            // A line's trailing space is the wrap point, not text.
            let mut l = l;
            while l.last().is_some_and(|(c, _)| *c == ' ') && l.len() > 1 {
                l.pop();
            }
            let mut out: Vec<Piece> = Vec::new();
            for (c, st) in l {
                match out.last_mut() {
                    Some((t, s)) if *s == st => t.push(c),
                    _ => out.push((c.to_string(), st)),
                }
            }
            out
        })
        .collect()
}

// ---------------------------------------------------------------- Tab stops, columns, hanging indents and the movable text block

/// The distance between tab stops when none are set (and past the last one that is), in page pixels.
pub const DEFAULT_TAB: f32 = 56.0;
/// The space between columns of text.
pub const COLUMN_GAP: f32 = 16.0;
pub const MAX_COLUMNS: u8 = 4;
pub const MAX_TABS: usize = 12;

/// The most space above or below a paragraph, in page pixels.
pub const MAX_PARA_SPACE: f32 = 100.0;

/// A paragraph spacing from anywhere (a typed number, a file): finite, never negative, at most `MAX_PARA_SPACE`. Anything else is none.
pub fn clean_para(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, MAX_PARA_SPACE) } else { 0.0 }
}

/// Does this label need the full layout (tab stops, columns, a hanging indent, space around paragraphs, or a text block moved or turned)? The plain and rich paths do the rest.
pub fn advanced(s: &Shape) -> bool {
    !s.tabs.is_empty() || s.columns > 1 || s.hang > 0 || clean_para(s.space_before) > 0.0 || clean_para(s.space_after) > 0.0 || s.block.is_some_and(|b| !b.is_none())
}

/// Characters with their styles, and where on the line they start: one run of a line before it is turned into styled pieces.
type Run = (f32, Vec<(char, CharStyle)>);

/// A run of text on one line: where it starts (page pixels from the left of the text area, columns and alignment included) and its styled pieces.
#[derive(Clone, Debug)]
pub struct Seg {
    pub x: f32,
    pub pieces: Vec<Piece>,
}

/// One line of a laid-out label: its top and height within its column (a column starts at 0), and its runs (a tab starts a new one).
#[derive(Clone, Debug)]
pub struct AdvLine {
    pub y: f32,
    pub h: f32,
    pub segs: Vec<Seg>,
}

#[derive(Clone, Debug, Default)]
pub struct Advanced {
    pub lines: Vec<AdvLine>,
    /// The height of the tallest column.
    pub height: f32,
}

/// The tab stops of a label, cleaned: finite, above zero, in order, at most `MAX_TABS`.
pub fn clean_tabs(tabs: &[f32]) -> Vec<f32> {
    let mut v: Vec<f32> = tabs.iter().copied().filter(|t| t.is_finite() && *t > 0.5 && *t < 5000.0).collect();
    v.sort_by(f32::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    v.truncate(MAX_TABS);
    v
}

/// Where a tab from `x` ends up: the next stop to the right, or past the last stop (or with none set) the next multiple of the default width.
pub fn next_tab_stop(stops: &[f32], x: f32) -> f32 {
    if let Some(s) = stops.iter().find(|s| **s > x + 0.5) {
        return *s;
    }
    let last = stops.last().copied().unwrap_or(0.0);
    last + (((x - last) / DEFAULT_TAB).floor() + 1.0) * DEFAULT_TAB
}

fn pieces_of(chars: &[(char, CharStyle)]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for (c, st) in chars {
        match out.last_mut() {
            Some((t, s)) if s == st => t.push(*c),
            _ => out.push((c.to_string(), *st)),
        }
    }
    out
}

/// The label laid out with tab stops, columns, a hanging indent and space around paragraphs (`para` is the space above and below each paragraph, in page pixels): wrapped to the width given, a tab moving to its next stop, a bullet hanging out to the left of
/// the text when `hang` is set, and the lines poured into `columns` columns of equal width. `measure` is each backend's own width of a character at its size.
#[allow(clippy::too_many_arguments)] // the label, its look, its list marks, its tabs, columns and hang, its spacing and width, and the ruler: one call, one layout
pub fn layout_advanced(text: &str, rich: &[CharStyle], base: &Style, marks: Marks, tabs: &[f32], columns: u8, hang: u8, spacing: f32, para: (f32, f32), width: f32, measure: &dyn Fn(char, &CharStyle) -> f32) -> Advanced {
    let raw: Vec<char> = text.chars().collect();
    let fits = rich.len() == raw.len();
    let chars: Vec<(char, CharStyle)> = raw.iter().enumerate().map(|(i, c)| (*c, if fits { rich[i] } else { CharStyle::default() })).collect();
    let stops = clean_tabs(tabs);
    let cols = columns.clamp(1, MAX_COLUMNS) as usize;
    let col_w = ((width - COLUMN_GAP * (cols as f32 - 1.0)) / cols as f32).max(24.0);
    let hang_px = (hang.min(MAX_INDENT) as f32 * INDENT_PX).min((col_w - 24.0).max(0.0));
    let w_of = |chs: &[(char, CharStyle)]| -> f32 { chs.iter().map(|(c, s)| measure(*c, s)).sum() };
    let (before, after) = (clean_para(para.0), clean_para(para.1));
    // Visual lines, each a list of (start x, characters), and which paragraph each belongs to.
    let mut vlines: Vec<Vec<Run>> = Vec::new();
    let mut vpara: Vec<usize> = Vec::new();
    let mut para_no = 0;
    let mut i = 0;
    let mut line_no = 0;
    while i <= chars.len() {
        let end = chars[i..].iter().position(|(c, _)| *c == '\n').map_or(chars.len(), |p| i + p);
        let para = &chars[i..end];
        let mut line: Vec<(f32, Vec<(char, CharStyle)>)> = Vec::new();
        let mut x = 0.0f32;
        let mut has_text = false;
        if !para.is_empty() {
            line_no += 1;
            if let Some(lead) = marks.lead(line_no) {
                let b = CharStyle { color: para[0].1.color, size: para[0].1.size, ..CharStyle::default() };
                let lead_chars: Vec<(char, CharStyle)> = lead.chars().map(|c| (c, b)).collect();
                x += w_of(&lead_chars);
                line.push((0.0, lead_chars));
                // The text starts where the hanging indent puts it, and the bullet hangs out to the left.
                if hang_px > x {
                    x = hang_px;
                }
                line.push((x, Vec::new()));
            }
        }
        let mut k = 0;
        while k < para.len() {
            if para[k].0 == '\t' {
                let stop = next_tab_stop(&stops, x);
                if stop + 8.0 > col_w && has_text {
                    vlines.push(std::mem::take(&mut line));
                    x = hang_px;
                    line.push((x, Vec::new()));
                    has_text = false;
                } else {
                    x = stop;
                    line.push((x, Vec::new()));
                }
                k += 1;
                continue;
            }
            let stop_at = para[k..].iter().position(|(c, _)| *c == ' ' || *c == '\t').map_or(para.len(), |p| if para[k + p].0 == ' ' { k + p + 1 } else { k + p });
            let word = &para[k..stop_at.max(k + 1)];
            let ww = w_of(word);
            let visible = ww - word.last().filter(|(c, _)| *c == ' ').map_or(0.0, |(c, s)| measure(*c, s));
            if has_text && x + visible > col_w {
                vlines.push(std::mem::take(&mut line));
                x = hang_px;
                line.push((x, Vec::new()));
                has_text = false;
            }
            if line.is_empty() {
                line.push((x, Vec::new()));
            }
            line.last_mut().expect("a segment was just made").1.extend_from_slice(word);
            if word.iter().any(|(c, _)| *c != ' ') {
                has_text = true;
            }
            x += ww;
            k += word.len();
        }
        vlines.push(line);
        vpara.resize(vlines.len(), para_no);
        para_no += 1;
        if end >= chars.len() {
            break;
        }
        i = end + 1;
    }
    // Heights and the x each run starts at (alignment, for lines with a single run), then pour the lines into columns.
    let n = vlines.len();
    let per = n.div_ceil(cols).max(1);
    let mut lines: Vec<AdvLine> = Vec::new();
    let mut col_y = vec![0.0f32; cols];
    for (idx, vl) in vlines.into_iter().enumerate() {
        let mut segs: Vec<(f32, Vec<(char, CharStyle)>)> = vl.into_iter().filter(|(_, c)| !c.is_empty()).collect();
        // A line's trailing space is the wrap point, not text.
        if let Some((_, last)) = segs.last_mut() {
            while last.len() > 1 && last.last().is_some_and(|(c, _)| *c == ' ') {
                last.pop();
            }
        }
        let size = segs.iter().flat_map(|(_, c)| c.iter().map(|(_, s)| run_size(base, s))).fold(base.font_size, f32::max);
        let h = size * 1.25 * spacing;
        let col = (idx / per).min(cols - 1);
        let shift = if segs.len() == 1 && hang == 0 {
            let lw = segs[0].0 + w_of(&segs[0].1);
            match base.align {
                HAlign::Left => 0.0,
                HAlign::Center => ((col_w - lw) / 2.0).max(0.0),
                HAlign::Right => (col_w - lw).max(0.0),
            }
        } else {
            0.0
        };
        let col_x = col as f32 * (col_w + COLUMN_GAP);
        // Space above a paragraph (not at the top of a column) and below it (not after the last line of the label).
        let first_of_para = idx == 0 || vpara[idx - 1] != vpara[idx];
        let last_of_para = idx + 1 == n || vpara[idx + 1] != vpara[idx];
        let gap_above = if first_of_para && col_y[col] > 0.0 { before } else { 0.0 };
        let gap_below = if last_of_para && idx + 1 < n { after } else { 0.0 };
        lines.push(AdvLine { y: col_y[col] + gap_above, h, segs: segs.into_iter().map(|(sx, c)| Seg { x: col_x + sx + shift, pieces: pieces_of(&c) }).collect() });
        col_y[col] += gap_above + h + gap_below;
    }
    Advanced { lines, height: col_y.iter().copied().fold(0.0, f32::max) }
}

/// The ruler the picture exports and the PDF use for the width of a character (the same as `wrap_lines`).
pub fn export_measure(base: &Style) -> impl Fn(char, &CharStyle) -> f32 + '_ {
    move |c, st| crate::pdf::text_w(&c.to_string(), run_size(base, st), run_bold(base, st)) * if st.mono { 1.1 } else { 1.0 }
}

/// Where a point of the label's text area lands on the page, and how far the text there is turned (degrees): the text area of the shape, moved and turned by the
/// shape's text block when it has one. `shape_angle` is how far the shape turns its text (a label under its shape may stay upright). `local` is in the shape's
/// own coordinates, as `text_rect_local` gives them; `area` is that text area.
pub fn place(s: &Shape, shape_angle: f32, area: eframe::egui::Rect, local: eframe::egui::Pos2) -> (eframe::egui::Pos2, f32) {
    use eframe::egui::vec2;
    let rot = |deg: f32, v: eframe::egui::Vec2| {
        let (sn, cs) = deg.to_radians().sin_cos();
        vec2(v.x * cs - v.y * sn, v.x * sn + v.y * cs)
    };
    let block = s.block.map(TextBlock::sane).unwrap_or_default();
    let pivot = area.center();
    let at = s.center + rot(shape_angle, pivot.to_vec2() + vec2(block.dx, block.dy));
    let total = shape_angle + block.angle;
    (at + rot(total, local - pivot), total)
}

/// The label as HTML for draw.io: bold, italic, underline, strike-through, super/subscript, color, size and typewriter font in spans.
pub fn html(text: &str, rich: &[CharStyle], marks: Marks) -> String {
    let esc = |t: &str| crate::limits::xml_clean(t).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut out = String::new();
    for (t, st) in runs(text, rich) {
        let mut open = String::new();
        let mut close = String::new();
        for (on, tag) in [(st.bold, "b"), (st.italic, "i"), (st.underline, "u"), (st.strike, "s"), (st.script > 0, "sup"), (st.script < 0, "sub")] {
            if on {
                open += &format!("<{tag}>");
                close = format!("</{tag}>{close}");
            }
        }
        let mut css = String::new();
        if let Some(c) = st.color {
            css += &format!("color:#{:02X}{:02X}{:02X};", c.r(), c.g(), c.b());
        }
        if let Some(s) = st.size {
            css += &format!("font-size:{}px;", (s * 96.0 / 72.0).round());
        }
        if st.mono {
            css += "font-family:monospace;";
        }
        if !css.is_empty() {
            open += &format!("<span style=\"{css}\">");
            close = format!("</span>{close}");
        }
        let body = esc(&t).replace('\n', "<br>").replace('\t', "&emsp;&emsp;&emsp;&emsp;");
        out += &format!("{open}{body}{close}");
    }
    if marks.bullets || marks.numbered {
        let mut n = 0;
        out = out
            .split("<br>")
            .map(|l| {
                if l.is_empty() {
                    return String::new();
                }
                n += 1;
                format!("{}{l}", marks.lead(n).unwrap_or_default())
            })
            .collect::<Vec<_>>()
            .join("<br>");
    }
    if marks.indent > 0 {
        out = format!("<div style=\"margin-left:{}px;text-align:left\">{out}</div>", (marks.indent as f32 * INDENT_PX) as u32);
    }
    out
}

/// Underline or strike-through for the whole label of every selected shape (the Font group's U and S buttons).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LabelMark {
    Underline,
    Strike,
}

impl crate::app::App {
    fn marks_of(&self, mark: LabelMark) -> Vec<bool> {
        self.selected_shapes()
            .iter()
            .filter_map(|id| self.cur().shape(*id))
            .filter(|s| !s.text.is_empty())
            .map(|s| all(&s.rich, s.text.chars().count(), 0, s.text.chars().count(), |c| if mark == LabelMark::Underline { c.underline } else { c.strike }))
            .collect()
    }

    /// Is every selected shape's whole label marked? (For showing the button pressed.)
    pub fn label_marked(&self, mark: LabelMark) -> bool {
        let v = self.marks_of(mark);
        !v.is_empty() && v.iter().all(|b| *b)
    }

    /// Turn the mark on for every selected label, or off if they all already have it.
    pub fn toggle_label_mark(&mut self, mark: LabelMark) {
        let on = !self.label_marked(mark);
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id).filter(|s| !s.text.is_empty() && !s.lock.text) {
                let n = s.text.chars().count();
                apply(&mut s.rich, n, 0, n, |c| match mark {
                    LabelMark::Underline => c.underline = on,
                    LabelMark::Strike => c.strike = on,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Sel;

    fn bold() -> CharStyle {
        CharStyle { bold: true, ..CharStyle::default() }
    }

    #[test]
    fn underline_and_strike_buttons_mark_whole_labels_and_toggle() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let a = h.app.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(200.0, 200.0));
        let b = h.app.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(400.0, 200.0));
        h.app.cur_mut().shape_mut(a).unwrap().text = "One".into();
        h.app.cur_mut().shape_mut(b).unwrap().text = "Two words".into();
        h.app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        assert!(!h.app.label_marked(LabelMark::Underline));
        h.app.toggle_label_mark(LabelMark::Underline);
        assert!(h.app.label_marked(LabelMark::Underline) && !h.app.label_marked(LabelMark::Strike));
        assert!(h.app.cur().shape(b).unwrap().rich.iter().all(|c| c.underline) && h.app.cur().shape(b).unwrap().rich.len() == 9);
        h.app.toggle_label_mark(LabelMark::Strike);
        let s = h.app.cur().shape(a).unwrap();
        assert!(s.rich.iter().all(|c| c.underline && c.strike));
        // One shape already marked: the first click marks the other, the next clears both.
        h.app.toggle_label_mark(LabelMark::Strike);
        assert!(h.app.cur().shape(a).unwrap().rich.iter().all(|c| c.underline && !c.strike));
        h.app.toggle_label_mark(LabelMark::Underline);
        assert!(h.app.cur().shape(a).unwrap().rich.is_empty(), "nothing special left: no styles kept");
        // It shows in the picture, and one Undo takes it back.
        h.app.toggle_label_mark(LabelMark::Underline);
        assert!(crate::export::page_to_svg(h.app.cur(), &Default::default()).contains("text-decoration=\"underline\""));
        h.app.do_undo();
        assert!(!h.app.label_marked(LabelMark::Underline));
    }

    #[test]
    fn typing_inside_formatted_text_takes_the_look_around_it_and_deleting_keeps_the_rest() {
        let rich = vec![bold(), bold(), CharStyle::default(), CharStyle::default()];
        // "abcd" (ab bold) -> "abXcd": X is typed after a bold b, so it is bold.
        let r = reconcile("abcd", "abXcd", &rich);
        assert_eq!(r.len(), 5);
        assert!(r[2].bold && !r[3].bold && !r[4].bold);
        // Typing at the very start takes the style of the first character.
        assert!(reconcile("abcd", "Zabcd", &rich)[0].bold);
        // Deleting "bc" leaves a(bold) d(plain).
        let r = reconcile("abcd", "ad", &rich);
        assert_eq!(r.len(), 2);
        assert!(r[0].bold && !r[1].bold);
        // Replacing everything with plain-length text keeps a sane length; clearing it all leaves nothing.
        assert_eq!(reconcile("abcd", "", &rich).len(), 0);
        // Labels that were never formatted stay unformatted.
        assert!(reconcile("abc", "abXc", &[]).is_empty());
    }

    #[test]
    fn styles_can_be_applied_to_a_stretch_and_removed_again() {
        let mut r = Vec::new();
        apply(&mut r, 5, 1, 3, |c| c.bold = true);
        assert_eq!(r.iter().map(|c| c.bold).collect::<Vec<_>>(), [false, true, true, false, false]);
        assert!(all(&r, 5, 1, 3, |c| c.bold) && !all(&r, 5, 0, 3, |c| c.bold));
        apply(&mut r, 5, 1, 3, |c| c.bold = false);
        assert!(r.is_empty(), "a label with nothing special keeps no styles");
        // Out-of-range stretches are harmless.
        apply(&mut r, 3, 2, 99, |c| c.italic = true);
        assert_eq!(r.len(), 3);
        assert!(r[2].italic && !r[1].italic);
    }

    #[test]
    fn runs_group_equal_neighbors_and_mismatched_styles_mean_plain() {
        let r = vec![bold(), bold(), CharStyle::default()];
        assert_eq!(runs("abc", &r), vec![("ab".to_string(), bold()), ("c".to_string(), CharStyle::default())]);
        assert_eq!(runs("abcd", &r), vec![("abcd".to_string(), CharStyle::default())], "the text changed elsewhere: shown plain");
    }

    #[test]
    fn wrapping_keeps_styles_and_adds_bullets_per_line_of_text() {
        let base = Style::default();
        let text = "hello big world\nsecond";
        let mut rich = vec![CharStyle::default(); text.chars().count()];
        for st in rich.iter_mut().take(5) {
            st.bold = true;
        }
        let lines = wrap_lines(text, &rich, &base, Marks::default(), 60.0);
        assert!(lines.len() >= 3, "{lines:?}");
        assert_eq!(lines[0][0].0, "hello");
        assert!(lines[0][0].1.bold);
        assert_eq!(lines.last().unwrap()[0].0, "second");
        let b = wrap_lines("one\n\ntwo", &[], &base, Marks { bullets: true, ..Marks::default() }, 500.0);
        assert_eq!(b.len(), 3);
        assert!(b[0][0].0.starts_with('\u{2022}') && b[1].iter().all(|(t, _)| t.is_empty()) && b[2][0].0.starts_with('\u{2022}'), "{b:?}");
    }

    #[test]
    fn html_carries_every_kind_of_formatting() {
        let r = vec![CharStyle { bold: true, color: Some(Color32::from_rgb(255, 0, 0)), ..CharStyle::default() }, CharStyle { italic: true, underline: true, size: Some(18.0), ..CharStyle::default() }, CharStyle::default()];
        let h = html("a<b", &r, Marks::default());
        assert!(h.contains("<b><span style=\"color:#FF0000;\">a</span></b>"), "{h}");
        assert!(h.contains("<i><u><span style=\"font-size:24px;\">&lt;</span></u></i>"), "{h}");
        assert!(h.ends_with('b'));
        assert_eq!(html("x\ny", &[], Marks { bullets: true, ..Marks::default() }), "\u{2022} x<br>\u{2022} y");
    }

    #[test]
    fn the_layout_job_has_a_section_per_style_change_and_a_bold_only_pass() {
        let base = Style::default();
        let r = vec![bold(), CharStyle::default()];
        let all = layout_job("ab", &r, &base, 1.0, Marks::default(), 1.0, 100.0, Color32::BLACK, Pass::All);
        assert_eq!(all.text, "ab");
        let bold_only = layout_job("ab", &r, &base, 1.0, Marks::default(), 1.0, 100.0, Color32::BLACK, Pass::BoldOnly);
        let visible: Vec<bool> = bold_only.sections.iter().map(|s| s.format.color != Color32::TRANSPARENT).collect();
        assert_eq!(visible, [true, false]);
        let bulleted = layout_job("a\nb", &[], &base, 1.5, Marks { bullets: true, ..Marks::default() }, 1.0, 100.0, Color32::BLACK, Pass::All);
        assert_eq!(bulleted.text.matches('\u{2022}').count(), 2);
    }

    fn labeled() -> Shape {
        let mut s = Shape::new(1, ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        s.text = "Core router".into();
        s.rich = vec![CharStyle::default(); 11];
        for st in s.rich.iter_mut().take(4) {
            st.bold = true;
            st.color = Some(Color32::from_rgb(255, 0, 0));
        }
        for st in s.rich.iter_mut().skip(5) {
            st.underline = true;
        }
        s
    }

    #[test]
    fn rich_labels_reach_svg_png_drawio_and_survive_every_save_format() {
        let mut doc = Document::blank();
        doc.pages[0].shapes.push(labeled());
        let svg = crate::export::page_to_svg(&doc.pages[0], &Default::default());
        assert!(svg.contains("font-weight=\"bold\"") && svg.contains("fill=\"#ff0000\"") && svg.contains("text-decoration=\"underline\""), "{svg}");
        assert!(svg.contains(">Core<") && svg.contains(">router<"));
        // A picture export still renders.
        assert!(crate::export::render_page(&doc.pages[0], &Default::default(), 1.0).is_ok());
        // .diagram (JSON).
        let back: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(back.pages[0].shapes[0].rich, doc.pages[0].shapes[0].rich);
        // .vsdx keeps the label's text and, hidden, its formatting.
        let path = std::env::temp_dir().join("ds_rich.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let again = crate::vsdx_read::read(&path).unwrap().doc;
        let s = &again.pages[0].shapes[0];
        assert_eq!(s.text, "Core router");
        assert_eq!(s.rich, doc.pages[0].shapes[0].rich, "formatting restored");
        // draw.io and PDF write without trouble.
        let dpath = std::env::temp_dir().join("ds_rich.drawio");
        crate::drawio_write::write(&doc, &dpath).unwrap();
        let x = std::fs::read_to_string(&dpath).unwrap();
        assert!(x.contains("&lt;b&gt;"), "html label in the draw.io file");
        assert!(crate::pdf::write(&doc, &std::env::temp_dir().join("ds_rich.pdf")).is_ok());
    }

    #[test]
    fn formatting_a_label_in_the_editor_and_committing_keeps_it() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let id = h.app.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        h.app.cur_mut().shape_mut(id).unwrap().text = "Edge switch".into();
        h.app.selection = vec![Sel::Shape(id)];
        h.app.start_edit(Sel::Shape(id), None);
        h.frame();
        h.frame();
        // Select everything and press Cmd-B, then Cmd-I.
        h.key(egui::Key::A, egui::Modifiers::COMMAND);
        h.key(egui::Key::B, egui::Modifiers::COMMAND);
        h.key(egui::Key::I, egui::Modifiers::COMMAND);
        h.app.commit_edit();
        let s = h.app.cur().shape(id).unwrap();
        assert_eq!(s.rich.len(), 11, "{:?}", s.rich);
        assert!(s.rich.iter().all(|c| c.bold && c.italic), "{:?}", s.rich);
        assert!(is_rich(s));
        // Typing more text inside it keeps the look; one Undo takes the formatting back.
        h.app.start_edit(Sel::Shape(id), None);
        h.app.edit_text = "Edge core switch".into();
        h.app.commit_edit();
        let s = h.app.cur().shape(id).unwrap();
        assert_eq!(s.rich.len(), 16);
        assert!(s.rich.iter().all(|c| c.bold));
        h.app.do_undo();
        assert_eq!(h.app.cur().shape(id).unwrap().rich.len(), 11);
        h.app.do_undo();
        assert!(h.app.cur().shape(id).unwrap().rich.is_empty());
    }

    #[test]
    fn numbered_lists_indents_tabs_and_scripts_lay_out_and_export() {
        let base = Style::default();
        let n = Marks { numbered: true, ..Marks::default() };
        // Numbers count the non-empty lines.
        let lines = wrap_lines("first\n\nsecond\nthird", &[], &base, n, 500.0);
        assert!(lines[0][0].0.starts_with("1. ") && lines[2][0].0.starts_with("2. ") && lines[3][0].0.starts_with("3. "), "{lines:?}");
        assert_eq!(html("a\nb", &[], n), "1. a<br>2. b");
        let job = layout_job("a\nb", &[], &base, 1.0, n, 1.0, 100.0, Color32::BLACK, Pass::All);
        assert!(job.text.contains("1. a") && job.text.contains("2. b"));
        // A tab is a wide space, in the layout, the wrapped export and the HTML.
        let tab = wrap_lines("a\tb", &[], &base, Marks::default(), 500.0);
        assert!(tab[0][0].0.contains('\u{2003}'));
        assert!(layout_job("a\tb", &[], &base, 1.0, Marks::default(), 1.0, 100.0, Color32::BLACK, Pass::All).text.contains('\u{2003}'));
        assert!(html("a\tb", &[], Marks::default()).contains("&emsp;"));
        // Superscript and subscript are smaller; HTML and SVG say which way they go.
        let sup = CharStyle { script: 1, ..CharStyle::default() };
        let sub = CharStyle { script: -1, ..CharStyle::default() };
        assert!(run_size(&base, &sup) < base.font_size * 0.7);
        let h = html("x2", &[CharStyle::default(), sup], Marks::default());
        assert!(h.contains("<sup>2</sup>"), "{h}");
        assert!(html("H2O", &[CharStyle::default(), sub, CharStyle::default()], Marks::default()).contains("<sub>2</sub>"));
        let mut s = Shape::new(1, ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        s.text = "x2".into();
        s.rich = vec![CharStyle::default(), sup];
        s.indent = 2;
        s.numbered = true;
        let mut page = Page::new("P".into());
        page.shapes.push(s.clone());
        let svg = crate::export::page_to_svg(&page, &Default::default());
        assert!(svg.contains("baseline-shift=\"super\"") && svg.contains("1. "), "{svg}");
        // The indent moves the text in; the shape knows its label is rich.
        assert!(is_rich(&s));
        let tr = crate::render::text_rect_local(&s);
        assert!((indent_rect(&s, tr).min.x - tr.min.x - 28.0).abs() < 0.01);
        // Saved in .diagram and .vsdx.
        let mut doc = Document::blank();
        doc.pages[0].shapes.push(s.clone());
        let back: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert!(back.pages[0].shapes[0].numbered && back.pages[0].shapes[0].indent == 2 && back.pages[0].shapes[0].rich[1].script == 1);
        let path = std::env::temp_dir().join("ds_text_details.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let again = crate::vsdx_read::read(&path).unwrap().doc;
        let t = &again.pages[0].shapes[0];
        assert!(t.numbered && t.indent == 2 && t.rich == s.rich, "{:?}", (t.numbered, t.indent, &t.rich));
        // draw.io gets the HTML.
        let dpath = std::env::temp_dir().join("ds_text_details.drawio");
        crate::drawio_write::write(&doc, &dpath).unwrap();
        assert!(std::fs::read_to_string(&dpath).unwrap().contains("&lt;sup&gt;"));
    }

    #[test]
    fn a_script_set_in_the_editor_is_kept_when_the_label_is_committed() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let id = h.app.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        h.app.cur_mut().shape_mut(id).unwrap().text = "E=mc2".into();
        h.app.selection = vec![Sel::Shape(id)];
        h.app.start_edit(Sel::Shape(id), None);
        h.frame();
        h.frame();
        let n = h.app.edit_text.chars().count();
        apply(&mut h.app.edit_rich, n, 4, 5, |c| c.script = 1);
        h.app.commit_edit();
        let s = h.app.cur().shape(id).unwrap();
        assert_eq!(s.rich.iter().map(|c| c.script).collect::<Vec<_>>(), [0, 0, 0, 0, 1]);
        assert!(crate::export::page_to_svg(h.app.cur(), &Default::default()).contains("baseline-shift"));
    }
}

#[cfg(test)]
mod bullet_style_tests {
    use super::*;

    #[test]
    fn each_bullet_look_is_a_different_character_in_front_of_every_line_and_survives_a_visio_file() {
        for (style, ch) in [(0u8, '\u{2022}'), (1, '\u{2013}'), (2, '\u{203A}'), (3, '*'), (200, '\u{2022}')] {
            let m = Marks { bullets: true, style, ..Marks::default() };
            assert_eq!(m.lead(1), Some(format!("{ch} ")), "{style}");
        }
        assert_eq!(Marks { numbered: true, style: 2, ..Marks::default() }.lead(4), Some("4. ".into()), "numbers ignore the bullet look");
        let mut doc = Document::blank();
        let mut s = Shape::new(1, ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        s.text = "one\ntwo".into();
        s.bullets = true;
        s.bullet_style = 3;
        doc.pages[0].shapes.push(s);
        let path = std::env::temp_dir().join("ds_bullet_style.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let b = &back.pages[0].shapes[0];
        assert!(b.bullets && b.bullet_style == 3);
        let json: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(json.pages[0].shapes[0].bullet_style, 3);
    }
}
