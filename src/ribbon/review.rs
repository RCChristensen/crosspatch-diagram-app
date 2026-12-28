// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the Review tab: checks, rules, comments and comparing drawings.

use super::*;

pub(super) fn review_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Proofing", |ui| {
        if big_button(ui, Icon::SelectAll, "Accessibility", app.access.is_some(), "Find pictures with no description, text that is hard to read, and very small text").clicked() {
            app.run_access_check();
        }
    });
    group(ui, "Compare", |ui| {
        if big_button(ui, Icon::Layout, "Compare Tabs", app.delta.open, "Keep the planned design, the as-built drawing and the current version each in its own tab, then make a new tab that shows what differs: shapes and lines planned and not built (red dashed), built or new without being planned (green), and written differently (amber). Works for any drawing, not only networks").clicked() {
            app.open_delta();
        }
        if big_button(ui, Icon::Layout, "Compare Drawings", app.compare.open, "Pick another drawing file and list what was added, taken out and changed compared with this one. Nothing in either drawing is changed.").clicked() {
            app.compare_dialog();
        }
    });
    group(ui, "Diagram Rules", |ui| {
        if big_button(ui, Icon::SelectAll, "Check Diagram", app.validate.results_open, "Test this page against your own rules (every decision has two exits, every switch has an IP address...) and list what breaks them").clicked() {
            app.check_diagram();
        }
        if big_button(ui, Icon::Layout, "Rules", app.validate.rules_open, "Write the rules this page is checked against").clicked() {
            app.validate.rules_open = !app.validate.rules_open;
        }
    });
    group(ui, "Comments", |ui| {
        if big_button(ui, Icon::Callout, "New Comment", false, "Add a comment next to the selected shape, or on the page when nothing is selected").clicked() {
            app.add_comment();
        }
        if big_button(ui, Icon::Callout, "Comments", app.feat.comments_open, "Show the comments on this page").clicked() {
            app.feat.comments_open = !app.feat.comments_open;
        }
        column(ui, |ui| {
            ui.checkbox(&mut app.feat.show_comments, &*crate::locale::t("Show markers"));
        });
    });
    group(ui, "Editing", |ui| {
        if big_button(ui, Icon::SelectAll, "Find & Replace", app.feat.find_open, &format!("Search text on every page ({SYM_CMD}F)")).clicked() {
            app.feat.find_open = !app.feat.find_open;
        }
        if big_button(ui, Icon::Text, "Spelling", false, "Check spelling of shape text").clicked() {
            app.start_spellcheck();
        }
    });
    group(ui, "Organize", |ui| {
        if big_button(ui, Icon::Group, "Layers", app.feat.layers_open, "Show, hide and lock groups of shapes").clicked() {
            app.feat.layers_open = !app.feat.layers_open;
        }
    });
    group(ui, "Protect", |ui| {
        if big_button(ui, Icon::Save, "Mark as Final", app.doc.info.marked_final, "Lock the drawing against changes made by accident: edits are not kept until you choose this again. There is no password, so it stops slips, not people").clicked() {
            app.toggle_final();
        }
    });
    group(ui, "Reports", |ui| {
        if big_button(ui, Icon::Export, "Shape Data Report", false, "Export every shape's data (IP, hostname...) to a spreadsheet").clicked() {
            app.export_shape_report();
        }
    });
}
