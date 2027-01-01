// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Text fields that fill themselves in ({page}, {pages}, {bates}, {date}, {file}, {pagename}) and page
//! headers and footers. Fields work in any label, in headers and footers, and in every export.

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Align2, Color32, Painter, Pos2, RichText, pos2, vec2};
use serde::{Deserialize, Serialize};

pub const TOKENS: [(&str, &str); 7] = [("{bates}", "running page number with the prefix and start you set, ABC000001"), ("{page}", "page number"), ("{pages}", "number of pages"), ("{date}", "today's date"), ("{file}", "file name"), ("{pagename}", "page name"), ("{scale}", "drawing scale")];

/// How `{bates}` numbers the pages: a prefix in front ("ACME-") and the number the first page gets (so the second file of a set can carry on from the first).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bates {
    #[serde(default)]
    pub prefix: String,
    #[serde(default = "first_page")]
    pub start: u32,
}

fn first_page() -> u32 {
    1
}

impl Default for Bates {
    fn default() -> Self {
        Bates { prefix: String::new(), start: 1 }
    }
}

impl Bates {
    pub fn is_default(&self) -> bool {
        *self == Bates::default()
    }

    /// The Bates number of the `page_no`th page (counting from 1), six digits after the prefix.
    pub fn number(&self, page_no: usize) -> String {
        let n = (self.start as u64).saturating_add(page_no.saturating_sub(1) as u64).min(999_999_999);
        format!("{}{:06}", self.prefix.chars().take(24).filter(|c| !c.is_control()).collect::<String>(), n)
    }
}

/// Text printed at the top and bottom of every page: left, center and right.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeaderFooter {
    pub header: [String; 3],
    pub footer: [String; 3],
    /// How the text looks (the same on every place of every page).
    #[serde(default, skip_serializing_if = "HfStyle::is_default")]
    pub style: HfStyle,
}

/// How header and footer text looks: font, size, bold, italic and color.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HfStyle {
    /// Which font (see `fonts::CATALOG`).
    pub font: u8,
    /// In points.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub color: Color32,
}

impl Default for HfStyle {
    fn default() -> Self {
        HfStyle { font: 0, size: 11.0, bold: false, italic: false, color: Color32::from_gray(90) }
    }
}

impl HfStyle {
    pub const MIN_SIZE: f32 = 6.0;
    pub const MAX_SIZE: f32 = 36.0;

    pub fn is_default(&self) -> bool {
        *self == HfStyle::default()
    }

    /// The size in points, always a usable number (a drawing from elsewhere may hold anything).
    pub fn size_pt(&self) -> f32 {
        if self.size.is_finite() { self.size.clamp(Self::MIN_SIZE, Self::MAX_SIZE) } else { HfStyle::default().size }
    }

    /// The shape style the text is drawn with.
    pub fn text_style(&self, align: HAlign) -> Style {
        Style { font: self.font, font_size: self.size_pt(), bold: self.bold, italic: self.italic, text_color: self.color, align, no_fill: true, no_line: true, ..Style::default() }
    }

    /// How far in from the page's top or bottom edge the text is centered: a little more for bigger text.
    pub fn edge(&self) -> f32 {
        (self.size_pt() * 0.6 + 10.5).max(16.0)
    }
}

impl HeaderFooter {
    pub fn with_style(mut self, style: HfStyle) -> HeaderFooter {
        self.style = style;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.header.iter().chain(self.footer.iter()).all(|s| s.trim().is_empty())
    }
}

/// What goes between two items that share one place in the simple header and footer ("my file  ·  Page 3 of 8").
const JOIN: &str = " \u{00B7} ";

/// How the page number is written in the simple header and footer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageNumberStyle {
    Plain,
    Page,
    PageOf,
}

impl PageNumberStyle {
    pub const ALL: [PageNumberStyle; 3] = [PageNumberStyle::Plain, PageNumberStyle::Page, PageNumberStyle::PageOf];

    /// The text with its fields, as it is stored in the header or footer.
    pub fn text(self) -> &'static str {
        match self {
            PageNumberStyle::Plain => "{page}",
            PageNumberStyle::Page => "Page {page}",
            PageNumberStyle::PageOf => "Page {page} of {pages}",
        }
    }

    /// The name shown in the drop-down, with an example.
    pub fn label(self) -> String {
        match self {
            PageNumberStyle::Plain => crate::locale::t("Number only (3)").to_string(),
            PageNumberStyle::Page => crate::locale::t("Page 3").to_string(),
            PageNumberStyle::PageOf => crate::locale::t("Page 3 of 8").to_string(),
        }
    }
}

