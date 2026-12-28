// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Views: zoom to the selection, an overview map of the page with the part on screen outlined (click or drag in it to move there), and named views, which remember a spot
//! and zoom on a page so one click comes back to it (a long drawing's "core room", "rack row 3"...). Also the welcome tour shown once on a first run.

use crate::app::*;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};
use serde::{Deserialize, Serialize};

/// A named spot and zoom on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewMark {
    pub name: String,
    pub center: Pos2,
    pub zoom: f32,
}

/// Most named views one page keeps.
pub const MAX_VIEW_MARKS: usize = 100;
/// Most shapes drawn as little boxes in the overview (a bigger page shows a sample, which is enough to find your way).
const OVERVIEW_SHAPES: usize = 3000;

impl App {
    /// Fit the view to the selected shapes (the whole page if none are selected).
    pub fn zoom_to_selection(&mut self) {
        let ids = self.selected_shapes();
        let page = self.cur();
        let boxes: Vec<egui::Rect> = ids.iter().filter_map(|id| page.shape(*id)).map(|s| s.bounds()).collect();
        let Some(first) = boxes.first().copied() else {
            self.need_fit = true;
            return;
        };
        let b = boxes.iter().fold(first, |a, r| a.union(*r));
        self.zoom_to_rect(b);
    }

    /// Zoom and move the view so that a part of the page fills the drawing area.
    pub fn zoom_to_rect(&mut self, b: egui::Rect) {
        let area = self.canvas_rect;
        if !area.is_positive() || !b.is_finite() {
            return;
        }
        let z = ((area.width() - 120.0) / b.width().max(1.0)).min((area.height() - 120.0) / b.height().max(1.0));
        let z = if z.is_finite() { z.clamp(0.1, 8.0) } else { 1.0 };
        self.zoom = z;
        self.pan = area.size() * 0.5 - b.center().to_vec2() * z;
    }

    /// Zoom to Area: the next drag on the page draws a box, and the view zooms to it.
    pub fn start_zoom_area(&mut self) {
        self.zoom_area_armed = true;
        self.tool = Tool::Pointer;
        self.status = "Zoom to Area: drag a box around what to zoom into (Esc to cancel)".into();
    }

    /// Remember the part of the page now on screen under a name.
    pub fn add_view_mark(&mut self, name: &str) -> bool {
        let name = name.trim();
        if self.cur().view_marks.len() >= MAX_VIEW_MARKS {
            self.status = format!("A page keeps at most {MAX_VIEW_MARKS} named views");
            return false;
        }
        let name = if name.is_empty() { format!("View {}", self.cur().view_marks.len() + 1) } else { name.chars().take(60).collect() };
        let mark = ViewMark { name: name.clone(), center: self.view_center_page(), zoom: self.zoom };
        self.checkpoint();
        self.cur_mut().view_marks.push(mark);
        self.status = format!("Saved the view \"{name}\"");
        true
    }

    /// Show a named view of this page.
    pub fn go_to_view_mark(&mut self, i: usize) {
        let Some(m) = self.cur().view_marks.get(i).cloned() else { return };
        let area = self.canvas_rect;
        if !area.is_positive() || !m.zoom.is_finite() || m.zoom <= 0.0 {
            return;
        }
        self.zoom = m.zoom.clamp(0.1, 8.0);
        self.pan = area.size() * 0.5 - m.center.to_vec2() * self.zoom;
        self.status = format!("View: {}", m.name);
    }

    /// Center the screen on a page point, keeping the zoom.
    pub fn center_on(&mut self, p: Pos2) {
        let area = self.canvas_rect;
        if area.is_positive() && self.zoom > 0.0 {
            self.pan = area.size() * 0.5 - p.to_vec2() * self.zoom;
        }
    }

