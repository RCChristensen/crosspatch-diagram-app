// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Page watermarks: a word like DRAFT or CONFIDENTIAL in big pale letters slanting up across the page, behind everything. It is
//! drawn on screen, in PNG/SVG/PDF exports and in print, and saved with the drawing. (Visio and draw.io files do not carry it.)

use crate::model::*;
use eframe::egui::{self, Color32, FontId, Painter, Vec2, pos2, vec2};

/// Longest watermark, in characters.
pub const MAX_CHARS: usize = 40;
/// The slant, in degrees clockwise (negative: rising to the right).
pub const ANGLE: f32 = -30.0;
const COLOR: Color32 = Color32::from_rgba_premultiplied(70, 70, 70, 70);

/// The ready-made words offered in the menu.
pub const PRESETS: [&str; 5] = ["DRAFT", "CONFIDENTIAL", "COPY", "SAMPLE", "DO NOT COPY"];

/// The size of the lettering in page pixels: wide enough to run most of the way across the page's diagonal whatever the word.
pub fn font_px(page: &Page, text: &str) -> f32 {
    let size = page.size();
    let diagonal = size.length();
    let em = crate::pdf::text_w(text, 1.0, true).max(0.5);
    (diagonal * 0.62 / em).clamp(24.0, 160.0)
}

/// The text with anything that is not a plain printable character taken out, cut to `MAX_CHARS`.
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(MAX_CHARS).collect::<String>().trim().to_string()
}

/// Rotate `v` by `deg` degrees clockwise (the page's y runs down).
fn rotate(v: Vec2, deg: f32) -> Vec2 {
    let (s, c) = deg.to_radians().sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// Draw the watermark of `page` on screen.
pub fn draw(painter: &Painter, view: &crate::render::View, page: &Page) {
    if page.watermark.is_empty() {
        return;
    }
    let px = font_px(page, &page.watermark);
    let galley = painter.layout_no_wrap(page.watermark.clone(), FontId::proportional(px * view.zoom), COLOR);
    let center = view.to_screen(pos2(page.size().x / 2.0, page.size().y / 2.0));
    let top_left = center - rotate(galley.size() / 2.0, ANGLE);
    painter.add(egui::epaint::TextShape::new(top_left, galley, COLOR).with_angle(ANGLE.to_radians()));
}

/// The watermark as an SVG element for `page` (empty text for none).
pub fn svg(page: &Page) -> String {
    if page.watermark.is_empty() {
        return String::new();
    }
    let size = page.size();
    let px = font_px(page, &page.watermark);
    let esc = crate::limits::xml_clean(&page.watermark).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<text x=\"{x}\" y=\"{y}\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"{px}\" font-weight=\"bold\" fill=\"#464646\" fill-opacity=\"0.27\" text-anchor=\"middle\" dominant-baseline=\"central\" transform=\"rotate({ANGLE} {x} {y})\">{esc}</text>\n",
        x = size.x / 2.0,
        y = size.y / 2.0
    )
}

/// The page position where the unrotated text block starts, so that it ends up centered on the page after turning by `ANGLE`.
pub fn pdf_anchor(page: &Page) -> (eframe::egui::Pos2, f32, f32) {
    let size = page.size();
    let px = font_px(page, &page.watermark);
    let width = crate::pdf::text_w(&page.watermark, px, true);
    let block = vec2(width, px * 1.2);
    (pos2(size.x / 2.0, size.y / 2.0) - rotate(block / 2.0, ANGLE), px, width)
}

impl crate::app::App {
    /// Set (or, with an empty word, remove) this page's watermark.
    pub fn set_watermark(&mut self, text: &str) {
        let text = clean(text);
        if self.cur().watermark == text {
            return;
        }
        self.checkpoint();
        self.status = if text.is_empty() { "Watermark removed".into() } else { format!("Watermark \u{201C}{text}\u{201D} added to this page") };
        self.cur_mut().watermark = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watermark_is_cleaned_set_undone_and_written_to_svg_and_pdf() {
        assert_eq!(clean("  DRAFT\n\t "), "DRAFT");
        assert_eq!(clean(&"x".repeat(100)).chars().count(), MAX_CHARS);
        let mut app = crate::app::App::with_ctx(&egui::Context::default(), None, vec![], false);
        assert!(app.cur().watermark.is_empty());
        let plain = crate::export::page_to_svg(app.cur(), &app.doc.images);
        assert!(!plain.contains("fill-opacity=\"0.27\""), "nothing without a watermark");
        app.set_watermark("CONFIDENTIAL & <secret>");
        let svg = crate::export::page_to_svg(app.cur(), &app.doc.images);
        assert!(svg.contains("CONFIDENTIAL &amp; &lt;secret&gt;") && svg.contains("rotate(-30"), "{svg}");
        // The lettering fits across the page.
        let size = app.cur().size();
        let px = font_px(app.cur(), &app.cur().watermark);
        let width = crate::pdf::text_w(&app.cur().watermark, px, true);
        assert!(width < size.length() * 0.7 && width > 50.0, "{width} on {size:?}");
        let path = std::env::temp_dir().join("ds_watermark.pdf");
        crate::pdf::write(&app.doc, &path).unwrap();
        let pdf = std::fs::read(&path).unwrap();
        // The page's content is compressed: unpack every stream and look for the word.
        let mut found = false;
        let marker = b"stream\n";
        let mut at = 0;
        while let Some(i) = pdf[at..].windows(marker.len()).position(|w| w == marker) {
            let start = at + i + marker.len();
            let Some(len) = pdf[start..].windows(9).position(|w| w == b"endstream") else { break };
            if let Ok(raw) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[start..start + len]) {
                found |= raw.windows(12).any(|w| w == b"CONFIDENTIAL");
            }
            at = start + len;
        }
        assert!(found, "the PDF holds the word");
        let json = serde_json::to_string(&app.doc).unwrap();
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pages[0].watermark, "CONFIDENTIAL & <secret>");
        app.do_undo();
        assert!(app.cur().watermark.is_empty(), "one Undo removes it");
    }
}
