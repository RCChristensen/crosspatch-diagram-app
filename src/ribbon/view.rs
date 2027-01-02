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
            // Light, Dark or System (follow the Mac's own setting): the same choice as the button at the bottom right.
            let now = if app.privacy.follow_system { 2 } else if app.privacy.dark { 1 } else { 0 };
            let names = [crate::locale::t("Light"), crate::locale::t("Dark"), crate::locale::t("System")];
            let mut pick = now;
            egui::ComboBox::from_id_salt("appearance_choice")
                .selected_text(&*names[now])
                .width(110.0)
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut pick, i, &**n);
                    }
                })
                .response
                .on_hover_text(&*crate::locale::t("Dark window, ribbon and panels. The drawing's own colors do not change"));
            if pick != now {
                match pick {
                    0 => app.set_appearance(false, false),
                    1 => app.set_appearance(false, true),
                    _ => app.set_appearance(true, app.privacy.dark),
                }
            }
            if ui.checkbox(&mut app.privacy.sketch_look, &*crate::locale::t("Sketch look")).on_hover_text(&*crate::locale::t("Show shapes and lines as if drawn by hand. Only how the drawing looks on screen: the file and its exports are not changed")).changed() {
                app.privacy.save();
            }
            if ui.checkbox(&mut app.privacy.link_glow, &*crate::locale::t("Glow on links")).on_hover_text(&*crate::locale::t("Mark the lines that end on the selected shape with a red glow, narrower where other lines run close by. Only how the drawing looks on screen")).changed() {
                app.privacy.save();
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
