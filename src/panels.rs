// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Quick access bar, Shapes panel, Format panel, page tabs and status bar.

use crate::app::*;
use crate::model::*;
use crate::render;
use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense, Stroke, pos2, vec2};

mod format;
mod shapes;
#[cfg(test)]
pub(crate) use shapes::kind_matches_search;

impl App {
    pub fn quick_access_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("qat")
            .exact_size(30.0)
            .frame(egui::Frame::new().fill(ACCENT).inner_margin(Margin::symmetric(8, 0)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let logo = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover()).0;
                    ui.painter().rect_filled(logo, 3.0, Color32::WHITE);
                    ui.painter().rect_filled(Rect::from_min_size(logo.min + vec2(4.0, 4.0), vec2(7.0, 6.0)), 1.0, ACCENT);
                    ui.painter().rect_filled(Rect::from_min_size(logo.min + vec2(9.0, 10.0), vec2(7.0, 6.0)), 1.0, ACCENT);
                    ui.add_space(8.0);
                    if qat_button(ui, SYM_SAVE, &format!("Save ({SYM_CMD}S)")).clicked() {
                        self.save(false);
                    }
                    if qat_button(ui, SYM_UNDO, &format!("Undo ({SYM_CMD}Z)")).clicked() {
                        self.do_undo();
                    }
                    if qat_button(ui, SYM_REDO, &format!("Redo ({SYM_SHIFT}{SYM_CMD}Z)")).clicked() {
                        self.do_redo();
                    }
                    if qat_button(ui, "\u{1F50D}", &format!("Tell me what you want to do ({SYM_CMD}K)")).clicked() {
                        self.open_command_search();
                    }
                    let title = format!("{} - {}", self.doc_title(), crate::app_title());
                    let r = ui.max_rect();
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, title, FontId::proportional(13.0), Color32::WHITE);
                });
            });
    }

    pub fn page_tabs(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("pagetabs")
            .exact_size(28.0)
            .frame(
                egui::Frame::new()
                    .fill(band())
                    .stroke(Stroke::new(1.0, border()))
                    .inner_margin(Margin::symmetric(6, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui.add(egui::Button::new(RichText::new(SYM_LEFT).size(16.0)).frame(false)).clicked() && self.page > 0 {
                        self.switch_page(self.page - 1);
                    }
                    if ui.add(egui::Button::new(RichText::new(SYM_RIGHT).size(16.0)).frame(false)).clicked() && self.page + 1 < self.doc.pages.len() {
                        self.switch_page(self.page + 1);
                    }
                    ui.add_space(6.0);
                    let mut action: Option<(&str, usize)> = None;
                    let mut bg_toggle: Option<usize> = None;
                    let mut bg_choose: Option<(usize, Option<String>)> = None;
                    let mut bg_everywhere: Option<String> = None;
                    let can_delete = self.doc.pages.len() > 1;
                    // Dragging a page tab sideways moves the page: where each tab is, the one being dragged, and the one just let go.
                    let mut tab_rects: Vec<egui::Rect> = Vec::new();
                    let (mut dragging, mut dropped): (Option<usize>, Option<usize>) = (None, None);
                    for i in 0..self.doc.pages.len() {
                        if self.renaming_page == Some(i) {
                            let r = ui.add(egui::TextEdit::singleline(&mut self.rename_text).desired_width(90.0));
                            tab_rects.push(r.rect);
                            if !self.rename_focused {
                                r.request_focus();
                                self.rename_focused = true;
                            }
                            // Esc gives the edit up; Return or a click anywhere else keeps the new name.
                            if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
                                action = Some(("cancelrename", i));
                            } else if r.lost_focus() {
                                action = Some(("rename", i));
                            }
                            continue;
                        }
                        let active = i == self.page;
                        let name = if self.doc.pages[i].is_background { format!("\u{25A6} {}", self.doc.pages[i].name) } else { self.doc.pages[i].name.clone() };
                        let galley = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(12.5), Color32::BLACK);
                        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 24.0), Sense::click_and_drag());
                        tab_rects.push(rect);
                        if resp.dragged() {
                            dragging = Some(i);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                        if resp.drag_stopped() {
                            dropped = Some(i);
                        }
                        a11y_button(ui, &resp, &format!("Page {name}"), Some(i == self.page));
                        let p = ui.painter();
                        if active {
                            p.rect(rect, CornerRadius { nw: 0, ne: 0, sw: 3, se: 3 }, surface(), Stroke::new(1.0, border()), egui::StrokeKind::Inside);
                            p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(2.0, ACCENT));
                        } else if resp.hovered() {
                            p.rect_filled(rect, 3.0, gray(225));
                        } else if self.doc.pages[i].generated.is_some() {
                            // A page made from another (a view) is tinted blue so it is plain it is a new page.
                            p.rect_filled(rect, 3.0, Color32::from_rgb(0xDC, 0xE9, 0xFA));
                        }
                        let color = if active { accent_ink() } else { gray(60) };
                        p.text(rect.center(), egui::Align2::CENTER_CENTER, name, FontId::proportional(12.5), color);
                        let resp = if self.doc.pages[i].generated.is_some() { resp.on_hover_text(&*crate::locale::t("A page generated from another one (a view). The page it was made from is unchanged.")) } else { resp };
                        if resp.clicked() {
                            action = Some(("switch", i));
                        }
                        if resp.double_clicked() {
                            action = Some(("startrename", i));
                        }
                        resp.context_menu(|ui| {
                            if ui.button(&*crate::locale::t("Rename")).clicked() {
                                action = Some(("startrename", i));
                                ui.close();
                            }
                            // Background pages: a shared border, logo or header drawn under other pages.
                            let is_bg = self.doc.pages[i].is_background;
                            if ui.button(if is_bg { "\u{2713} Use as a background page" } else { "Use as a background page" }).clicked() {
                                bg_toggle = Some(i);
                                ui.close();
                            }
                            if !is_bg {
                                let backs: Vec<String> = self.doc.pages.iter().filter(|p| p.is_background).map(|p| p.name.clone()).collect();
                                let current = self.doc.pages[i].background_page.clone();
                                ui.menu_button(&*crate::locale::t("Background page"), |ui| {
                                    if backs.is_empty() {
                                        ui.label(&*crate::locale::t("No background pages yet: right-click a page and choose Use as a background page."));
                                    }
                                    if !backs.is_empty() && ui.selectable_label(current.is_none(), &*crate::locale::t("None")).clicked() {
                                        bg_choose = Some((i, None));
                                        ui.close();
                                    }
                                    for b in &backs {
                                        if ui.selectable_label(current.as_deref() == Some(b.as_str()), b).clicked() {
                                            bg_choose = Some((i, Some(b.clone())));
                                            ui.close();
                                        }
                                        if ui.small_button(format!("Use \"{b}\" on every page")).clicked() {
                                            bg_everywhere = Some(b.clone());
                                            ui.close();
                                        }
                                    }
                                });
                            }
                            if ui.add_enabled(i > 0, egui::Button::new(&*crate::locale::t("Move left"))).clicked() {
                                action = Some(("moveleft", i));
                                ui.close();
                            }
                            if ui.add_enabled(i + 1 < self.doc.pages.len(), egui::Button::new(&*crate::locale::t("Move right"))).clicked() {
                                action = Some(("moveright", i));
                                ui.close();
                            }
                            if ui.button(&*crate::locale::t("Duplicate")).clicked() {
                                action = Some(("duplicate", i));
                                ui.close();
                            }
                            if ui.add_enabled(can_delete, egui::Button::new(&*crate::locale::t("Delete"))).clicked() {
                                action = Some(("delete", i));
                                ui.close();
                            }
                        });
                    }
                    if let (Some(from), Some(x)) = (dragging.or(dropped), ui.input(|inp| inp.pointer.interact_pos().or(inp.pointer.latest_pos()).map(|q| q.x))) {
                        let centers: Vec<f32> = tab_rects.iter().map(|r| r.center().x).collect();
                        let to = drop_slot(&centers, from, x);
                        if dragging.is_some() && tab_rects.len() > 1 {
                            // A line where the page would go.
                            let others: Vec<egui::Rect> = tab_rects.iter().enumerate().filter(|(k, _)| *k != from).map(|(_, r)| *r).collect();
                            let mx = if to < others.len() { others[to].min.x - 1.0 } else { others.last().map_or(0.0, |r| r.max.x + 1.0) };
                            let (top, bottom) = (tab_rects[0].min.y, tab_rects[0].max.y);
                            ui.painter().line_segment([pos2(mx, top), pos2(mx, bottom)], Stroke::new(2.5, ACCENT));
                        }
                        if let Some(d) = dropped
                            && to != d
                        {
                            self.move_page(d, to);
                        }
                    }
                    if ui.add(egui::Button::new(RichText::new(&*crate::locale::t("+")).size(15.0)).frame(false)).on_hover_text(&*crate::locale::t("Insert page")).clicked() {
                        self.new_page();
                    }
                    if let Some(i) = bg_toggle {
                        let on = !self.doc.pages[i].is_background;
                        self.set_is_background(i, on);
                    }
                    if let Some((i, b)) = bg_choose {
                        self.set_background_of(i, b);
                    }
                    if let Some(name) = bg_everywhere {
                        self.use_background_everywhere(&name);
                    }
                    match action {
                        Some(("switch", i)) => self.switch_page(i),
                        Some(("startrename", i)) => {
                            self.renaming_page = Some(i);
                            self.rename_text = self.doc.pages[i].name.clone();
                            self.rename_focused = false;
                        }
                        Some(("cancelrename", _)) => self.renaming_page = None,
                        Some(("rename", i)) => {
                            let t = self.rename_text.trim().to_string();
                            if !t.is_empty() {
                                self.checkpoint();
                                let got = self.rename_page(i, &t);
                                if got != t {
                                    self.status = format!("A page called {t} already exists, so this one is named {got}");
                                }
                            }
                            self.renaming_page = None;
                        }
                        Some(("moveleft", i)) => self.move_page(i, i.saturating_sub(1)),
                        Some(("moveright", i)) => self.move_page(i, i + 1),
                        Some(("duplicate", i)) => self.duplicate_page(i),
                        Some(("delete", i)) => self.delete_page(i),
                        _ => {}
                    }
                });
            });
    }

    pub fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .exact_size(24.0)
            .frame(egui::Frame::new().fill(band()).inner_margin(Margin::symmetric(10, 0)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let small = |t: String| RichText::new(t).size(11.5).color(gray(70));
                    ui.label(small(crate::locale::tf("Page {} of {}", &[&(self.page + 1), &self.doc.pages.len()])));
                    ui.separator();
                    if self.doc.info.marked_final {
                        ui.label(small(crate::locale::t("Marked as final").into_owned()).strong());
                        ui.separator();
                    }
                    let ids = self.selected_shapes();
                    if ids.len() == 1 && self.selection.len() == 1 {
                        if let Some(s) = self.cur().shape(ids[0]) {
                            ui.label(small(format!(
                                "{}: {:.2} in.   {}: {:.2} in.   {}: {:.0}{SYM_DEG}",
                                crate::locale::t("Width"),
                                s.size.x / PX_PER_INCH,
                                crate::locale::t("Height"),
                                s.size.y / PX_PER_INCH,
                                crate::locale::t("Angle"),
                                s.angle
                            )));
                            ui.separator();
                        }
                    } else if !self.selection.is_empty() {
                        ui.label(small(crate::locale::tf("{} items selected", &[&self.selection.len()])));
                        ui.separator();
                    }
                    ui.label(small(crate::locale::t(&self.status).into_owned()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui
                            .add(egui::Button::new(&*crate::locale::t(SYM_FIT)).frame(false))
                            .on_hover_text(format!("Fit page to window ({SYM_CMD}0)"))
                            .clicked()
                        {
                            self.need_fit = true;
                        }
                        if ui.selectable_label(self.show_grid, &*crate::locale::t("Grid")).on_hover_text(&*crate::locale::t("Show or hide the grid lines on the page")).clicked() {
                            self.show_grid = !self.show_grid;
                        }
                        ui.label(small(format!("{:.0}%", self.zoom * 100.0)));
                        if ui.add(egui::Button::new(&*crate::locale::t("+")).frame(false).small()).clicked() {
                            self.zoom_by(1.2);
                        }
                        let mut z = self.zoom;
                        let resp = ui.add_sized([120.0, 16.0], egui::Slider::new(&mut z, 0.1..=4.0).logarithmic(true).show_value(false));
                        if resp.changed() {
                            self.zoom_by(z / self.zoom);
                        }
                        if ui.add(egui::Button::new(SYM_MINUS).frame(false).small()).clicked() {
                            self.zoom_by(1.0 / 1.2);
                        }
                        ui.separator();
                        // Light, dark or follow the Mac: beside the language, since both are about how the app looks and reads.
                        let label = if self.privacy.follow_system { "System" } else if self.privacy.dark { "Dark" } else { "Light" };
                        if ui.selectable_label(self.privacy.dark, &*crate::locale::t(label)).on_hover_text(&*crate::locale::t("Click to go round: Light, Dark, then System (follow the Mac's own light or dark setting). The drawing's colors do not change")).clicked() {
                            self.cycle_appearance();
                        }
                        // The language and spelling: US English unless another is chosen (saved with the other settings).
                        let here = crate::locale::current();
                        ui.menu_button(small(here.label().into()), |ui| {
                            for l in crate::locale::Locale::ALL {
                                if ui.selectable_label(l == here, l.label()).clicked() {
                                    crate::locale::set_current(l);
                                    self.privacy.language = l.code().to_string();
                                    self.privacy.save();
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            });
    }
}

/// Where a page tab dragged to `x` lands: how many of the other tabs have their middle to the left of it (so the tab ends up between them and the rest).
/// `centers` are the middles of all the tabs, `dragged` the one being moved.
pub fn drop_slot(centers: &[f32], dragged: usize, x: f32) -> usize {
    centers.iter().enumerate().filter(|(k, c)| *k != dragged && **c < x).count()
}

fn qat_button(ui: &mut egui::Ui, icon: &str, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
    a11y_button(ui, &resp, tip, None);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 3.0, ACCENT_DARK);
    }
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon, FontId::proportional(14.0), Color32::WHITE);
    resp.on_hover_text(tip)
}

fn section(ui: &mut egui::Ui, name: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(name.to_uppercase()).size(11.0).strong().color(accent_ink()));
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment([pos2(r.min.x, r.min.y), pos2(r.max.x, r.min.y)], Stroke::new(1.0, border()));
    ui.add_space(4.0);
}
