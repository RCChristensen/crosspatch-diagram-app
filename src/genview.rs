// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A strip over the bottom of the drawing while a generated page (VLAN, IP / subnet, per-area, path, pivot...) is showing: it says the page
//! is a new one made from another, that the original is untouched, and gives a one-click way back and a one-click way to remove what was made.

use crate::app::*;
use eframe::egui::{self, Align2, Color32, RichText, Stroke, vec2};

/// The pages that go together with the current generated page: all of a per-area set, else just the page itself.
fn family(app: &App) -> Vec<usize> {
    let Some(g) = app.cur().generated.as_ref() else { return Vec::new() };
    if g.kind == "area" {
        (0..app.doc.pages.len()).filter(|i| app.doc.pages[*i].generated.as_ref().is_some_and(|x| x.kind == "area" && x.source == g.source)).collect()
    } else {
        vec![app.page]
    }
}

/// What kind of page this is, in plain words.
fn kind_words(kind: &str) -> &'static str {
    match kind {
        "vlan" => "VLAN view",
        "ip" => "IP / subnet view",
        "area" => "per-area view",
        "path" => "path view",
        "pivot" => "pivot diagram",
        _ => "generated page",
    }
}

impl App {
    /// The page the current generated page was made from (its source, else the page before it).
    fn generated_origin(&self) -> usize {
        self.cur().generated.as_ref().and_then(|g| self.page_index(&g.source)).filter(|i| self.doc.pages.get(*i).is_some_and(|p| p.generated.is_none())).unwrap_or_else(|| self.doc.pages.iter().position(|p| p.generated.is_none()).unwrap_or(0))
    }

    /// Take away the generated page showing (and the rest of its per-area set) and return to the page it came from. One undo puts them back.
    pub fn remove_generated_pages(&mut self) {
        let mut gone = family(self);
        let origin_name = self.doc.pages[self.generated_origin()].name.clone();
        // Never leave a drawing with no pages.
        if gone.is_empty() || gone.len() >= self.doc.pages.len() {
            return;
        }
        self.checkpoint();
        gone.sort_unstable();
        let names: Vec<String> = gone.iter().map(|i| self.doc.pages[*i].name.clone()).collect();
        for i in gone.iter().rev() {
            self.doc.pages.remove(*i);
        }
        for n in &names {
            self.forget_page_links(n);
        }
        let back = self.page_index(&origin_name).unwrap_or(0);
        self.page = back;
        self.selection.clear();
        self.need_fit = true;
        self.status = format!("Removed the generated page{}; you are back on \"{origin_name}\"", if names.len() == 1 { "" } else { "s" });
    }

    /// Draw the strip when a generated page is showing.
    pub fn generated_strip(&mut self, ctx: &egui::Context) {
        let Some(g) = self.cur().generated.clone() else { return };
        if self.presenting || self.hide_chrome_for_export || self.canvas_rect == egui::Rect::NOTHING {
            return;
        }
        let origin = self.generated_origin();
        let origin_name = self.doc.pages[origin].name.clone();
        let extra = family(self).len().saturating_sub(1);
        let (mut back, mut remove) = (false, false);
        egui::Area::new(egui::Id::unique("generated-strip")).order(egui::Order::Foreground).fixed_pos(self.canvas_rect.center_bottom() - vec2(0.0, 12.0)).pivot(Align2::CENTER_BOTTOM).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(Color32::from_rgb(0xE8, 0xF1, 0xFB)).stroke(Stroke::new(1.0, Color32::from_rgb(0x1F, 0x6F, 0xD1))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let more = if extra > 0 { format!(" (one of {} pages made together)", extra + 1) } else { String::new() };
                    ui.label(RichText::new(format!("This is a new page: a {} made from \"{origin_name}\"{more}. Your original page is unchanged.", kind_words(&g.kind))).color(Color32::from_rgb(0x12, 0x3F, 0x7A)));
                    if ui.button(format!("Back to {origin_name}")).on_hover_text(&*crate::locale::t("Go back to the page this was made from; the generated page stays in the tabs")).clicked() {
                        back = true;
                    }
                    if ui.button(if extra > 0 { "Remove these pages" } else { "Remove this page" }).on_hover_text(&*crate::locale::t("Delete what was generated and return to the original (Undo brings it back)")).clicked() {
                        remove = true;
                    }
                });
            });
        });
        if remove {
            self.remove_generated_pages();
        } else if back {
            self.switch_page(origin);
            self.need_fit = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn site_drawing() -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        for (i, (name, site)) in [("a1", "Oslo"), ("a2", "Oslo"), ("b1", "Bergen")].iter().enumerate() {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(100.0 + 150.0 * i as f32, 200.0));
            s.text = (*name).into();
            s.data = vec![DataField { label: "Site".into(), value: (*site).into() }];
            app.cur_mut().shapes.push(s);
        }
        app
    }

    #[test]
    fn a_generated_set_of_pages_can_be_left_or_removed_in_one_click_and_undone() {
        let mut app = site_drawing();
        let original = app.doc.pages[0].name.clone();
        let shapes_before = app.doc.pages[0].shapes.len();
        app.generate_area_views("Site");
        let made = app.doc.pages.len();
        assert!(made > 2 && app.cur().generated.is_some());
        // On the generated overview, the per-area choice is still offered (it reads the page it was made from).
        let src = app.generated_origin();
        assert_eq!(app.doc.pages[src].name, original);
        assert_eq!(crate::areaview::area_fields(&app.doc.pages[src]), vec!["Site".to_string()]);
        // Going back leaves the pages in the tabs.
        app.switch_page(src);
        assert_eq!(app.doc.pages.len(), made);
        // Remove them from the overview: the original is back, alone, untouched.
        app.switch_page(src + 1);
        app.remove_generated_pages();
        assert_eq!(app.doc.pages.len(), 1);
        assert_eq!(app.doc.pages[app.page].name, original);
        assert_eq!(app.doc.pages[0].shapes.len(), shapes_before);
        // One undo brings the generated pages back.
        app.do_undo();
        assert_eq!(app.doc.pages.len(), made);
        // The strip draws over a generated page (and over an ordinary one it draws nothing).
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = app.doc.clone();
        for p in 0..h.app.doc.pages.len() {
            h.app.switch_page(p);
            h.frame();
            h.frame();
        }
        app.page = 0;
        app.remove_generated_pages();
        assert_eq!(app.doc.pages.len(), made, "nothing is removed from an ordinary page");
    }
}
