// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! File > Help & Privacy: how to get started, the keyboard shortcuts, and a plain statement of what the app does with your files and
//! the network. The text is written here (not fetched from anywhere); folders are shown with your home folder written as `~`.

use crate::app::{App, SYM_CMD};
use eframe::egui::{self, Align2, Color32, RichText};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HelpTab {
    #[default]
    Start,
    Keys,
    Privacy,
}

/// The shortcuts the program answers to, as (keys, what it does). `cmd` is the Command key's symbol.
pub fn shortcuts(cmd: &str) -> Vec<(String, &'static str)> {
    let c = |k: &str| format!("{cmd}{k}");
    vec![
        (c("N"), "New drawing"),
        (c("O"), "Open a drawing"),
        (c("S"), "Save"),
        (c("W"), "Close this drawing"),
        (c("P"), "Print"),
        (c("Z"), "Undo"),
        (format!("{cmd}\u{21E7}Z  or  {cmd}Y"), "Redo"),
        (c("A"), "Select all"),
        (c("D"), "Duplicate the selection"),
        (c("G"), "Group"),
        (format!("{cmd}\u{21E7}G"), "Ungroup"),
        (c("F"), "Find and Replace"),
        (format!("{cmd}\u{21E7}C"), "Copy the selection as a picture"),
        (format!("{cmd}\u{2325}C  /  {cmd}\u{2325}V"), "Format Painter: pick up a look / put it down"),
        (c("1"), "Pointer tool"),
        (c("2"), "Text tool"),
        (c("3"), "Connector tool"),
        (c("0"), "Fit the page in the window"),
        (format!("{c1}  /  {c2}", c1 = c("]"), c2 = c("[")), "Bring forward / send backward one step"),
        (format!("{cmd}\u{21E7}]  /  {cmd}\u{21E7}["), "Bring to front / send to back"),
        (format!("{cmd}\u{21E7}V"), "Paste in place"),
        ("\u{2325}Tab  /  \u{21E7}\u{2325}Tab".to_string(), "Select the next / previous shape"),
        ("\u{2325} drag  /  \u{2325} click".to_string(), "Copy while dragging / pick the shape underneath"),
        (format!("{c1}  /  {c2}", c1 = c("+"), c2 = c("\u{2212}")), "Zoom in / out"),
        ("\u{2303}Tab".to_string(), "Next drawing tab"),
        ("Arrow keys".to_string(), "Nudge the selection one pixel (\u{21E7} for twelve)"),
        ("F2".to_string(), "Edit the label of the selected shape (or just start typing)"),
        ("Delete".to_string(), "Delete the selection"),
        ("Esc".to_string(), "Stop drawing, or clear the selection and go back to the Pointer tool"),
    ]
}

/// A folder written with the user's home folder as `~`.
fn tidy(p: &std::path::Path) -> String {
    let shown = p.display().to_string();
    match std::env::var("HOME") {
        Ok(h) if h.len() > 1 => shown.replace(&h, "~"),
        _ => shown,
    }
}

/// The privacy statement, one paragraph per entry (heading, text).
pub fn privacy_points(support: &str) -> Vec<(&'static str, String)> {
    vec![
        ("No network", "Crosspatch has no network code at all, and the signed app has no network permission, so it cannot send or fetch anything. It does not check for updates, report crashes or count how it is used.".to_string()),
        ("Your files", "It reads and writes only files you choose in an open or save panel (and the folders below). The App Sandbox, which macOS enforces, keeps it out of your other folders.".to_string()),
        ("What it keeps", format!("Its settings, imported stencils and folders, and (if you leave them on) crash-recovery copies live in {support}. Version History is off unless you turn it on. A drawing you print is a temporary PDF removed when the app starts and quits. File > Saved Copies shows what is kept and deletes it.")),
        ("Links", "A link in a drawing opens only after you confirm it, and only web, ssh and mail addresses are allowed. A link is never opened for you.".to_string()),
        ("Calendar and other apps", "Add to Calendar and Print hand a file to Calendar or your PDF app, which ask you what to do with it. The app never reads your calendar or contacts.".to_string()),
        ("Your name", "Comments and the title block start with no author. Nothing from your Mac account (your user name, home folder or computer name) is put into drawings or exports.".to_string()),
        ("Files from other people", "Drawings are opened by readers written to refuse oversized, nested or damaged files, and formulas in them can only change shapes on their own page. Still, open files from people you trust.".to_string()),
    ]
}

