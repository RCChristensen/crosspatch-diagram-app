// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Grid, ruler and snap settings (View > Visual Aids > Grid and Snap): how far apart the grid lines are, how finely things snap to them, and the
//! switches that go with them (grid, rulers, snap to grid, alignment guides, centimeter ruler). The choices are kept with the other settings.

use crate::app::*;
use eframe::egui::{self, RichText, pos2};

/// The grid line spacing the program starts with: a quarter inch, in page pixels.
pub const DEFAULT_GRID: f32 = crate::model::PX_PER_INCH / 4.0;
/// Closest and furthest apart the grid lines may be (page pixels).
pub const MIN_GRID: f32 = 4.0;
pub const MAX_GRID: f32 = 240.0;
/// Snap points per grid step: on the lines only, half way between them too (the starting choice), or every quarter.
pub const DIVISIONS: [u8; 3] = [1, 2, 4];

impl App {
    /// The distance between grid lines in page pixels, always a sane number.
    pub fn grid_step(&self) -> f32 {
        let g = self.privacy.grid_step;
        if g.is_finite() { g.clamp(MIN_GRID, MAX_GRID) } else { DEFAULT_GRID }
    }

    /// The distance things snap to (the grid step divided by the snap divisions).
    pub fn snap_step(&self) -> f32 {
        let d = if DIVISIONS.contains(&self.privacy.snap_divisions) { self.privacy.snap_divisions } else { 2 };
        (self.grid_step() / d as f32).max(1.0)
    }

    /// One ruler unit in page pixels: an inch, or a centimeter with the centimeter ruler.
    fn ruler_unit_px(&self) -> f32 {
        if self.privacy.metric_rulers { crate::model::PX_PER_INCH / 2.54 } else { crate::model::PX_PER_INCH }
    }

    pub fn grid_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.grid_open;
        let unit_px = self.ruler_unit_px();
        let unit = if self.privacy.metric_rulers { "cm" } else { "in" };
        let mut changed = false;
        crate::app::window("Grid and Snap").open(&mut open).resizable(false).default_width(320.0).default_pos(pos2(520.0, 220.0)).show(ctx, |ui| {
            egui::Grid::new("grid_set").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Grid lines every"));
                ui.horizontal(|ui| {
                    let mut v = self.grid_step() / unit_px;
                    if ui.add(egui::DragValue::new(&mut v).speed(0.01).range((MIN_GRID / unit_px)..=(MAX_GRID / unit_px)).max_decimals(3)).changed() {
                        self.privacy.grid_step = (v * unit_px).clamp(MIN_GRID, MAX_GRID);
                        changed = true;
                    }
                    ui.label(unit);
                    if ui.small_button(&*crate::locale::t("Reset")).on_hover_text(&*crate::locale::t("A quarter inch")).clicked() {
                        self.privacy.grid_step = DEFAULT_GRID;
                        changed = true;
                    }
                });
                ui.end_row();
                ui.label(&*crate::locale::t("Snap to"));
                egui::ComboBox::from_id_salt("snap_div").selected_text(&*crate::locale::t(match self.privacy.snap_divisions { 1 => "the grid lines", 4 => "every quarter of a grid step", _ => "every half grid step" })).show_ui(ui, |ui| {
                    for (d, text) in [(1u8, "the grid lines"), (2, "every half grid step"), (4, "every quarter of a grid step")] {
                        if ui.selectable_value(&mut self.privacy.snap_divisions, d, &*crate::locale::t(text)).changed() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            });
            ui.separator();
            ui.checkbox(&mut self.show_grid, &*crate::locale::t("Show the grid"));
            ui.checkbox(&mut self.snap, &*crate::locale::t("Snap to the grid while dragging"));
            ui.checkbox(&mut self.show_guides, &*crate::locale::t("Alignment guides (snap to other shapes' edges, middles and equal gaps)"));
            ui.checkbox(&mut self.show_rulers, &*crate::locale::t("Show the rulers"));
            if ui.checkbox(&mut self.privacy.metric_rulers, &*crate::locale::t("Centimeter ruler (inches when off)")).changed() {
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} guide line(s) on this page. Drag from a ruler to add one.", self.cur().ruler_guides.len())).size(11.0).weak());
                if ui.add_enabled(!self.cur().ruler_guides.is_empty(), egui::Button::new(&*crate::locale::t("Clear"))).clicked() {
                    self.clear_ruler_guides();
                }
            });
            ui.label(RichText::new(format!("Snapping every {:.2} {unit}.", self.snap_step() / unit_px)).size(11.0).weak());
        });
        self.feat.grid_open = open;
        if changed {
            self.privacy.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::with_ctx(&egui::Context::default(), None, Vec::new(), false)
    }

    #[test]
    fn the_defaults_keep_the_old_grid_and_snap_and_odd_values_are_made_sane() {
        let mut a = app();
        assert_eq!((a.grid_step(), a.snap_step()), (24.0, 12.0), "a quarter inch of grid, snapping every half step as before");
        a.privacy.grid_step = 48.0;
        a.privacy.snap_divisions = 4;
        assert_eq!(a.snap_step(), 12.0);
        a.privacy.snap_divisions = 1;
        assert_eq!(a.snap_step(), 48.0);
        // Nonsense from a damaged settings file: clamped or replaced, never zero, negative or NaN.
        for bad in [0.0, -5.0, f32::NAN, f32::INFINITY, 1.0e9] {
            a.privacy.grid_step = bad;
            a.privacy.snap_divisions = 7;
            let (g, s) = (a.grid_step(), a.snap_step());
            assert!(g.is_finite() && (MIN_GRID..=MAX_GRID).contains(&g) && s >= 1.0 && s.is_finite(), "{bad}: {g} {s}");
        }
    }

    #[test]
    fn dragging_snaps_to_the_chosen_step_and_the_settings_survive_a_save() {
        let mut a = app();
        a.privacy.grid_step = 40.0;
        a.privacy.snap_divisions = 1;
        let id = a.add_shape(crate::model::ShapeKind::Rectangle, pos2(333.0, 217.0));
        let s = a.cur().shape(id).unwrap();
        let tl = s.center - s.size / 2.0;
        assert!((tl.x / 40.0 - (tl.x / 40.0).round()).abs() < 1e-3 && (tl.y / 40.0 - (tl.y / 40.0).round()).abs() < 1e-3, "new shapes land on the 40 px grid: {tl:?}");
        let json = serde_json::to_string(&a.privacy).unwrap();
        let back = crate::privacy::Privacy::from_json(&json).unwrap();
        assert_eq!((back.grid_step, back.snap_divisions), (40.0, 1));
        assert_eq!(crate::privacy::Privacy::from_json("{}").unwrap().grid_step, DEFAULT_GRID, "old settings get the default");
    }
}