/// The simple way to set the header and footer: tick what to print and choose where. Places are numbered 0 to 2 (the header's left, center and
/// right) and 3 to 5 (the footer's). Anything else (your own text, the other fields) needs the advanced editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleHf {
    pub page_on: bool,
    pub page_slot: usize,
    pub page_style: PageNumberStyle,
    pub date_on: bool,
    pub date_slot: usize,
    pub file_on: bool,
    pub file_slot: usize,
}

impl Default for SimpleHf {
    /// Nothing ticked; each item starts in the footer, spread out so that all three together do not meet.
    fn default() -> Self {
        SimpleHf { page_on: false, page_slot: 4, page_style: PageNumberStyle::PageOf, date_on: false, date_slot: 5, file_on: false, file_slot: 3 }
    }
}

impl SimpleHf {
    /// The place's name, for the drop-down.
    pub fn slot_name(slot: usize) -> String {
        match slot {
            0 => crate::locale::t("Top left").to_string(),
            1 => crate::locale::t("Top center").to_string(),
            2 => crate::locale::t("Top right").to_string(),
            3 => crate::locale::t("Bottom left").to_string(),
            4 => crate::locale::t("Bottom center").to_string(),
            _ => crate::locale::t("Bottom right").to_string(),
        }
    }

    /// The header and footer these choices make. Items that share a place are written one after the other: file name, date, page number.
    pub fn to_header_footer(&self) -> HeaderFooter {
        let mut slots: [Vec<&str>; 6] = Default::default();
        if self.file_on {
            slots[self.file_slot.min(5)].push("{file}");
        }
        if self.date_on {
            slots[self.date_slot.min(5)].push("{date}");
        }
        if self.page_on {
            slots[self.page_slot.min(5)].push(self.page_style.text());
        }
        let s: Vec<String> = slots.iter().map(|v| v.join(JOIN)).collect();
        HeaderFooter { header: [s[0].clone(), s[1].clone(), s[2].clone()], footer: [s[3].clone(), s[4].clone(), s[5].clone()], style: HfStyle::default() }
    }

    /// The simple choices that make exactly this header and footer, or `None` when it holds anything the simple choices can not say (so that
    /// switching to them never changes or loses text).
    pub fn from_header_footer(hf: &HeaderFooter) -> Option<SimpleHf> {
        let mut s = SimpleHf::default();
        for slot in 0..6 {
            let text = if slot < 3 { &hf.header[slot] } else { &hf.footer[slot - 3] };
            if text.is_empty() {
                continue;
            }
            for piece in text.split(JOIN) {
                match piece {
                    "{file}" if !s.file_on => (s.file_on, s.file_slot) = (true, slot),
                    "{date}" if !s.date_on => (s.date_on, s.date_slot) = (true, slot),
                    p if !s.page_on && PageNumberStyle::ALL.iter().any(|st| st.text() == p) => {
                        s.page_on = true;
                        s.page_slot = slot;
                        s.page_style = *PageNumberStyle::ALL.iter().find(|st| st.text() == p)?;
                    }
                    _ => return None,
                }
            }
        }
        (s.to_header_footer().with_style(hf.style) == *hf).then_some(s)
    }
}

#[derive(Clone, Debug)]
pub struct FieldCtx {
    pub page_no: usize,
    pub pages: usize,
    pub date: String,
    pub file: String,
    pub page_name: String,
    pub scale: String,
    pub bates: Bates,
}

pub fn has_fields(text: &str) -> bool {
    text.contains('{') && TOKENS.iter().any(|(t, _)| text.contains(t))
}

pub fn resolve(text: &str, ctx: &FieldCtx) -> String {
    if !has_fields(text) {
        return text.to_string();
    }
    text.replace("{bates}", &ctx.bates.number(ctx.page_no)).replace("{pages}", &ctx.pages.to_string()).replace("{pagename}", &ctx.page_name).replace("{page}", &ctx.page_no.to_string()).replace("{date}", &ctx.date).replace("{file}", &ctx.file).replace("{scale}", &ctx.scale)
}