impl App {
    pub fn help_window(&mut self, ctx: &egui::Context) {
        let Some(mut tab) = self.help_tab else { return };
        let mut open = true;
        crate::app::window("Help & Privacy").open(&mut open).resizable(true).default_width(520.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (t, name) in [(HelpTab::Start, "Getting started"), (HelpTab::Keys, "Keyboard shortcuts"), (HelpTab::Privacy, "Privacy")] {
                    ui.selectable_value(&mut tab, t, &*crate::locale::t(name));
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| match tab {
                HelpTab::Start => {
                    for (head, text) in [
                        ("Draw", "Home > Shapes: pick a shape from the drop-down, then drag on the page to draw it. Drag a shape from the Shapes panel on the left to place a ready-made one. Double-click a shape to type in it."),
                        ("Connect", "Home > Connector, then drag from one shape to another. Drag a bend of a line to reshape it; Format panel > Corners > Rounded rounds the bends."),
                        ("Start from something", "File > From Template has a network diagram, rack layout, floor plan, flowchart, UML, ER, BPMN, electrical, P&ID, HVAC, calendar, Venn, SWOT and brainstorm. Data > Generate View builds pages from tables or plain text, and the Network tab builds them from pasted network output and checks them."),
                        ("Look", "The Format panel on the right changes fill, line, text and effects. Home > Shape Styles has quick looks and Named Styles you can reuse. Design has page size, background, watermark and themes."),
                        ("Check", "Review > Check Diagram tests the page against rules you write (there are presets for flowcharts, BPMN and network devices). Compare Drawings lists what changed against another file."),
                        ("Share", "File > Export > Visio copy writes a .vsdx; there are also PDF, PNG, SVG, a web page, draw.io, AutoCAD (DXF) and calendar (.ics) exports."),
                    ] {
                        ui.label(RichText::new(&*crate::locale::t(head)).strong());
                        ui.label(RichText::new(&*crate::locale::t(text)).size(12.0).color(crate::appearance::gray(60)));
                        ui.add_space(6.0);
                    }
                    // Which app opens Visio drawings when you double-click them: the Mac's own setting, which the system changes (and may ask you to confirm).
                    let now = ui.input(|i| i.time);
                    if now - self.visio_default.1 > 5.0 {
                        self.visio_default = (crate::macwin::visio_default_state(), now);
                    }
                    ui.label(RichText::new(&*crate::locale::t("Visio files")).strong());
                    ui.label(RichText::new(&*crate::locale::t("Double-click a Visio drawing in Finder to open it here. To make Crosspatch the app the Mac uses for them, use the button below (the Mac may ask you to confirm).")).size(12.0).color(crate::appearance::gray(60)));
                    let is_default = self.visio_default.0 == crate::macwin::DefaultApp::Yes;
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!is_default, egui::Button::new(&*crate::locale::t("Make Crosspatch the default app for Visio files"))).clicked() {
                            self.make_visio_default_app(now);
                        }
                        if is_default {
                            ui.label(RichText::new(&*crate::locale::t("Crosspatch already opens Visio drawings")).size(12.0).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
                        }
                    });
                }
                HelpTab::Keys => {
                    egui::Grid::new("helpkeys").num_columns(2).spacing([24.0, 4.0]).striped(true).show(ui, |ui| {
                        for (keys, what) in shortcuts(SYM_CMD) {
                            ui.label(RichText::new(keys).monospace());
                            ui.label(what);
                            ui.end_row();
                        }
                    });
                }
                HelpTab::Privacy => {
                    for (head, text) in privacy_points(&tidy(&crate::privacy::app_support_dir())) {
                        ui.label(RichText::new(head).strong());
                        ui.label(RichText::new(text).size(12.0).color(crate::appearance::gray(60)));
                        ui.add_space(6.0);
                    }
                    if ui.button(&*crate::locale::t("Saved copies on this Mac...")).clicked() {
                        self.privacy_open = true;
                    }
                }
            });
        });
        self.help_tab = if open { Some(tab) } else { None };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_has_every_shortcut_and_a_privacy_statement_without_personal_details() {
        let keys = shortcuts("\u{2318}");
        assert!(keys.len() >= 20 && keys.iter().all(|(k, w)| !k.is_empty() && !w.is_empty()));
        for must in ["\u{2318}S", "\u{2318}Z", "\u{2318}F", "\u{2318}1", "Esc"] {
            assert!(keys.iter().any(|(k, _)| k.contains(must)), "{must}");
        }
        let pts = privacy_points("~/Library/Application Support/Crosspatch");
        let all: String = pts.iter().map(|(h, t)| format!("{h} {t}")).collect();
        assert!(all.contains("no network code") && all.contains("~/Library"));
        let me = std::env::var("USER").unwrap_or_default();
        assert!(me.len() < 3 || !all.contains(&me));
        // A path under the home folder is shown with ~.
        if let Ok(h) = std::env::var("HOME")
            && h.len() > 1
        {
            assert!(tidy(&std::path::Path::new(&h).join("Library/x")).starts_with("~/Library"));
        }
    }
}
