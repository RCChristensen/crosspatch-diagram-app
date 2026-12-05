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
            ui.checkbox(&mut app.show_rulers, "Ruler");
            ui.checkbox(&mut app.show_grid, "Grid");
            ui.checkbox(&mut app.show_guides, "Alignment guides");
        });
    });
    group(ui, "Visual Aids", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.snap, "Snap to grid");
        });
    });
    group(ui, "Task Panes", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.show_shapes, "Shapes");
            ui.checkbox(&mut app.show_format, "Format Shape");
        });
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