/// The header and footer texts with where each goes on a page of this size.
pub fn hf_items(hf: &HeaderFooter, ctx: &FieldCtx, size: egui::Vec2) -> Vec<(Pos2, HAlign, String)> {
    let mut out = Vec::new();
    let edge = hf.style.edge();
    for (row, y) in [(&hf.header, edge), (&hf.footer, size.y - edge)] {
        for (i, t) in row.iter().enumerate() {
            let text = resolve(t, ctx);
            if text.trim().is_empty() {
                continue;
            }
            let (x, a) = match i {
                0 => (24.0, HAlign::Left),
                1 => (size.x / 2.0, HAlign::Center),
                _ => (size.x - 24.0, HAlign::Right),
            };
            out.push((pos2(x, y), a, text));
        }
    }
    out
}

/// The page's header and footer on screen.
pub fn draw_header_footer(painter: &Painter, view: &View, page: &Page, ctx: &FieldCtx) {
    for (p, a, text) in hf_items(&page.header_footer, ctx, page.size()) {
        let anchor = match a {
            HAlign::Left => Align2::LEFT_CENTER,
            HAlign::Center => Align2::CENTER_CENTER,
            HAlign::Right => Align2::RIGHT_CENTER,
        };
        let st = page.header_footer.style.text_style(a);
        let galley = painter.layout_job(crate::render::text_job(&text, &st, view.zoom, f32::INFINITY, st.text_color));
        let rect = anchor.anchor_size(view.to_screen(p), galley.size());
        let thick = crate::render::bold_thickness(st.font_size * view.zoom);
        let passes: &[f32] = if st.bold { &[0.0, 0.5, 1.0] } else { &[0.0] };
        for k in passes {
            painter.add(egui::epaint::TextShape::new(rect.min + vec2(thick * k, 0.0), galley.clone(), st.text_color));
        }
    }
}

/// One row's place choice in the simple header and footer: a drop-down of the six places, greyed out while its item is not ticked.
fn slot_box(ui: &mut egui::Ui, id: &str, on: bool, slot: &mut usize) {
    ui.add_enabled_ui(on, |ui| {
        egui::ComboBox::from_id_salt(id).selected_text(SimpleHf::slot_name(*slot)).width(150.0).show_ui(ui, |ui| {
            for i in 0..6 {
                ui.selectable_value(slot, i, SimpleHf::slot_name(i));
            }
        });
    });
}

/// Take the background pages out (unless every page is one).
fn keep_foreground(d: &mut Document) {
    if d.pages.iter().any(|p| !p.is_background) {
        d.pages.retain(|p| !p.is_background);
    }
}

/// A copy of the page for output: fields filled in, header and footer drawn as plain text.
pub fn resolved_page(page: &Page, ctx: &FieldCtx, with_header_footer: bool) -> Page {
    let mut p = page.clone();
    for s in &mut p.shapes {
        s.text = resolve(&s.text, ctx);
    }
    for c in &mut p.connectors {
        c.text = resolve(&c.text, ctx);
    }
    if with_header_footer {
        for (k, (at, a, text)) in hf_items(&page.header_footer, ctx, page.size()).into_iter().enumerate() {
            let mut s = Shape::new(u64::MAX - k as u64, ShapeKind::Text, at + vec2(0.0, 0.0));
            let hs = page.header_footer.style;
            s.size = vec2(320.0 * hs.size_pt() / 9.0, (hs.size_pt() * 1.8).max(16.0));
            s.center = match a {
                HAlign::Left => at + vec2(s.size.x / 2.0, 0.0),
                HAlign::Center => at,
                HAlign::Right => at - vec2(s.size.x / 2.0, 0.0),
            };
            s.text = text;
            let look = hs.text_style(a);
            (s.style.font, s.style.font_size, s.style.bold, s.style.italic, s.style.text_color, s.style.align) = (look.font, look.font_size, look.bold, look.italic, look.text_color, a);
            s.style.no_fill = true;
            s.style.no_line = true;
            p.shapes.push(s);
        }
    }
    p
}

