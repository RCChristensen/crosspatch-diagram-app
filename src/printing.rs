// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Print setup: paper, margins, scaling (fit to one sheet, or a percentage), tiling a large page
//! across several sheets, and a preview of exactly what lands on each sheet.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, Rect, RichText, Stroke, TextureHandle, pos2, vec2};

#[derive(Clone, Debug, PartialEq)]
pub struct PrintSetup {
    pub paper: PaperSize,
    pub margin_in: f32,
    /// Fit each page onto one sheet (otherwise `percent` is used).
    pub fit: bool,
    pub percent: f32,
    /// With a percentage: split a page that is bigger than a sheet across as many sheets as it needs.
    pub tile: bool,
    /// Print "Sheet 2-1 of 6" in the margin of tiled sheets.
    pub labels: bool,
    /// Print only the selected shapes (and the lines between them) from the page on screen, on a page cut to fit them.
    pub selection_only: bool,
    /// Fit each page onto this many sheets across and down (the biggest size that does it); used instead of `fit` and `percent`.
    pub sheets: Option<(usize, usize)>,
    /// Keep the buttons that open another page, worded for paper ("Go to page 3"); off leaves the back buttons out.
    pub links: bool,
    /// Two pages to a sheet, in the order that makes a booklet when the sheets are printed on both sides and folded (the paper turns sideways).
    pub booklet: bool,
    /// When a page is tiled across several sheets: how far each sheet reaches into the next, in inches, so the sheets can be glued edge to edge.
    pub overlap_in: f32,
}

impl Default for PrintSetup {
    fn default() -> Self {
        PrintSetup { paper: PaperSize::Letter, margin_in: 0.5, fit: true, percent: 100.0, tile: false, labels: true, selection_only: false, sheets: None, links: true, booklet: false, overlap_in: 0.0 }
    }
}

/// How one page lands on sheets of paper. All sizes are in points (1/72 inch).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub scale: f32,
    pub cols: usize,
    pub rows: usize,
    pub sheet: (f32, f32),
    pub margin: f32,
    /// The printable area of a sheet.
    pub area: (f32, f32),
    /// The page, in points, before scaling.
    pub page: (f32, f32),
    /// How far a tiled sheet reaches into the next one, in points.
    pub overlap: f32,
}

/// Most sheets in a row or a column of a tiled print: a very big page at a big scale would otherwise ask for millions of sheets (and a PDF to match).
pub const MAX_TILES_ACROSS: usize = 40;

pub fn layout(page_px: egui::Vec2, setup: &PrintSetup) -> Layout {
    let page = (page_px.x * 0.75, page_px.y * 0.75);
    let inches = setup.paper.inches();
    // The sheet turns to match the page.
    let (sw, sh) = if page.0 >= page.1 { (inches.y * 72.0, inches.x * 72.0) } else { (inches.x * 72.0, inches.y * 72.0) };
    let margin = (setup.margin_in * 72.0).clamp(0.0, sw.min(sh) / 3.0);
    let area = ((sw - 2.0 * margin).max(36.0), (sh - 2.0 * margin).max(36.0));
    let overlap = if setup.tile && !setup.fit && setup.sheets.is_none() { (setup.overlap_in * 72.0).clamp(0.0, area.0.min(area.1) / 3.0) } else { 0.0 };
    // Sheets needed to cover `len` points with sheets of `room` that each reach `overlap` into the next.
    let needed = |len: f32, room: f32| if len <= room + 0.01 { 1 } else { 1 + ((len - room) / (room - overlap)).ceil() as usize };
    let (scale, cols, rows) = if let Some((c, r)) = setup.sheets {
        let (c, r) = (c.clamp(1, 20), r.clamp(1, 20));
        ((((c as f32) * area.0 / page.0).min((r as f32) * area.1 / page.1)).clamp(0.05, 8.0), c, r)
    } else if setup.fit {
        ((area.0 / page.0).min(area.1 / page.1).clamp(0.05, 4.0), 1, 1)
    } else {
        let s = (setup.percent / 100.0).clamp(0.05, 8.0);
        if setup.tile {
            (s, needed(page.0 * s, area.0).clamp(1, MAX_TILES_ACROSS), needed(page.1 * s, area.1).clamp(1, MAX_TILES_ACROSS))
        } else {
            (s, 1, 1)
        }
    };
    Layout { scale, cols, rows, sheet: (sw, sh), margin, area, page, overlap }
}