    pub fn views_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.views_open;
        let mut go: Option<usize> = None;
        let mut del: Option<usize> = None;
        let mut add = false;
        let mut jump: Option<Pos2> = None;
        crate::app::window("Overview and Views").open(&mut open).default_width(300.0).default_pos(pos2(960.0, 180.0)).show(ctx, |ui| {
            let page = self.cur();
            let size = page.size();
            let box_w = ui.available_width().clamp(200.0, 300.0);
            let k = box_w / size.x.max(1.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(box_w, (size.y * k).clamp(40.0, 260.0)), Sense::click_and_drag());
            let k = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
            let origin = rect.min;
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 2.0, if is_dark() { Color32::from_gray(60) } else { Color32::WHITE });
            for s in page.shapes.iter().take(OVERVIEW_SHAPES) {
                let b = s.bounds();
                let r = Rect::from_min_max(origin + b.min.to_vec2() * k, origin + b.max.to_vec2() * k);
                p.rect_filled(r.intersect(rect), 0.0, Color32::from_rgb(0x7F, 0xA6, 0xDD));
            }
            // The part of the page on screen.
            let area = self.canvas_rect;
            if area.is_positive() && self.zoom > 0.0 {
                let lo = (area.min - (area.min + self.pan)) / self.zoom;
                let hi = (area.max - (area.min + self.pan)) / self.zoom;
                let view = Rect::from_min_max(origin + lo * k, origin + hi * k);
                p.rect_stroke(view.intersect(rect.expand(2.0)), 0.0, Stroke::new(2.0, SELECT), egui::StrokeKind::Inside);
            }
            p.rect_stroke(rect, 2.0, Stroke::new(1.0, border()), egui::StrokeKind::Inside);
            if (resp.clicked() || resp.dragged()) && let Some(pt) = resp.interact_pointer_pos() {
                let q = (pt - origin) / k.max(1e-6);
                jump = Some(pos2(q.x.clamp(0.0, size.x), q.y.clamp(0.0, size.y)));
            }
            ui.label(RichText::new(&*crate::locale::t("Click or drag in the map to move there.")).weak().size(11.0));
            ui.separator();
            ui.label(RichText::new(&*crate::locale::t("Named views of this page")).strong());
            let n = self.cur().view_marks.len();
            if n == 0 {
                ui.label(RichText::new(&*crate::locale::t("None yet. Move to a spot, name it and press Save this view.")).weak());
            }
            for i in 0..n {
                ui.horizontal(|ui| {
                    if ui.button(self.cur().view_marks[i].name.clone()).on_hover_text(&*crate::locale::t("Go to this view")).clicked() {
                        go = Some(i);
                    }
                    if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Forget this view")).clicked() {
                        del = Some(i);
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.feat.view_name).hint_text(&*crate::locale::t("Name")).desired_width(150.0));
                if ui.button(&*crate::locale::t("Save this view")).on_hover_text(&*crate::locale::t("Remember the spot and zoom now on screen")).clicked() {
                    add = true;
                }
            });
        });
        self.feat.views_open = open;
        if let Some(pt) = jump {
            self.center_on(pt);
        }
        if let Some(i) = go {
            self.go_to_view_mark(i);
        }
        if let Some(i) = del {
            self.checkpoint();
            self.cur_mut().view_marks.remove(i);
        }
        if add {
            let name = std::mem::take(&mut self.feat.view_name);
            self.add_view_mark(&name);
        }
    }

    /// The welcome tour: a few steps on what to try first. Shown once on a first run (and from File > Help > Welcome Tour).
    pub fn tour_window(&mut self, ctx: &egui::Context) {
        const STEPS: [(&str, &str); 6] = [
            ("Welcome to Crosspatch", "Diagrams for Mac, built for networks and infrastructure. Nothing you draw or paste leaves this Mac: the app has no network access at all."),
            ("Draw", "Drag shapes from the Shapes panel on the left onto the page, or press Cmd-K and type what you want (try \"rectangle\"). Draw lines with the Connector tool and glue them to shapes."),
            ("Build a network from text", "On the Network tab, From Neighbors and From Config read pasted show cdp or running-config text and draw the topology for you. File > From Template > Example network has a ready-made one to try."),
            ("Check it", "Find Weak Points, Trace Path, Failure Test, IP Planner and the other checks on the Network tab read the drawing as a network. Review > Check Diagram applies your own rules."),
            ("Find your way", "Cmd-K searches every command. View > Overview shows a map of the page and remembers named views. The Undo List (File tab) shows every step in words."),
            ("Make it yours", "View > Dark appearance (or the Dark/Light button at the bottom right) switches the look. File > Help & Privacy lists every shortcut and exactly what the app keeps on this Mac."),
        ];
        let mut open = self.feat.tour_open;
        let mut done = false;
        let screen = ctx.content_rect();
        let step = self.feat.tour_step.min(STEPS.len() - 1);
        crate::app::window("Welcome").open(&mut open).default_width(420.0).resizable(false).default_pos(pos2(screen.center().x - 210.0, screen.top() + 110.0)).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t(STEPS[step].0)).strong().size(16.0));
            ui.add_space(4.0);
            ui.label(&*crate::locale::t(STEPS[step].1));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::locale::tf("{} of {}", &[&(step + 1), &STEPS.len()])).weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if step + 1 < STEPS.len() {
                        if ui.button(&*crate::locale::t("Next")).clicked() {
                            self.feat.tour_step = step + 1;
                        }
                    } else if ui.button(&*crate::locale::t("Done")).clicked() {
                        done = true;
                    }
                    if step > 0 && ui.button(&*crate::locale::t("Back")).clicked() {
                        self.feat.tour_step = step - 1;
                    }
                });
            });
        });
        if done || !open {
            self.feat.tour_open = false;
            self.feat.tour_step = 0;
            // Seen: it is not shown again by itself.
            if !self.privacy.seen_tour {
                self.privacy.seen_tour = true;
                self.privacy.save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Document;

    fn app() -> App {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.canvas_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0));
        a.zoom = 1.0;
        a.pan = vec2(0.0, 0.0);
        a
    }

    #[test]
    fn a_named_view_remembers_the_spot_and_zoom_and_comes_back_to_it() {
        let mut a = app();
        a.center_on(pos2(700.0, 500.0));
        a.zoom_by(2.0);
        assert!(a.add_view_mark("Rack row 3"));
        let mark = a.cur().view_marks[0].clone();
        assert_eq!(mark.name, "Rack row 3");
        // Wander off, then come back.
        a.zoom = 0.5;
        a.pan = vec2(-900.0, 40.0);
        a.go_to_view_mark(0);
        assert!((a.zoom - mark.zoom).abs() < 1e-3);
        let on_screen = a.pan + mark.center.to_vec2() * a.zoom;
        assert!((on_screen.x - 500.0).abs() < 1.0 && (on_screen.y - 400.0).abs() < 1.0, "{on_screen:?}");
        // Undo takes the view back out; a nameless one gets a name.
        a.do_undo();
        assert!(a.cur().view_marks.is_empty());
        a.add_view_mark("  ");
        assert_eq!(a.cur().view_marks[0].name, "View 1");
    }

    #[test]
    fn views_are_saved_with_the_drawing_and_old_files_have_none() {
        let mut a = app();
        a.add_view_mark("A");
        let json = serde_json::to_string(&a.doc).unwrap();
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pages[0].view_marks.len(), 1);
        let old = json.replace("\"view_marks\"", "\"other_field\"");
        assert!(serde_json::from_str::<Document>(&old).unwrap().pages[0].view_marks.is_empty());
    }

    #[test]
    fn a_page_keeps_a_limited_number_of_views() {
        let mut a = app();
        for i in 0..MAX_VIEW_MARKS {
            assert!(a.add_view_mark(&format!("v{i}")));
        }
        assert!(!a.add_view_mark("one too many"));
        assert_eq!(a.cur().view_marks.len(), MAX_VIEW_MARKS);
    }

    #[test]
    fn zoom_to_selection_centers_what_is_selected() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.canvas_rect = egui::Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1000.0, 800.0));
        let id = a.cur().shapes[0].id;
        a.selection = vec![Sel::Shape(id)];
        a.zoom_to_selection();
        let s = a.cur().shape(id).unwrap().bounds();
        let on_screen = a.pan + s.center().to_vec2() * a.zoom;
        assert!((on_screen.x - 500.0).abs() < 1.0 && (on_screen.y - 400.0).abs() < 1.0, "{on_screen:?}");
        assert!(a.zoom > 0.1);
    }
}
