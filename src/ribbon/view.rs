// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the View tab: zoom, grid, panels and presenting.

use super::*;

pub(super) fn view_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Window", |ui| {
        let full = ui.ctx().input(|i| i.viewport().fullscreen).unwrap_or(false);
        if big_button(ui, Icon::Fit, "Full Screen", full, "Fill the whole screen, or go back to a normal window").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
    });
    group(ui, "Present", |ui| {
        if big_button(ui, Icon::Fit, "Present", false, "Show the drawing full screen, one page at a time: arrow keys or Space turn the pages, Esc ends. Nothing can be edited while presenting.").clicked() {
            let ctx = ui.ctx().clone();
            app.start_presenting(&ctx);
        }
    });
    group(ui, "Show", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.show_rulers, &*crate::locale::t("Ruler"));
            ui.checkbox(&mut app.show_grid, &*crate::locale::t("Grid"));
            ui.checkbox(&mut app.show_page_breaks, &*crate::locale::t("Page breaks")).on_hover_text(&*crate::locale::t("Show where the printed sheets end, using the paper and size chosen in the Print window"));
            ui.checkbox(&mut app.show_guides, &*crate::locale::t("Alignment guides")).on_hover_text(&*crate::locale::t("While dragging or resizing, snap to other shapes' edges and middles, and to equal gaps between shapes"));
        });
    });
    group(ui, "Appearance", |ui| {
        column(ui, |ui| {
            let mut dark = app.privacy.dark;
            if ui.checkbox(&mut dark, &*crate::locale::t("Dark appearance")).on_hover_text(&*crate::locale::t("Dark window, ribbon and panels. The drawing's own colors do not change")).changed() {
                app.toggle_dark();
            }
            if ui.checkbox(&mut app.privacy.sketch_look, &*crate::locale::t("Sketch look")).on_hover_text(&*crate::locale::t("Show shapes and lines as if drawn by hand. Only how the drawing looks on screen: the file and its exports are not changed")).changed() {
                app.privacy.save();
            }
            let mut follow = app.privacy.follow_system;
            if ui.checkbox(&mut follow, &*crate::locale::t("Match system")).on_hover_text(&*crate::locale::t("Follow the Mac's own light or dark setting (System Settings > Appearance)")).changed() {
                app.set_appearance(follow, app.privacy.dark);
            }
        });
    });
    group(ui, "Visual Aids", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.snap, &*crate::locale::t("Snap to grid"));
            if ui.button(&*crate::locale::t("Grid and Snap...")).on_hover_text(&*crate::locale::t("Grid spacing, how finely things snap, and the switches for the grid, rulers and guides")).clicked() {
                app.feat.grid_open = true;
            }
            if ui.checkbox(&mut app.privacy.metric_rulers, &*crate::locale::t("Centimeter ruler")).on_hover_text(&*crate::locale::t("Number the rulers in centimeters instead of inches")).changed() {
                app.privacy.save();
            }
        });
    });
    group(ui, "Task Panes", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.show_shapes, &*crate::locale::t("Shapes"));
            ui.checkbox(&mut app.show_format, &*crate::locale::t("Format Shape"));
        });
    });
    group(ui, "Views", |ui| {
        if big_button(ui, Icon::Fit, "Overview", app.feat.views_open, "A map of the page with the part on screen outlined (click in it to move there), and named views you can come back to").clicked() {
            app.feat.views_open = !app.feat.views_open;
        }
        if big_button(ui, Icon::ZoomIn, "Zoom to Selection", false, "Fill the window with the selected shapes").clicked() {
            app.zoom_to_selection();
        }
    });
    group(ui, "Zoom", |ui| {
        if big_button(ui, Icon::Fit, "Fit to Window", false, &format!("Show the whole page ({SYM_CMD}0)")).clicked() {
            app.need_fit = true;
        }
        if big_button(ui, Icon::ZoomIn, "100%", false, "Actual size").clicked() {
            app.zoom_by(1.0 / app.zoom);
        }
        if big_button(ui, Icon::ZoomIn, "Zoom In", false, &format!("Zoom in ({SYM_CMD}+)")).clicked() {
            app.zoom_by(1.25);
        }
        if big_button(ui, Icon::ZoomOut, "Zoom Out", false, &format!("Zoom out ({SYM_CMD}-)")).clicked() {
            app.zoom_by(0.8);
        }
    });
}