impl Layout {
    pub fn sheets(&self) -> usize {
        self.cols * self.rows
    }

    /// The matrix that puts sheet (row, col) of the page on the paper: scale, then the shift.
    /// The page's own coordinates have their origin at the bottom left.
    pub fn transform(&self, row: usize, col: usize) -> (f32, f32, f32) {
        let s = self.scale;
        if self.sheets() == 1 {
            // One sheet: the page sits in the middle of the printable area.
            return (s, self.margin + (self.area.0 - self.page.0 * s) / 2.0, self.margin + (self.area.1 - self.page.1 * s) / 2.0);
        }
        let x0 = col as f32 * (self.area.0 - self.overlap) / s;
        let y0 = self.page.1 - row as f32 * (self.area.1 - self.overlap) / s - self.area.1 / s;
        (s, self.margin - x0 * s, self.margin - y0 * s)
    }
}

/// The lines where printed sheets end on the page (dashed, blue): the edge of each sheet's printable area, as the Print window's settings would lay the page out.
/// A page that fits on one sheet shows the printable area it will sit in.
pub fn draw_page_breaks(painter: &egui::Painter, view: &crate::render::View, page_rect: egui::Rect, page_px: egui::Vec2, setup: &PrintSetup) {
    use egui::{Stroke, pos2};
    let l = layout(page_px, setup);
    let color = egui::Color32::from_rgb(0x2B, 0x7C, 0xE0);
    let stroke = Stroke::new(1.0, color);
    // Points on the sheet to page pixels (a point is 4/3 of a pixel), at the printing scale.
    let px = |pts: f32| pts / l.scale / 0.75;
    let (aw, ah) = (px(l.area.0), px(l.area.1));
    if l.sheets() == 1 {
        // One sheet: the page sits in the middle of the printable area (or, bigger than it, is cut at its edges).
        let (w, h) = (page_px.x, page_px.y);
        let (ox, oy) = ((w - aw) / 2.0, (h - ah) / 2.0);
        let r = egui::Rect::from_min_max(view.to_screen(pos2(ox, oy)), view.to_screen(pos2(ox + aw, oy + ah)));
        painter.extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], stroke, 6.0, 4.0));
        return;
    }
    let (stepx, stepy) = (aw - px(l.overlap), ah - px(l.overlap));
    for c in 1..l.cols {
        let x = view.to_screen(pos2(c as f32 * stepx, 0.0)).x;
        painter.extend(egui::Shape::dashed_line(&[pos2(x, page_rect.min.y), pos2(x, page_rect.max.y)], stroke, 6.0, 4.0));
    }
    for r in 1..l.rows {
        let y = view.to_screen(pos2(0.0, r as f32 * stepy)).y;
        painter.extend(egui::Shape::dashed_line(&[pos2(page_rect.min.x, y), pos2(page_rect.max.x, y)], stroke, 6.0, 4.0));
    }
}

pub struct PrintUi {
    pub tex: Option<(usize, TextureHandle)>,
}

impl App {
    pub fn print(&mut self) {
        self.print_ui = Some(PrintUi { tex: None });
    }

    /// Make the PDF with the chosen setup and open it in the PDF app, which prints it.
    pub fn print_now(&mut self) {
        self.stamp_title_blocks();
        // A uniquely named PDF that only this account can read; it is removed when the app starts and when it quits.
        let Ok(path) = crate::privacy::new_print_file() else {
            self.status = "Couldn't prepare printing: no private place to put the PDF".into();
            return;
        };
        let mut doc = self.output_doc_foreground_for_paper();
        let sel = self.selection.clone();
        let selection_page = if self.print_setup.selection_only { selection_page(&doc.pages[self.page.min(doc.pages.len() - 1)], &sel) } else { None };
        if self.print_setup.selection_only && selection_page.is_none() {
            self.status = "Select something on the page first, or untick \"Only the selected shapes\"".into();
            let _ = std::fs::remove_file(&path);
            return;
        }
        if let Some(page) = selection_page {
            doc.pages = vec![page];
        }
        match crate::pdf::write_print(&doc, &path, &self.print_setup) {
            Ok(()) => {
                crate::macwin::open_file(&path);
                self.status = "Opened the drawing in your PDF app \u{2014} press \u{2318}P there to print".into();
            }
            Err(e) => self.status = format!("Couldn't prepare printing: {e}"),
        }
    }

