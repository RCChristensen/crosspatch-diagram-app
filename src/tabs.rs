// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Several drawings open at once, each in its own tab (like PDF tabs in Acrobat).
//!
//! The active drawing lives in the `App` fields; the others are parked as `DocTab`s and
//! swapped in when you click their tab.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Sense, Stroke, Vec2, vec2};
use std::path::PathBuf;

pub struct DocTab {
    pub doc: Document,
    pub page: usize,
    pub undo: Vec<(Document, usize)>,
    pub redo: Vec<(Document, usize)>,
    pub saved_depth: Option<usize>,
    pub saved_doc: Option<Document>,
    pub selection: Vec<Sel>,
    pub file: Option<PathBuf>,
    pub dirty: bool,
    pub zoom: f32,
    pub pan: Vec2,
    pub need_fit: bool,
    pub name: String,
}

impl DocTab {
    fn title(&self) -> String {
        self.file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.name.clone())
    }
}

impl App {
    /// Move the active drawing out of the App into a parked tab.
    fn park(&mut self) -> DocTab {
        self.commit_edit();
        self.drag = Drag::None;
        DocTab {
            doc: std::mem::replace(&mut self.doc, Document::blank()),
            page: self.page,
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            saved_depth: self.saved_depth.replace(0),
            saved_doc: self.saved_doc.take(),
            selection: std::mem::take(&mut self.selection),
            file: self.file.take(),
            dirty: self.dirty,
            zoom: self.zoom,
            pan: self.pan,
            need_fit: self.need_fit,
            name: self.doc_name.clone(),
        }
    }

    fn unpark(&mut self, t: DocTab) {
        self.doc = t.doc;
        self.page = t.page.min(self.doc.pages.len().saturating_sub(1));
        self.undo = t.undo;
        self.redo = t.redo;
        self.saved_depth = t.saved_depth;
        self.saved_doc = t.saved_doc;
        self.feat.undo_serial += 1;
        self.selection = t.selection;
        self.file = t.file;
        self.dirty = t.dirty;
        self.zoom = t.zoom;
        self.pan = t.pan;
        self.need_fit = t.need_fit;
        self.doc_name = t.name;
        self.editing = None;
        self.drag = Drag::None;
    }

    pub fn switch_tab(&mut self, i: usize) {
        if i == self.active_tab || i >= self.tabs.len() {
            return;
        }
        let cur = self.park();
        self.tabs[self.active_tab] = Some(cur);
        if let Some(t) = self.tabs[i].take() {
            self.unpark(t);
        }
        self.active_tab = i;
    }

    /// Open a new, empty drawing in its own tab and switch to it.
    pub fn new_tab(&mut self) {
        let cur = self.park();
        self.tabs[self.active_tab] = Some(cur);
        self.untitled += 1;
        self.doc_name = format!("Drawing{}", self.untitled);
        self.doc = Document::blank();
        self.page = 0;
        self.dirty = false;
        self.need_fit = true;
        self.tabs.push(None);
        self.active_tab = self.tabs.len() - 1;
        self.status = "New drawing".into();
    }

    /// An untouched drawing that a newly opened file can simply replace.
    pub fn is_pristine(&self) -> bool {
        self.file.is_none() && !self.dirty && self.undo.is_empty()
    }