impl App {
    pub fn field_ctx(&self, page_idx: usize) -> FieldCtx {
        FieldCtx {
            // Background pages aren't numbered or counted: "Page 2 of 3" means the 2nd of 3 real pages.
            page_no: self.doc.pages.iter().take(page_idx + 1).filter(|p| !p.is_background).count().max(1),
            pages: self.doc.pages.iter().filter(|p| !p.is_background).count().max(1),
            date: crate::findlayers::today(),
            file: self.doc_title().trim_start_matches(SYM_DOT).trim().to_string(),
            page_name: self.doc.pages.get(page_idx).map(|p| p.name.clone()).unwrap_or_default(),
            scale: self.doc.pages.get(page_idx).and_then(|p| p.scale.as_ref().map(|s| s.label())).unwrap_or_else(|| "no scale".into()),
            bates: self.doc.bates.clone(),
        }
    }

    /// Like `output_doc`, without the background pages (they print and export underneath the pages that use them,
    /// not as pages of their own). Page numbers in it are the same as on screen.
    pub fn output_doc_foreground(&self) -> Document {
        let mut d = self.output_doc();
        keep_foreground(&mut d);
        d
    }

    /// The drawing as it goes onto paper or into a PDF: like `output_doc`, with the link buttons reworded (or left out) as the Print window says.
    pub fn output_doc_for_paper(&self) -> Document {
        let mut d = self.output_doc();
        let numbers: Vec<Option<usize>> = (0..d.pages.len()).map(|i| (!self.doc.pages[i].is_background).then(|| self.field_ctx(i).page_no)).collect();
        crate::pagelinks::paper_links(&mut d, &numbers, self.print_setup.links);
        d
    }

    /// `output_doc_for_paper` without the background pages.
    pub fn output_doc_foreground_for_paper(&self) -> Document {
        let mut d = self.output_doc_for_paper();
        keep_foreground(&mut d);
        d
    }

    /// The drawing as it is exported or printed: every field filled in and headers and footers added.
    pub fn output_doc(&self) -> Document {
        let mut d = self.doc.clone();
        for i in 0..d.pages.len() {
            let ctx = self.field_ctx(i);
            d.pages[i] = resolved_page(&self.doc.pages[i], &ctx, true);
            // A background page goes underneath, with its fields filled in for this page.
            if let Some(bi) = self.background_index(i) {
                let bg = resolved_page(&self.doc.pages[bi], &ctx, true);
                d.pages[i] = crate::background::merged_with_background(&d.pages[i], &bg);
            }
        }
        d
    }

    /// Open the header and footer window: on the simple choices when what the page has can be said with them (or nothing is set yet), otherwise
    /// on the advanced editor, so that nothing you typed is hidden.
    pub fn open_header_footer(&mut self) {
        let hf = self.cur().header_footer.clone();
        match SimpleHf::from_header_footer(&hf) {
            Some(s) => {
                self.hf_simple = s;
                self.hf_advanced = false;
            }
            None => self.hf_advanced = true,
        }
        self.hf_draft = Some(hf);
    }

