// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the Data tab: generate views, external data, display data and reports.

use super::*;

pub(super) fn data_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Generate View", |ui| {
        menu_big(ui, Icon::Layout, "Generate View", "Make a new page from a table, from plain text or from the devices' data (an org chart, Gantt chart, timeline, flowchart or pivot tree)", |ui| {
            if ui.button(&*crate::locale::t("Org chart from a table...")).on_hover_text(&*crate::locale::t("Name and boss columns (CSV, Excel or a database file) become an org chart")).clicked() {
                app.open_wizard(crate::wizards::Kind::Org);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Active Directory diagram from a table...")).on_hover_text(&*crate::locale::t("An Active Directory export with a distinguished name per row becomes a tree of the domain, its OUs and what sits in them")).clicked() {
                app.open_wizard(crate::wizards::Kind::Directory);
                ui.close();
            }
            if ui.button(&*crate::locale::t("ERD from a database file...")).on_hover_text(&*crate::locale::t("A SQLite database file becomes a box per table listing its columns, with a line (crow's foot at the table that holds the key) for every foreign key")).clicked() {
                app.erd_from_database_dialog();
                ui.close();
            }
            if ui.button(&*crate::locale::t("Gantt chart from a table...")).on_hover_text(&*crate::locale::t("Task, start and end columns become bars on a month scale, with milestones and a today line")).clicked() {
                app.open_wizard(crate::wizards::Kind::Gantt);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Diagram from text...")).on_hover_text(&*crate::locale::t("Type lines like A[Start] --> B{Ready?} and get a flowchart (a small Mermaid-style language, read offline)")).clicked() {
                app.open_text_diagram();
                ui.close();
            }
            if ui.button(&*crate::locale::t("Timeline from a table...")).on_hover_text(&*crate::locale::t("Event and date columns become markers on one line in date order, with names on stems above and below")).clicked() {
                app.open_wizard(crate::wizards::Kind::Timeline);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Pivot diagram...")).on_hover_text(&*crate::locale::t("Break the devices down by their data, level by level, as a tree with counts")).clicked() {
                app.pivot.open = true;
                ui.close();
            }
        });
    });
    group(ui, "External Data", |ui| {
        if big_button(ui, Icon::Open, "Link Data", app.link.open, "Fill shape data from a spreadsheet (CSV or Excel), matched by hostname or label").clicked() {
            app.link_data_dialog();
        }
        let linked = app.doc.data_link.is_some();
        if big_button(ui, Icon::RotateR, "Refresh Data", false, "Re-read the linked spreadsheet").clicked() && linked {
            app.refresh_data();
        } else if !linked {
            // (Refresh is only useful once a spreadsheet is linked.)
        }
    });
    group(ui, "Display Data", |ui| {
        if big_button(ui, Icon::Layout, "Macros", app.macros.open, "Run or write a saved list of commands (select where Status = Down, set fill red...) on this page").clicked() {
            app.macros.open = !app.macros.open;
        }
        if big_button(ui, Icon::Callout, "Data Visuals", app.net.visuals_open, "Draw bars, icons and badges on shapes from their data (CPU load as a bar, Status as a tick or cross, a value in a badge)").clicked() {
            app.net.visuals_open = !app.net.visuals_open;
        }
        let labels = app.data_labels();
        menu_big(ui, Icon::Callout, "Data Graphics", "Show shape data fields under each shape", |ui| {
            if labels.is_empty() {
                ui.label(&*crate::locale::t("No shape data on this page yet."));
            }
            for l in &labels {
                let mut on = app.cur().data_graphics.contains(l);
                if ui.checkbox(&mut on, l).changed() {
                    app.checkpoint();
                    let dg = &mut app.cur_mut().data_graphics;
                    if on {
                        dg.push(l.clone());
                    } else {
                        dg.retain(|x| x != l);
                    }
                }
            }
            if !app.cur().data_graphics.is_empty() {
                ui.separator();
                if ui.button(&*crate::locale::t("Hide all")).clicked() {
                    app.checkpoint();
                    app.cur_mut().data_graphics.clear();
                    ui.close();
                }
            }
        });
    });
    group(ui, "Reports", |ui| {
        if big_button(ui, Icon::Export, "Shape Data Report", false, "Export every shape's data to a spreadsheet").clicked() {
            app.export_shape_report();
        }
        if big_button(ui, Icon::Export, "Excel Workbook", false, "One Excel file with the cable list, inventory and shape data on separate sheets").clicked() {
            app.export_excel();
        }
    });
}
