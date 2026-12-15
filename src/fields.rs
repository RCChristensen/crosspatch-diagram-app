//! Text fields that fill themselves in ({page}, {pages}, {bates}, {date}, {file}, {pagename}) and page
//! headers and footers. Fields work in any label, in headers and footers, and in every export.

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, RichText, pos2, vec2};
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
}

impl HeaderFooter {
    pub fn is_empty(&self) -> bool {
        self.header.iter().chain(self.footer.iter()).all(|s| s.trim().is_empty())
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
    for (row, y) in [(&hf.header, 16.0), (&hf.footer, size.y - 16.0)] {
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
        painter.text(view.to_screen(p), anchor, text, FontId::proportional((9.0 * view.zoom).max(4.0)), Color32::from_gray(90));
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
            s.size = vec2(320.0, 16.0);
            s.center = match a {
                HAlign::Left => at + vec2(s.size.x / 2.0, 0.0),
                HAlign::Center => at,
                HAlign::Right => at - vec2(s.size.x / 2.0, 0.0),
            };
            s.text = text;
            s.style.font_size = 9.0;
            s.style.text_color = Color32::from_gray(90);
            s.style.align = a;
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
            file: self.doc_title().trim_end_matches(SYM_DOT).trim().to_string(),
            page_name: self.doc.pages.get(page_idx).map(|p| p.name.clone()).unwrap_or_default(),
            scale: self.doc.pages.get(page_idx).and_then(|p| p.scale.as_ref().map(|s| s.label())).unwrap_or_else(|| "no scale".into()),
            bates: self.doc.bates.clone(),
        }
    }

    /// Like `output_doc`, without the background pages (they print and export underneath the pages that use them,
    /// not as pages of their own). Page numbers in it are the same as on screen.
    pub fn output_doc_foreground(&self) -> Document {
        let mut d = self.output_doc();
        if d.pages.iter().any(|p| !p.is_background) {
            d.pages.retain(|p| !p.is_background);
        }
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

    pub fn open_header_footer(&mut self) {
        self.hf_draft = Some(self.cur().header_footer.clone());
    }

    pub fn header_footer_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.hf_draft.clone() else { return };
        let mut open = true;
        let (mut apply, mut clear) = (false, false);
        let mut bates = self.doc.bates.clone();
        crate::app::window("Header and footer").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Printed at the top and bottom of every page, on screen, in PDF and in every export.")).size(11.0).color(Color32::from_gray(100)));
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
            ui.label(RichText::new(format!("{}: {}", crate::locale::t("Fields"), TOKENS.iter().map(|(t, d)| format!("{t} = {}", crate::locale::t(d))).collect::<Vec<_>>().join(",  "))).size(11.0).color(Color32::from_gray(100)));
            ui.label(RichText::new(&*crate::locale::t("The same fields work inside any shape's text.")).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("Bates numbers: prefix"));
                ui.add(egui::TextEdit::singleline(&mut bates.prefix).desired_width(90.0).hint_text(&*crate::locale::t("ACME-")));
                ui.label(&*crate::locale::t("first page is"));
                let mut start = bates.start;
                if ui.add(egui::DragValue::new(&mut start).range(0..=999_999_999)).on_hover_text(&*crate::locale::t("The number the first page gets, so a second file can carry on from the first")).changed() {
                    bates.start = start;
                }
                ui.label(RichText::new(format!("e.g. {}", bates.number(1))).size(11.0).color(Color32::from_gray(100)));
            });
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Apply to every page"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Clear")).clicked() {
                    clear = true;
                }
            });
        });
        if clear {
            draft = HeaderFooter::default();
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
            p.header_footer = HeaderFooter { header: [String::new(), "{file}".into(), String::new()], footer: [String::new(), String::new(), "Page {page}".into()] };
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
        let hf = HeaderFooter { header: ["{file}".into(), String::new(), "{date}".into()], footer: [String::new(), "Page {page} of {pages}".into(), String::new()] };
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