    pub fn print_window(&mut self, ctx: &egui::Context) {
        if self.print_ui.is_none() {
            return;
        }
        let mut open = true;
        let mut print = false;
        let mut setup = self.print_setup.clone();
        // A picture of the current page for the preview.
        let need_tex = self.print_ui.as_ref().is_some_and(|p| p.tex.as_ref().is_none_or(|t| t.0 != self.page));
        if need_tex {
            let out = self.output_doc_for_paper();
            if let Ok(img) = crate::export::render_page(&out.pages[self.page], &out.images, 0.5) {
                let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                let tex = ctx.load_texture("print-preview", color, egui::TextureOptions::LINEAR);
                if let Some(p) = &mut self.print_ui {
                    p.tex = Some((self.page, tex));
                }
            }
        }
        let tex = self.print_ui.as_ref().and_then(|p| p.tex.as_ref().map(|t| t.1.clone()));
        let page_px = self.cur().size();
        let pages = self.doc.pages.len();
        let has_selection = !self.selection.is_empty();
        let has_links = crate::pagelinks::has_link_buttons(&self.doc);
        if !has_selection {
            self.print_setup.selection_only = false;
        }
        crate::app::window("Print").open(&mut open).collapsible(false).default_width(640.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.label(RichText::new(&*crate::locale::t("Paper")).strong());
                    egui::ComboBox::from_id_salt("print-paper").selected_text(setup.paper.label()).width(230.0).show_ui(ui, |ui| {
                        for p in PaperSize::ALL {
                            ui.selectable_value(&mut setup.paper, p, p.label());
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(&*crate::locale::t("Margins")).strong());
                    ui.add(egui::Slider::new(&mut setup.margin_in, 0.0..=1.5).suffix(" in").fixed_decimals(2));
                    ui.add_space(4.0);
                    ui.checkbox(&mut setup.booklet, &*crate::locale::t("Booklet: two pages to a sheet")).on_hover_text(&*crate::locale::t("Lays the pages two to a side on sideways sheets, in the order that reads right once the sheets are printed on both sides (flip on the short edge), nested and folded. Fewer than a multiple of four pages leaves blanks at the end."));
                    ui.label(RichText::new(&*crate::locale::t("Scale")).strong());
                    ui.add_enabled_ui(!setup.booklet, |ui| {
                    let mut by_sheets = setup.sheets.is_some();
                    if ui.checkbox(&mut by_sheets, &*crate::locale::t("Fit each page to a number of sheets")).on_hover_text(&*crate::locale::t("The biggest size at which the page fills this many sheets across and down")).changed() {
                        setup.sheets = by_sheets.then_some((2, 1));
                    }
                    if let Some((c, r)) = &mut setup.sheets {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(c).range(1..=20));
                            ui.label(&*crate::locale::t("across by"));
                            ui.add(egui::DragValue::new(r).range(1..=20));
                            ui.label(&*crate::locale::t("down"));
                        });
                    }
                    ui.add_enabled_ui(setup.sheets.is_none(), |ui| {
                        ui.radio_value(&mut setup.fit, true, &*crate::locale::t("Fit each page on one sheet"));
                        ui.radio_value(&mut setup.fit, false, &*crate::locale::t("Set the size"));
                    });
                    ui.add_enabled_ui(!setup.fit && setup.sheets.is_none(), |ui| {
                        ui.add(egui::Slider::new(&mut setup.percent, 10.0..=400.0).suffix(" %").logarithmic(true));
                        ui.checkbox(&mut setup.tile, &*crate::locale::t("Tile a big page across several sheets"));
                        ui.add_enabled(setup.tile, egui::Slider::new(&mut setup.overlap_in, 0.0..=1.0).suffix(" in").fixed_decimals(2).text(&*crate::locale::t("Overlap"))).on_hover_text(&*crate::locale::t("How far each sheet reaches into the next, so the sheets can be glued or taped edge to edge"));
                    });
                    });
                    ui.checkbox(&mut setup.labels, &*crate::locale::t("Mark tiles (\"Sheet 1-2 of 6\")"));
                    ui.add_enabled(has_selection, egui::Checkbox::new(&mut setup.selection_only, &*crate::locale::t("Only the selected shapes"))).on_hover_text(&*crate::locale::t("Print just what is selected on this page, on a sheet cut to fit it"));
                    if has_links {
                        ui.checkbox(&mut setup.links, &*crate::locale::t("Show the link buttons with page numbers")).on_hover_text(&*crate::locale::t("Buttons that open another page read \"Go to page 3\" and \"Back to ... (page 1)\". Untick to leave the back buttons out. Also used when you export a PDF."));
                    }
                    ui.add_space(6.0);
                    let l = layout(page_px, &setup);
                    if setup.booklet {
                        let n = crate::pdf::booklet_order(pages).len() / 2;
                        ui.label(format!("Booklet: {pages} page{} on {n} sheet{} (print on both sides).", if pages == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }));
                    } else {
                    ui.label(format!("This page: {} sheet{} at {:.0}%. {} page{} in the drawing.", l.sheets(), if l.sheets() == 1 { "" } else { "s" }, l.scale * 100.0, pages, if pages == 1 { "" } else { "s" }));
                    if !setup.fit && !setup.tile && (page_px.x * 0.75 * l.scale > l.area.0 + 1.0 || page_px.y * 0.75 * l.scale > l.area.1 + 1.0) {
                        ui.label(RichText::new(&*crate::locale::t("Bigger than one sheet: the edges are cut off. Turn on tiling to use several sheets.")).size(11.0).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
                    }
                    }
                    ui.add_space(6.0);
                    if ui.add(crate::app::primary_button(&*crate::locale::t("Print\u{2026}"))).on_hover_text(&*crate::locale::t("Opens the pages, laid out like this, in your PDF app to print")).clicked() {
                        print = true;
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(RichText::new(&*crate::locale::t("Preview of the page on screen")).strong());
                    draw_preview(ui, tex.as_ref(), page_px, &setup);
                });
            });
        });
        if setup.links != self.print_setup.links
            && let Some(p) = &mut self.print_ui
        {
            p.tex = None;
        }
        self.print_setup = setup;
        if print {
            self.print_now();
        }
        if !open {
            self.print_ui = None;
        }
    }
}