    pub fn header_footer_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.hf_draft.clone() else { return };
        let mut open = true;
        let (mut apply, mut clear) = (false, false);
        let mut bates = self.doc.bates.clone();
        let mut simple = self.hf_simple.clone();
        let mut advanced = self.hf_advanced;
        crate::app::window("Header and footer").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Printed at the top and bottom of every page, on screen, in PDF and in every export.")).size(11.0).color(crate::appearance::gray(100)));
            if !advanced {
                egui::Grid::new("hf-simple").num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
                    ui.checkbox(&mut simple.page_on, &*crate::locale::t("Page number"));
                    slot_box(ui, "hf-page-slot", simple.page_on, &mut simple.page_slot);
                    ui.add_enabled_ui(simple.page_on, |ui| {
                        egui::ComboBox::from_id_salt("hf-page-style").selected_text(simple.page_style.label()).width(150.0).show_ui(ui, |ui| {
                            for st in PageNumberStyle::ALL {
                                ui.selectable_value(&mut simple.page_style, st, st.label());
                            }
                        });
                    });
                    ui.end_row();
                    ui.checkbox(&mut simple.date_on, &*crate::locale::t("Date"));
                    slot_box(ui, "hf-date-slot", simple.date_on, &mut simple.date_slot);
                    ui.end_row();
                    ui.checkbox(&mut simple.file_on, &*crate::locale::t("File name"));
                    slot_box(ui, "hf-file-slot", simple.file_on, &mut simple.file_slot);
                    ui.end_row();
                });
                draft = simple.to_header_footer().with_style(draft.style);
            } else {
                egui::Grid::new("hf").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                    ui.label(&*crate::locale::t(""));
                    for h in ["Left", "Center", "Right"] {
                        ui.label(RichText::new(&*crate::locale::t(h)).strong());
                    }
                    ui.end_row();
                    ui.label(&*crate::locale::t("Header"));
                    for t in &mut draft.header {
                        ui.add(egui::TextEdit::singleline(t).desired_width(150.0));
                    }
                    ui.end_row();
                    ui.label(&*crate::locale::t("Footer"));
                    for t in &mut draft.footer {
                        ui.add(egui::TextEdit::singleline(t).desired_width(150.0));
                    }
                    ui.end_row();
                });
                ui.label(RichText::new(format!("{}: {}", crate::locale::t("Fields"), TOKENS.iter().map(|(t, d)| format!("{t} = {}", crate::locale::t(d))).collect::<Vec<_>>().join(",  "))).size(11.0).color(crate::appearance::gray(100)));
                ui.label(RichText::new(&*crate::locale::t("The same fields work inside any shape's text.")).size(11.0).color(crate::appearance::gray(100)));
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Bates numbers: prefix"));
                    ui.add(egui::TextEdit::singleline(&mut bates.prefix).desired_width(90.0).hint_text(&*crate::locale::t("ACME-")));
                    ui.label(&*crate::locale::t("first page is"));
                    let mut start = bates.start;
                    if ui.add(egui::DragValue::new(&mut start).range(0..=999_999_999)).on_hover_text(&*crate::locale::t("The number the first page gets, so a second file can carry on from the first")).changed() {
                        bates.start = start;
                    }
                    ui.label(RichText::new(format!("e.g. {}", bates.number(1))).size(11.0).color(crate::appearance::gray(100)));
                });
            }
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("Text"));
                egui::ComboBox::from_id_salt("hf-font").selected_text(crate::fonts::entry(draft.style.font).name).width(104.0).show_ui(ui, |ui| {
                    for e in crate::fonts::offered() {
                        ui.selectable_value(&mut draft.style.font, e.id, e.name).on_hover_text(e.license);
                    }
                });
                ui.add(egui::DragValue::new(&mut draft.style.size).range(HfStyle::MIN_SIZE..=HfStyle::MAX_SIZE).speed(0.2).suffix(" pt")).on_hover_text(&*crate::locale::t("Size"));
                ui.toggle_value(&mut draft.style.bold, RichText::new(&*crate::locale::t(" B ")).strong()).on_hover_text(&*crate::locale::t("Bold"));
                ui.toggle_value(&mut draft.style.italic, RichText::new(&*crate::locale::t(" I ")).italics()).on_hover_text(&*crate::locale::t("Italic"));
                ui.color_edit_button_srgba(&mut draft.style.color).on_hover_text(&*crate::locale::t("Color"));
                if ui.add_enabled(!draft.style.is_default(), egui::Button::new(&*crate::locale::t("Reset"))).clicked() {
                    draft.style = HfStyle::default();
                }
            });
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Apply to every page"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Clear")).clicked() {
                    clear = true;
                }
                ui.add_space(12.0);
                if !advanced {
                    if ui.button(&*crate::locale::t("Advanced")).on_hover_text(&*crate::locale::t("Type your own text and use more fields (page name, scale, Bates numbers)")).clicked() {
                        advanced = true;
                    }
                } else {
                    let back = SimpleHf::from_header_footer(&draft);
                    let hint = crate::locale::t("Your text uses more than the simple choices. Clear it to use them again.");
                    if ui.add_enabled(back.is_some(), egui::Button::new(&*crate::locale::t("Simple choices"))).on_disabled_hover_text(&*hint).clicked()
                        && let Some(s) = back
                    {
                        simple = s;
                        advanced = false;
                    }
                }
            });
        });
        self.hf_simple = simple;
        self.hf_advanced = advanced;
        if clear {
            draft = HeaderFooter::default();
            self.hf_simple = SimpleHf::default();
            apply = true;
        }
        if apply {
            self.checkpoint();
            self.doc.bates = bates;
            for p in &mut self.doc.pages {
                p.header_footer = draft.clone();
            }
            self.status = "Header and footer applied to every page".into();
        }
        if open {
            self.hf_draft = Some(draft);
        } else {
            self.hf_draft = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> FieldCtx {
        FieldCtx { page_no: 2, pages: 5, date: "2026-11-04".into(), file: "HQ network".into(), page_name: "Core".into(), scale: "1 in = 4 ft".into(), bates: Bates::default() }
    }

    #[test]
    fn fields_fill_in_and_other_braces_are_left_alone() {
        assert_eq!(resolve("Page {page} of {pages} \u{2014} {file}, {date} ({pagename})", &ctx()), "Page 2 of 5 \u{2014} HQ network, 2026-11-04 (Core)");
        assert_eq!(resolve("VLAN {10}", &ctx()), "VLAN {10}");
        assert_eq!(resolve("plain", &ctx()), "plain");
        assert!(has_fields("x {page}") && !has_fields("{nothing}"));
        assert_eq!(resolve("DOC-{bates}", &ctx()), "DOC-000002", "Bates numbers run page by page, six digits");
    }

    #[test]
    fn fields_and_headers_work_in_the_app_and_survive_a_visio_save() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc.pages.push(Page::new("Second".into()));
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(300.0, 300.0));
        s.text = "Sheet {page} of {pages}".into();
        app.cur_mut().shapes.push(s);
        for p in &mut app.doc.pages {
            p.header_footer = HeaderFooter { header: [String::new(), "{file}".into(), String::new()], style: HfStyle::default(), footer: [String::new(), String::new(), "Page {page}".into()] };
        }
        // What gets exported and printed has the values filled in, per page.
        let out = app.output_doc();
        assert!(out.pages[0].shapes.iter().any(|s| s.text == "Sheet 1 of 2"));
        assert!(out.pages[1].shapes.iter().any(|s| s.text == "Page 2"));
        assert!(app.doc.pages[0].shapes.iter().any(|s| s.text == "Sheet {page} of {pages}"), "the drawing keeps the fields");
        // Saved for Visio: the page shows the values, and reopening brings the fields and the settings back.
        let path = std::env::temp_dir().join("ds fields test.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut page1 = String::new();
        std::io::Read::read_to_string(&mut z.by_name("visio/pages/page1.xml").unwrap(), &mut page1).unwrap();
        assert!(page1.contains("Sheet 1 of 2") && page1.contains("ds fields test"), "Visio shows the filled-in text");
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert!(back.pages[0].shapes.iter().any(|s| s.text == "Sheet {page} of {pages}"), "the fields come back");
        assert_eq!(back.pages[1].header_footer.footer[2], "Page {page}");
        assert_eq!(back.pages[0].shapes.len(), app.doc.pages[0].shapes.len(), "the header and footer drawn for Visio aren't read back as shapes");
    }

    #[test]
    fn header_and_footer_land_in_the_corners_and_in_the_output_page() {
        let hf = HeaderFooter { header: ["{file}".into(), String::new(), "{date}".into()], style: HfStyle::default(), footer: [String::new(), "Page {page} of {pages}".into(), String::new()] };
        assert!(!hf.is_empty() && HeaderFooter::default().is_empty());
        let mut page = Page::new("Core".into());
        page.header_footer = hf.clone();
        let size = page.size();
        let items = hf_items(&hf, &ctx(), size);
        assert_eq!(items.len(), 3);
        assert!(items[0].0.y < 30.0 && items[0].1 == HAlign::Left && items[0].2 == "HQ network");
        assert!(items[2].0.y > size.y - 30.0 && items[2].2 == "Page 2 of 5" && (items[2].0.x - size.x / 2.0).abs() < 0.1);
        // The output page carries them as text and has its fields filled in.
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
        s.text = "Sheet {page}".into();
        page.shapes.push(s);
        let out = resolved_page(&page, &ctx(), true);
        assert!(out.shapes.iter().any(|s| s.text == "Sheet 2"));
        assert!(out.shapes.iter().any(|s| s.text == "Page 2 of 5"));
        assert_eq!(page.shapes.len(), 1, "the drawing itself is untouched");
    }

    #[test]
    fn the_simple_choices_make_a_header_and_footer_and_are_read_back_from_it() {
        // Just a page number: the middle of the footer, "Page 3 of 8", nothing else.
        let page = SimpleHf { page_on: true, ..SimpleHf::default() };
        let hf = page.to_header_footer();
        assert_eq!(hf.footer, [String::new(), "Page {page} of {pages}".to_string(), String::new()]);
        assert!(hf.header.iter().all(|s| s.is_empty()));
        assert_eq!(SimpleHf::from_header_footer(&hf), Some(page));
        // Nothing ticked is an empty header and footer, and an empty one is "simple".
        assert!(SimpleHf::default().to_header_footer().is_empty());
        assert_eq!(SimpleHf::from_header_footer(&HeaderFooter::default()), Some(SimpleHf::default()));
        // Three items in one place are written one after the other, and read back.
        let all = SimpleHf { page_on: true, page_slot: 5, page_style: PageNumberStyle::Plain, date_on: true, date_slot: 5, file_on: true, file_slot: 5 };
        assert_eq!(all.to_header_footer().footer[2], "{file} \u{00B7} {date} \u{00B7} {page}");
        assert_eq!(SimpleHf::from_header_footer(&all.to_header_footer()), Some(all));
        // Every place and every style reads back as it was made.
        for slot in 0..6 {
            for style in PageNumberStyle::ALL {
                let s = SimpleHf { page_on: true, page_slot: slot, page_style: style, ..SimpleHf::default() };
                assert_eq!(SimpleHf::from_header_footer(&s.to_header_footer()), Some(s));
            }
        }
        // Anything the simple choices can not say stays with the advanced editor, untouched.
        let own = |h: [&str; 3], f: [&str; 3]| HeaderFooter { header: h.map(String::from), footer: f.map(String::from), style: HfStyle::default() };
        assert_eq!(SimpleHf::from_header_footer(&own(["", "Draft", ""], ["", "", ""])), None, "your own text");
        assert_eq!(SimpleHf::from_header_footer(&own(["", "{pagename}", ""], ["", "", ""])), None, "a field the simple choices do not have");
        assert_eq!(SimpleHf::from_header_footer(&own(["", "", ""], ["", "Page {page} of {pages} \u{2014} {file}", ""])), None, "other joining text");
        assert_eq!(SimpleHf::from_header_footer(&own(["", "", ""], ["", "Page {page} \u{00B7} {file}", ""])), None, "the other way round would be reordered");
        assert_eq!(SimpleHf::from_header_footer(&own(["{page}", "", ""], ["", "{page}", ""])), None, "the page number twice");
        assert_eq!(SimpleHf::from_header_footer(&own(["", "", ""], [" {page}", "", ""])), None, "a stray space");
    }

    #[test]
    fn the_text_look_is_kept_in_a_saved_drawing_and_reaches_every_output() {
        // Bigger than before by default, and a file that never had a look gets the default.
        assert!(HfStyle::default().size > 9.0);
        let old: HeaderFooter = serde_json::from_str(r#"{"header":["","",""],"footer":["","","Page {page}"]}"#).unwrap();
        assert!(old.style.is_default());
        assert!(!serde_json::to_string(&old).unwrap().contains("style"), "the default look is not written");
        let look = HfStyle { font: 5, size: 16.0, bold: true, italic: true, color: Color32::from_rgb(0x20, 0x40, 0x90) };
        let hf = HeaderFooter { footer: [String::new(), "Page {page} of {pages}".into(), String::new()], ..Default::default() }.with_style(look);
        assert_eq!(serde_json::from_str::<HeaderFooter>(&serde_json::to_string(&hf).unwrap()).unwrap(), hf);
        // Nonsense from another file can not make the text vanish or fill the page.
        for bad in [f32::NAN, f32::INFINITY, -4.0, 0.0, 1.0e9] {
            let s = HfStyle { size: bad, ..look }.size_pt();
            assert!((HfStyle::MIN_SIZE..=HfStyle::MAX_SIZE).contains(&s), "{bad} -> {s}");
        }
        // Output pages: the text shapes carry the look, and sit further from the edge as the text grows.
        let mut page = Page::new("A".into());
        page.header_footer = hf.clone();
        let out = resolved_page(&page, &ctx(), true);
        let t = out.shapes.last().unwrap();
        assert_eq!((t.text.as_str(), t.style.font, t.style.font_size, t.style.bold, t.style.italic, t.style.text_color), ("Page 2 of 5", 5, 16.0, true, true, look.color));
        let small = hf_items(&HeaderFooter { style: HfStyle { size: 8.0, ..look }, ..hf.clone() }, &ctx(), vec2(800.0, 600.0))[0].0.y;
        let big = hf_items(&hf, &ctx(), vec2(800.0, 600.0))[0].0.y;
        assert!(big < small, "bigger text sits higher off the bottom edge: {big} vs {small}");
        // A Visio save brings the look back, and the page carries the size.
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.cur_mut().header_footer = hf.clone();
        let path = std::env::temp_dir().join("ds hf look test.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap();
        assert_eq!(back.doc.pages[0].header_footer, hf);
        let _ = std::fs::remove_file(&path);
        // The simple choices keep the look and still read the page back.
        let simple = SimpleHf { page_on: true, ..SimpleHf::default() };
        assert_eq!(SimpleHf::from_header_footer(&simple.to_header_footer().with_style(look)), Some(simple));
    }

    #[test]
    fn the_header_footer_window_has_text_settings_in_both_views() {
        let mut h = crate::tests::ui::Harness::new();
        h.frame();
        h.app.open_header_footer();
        h.frame();
        h.frame();
        assert!(h.find_text("Text").is_some() && h.find_text("Reset").is_some(), "the text row is on the simple view");
        h.app.hf_advanced = true;
        h.frame();
        assert!(h.find_text("Reset").is_some(), "and on the advanced view");
        // A look chosen while the simple view is open is what gets applied.
        h.app.hf_advanced = false;
        h.app.hf_simple.page_on = true;
        h.app.hf_draft.as_mut().unwrap().style.size = 20.0;
        h.frame();
        h.frame();
        assert_eq!(h.app.hf_draft.as_ref().unwrap().style.size, 20.0, "the simple choices do not reset the look");
    }

    #[test]
    fn the_header_footer_window_starts_simple_when_it_can_and_a_page_number_takes_two_clicks() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.open_header_footer();
        assert!(!h.app.hf_advanced, "nothing set yet: the simple choices");
        for _ in 0..3 {
            h.frame();
        }
        // Tick "Page number" and apply.
        let tick = h.find_text("Page number").expect("the Page number choice is shown");
        h.click(tick);
        for _ in 0..2 {
            h.frame();
        }
        let apply = h.find_text("Apply to every page").expect("the Apply button is shown");
        h.click(apply);
        for _ in 0..2 {
            h.frame();
        }
        assert!(h.app.doc.pages.iter().all(|p| p.header_footer.footer[1] == "Page {page} of {pages}"), "the middle of every page's footer has the page number");
        // Opened again, it shows that choice; the advanced editor shows the same text and can go back.
        h.app.hf_draft = None;
        h.app.open_header_footer();
        assert!(!h.app.hf_advanced && h.app.hf_simple.page_on);
        h.frame();
        let adv = h.find_text("Advanced").expect("the Advanced button is shown");
        h.click(adv);
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.hf_advanced);
        assert!(h.find_text("Simple choices").is_some() && h.find_text("Bates numbers: prefix").is_some(), "the full editor is behind Advanced");
        // Text of your own opens on the advanced editor, so nothing is hidden.
        h.app.hf_draft = None;
        h.app.cur_mut().header_footer.header[1] = "Draft".into();
        h.app.hf_advanced = false;
        h.app.open_header_footer();
        assert!(h.app.hf_advanced);
    }

    #[test]
    fn bates_numbers_carry_a_prefix_and_start_where_you_say() {
        let b = Bates { prefix: "ACME-".into(), start: 101 };
        assert_eq!(b.number(1), "ACME-000101");
        assert_eq!(b.number(3), "ACME-000103");
        let mut c = ctx();
        c.bates = b;
        assert_eq!(resolve("{bates} of the set", &c), "ACME-000102 of the set");
        // Nothing set: six digits from 1, as before; the setting is not saved when it is the default.
        assert_eq!(Bates::default().number(2), "000002");
        assert!(Bates::default().is_default() && !Bates { prefix: "x".into(), start: 1 }.is_default());
        // Absurd values stay sane (no overflow, no control characters in the prefix).
        assert_eq!(Bates { prefix: "a\nb".into(), start: u32::MAX }.number(usize::MAX).len(), 2 + 9);
        // Saved with the drawing and read back; an old drawing has the default.
        let mut doc = Document::blank();
        doc.bates = Bates { prefix: "P-".into(), start: 7 };
        let back: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(back.bates, doc.bates);
        assert!(serde_json::from_str::<Document>(&serde_json::to_string(&Document::blank()).unwrap()).unwrap().bates.is_default());
    }
}