    /// Close a tab now (no questions asked). The last tab is replaced by a blank drawing.
    pub fn close_tab_now(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            // Nothing else is open, so the fresh drawing starts the numbering over instead of counting up forever.
            self.untitled = 1;
            let _ = self.park();
            self.doc_name = "Drawing1".into();
            self.dirty = false;
            self.need_fit = true;
            return;
        }
        if i == self.active_tab {
            let next = if i + 1 < self.tabs.len() { i + 1 } else { i - 1 };
            self.switch_tab(next);
        }
        self.tabs.remove(i);
        if self.active_tab > i {
            self.active_tab -= 1;
        }
    }

    /// The next drawing with unsaved changes (the one on screen first).
    pub fn next_unsaved_tab(&self) -> Option<usize> {
        if self.dirty {
            return Some(self.active_tab);
        }
        self.tabs.iter().position(|t| t.as_ref().is_some_and(|t| t.dirty))
    }

    /// Close with a "save changes?" question when the drawing has unsaved work.
    pub fn request_close_tab(&mut self, i: usize) {
        self.settle_unsaved_marks();
        let dirty = if i == self.active_tab { self.dirty } else { self.tabs.get(i).and_then(|t| t.as_ref()).is_some_and(|t| t.dirty) };
        if dirty {
            self.switch_tab(i);
            self.closing_tab = Some(self.active_tab);
        } else {
            self.close_tab_now(i);
        }
    }

    pub(crate) fn tab_title(&self, i: usize) -> (String, bool) {
        if i == self.active_tab {
            let name = self.file.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| self.doc_name.clone());
            (name, self.dirty)
        } else {
            match self.tabs.get(i).and_then(|t| t.as_ref()) {
                Some(t) => (t.title(), t.dirty),
                None => ("Drawing".into(), false),
            }
        }
    }

    pub fn tab_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("doctabs")
            .exact_size(30.0)
            .frame(egui::Frame::new().fill(band()).stroke(Stroke::new(1.0, border())).inner_margin(Margin { left: 6, right: 6, top: 4, bottom: 0 }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let mut switch = None;
                    let mut close = None;
                    for i in 0..self.tabs.len() {
                        let (name, dirty) = self.tab_title(i);
                        let active = i == self.active_tab;
                        let label = if dirty { format!("{SYM_DOT} {name}") } else { name.clone() };
                        let g = ui.painter().layout_no_wrap(label.clone(), FontId::proportional(12.5), Color32::BLACK);
                        let w = (g.size().x + 44.0).clamp(110.0, 240.0);
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
                        a11y_button(ui, &resp, &format!("Drawing {name}"), Some(active));
                        let p = ui.painter();
                        let fill = if active {
                            surface()
                        } else if resp.hovered() {
                            panel_bg()
                        } else {
                            pick_tab()
                        };
                        p.rect(rect, CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, fill, Stroke::new(1.0, border()), egui::StrokeKind::Inside);
                        if active {
                            p.line_segment([rect.left_top() + vec2(3.0, 1.0), rect.right_top() + vec2(-3.0, 1.0)], Stroke::new(2.5, ACCENT));
                        }
                        // Small page icon, title, and a close button.
                        let icon = egui::Rect::from_min_size(rect.left_center() + vec2(8.0, -6.0), vec2(9.0, 12.0));
                        p.rect(icon, 1.0, Color32::WHITE, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
                        let text_rect = egui::Rect::from_min_max(rect.left_top() + vec2(22.0, 0.0), rect.right_bottom() - vec2(22.0, 0.0));
                        p.with_clip_rect(text_rect).text(text_rect.left_center(), Align2::LEFT_CENTER, &label, FontId::proportional(12.5), if active { gray(20) } else { gray(70) });
                        let x_rect = egui::Rect::from_center_size(rect.right_center() - vec2(12.0, 0.0), vec2(16.0, 16.0));
                        let x_resp = ui.interact(x_rect, ui.scope_id().with(("close-tab", i)), Sense::click());
                        if x_resp.hovered() {
                            p.rect_filled(x_rect, 3.0, gray(210));
                        }
                        if active || resp.hovered() || x_resp.hovered() {
                            p.text(x_rect.center(), Align2::CENTER_CENTER, SYM_CLOSE, FontId::proportional(14.0), gray(80));
                        }
                        if x_resp.on_hover_text(format!("Close ({SYM_CMD}W)")).clicked() {
                            close = Some(i);
                        } else if resp.clicked() {
                            switch = Some(i);
                        }
                        if resp.middle_clicked() {
                            close = Some(i);
                        }
                        resp.on_hover_text(self.tab_path(i));
                    }
                    if ui.add(egui::Button::new(RichText::new(&*crate::locale::t("+")).size(16.0)).frame(false)).on_hover_text(format!("New drawing ({SYM_CMD}N)")).clicked() {
                        self.new_tab();
                    }
                    if let Some(i) = close {
                        self.request_close_tab(i);
                    } else if let Some(i) = switch {
                        self.switch_tab(i);
                    }
                });
            });
    }

    fn tab_path(&self, i: usize) -> String {
        let file = if i == self.active_tab { self.file.clone() } else { self.tabs.get(i).and_then(|t| t.as_ref()).and_then(|t| t.file.clone()) };
        file.map(|f| f.display().to_string()).unwrap_or_else(|| "Not saved yet".into())
    }

    /// "Save changes?" dialog shown when closing a tab with unsaved work.
    pub fn close_prompt(&mut self, ctx: &egui::Context) {
        let Some(i) = self.closing_tab else { return };
        let (name, _) = self.tab_title(i);
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("close-tab-prompt")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(format!("Save changes to \u{201C}{name}\u{201D}?")).size(15.0).strong());
            ui.add_space(4.0);
            ui.label(&*crate::locale::t("Your changes will be lost if you don't save them."));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Don't Save")).clicked() {
                    choice = Some(0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new(&*crate::locale::t("Save")).color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        choice = Some(2);
                    }
                    if ui.button(&*crate::locale::t("Cancel")).clicked() {
                        choice = Some(1);
                    }
                });
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some(1);
        }
        if let Some(c) = choice {
            self.apply_close_choice(i, c);
        }
    }

    /// What the "Save changes?" buttons do: 0 Don't Save, 2 Save, anything else Cancel.
    pub fn apply_close_choice(&mut self, i: usize, choice: u8) {
        match choice {
            0 => {
                self.closing_tab = None;
                // Don't Save means it: the drawing's recovery copy is removed along with it, and no other is made.
                self.dirty = false;
                self.close_tab_now(i);
                self.autosave_now();
            }
            2 => {
                self.closing_tab = None;
                self.save(false);
                if !self.dirty {
                    self.close_tab_now(i);
                } else {
                    // Saving was canceled or failed: nothing closes.
                    self.quitting = false;
                }
            }
            _ => {
                self.closing_tab = None;
                self.quitting = false;
            }
        }
    }
}

