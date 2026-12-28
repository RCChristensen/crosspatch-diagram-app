// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The wizard window and the command that runs it.

use super::*;

// ---------------------------------------------------------------- the window and the command

impl App {
    pub fn open_wizard(&mut self, kind: Kind) {
        self.wizard = WizardState { open: Some(kind), ..Default::default() };
    }

    pub(super) fn wizard_load(&mut self, path: std::path::PathBuf, table: &str) {
        let tables = if crate::sqlite::looks_like_sqlite(&path) { crate::sqlite::tables(&path).unwrap_or_default() } else { Vec::new() };
        let table = if table.is_empty() { tables.first().cloned().unwrap_or_default() } else { table.to_string() };
        match crate::datalink::read_table_in(&path, &table) {
            Ok((h, r)) => {
                let w = &mut self.wizard;
                let v: Vec<Option<usize>> = match w.open {
                    Some(Kind::Timeline) => vec![guess(&h, &["event", "milestone", "name", "title"]), guess(&h, &["date", "when", "start", "day"]), guess(&h, &["detail", "description", "note"]), guess(&h, &["group", "category", "type", "team"])],
                    Some(Kind::Gantt) => vec![guess(&h, &["task", "activity", "name"]), guess(&h, &["start"]), guess(&h, &["end", "finish", "due"]), guess(&h, &["duration", "days"]), guess(&h, &["owner", "assigned", "resource"]), guess(&h, &["done", "progress", "complete"])],
                    Some(Kind::Directory) => vec![guess(&h, &["distinguishedname", "distinguished name", "dn"]), guess(&h, &["objectclass", "object class", "class", "type"]), guess(&h, &["displayname", "display name", "name", "samaccountname", "cn"])],
                    _ => vec![
                        guess(&h, &["name", "employee", "person"]),
                        guess(&h, &["manager", "boss", "reports to", "supervisor"]),
                        guess(&h, &["title", "role", "position"]),
                        guess(&h, &["department", "team", "unit"]),
                        h.iter().position(|c| matches!(c.trim().to_lowercase().as_str(), "id" | "employee id" | "emp id" | "employee_id" | "empid")),
                    ],
                };
                w.depends = if w.open == Some(Kind::Gantt) { guess(&h, &["depends", "predecessor", "after", "waits"]) } else { None };
                w.cols = [None; 6];
                for (i, c) in v.into_iter().enumerate() {
                    w.cols[i] = c;
                }
                w.path = path.display().to_string();
                w.tables = tables;
                w.table = table;
                w.headers = h;
                w.rows = r;
                w.message.clear();
            }
            Err(e) => self.wizard.message = format!("Couldn't read the file: {e}"),
        }
    }