/// A copy of the page holding only the selected shapes, the selected lines and the lines between selected shapes, moved to the
/// top-left and cut to fit them with a quarter-inch margin. None if nothing that is selected is on the page.
pub fn selection_page(page: &Page, selection: &[Sel]) -> Option<Page> {
    let shapes: Vec<u64> = selection.iter().filter_map(|s| if let Sel::Shape(id) = s { Some(*id) } else { None }).collect();
    let conns: Vec<u64> = selection.iter().filter_map(|s| if let Sel::Conn(id) = s { Some(*id) } else { None }).collect();
    let mut out = page.clone();
    out.shapes.retain(|s| shapes.contains(&s.id));
    out.connectors.retain(|c| conns.contains(&c.id) || (c.from.glued_shape().is_some_and(|f| shapes.contains(&f)) && c.to.glued_shape().is_some_and(|t| shapes.contains(&t))));
    out.comments.clear();
    // A line cut loose from a shape that is not printed must not pull a ghost of it along.
    out.connectors.retain(|c| [&c.from, &c.to].iter().all(|e| e.glued_shape().is_none_or(|s| out.shapes.iter().any(|x| x.id == s))));
    crate::pagesetup::fit_page(&mut out, 0.25)?;
    Some(out)
}

/// The sheets of paper, with the page on them; tiled pages show their cut lines.
fn draw_preview(ui: &mut egui::Ui, tex: Option<&TextureHandle>, page_px: egui::Vec2, setup: &PrintSetup) {
    let l = layout(page_px, setup);
    let (w, h) = (330.0f32, 270.0f32);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, Color32::from_gray(228));
    let image_at = |r: Rect| {
        if let Some(t) = tex {
            painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.rect_filled(r, 0.0, Color32::WHITE);
        }
        painter.rect_stroke(r, 0.0, Stroke::new(0.8, Color32::from_gray(150)), egui::StrokeKind::Outside);
    };
    if l.sheets() == 1 {
        // The paper, its margins, and the page as it will sit on it.
        let k = ((w - 16.0) / l.sheet.0).min((h - 16.0) / l.sheet.1);
        let paper = Rect::from_center_size(rect.center(), vec2(l.sheet.0 * k, l.sheet.1 * k));
        painter.rect_filled(paper, 0.0, Color32::WHITE);
        painter.rect_stroke(paper, 0.0, Stroke::new(1.0, Color32::from_gray(120)), egui::StrokeKind::Outside);
        let area = Rect::from_min_size(paper.min + vec2(l.margin * k, l.margin * k), vec2(l.area.0 * k, l.area.1 * k));
        painter.rect_stroke(area, 0.0, Stroke::new(0.6, Color32::from_rgb(0x2B, 0x7C, 0xE0)), egui::StrokeKind::Inside);
        let (s, tx, ty) = l.transform(0, 0);
        // The page's lower-left corner is (tx, ty) from the sheet's bottom-left.
        let (pw, ph) = (l.page.0 * s, l.page.1 * s);
        let left = paper.min.x + tx * k;
        let bottom = paper.max.y - ty * k;
        image_at(Rect::from_min_max(pos2(left, bottom - ph * k), pos2(left + pw * k, bottom)).intersect(paper));
    } else {
        // Several sheets: the whole page, cut into the tiles.
        let k = ((w - 16.0) / l.page.0).min((h - 16.0) / l.page.1);
        let img = Rect::from_center_size(rect.center(), vec2(l.page.0 * k, l.page.1 * k));
        image_at(img);
        let (tw, th) = (l.area.0 / l.scale * k, l.area.1 / l.scale * k);
        for r in 0..l.rows {
            for c in 0..l.cols {
                let tile = Rect::from_min_size(img.min + vec2(c as f32 * tw, r as f32 * th), vec2(tw, th)).intersect(img);
                painter.rect_stroke(tile, 0.0, Stroke::new(1.0, Color32::from_rgb(0xE0, 0x40, 0x80)), egui::StrokeKind::Inside);
                painter.text(tile.center(), egui::Align2::CENTER_CENTER, format!("{}-{}", r + 1, c + 1), egui::FontId::proportional(13.0), Color32::from_rgb(0xE0, 0x40, 0x80));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_fit_scale_and_tile_onto_sheets() {
        // A letter-landscape page (11 x 8.5 in) on a letter sheet with half-inch margins.
        let page = vec2(1056.0, 816.0);
        let l = layout(page, &PrintSetup::default());
        assert_eq!((l.cols, l.rows), (1, 1));
        assert!(l.scale > 0.8 && l.scale < 1.0, "under 100% to leave the margins: {}", l.scale);
        let (s, tx, ty) = l.transform(0, 0);
        assert!(tx >= l.margin - 0.01 && ty >= l.margin - 0.01 && l.page.0 * s + tx <= l.sheet.0 - l.margin + 0.5 && l.page.1 * s + ty <= l.sheet.1 - l.margin + 0.5, "inside the margins");
        // A big floor plan (6 x 4 feet) at 50% over letter sheets: tiled.
        let big = vec2(6.0 * 12.0 * 96.0, 4.0 * 12.0 * 96.0);
        let t = layout(big, &PrintSetup { fit: false, percent: 50.0, tile: true, ..Default::default() });
        assert_eq!((t.cols, t.rows), (4, 4), "6 x 4 ft at 50% on letter sheets");
        assert_eq!(t.sheets(), t.cols * t.rows);
        // Without tiling it stays on one sheet (and would be cut off); fit always makes one.
        assert_eq!(layout(big, &PrintSetup { fit: false, percent: 50.0, tile: false, ..Default::default() }).sheets(), 1);
        assert_eq!(layout(big, &PrintSetup::default()).sheets(), 1);
        // Margins can't swallow the sheet.
        assert!(layout(page, &PrintSetup { margin_in: 99.0, ..Default::default() }).area.0 >= 36.0);
        // Tile (0,0) starts at the page's top-left; the last tile reaches past the page's bottom-right.
        let (s, tx0, _) = t.transform(0, 0);
        assert!((tx0 - t.margin).abs() < 0.01);
        let (_, tx1, _) = t.transform(0, 1);
        assert!((tx0 - tx1 - t.area.0).abs() < 0.01 * s.max(1.0) + 0.5);
    }

    #[test]
    fn a_booklet_puts_the_pages_in_the_order_that_reads_right_when_folded() {
        use crate::pdf::booklet_order;
        // Eight pages: sheet 1 front 8|1, back 2|7; sheet 2 front 6|3, back 4|5 (counting from 1).
        let one_based = |p: Option<usize>| p.map(|i| i + 1);
        let sides: Vec<(Option<usize>, Option<usize>)> = booklet_order(8).into_iter().map(|(l, r)| (one_based(l), one_based(r))).collect();
        assert_eq!(sides, vec![(Some(8), Some(1)), (Some(2), Some(7)), (Some(6), Some(3)), (Some(4), Some(5))]);
        // Five pages are made up to eight with three blanks at the end.
        let five: Vec<_> = booklet_order(5).into_iter().map(|(l, r)| (one_based(l), one_based(r))).collect();
        assert_eq!(five, vec![(None, Some(1)), (Some(2), None), (None, Some(3)), (Some(4), Some(5))]);
        // Every page appears exactly once, whatever the count.
        for n in 1..=20 {
            let mut seen: Vec<usize> = booklet_order(n).into_iter().flat_map(|(l, r)| [l, r]).flatten().collect();
            seen.sort();
            assert_eq!(seen, (0..n).collect::<Vec<_>>(), "{n} pages");
            assert_eq!(booklet_order(n).len() % 2, 0, "whole sheets, both sides");
        }
        assert!(booklet_order(0).is_empty());
    }

    #[test]
    fn a_booklet_pdf_has_one_sideways_sheet_side_per_pair_with_each_page_drawn_once() {
        let mut doc = Document::blank();
        for i in 0..4 {
            let mut p = Page::new(format!("Page {}", i + 2));
            p.shapes.push(Shape::new(100 + i, ShapeKind::Rectangle, pos2(200.0, 200.0)));
            doc.pages.push(p);
        }
        // Five pages: two sheets, four sides.
        let path = std::env::temp_dir().join("ds_print_booklet.pdf");
        let setup = PrintSetup { booklet: true, ..Default::default() };
        crate::pdf::write_print(&doc, &path, &setup).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(text.contains("/Count 4"), "four sides");
        assert_eq!(text.matches("/Subtype /Form").count(), 5, "each page is drawn once and placed by reference");
        assert!(text.contains("/MediaBox [0 0 792.00 612.00]"), "Letter paper turned sideways");
        let at = bytes.windows(9).rposition(|w| w == b"startxref").unwrap();
        let off: usize = String::from_utf8_lossy(&bytes[at + 10..]).lines().next().unwrap().trim().parse().unwrap();
        assert_eq!(&bytes[off..off + 4], b"xref");
        // Without the setting the same drawing is one sheet per page.
        crate::pdf::write_print(&doc, &path, &PrintSetup::default()).unwrap();
        assert!(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("/Count 5"));
    }

    #[test]
    fn a_huge_page_at_a_big_scale_asks_for_a_bounded_number_of_sheets() {
        let huge = vec2(19200.0, 19200.0);
        for overlap in [0.0, 1.0] {
            let l = layout(huge, &PrintSetup { fit: false, percent: 800.0, tile: true, overlap_in: overlap, ..Default::default() });
            assert!(l.cols <= MAX_TILES_ACROSS && l.rows <= MAX_TILES_ACROSS, "{} x {}", l.cols, l.rows);
            assert!(l.sheets() >= 1);
        }
        let nan = layout(vec2(2400.0, 1600.0), &PrintSetup { fit: false, tile: true, overlap_in: f32::NAN, ..Default::default() });
        assert!(nan.sheets() >= 1 && nan.sheets() <= MAX_TILES_ACROSS * MAX_TILES_ACROSS);
    }

    #[test]
    fn overlapping_tiles_reach_into_the_next_sheet_and_still_cover_the_page() {
        let big = vec2(2400.0, 1600.0);
        let plain = layout(big, &PrintSetup { fit: false, percent: 100.0, tile: true, ..Default::default() });
        let glued = layout(big, &PrintSetup { fit: false, percent: 100.0, tile: true, overlap_in: 0.5, ..Default::default() });
        assert!(glued.sheets() >= plain.sheets(), "an overlap never needs fewer sheets");
        assert_eq!(glued.overlap, 36.0);
        // The last sheet in each direction reaches the far edge of the page, and neighbours share the overlap.
        let page = glued.page;
        let (_, tx0, _) = glued.transform(0, 0);
        let (_, tx1, _) = glued.transform(0, 1);
        assert!(((tx0 - tx1) / glued.scale - (glued.area.0 - glued.overlap) / glued.scale).abs() < 0.01, "sheets step by the area less the overlap");
        let last_col = glued.cols - 1;
        let (s, tx, _) = glued.transform(0, last_col);
        let left_in_page = (glued.margin - tx) / s;
        assert!(left_in_page + glued.area.0 / s >= page.0 - 0.01, "the last column reaches the page's right edge");
        let last_row = glued.rows - 1;
        let (_, _, ty) = glued.transform(last_row, 0);
        let bottom_in_page = -((ty - glued.margin) / s);
        assert!(bottom_in_page <= 0.01, "the last row reaches the page's bottom edge: {bottom_in_page}");
        // No overlap unless tiling is on.
        assert_eq!(layout(big, &PrintSetup { overlap_in: 0.5, ..Default::default() }).overlap, 0.0);
        assert_eq!(layout(big, &PrintSetup { fit: false, tile: false, overlap_in: 0.5, ..Default::default() }).overlap, 0.0);
    }

    #[test]
    fn a_tiled_print_makes_one_pdf_page_per_sheet() {
        let mut doc = Document::blank();
        doc.pages[0].custom_size = Some(vec2(2400.0, 1600.0));
        let path = std::env::temp_dir().join("ds_print_tiles.pdf");
        let setup = PrintSetup { fit: false, percent: 100.0, tile: true, ..Default::default() };
        let l = layout(vec2(2400.0, 1600.0), &setup);
        crate::pdf::write_print(&doc, &path, &setup).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        assert!(l.sheets() >= 6);
        assert!(text.contains(&format!("/Count {}", l.sheets())), "{} sheets", l.sheets());
        assert!(text.contains("/Contents ["), "each sheet is the shared drawing between its own shift and label");
        let at = bytes.windows(9).rposition(|w| w == b"startxref").unwrap();
        let off: usize = String::from_utf8_lossy(&bytes[at + 10..]).lines().next().unwrap().trim().parse().unwrap();
        assert_eq!(&bytes[off..off + 4], b"xref");
        // Fit: one sheet per page.
        crate::pdf::write_print(&doc, &path, &PrintSetup::default()).unwrap();
        assert!(String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("/Count 1"));
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn printing_the_selection_keeps_only_it_and_cuts_the_page_to_fit() {
        let doc = crate::templates::build(crate::templates::Template::Bpmn);
        let page = &doc.pages[0];
        let pick: Vec<Sel> = ["Review request", "Approved?", "Carry out the request"].iter().map(|t| Sel::Shape(page.shapes.iter().find(|s| s.text == *t).unwrap().id)).collect();
        let cut = selection_page(page, &pick).unwrap();
        assert_eq!(cut.shapes.len(), 3);
        // Review>Approved and Approved>Carry out are between selected shapes; the others touch shapes left out.
        assert_eq!(cut.connectors.len(), 2);
        let b = crate::pagesetup::drawing_bounds(&cut).unwrap();
        assert!((b.min.x - 24.0).abs() < 0.01 && (b.min.y - 24.0).abs() < 0.01, "a quarter inch from the corner: {b:?}");
        assert!(cut.size().x < page.size().x && cut.size().x >= b.max.x);
        assert!(page.shapes.len() > 3, "the drawing itself is untouched");
        // Nothing selected on this page: nothing to print.
        assert!(selection_page(page, &[]).is_none());
        assert!(selection_page(page, &[Sel::Shape(99_999)]).is_none());
        // A line selected on its own brings no ghost of a shape that is left out.
        let conn = Sel::Conn(page.connectors[0].id);
        assert!(selection_page(page, &[conn]).is_none() || selection_page(page, &[conn]).unwrap().connectors.is_empty());
    }
}

#[cfg(test)]
mod sheet_tests {
    use super::*;

    #[test]
    fn a_page_can_be_fitted_to_a_number_of_sheets_and_breaks_fall_between_them() {
        let page = egui::vec2(2112.0, 816.0);
        let mut setup = PrintSetup::default();
        let one = layout(page, &setup);
        assert_eq!(one.sheets(), 1);
        setup.sheets = Some((2, 1));
        let two = layout(page, &setup);
        assert_eq!((two.cols, two.rows), (2, 1));
        assert!(two.scale > one.scale, "two sheets across allow a bigger size than one: {} vs {}", two.scale, one.scale);
        // The page just fills the two sheets (width or height is the limit).
        let used = (page.x * 0.75 * two.scale / (2.0 * two.area.0), page.y * 0.75 * two.scale / two.area.1);
        assert!(used.0.max(used.1) > 0.999 && used.0.max(used.1) < 1.001, "{used:?}");
        // Nonsense counts are held to 1..=20.
        setup.sheets = Some((0, 500));
        let l = layout(page, &setup);
        assert_eq!((l.cols, l.rows), (1, 20));
    }
}

