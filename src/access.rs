// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Alt text and an accessibility check: pictures that nothing describes, text too faint to read, text too small.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub page: usize,
    pub shape: u64,
    pub message: String,
}

fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// WCAG contrast ratio between two colors (1 to 21).
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn describe(s: &Shape) -> String {
    let t = s.text.lines().next().unwrap_or("").trim();
    if t.is_empty() { s.kind.label().to_string() } else { t.to_string() }
}

pub fn check(doc: &Document) -> Vec<Finding> {
    let mut out = Vec::new();
    for (pi, page) in doc.pages.iter().enumerate() {
        for s in &page.shapes {
            let alt = s.data.iter().any(|d| d.label == "Alt text" && !d.value.trim().is_empty());
            let picture = !s.images.is_empty() || (s.kind == ShapeKind::Custom && !s.paths.is_empty());
            if picture && s.text.trim().is_empty() && !alt {
                out.push(Finding { page: pi, shape: s.id, message: format!("A picture has no label and no alt text ({})", describe(s)) });
            }
            // Text inside a filled shape, against that fill; on its own, against the page.
            if !s.text.trim().is_empty() && !s.kind.is_container() {
                let behind = if s.style.no_fill || s.label_below() || s.kind == ShapeKind::Text { page.background } else { s.style.fill };
                let ratio = contrast(s.style.text_color, behind);
                if ratio < 3.0 {
                    out.push(Finding { page: pi, shape: s.id, message: format!("The text of \"{}\" is hard to read ({ratio:.1}:1 against its background; 3:1 is the minimum)", describe(s)) });
                }
                if s.style.font_size < 8.0 {
                    out.push(Finding { page: pi, shape: s.id, message: format!("The text of \"{}\" is very small ({:.0} pt)", describe(s), s.style.font_size) });
                }
            }
        }
    }
    out
}

impl App {
    pub fn run_access_check(&mut self) {
        let f = check(&self.doc);
        self.status = if f.is_empty() { "Accessibility check: nothing to fix".into() } else { format!("Accessibility check: {} thing(s) to look at", f.len()) };
        self.access = Some(f);
    }

    /// Edit a shape's alt text (kept as the shape data field "Alt text").
    pub fn edit_alt_text(&mut self, id: u64) {
        if self.cur().shape(id).is_some_and(|s| !s.data.iter().any(|d| d.label == "Alt text")) {
            self.checkpoint();
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.data.push(DataField { label: "Alt text".into(), value: String::new() });
            }
        }
        self.start_data_edit(id, "Alt text");
    }

    pub fn access_window(&mut self, ctx: &egui::Context) {
        let Some(found) = self.access.clone() else { return };
        let mut open = true;
        let mut jump = None;
        let mut again = false;
        crate::app::window("Accessibility check").open(&mut open).default_width(480.0).default_height(300.0).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Looks for pictures with no label or alt text, text that is hard to read against its background, and very small text. Right-click a shape > Alt text... to describe it.")).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Check again"))).clicked() {
                    again = true;
                }
                ui.label(if found.is_empty() { crate::locale::t("Nothing to fix.").into_owned() } else { format!("{} finding(s) \u{2014} click one to go to the shape", found.len()) });
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for f in &found {
                    let page = if self.doc.pages.len() > 1 { format!("[{}] ", self.doc.pages[f.page].name) } else { String::new() };
                    if ui.add(egui::Label::new(format!("\u{25CF} {page}{}", f.message)).sense(egui::Sense::click()).wrap()).clicked() {
                        jump = Some((f.page, f.shape));
                    }
                }
            });
        });
        if let Some((p, id)) = jump {
            self.go_to_shape(p, id);
        }
        if again {
            self.run_access_check();
        }
        if !open {
            self.access = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn finds_undescribed_pictures_faint_and_tiny_text() {
        let mut doc = Document::blank();
        let mut pic = Shape::new(doc.alloc_id(), ShapeKind::Custom, pos2(100.0, 100.0));
        pic.text.clear();
        pic.paths = vec![GeomPath { pts: vec![pos2(-0.5, -0.5), pos2(0.5, -0.5), pos2(0.5, 0.5)], closed: true, fill: true, line: true, fill_color: None, line_color: None, line_width: None }];
        let pid = pic.id;
        let mut faint = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(300.0, 100.0));
        faint.text = "Hard to read".into();
        faint.style.fill = Color32::from_rgb(0xEE, 0xEE, 0xEE);
        faint.style.text_color = Color32::from_rgb(0xFA, 0xFA, 0xFA);
        let fid = faint.id;
        let mut tiny = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(500.0, 100.0));
        tiny.text = "Tiny".into();
        tiny.style.fill = Color32::WHITE;
        tiny.style.text_color = Color32::BLACK;
        tiny.style.font_size = 6.0;
        let tid = tiny.id;
        let mut fine = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(700.0, 100.0));
        fine.text = "Fine".into();
        fine.style.fill = Color32::WHITE;
        fine.style.text_color = Color32::BLACK;
        fine.size = vec2(80.0, 40.0);
        doc.pages[0].shapes.extend([pic, faint, tiny, fine]);
        let found = check(&doc);
        assert!(found.iter().any(|f| f.shape == pid && f.message.contains("no label")));
        assert!(found.iter().any(|f| f.shape == fid && f.message.contains("hard to read")));
        assert!(found.iter().any(|f| f.shape == tid && f.message.contains("very small")));
        assert_eq!(found.len(), 3, "{found:#?}");
        // Alt text satisfies the picture rule.
        doc.pages[0].shapes[0].data.push(DataField { label: "Alt text".into(), value: "Core switch".into() });
        assert!(!check(&doc).iter().any(|f| f.shape == pid));
        assert!(contrast(Color32::BLACK, Color32::WHITE) > 20.0 && contrast(Color32::WHITE, Color32::WHITE) < 1.01);
    }
}