    /// Build the chart from the table in the window.
    pub fn run_wizard(&mut self) {
        let Some(kind) = self.wizard.open else { return };
        let source = std::path::Path::new(&self.wizard.path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "table".into());
        let (rows, cols) = (self.wizard.rows.clone(), self.wizard.cols);
        let mut scratch = self.doc.clone();
        let made = match kind {
            Kind::Org => org_chart(&mut scratch, &rows, cols, &source),
            Kind::Gantt => gantt_with(&mut scratch, &rows, cols, self.wizard.depends, &source),
            Kind::Timeline => timeline(&mut scratch, &rows, cols, &source),
            Kind::Directory => directory_chart(&mut scratch, &rows, cols, &source),
        };
        let page = match made {
            Ok(p) => p,
            Err(e) => {
                self.wizard.message = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        let gen_kind = page.generated.as_ref().map(|g| g.kind.clone()).unwrap_or_default();
        self.doc.pages.retain(|p| !p.generated.as_ref().is_some_and(|g| g.kind == gen_kind && g.source == source));
        let mut name = page.name.clone();
        let mut k = 2;
        while self.doc.pages.iter().any(|q| q.name == name) {
            name = format!("{} {k}", page.name);
            k += 1;
        }
        self.doc.pages.push(Page { name, ..page });
        let idx = self.doc.pages.len() - 1;
        self.page = self.page.min(idx.saturating_sub(1));
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("{} built from the table", match kind { Kind::Org => "Org chart", Kind::Gantt => "Gantt chart", Kind::Timeline => "Timeline", Kind::Directory => "Directory diagram" });
        self.wizard.open = None;
    }

    pub fn wizard_window(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.wizard.open else { return };
        let mut open = true;
        let (mut pick, mut go, mut retable) = (false, false, false);
        let title = match kind { Kind::Org => "Org Chart from a Table", Kind::Gantt => "Gantt Chart from a Table", Kind::Timeline => "Timeline from a Table", Kind::Directory => "Active Directory Diagram from a Table" };
        crate::app::window(title).open(&mut open).resizable(false).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(match kind { Kind::Directory => "An Active Directory export (for example Get-ADObject or Get-ADUser | Export-Csv) with a distinguished name per row, like CN=Ann,OU=Sales,DC=corp,DC=local. The domain and its OUs become boxes with what sits in each below them; the type column colors them.", Kind::Org => "A table with a row per person: their name and their boss's name (or id), and optionally title and department.", Kind::Gantt => "A table with a row per task: name, start date, and an end date or a number of days; optionally owner and % done. A Microsoft Project file saved as XML (Save As > XML Format) works too.", Kind::Timeline => "A table with a row per event: its name and its date; optionally some details and a group (one color per group)." }).size(11.0).color(Color32::from_gray(110)));
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Choose a file...")).on_hover_text(&*crate::locale::t("CSV, Excel or a SQLite database file")).clicked() {
                    pick = true;
                }
                ui.label(std::path::Path::new(&self.wizard.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "no file chosen".into()));
            });
            if self.wizard.tables.len() > 1 {
                let before = self.wizard.table.clone();
                egui::ComboBox::from_id_salt("wiztable").selected_text(self.wizard.table.clone()).show_ui(ui, |ui| {
                    for t in self.wizard.tables.clone() {
                        ui.selectable_value(&mut self.wizard.table, t.clone(), t);
                    }
                });
                retable = self.wizard.table != before;
            }
            if !self.wizard.headers.is_empty() {
                let names: &[&str] = match kind { Kind::Directory => &["Distinguished name", "Type (user, group, computer, OU)", "Display name (optional)"], Kind::Org => &["Name", "Boss", "Title", "Department", "Id of each person"], Kind::Gantt => &["Task", "Start date", "End date", "Days (instead of end)", "Owner", "% done"], Kind::Timeline => &["Event", "Date", "Details", "Group"] };
                let headers = self.wizard.headers.clone();
                egui::Grid::new("wizcols").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    for (i, label) in names.iter().enumerate() {
                        ui.label(*label);
                        let shown = self.wizard.cols[i].and_then(|c| headers.get(c).cloned()).unwrap_or_else(|| "(none)".into());
                        egui::ComboBox::from_id_salt(("wizcol", i)).selected_text(shown).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.wizard.cols[i], None, &*crate::locale::t("(none)"));
                            for (c, h) in headers.iter().enumerate() {
                                ui.selectable_value(&mut self.wizard.cols[i], Some(c), h);
                            }
                        });
                        ui.end_row();
                    }
                });
                if kind == Kind::Gantt {
                    ui.horizontal(|ui| {
                        ui.label(&*crate::locale::t("Depends on"));
                        let shown = self.wizard.depends.and_then(|c| headers.get(c).cloned()).unwrap_or_else(|| "(none)".into());
                        egui::ComboBox::from_id_salt("wizdepends").selected_text(shown).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.wizard.depends, None, &*crate::locale::t("(none)"));
                            for (c, h) in headers.iter().enumerate() {
                                ui.selectable_value(&mut self.wizard.depends, Some(c), h);
                            }
                        });
                    });
                    ui.label(RichText::new(&*crate::locale::t("Names of the tasks that must finish first, separated by ; or ,")).size(10.5).color(Color32::from_gray(120)));
                }
                ui.label(RichText::new(format!("{} rows", self.wizard.rows.len())).size(11.0).color(Color32::from_gray(110)));
                if ui.add(crate::app::primary_button(&*crate::locale::t("Build the chart"))).clicked() {
                    go = true;
                }
            }
            if !self.wizard.message.is_empty() {
                ui.label(RichText::new(&self.wizard.message).size(11.0).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
            }
        });
        if pick
            && let Some(p) = crate::dialog::FileDialog::new().set_title("Choose the table").add_filter("Table or Project XML", &["csv", "xlsx", "xls", "xlsb", "ods", "xml", "sqlite", "sqlite3", "db", "db3"]).pick_file() {
                self.wizard_load(p, "");
            }
        if retable {
            let (p, t) = (std::path::PathBuf::from(self.wizard.path.clone()), self.wizard.table.clone());
            self.wizard_load(p, &t);
        }
        if go {
            self.run_wizard();
        }
        if !open {
            self.wizard.open = None;
        }
    }
}
