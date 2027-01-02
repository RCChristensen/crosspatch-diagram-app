// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Find & replace, shape data, comments and layers.

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Stroke, pos2, vec2};

#[derive(Default)]
pub struct FeatureState {
    pub find_open: bool,
    pub find: String,
    pub replace: String,
    pub match_case: bool,
    /// Last match: (page, item, occurrence counter used to step through results).
    pub find_cursor: usize,
    pub find_note: String,
    pub comments_open: bool,
    pub active_comment: Option<u64>,
    pub layers_open: bool,
    pub new_layer: String,
    pub show_comments: bool,
    /// The Undo List window, and the words for its steps (kept until `undo_serial` moves on).
    pub undo_open: bool,
    pub undo_serial: u64,
    /// How long the undo history was when the words for its steps were last made (they are made again if it is not that long now, whatever else happened).
    pub undo_cache_len: usize,
    pub undo_cache_serial: u64,
    pub undo_cache: Vec<String>,
    /// The command search window (Cmd-K): its box, the chosen line, and whether the box should take the keyboard on the next frame.
    pub cmd_open: bool,
    pub cmd_query: String,
    pub cmd_sel: usize,
    pub cmd_focus: bool,
    /// The Crop Picture window and the percentages cut from each side (left, top, right, bottom).
    pub crop_open: bool,
    pub crop: [f32; 4],
    /// The Overview window, its name box, and the welcome tour with the step it is on.
    pub views_open: bool,
    pub view_name: String,
    pub tour_open: bool,
    pub tour_step: usize,
    /// The Number Shapes window and its choices (prefix, first number, style, number in the label).
    pub num_open: bool,
    pub num_prefix: String,
    pub num_start: i64,
    pub num_style: u8,
    pub num_in_label: bool,
    /// The File > Properties window and the text being edited.
    pub grid_open: bool,
    /// The Adjust Picture window and its choices.
    pub adj_open: bool,
    pub adj: crate::picadjust::Adjust,
    pub info_open: bool,
    pub info_draft: DocInfoDraft,
    /// The Servers tab's windows.
    pub servers: crate::servers::ServersState,
    /// The Array window and its choices.
    pub array: crate::arrayshapes::ArrayState,
    /// The Tags window and the tags typed in it.
    pub tags_open: bool,
    pub tag_input: String,
    /// The Phases window (names typed, last answer) and the Process Map from a Table window (last answer).
    pub phases_open: bool,
    pub phase_names: String,
    pub phase_note: String,
    pub process_open: bool,
    pub process_note: String,
    /// Boundary events are added as non-interrupting (a dashed ring) when set.
    pub boundary_non_interrupting: bool,
    /// The engineering windows: Instrument Tags (letters, first number, step, last answer), Bill of Materials (what it counts: 0 selection, 1 page, 2 drawing) and Net List.
    pub isa_open: bool,
    pub isa_letters: String,
    pub isa_start: u32,
    pub isa_step: u32,
    pub isa_note: String,
    pub bom_open: bool,
    pub bom_scope: u8,
    pub net_open: bool,
    pub eng_note: String,
    /// The Text Layout window (columns, hanging indent, tab stops, text block).
    pub textlayout_open: bool,
    /// The Cable, Port and Power Schedules window and the tab it shows.
    pub sched_open: bool,
    pub sched_tab: u8,
    /// The Planning window: its tab, the status overlay (0 off, 1 lifecycle, 2 compliance), the maintenance window being typed and the what-if host.
    pub plan_open: bool,
    pub plan_tab: u8,
    pub overlay: u8,
    pub maint_start: String,
    pub maint_hours: String,
    pub plan_note: String,
    pub whatif_host: String,
    /// A size and a set of data fields copied from a shape, to be pasted onto others (Copy Size, Copy Data).
    pub copied_size: Option<eframe::egui::Vec2>,
    pub copied_data: Option<Vec<DataField>>,
}

impl FeatureState {
    /// Open the Instrument Tags window, with FIC and 101 to start from the first time.
    pub fn open_instrument_tags(&mut self) {
        if self.isa_letters.is_empty() {
            self.isa_letters = "FIC".into();
            self.isa_start = 101;
            self.isa_step = 1;
        }
        self.isa_open = true;
    }
}

/// The document properties while the window is open (applied with the button).
pub type DocInfoDraft = crate::model::DocInfo;

impl FeatureState {
    pub fn new() -> Self {
        FeatureState { show_comments: true, ..Default::default() }
    }
}

const DATA_BOX_GAP: f32 = 4.0;

/// Widths for the field-name and value boxes of a data row: they split the width the panel has left
/// (a third and two thirds), after the remove button, and never get too small to type in.
pub fn data_box_widths(ui: &egui::Ui) -> (f32, f32) {
    let room = (ui.available_width() - 28.0 - 24.0 - 2.0 * DATA_BOX_GAP).max(120.0);
    ((room / 3.0).max(48.0), (room * 2.0 / 3.0).max(72.0))
}

/// A shape's IP address field (any capitals) with its value, when it has one filled in.
pub fn ip_field(s: &Shape) -> Option<(&str, &str)> {
    s.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case("ip address") && !d.value.trim().is_empty()).map(|d| (d.label.as_str(), d.value.as_str()))
}

impl Page {
    /// The first IP address typed on a page starts being shown under the shapes, as the drawn-from-neighbors pages do, so nobody has to find Data Graphics to
    /// see it. `had_ip` is whether the shape had one before. Once any shape has an address the choice is the person's (an off switch stays off).
    /// Returns true if it turned the display on.
    pub fn show_first_ip(&mut self, id: u64, had_ip: bool) -> bool {
        if had_ip {
            return false;
        }
        let Some(label) = self.shape(id).and_then(ip_field).map(|(l, _)| l.to_string()) else { return false };
        if self.data_graphics.iter().any(|g| g.eq_ignore_ascii_case(&label)) || self.shapes.iter().any(|o| o.id != id && ip_field(o).is_some()) {
            return false;
        }
        self.data_graphics.push(label);
        true
    }
}

/// Network-friendly presets for new shape data fields.
pub const DATA_PRESETS: [&str; 9] = ["Hostname", "IP Address", "Subnet", "VLAN", "VLANs", "Model", "Serial Number", "Location", "Owner"];

impl Page {
    pub fn layer(&self, id: Option<u32>) -> Option<&Layer> {
        id.and_then(|id| self.layers.iter().find(|l| l.id == id))
    }
    pub fn layer_hidden(&self, id: Option<u32>) -> bool {
        self.layer(id).is_some_and(|l| !l.visible)
    }
    /// Hidden or locked layers can't be clicked or selected.
    pub fn layer_blocked(&self, id: Option<u32>) -> bool {
        self.layer(id).is_some_and(|l| !l.visible || l.locked)
    }
}

/// Every place text can be found: (page, item, text).
fn text_items(doc: &Document) -> Vec<(usize, Sel, String)> {
    let mut out = Vec::new();
    for (pi, p) in doc.pages.iter().enumerate() {
        for s in &p.shapes {
            let mut t = s.text.clone();
            for d in &s.data {
                t.push('\n');
                t.push_str(&d.value);
            }
            out.push((pi, Sel::Shape(s.id), t));
        }
        for c in &p.connectors {
            out.push((pi, Sel::Conn(c.id), c.text.clone()));
        }
    }
    out
}

fn contains(hay: &str, needle: &str, case: bool) -> bool {
    if case { hay.contains(needle) } else { hay.to_lowercase().contains(&needle.to_lowercase()) }
}

fn replace_in(s: &mut String, find: &str, with: &str, case: bool) -> usize {
    if find.is_empty() {
        return 0;
    }
    if case {
        let n = s.matches(find).count();
        *s = s.replace(find, with);
        return n;
    }
    let lower = s.to_lowercase();
    let fl = find.to_lowercase();
    let mut out = String::new();
    let mut n = 0;
    let mut i = 0;
    while let Some(k) = lower[i..].find(&fl) {
        out.push_str(&s[i..i + k]);
        out.push_str(with);
        i += k + fl.len();
        n += 1;
    }
    out.push_str(&s[i..]);
    *s = out;
    n
}

/// Where the marker of a comment on the page as a whole goes: the top-right corner (the note it becomes in a saved Visio file is 150 wide, so it
/// fits), with each further one a row lower.
pub fn page_comment_spot(page: &Page) -> Pos2 {
    let size = page.size();
    let x = (size.x - 170.0).max(0.0);
    let rows = (((size.y - 80.0) / 52.0).floor() as usize).max(1);
    let taken = page.comments.iter().filter(|c| c.pos.x == x).count();
    pos2(x, 40.0 + (taken % rows) as f32 * 52.0)
}

impl App {
    pub fn find_next(&mut self) {
        let q = self.feat.find.clone();
        if q.is_empty() {
            return;
        }
        let items: Vec<(usize, Sel)> = text_items(&self.doc).into_iter().filter(|(_, _, t)| contains(t, &q, self.feat.match_case)).map(|(p, s, _)| (p, s)).collect();
        if items.is_empty() {
            self.feat.find_note = "No matches".into();
            return;
        }
        let k = self.feat.find_cursor % items.len();
        self.feat.find_cursor = k + 1;
        let (page, sel) = items[k];
        self.switch_page(page);
        self.selection = vec![sel];
        // Bring the match into view.
        let target = match sel {
            Sel::Shape(id) => self.cur().shape(id).map(|s| s.center),
            Sel::Conn(id) => self.cur().connector(id).map(|c| polyline_mid(&self.cur().connector_path(c))),
        };
        if let (Some(t), true) = (target, self.canvas_rect.is_positive()) {
            self.need_fit = false;
            self.pan = self.canvas_rect.size() / 2.0 - t.to_vec2() * self.zoom;
        }
        self.feat.find_note = format!("Match {} of {}", k + 1, items.len());
    }

    pub fn replace_current(&mut self) {
        let (q, r, case) = (self.feat.find.clone(), self.feat.replace.clone(), self.feat.match_case);
        let Some(sel) = self.selection.first().copied() else {
            self.find_next();
            return;
        };
        self.checkpoint();
        let page = self.cur_mut();
        let n = match sel {
            Sel::Shape(id) => page.shape_mut(id).map(|s| replace_in(&mut s.text, &q, &r, case) + s.data.iter_mut().map(|d| replace_in(&mut d.value, &q, &r, case)).sum::<usize>()),
            Sel::Conn(id) => page.connectors.iter_mut().find(|c| c.id == id).map(|c| replace_in(&mut c.text, &q, &r, case)),
        };
        if n.unwrap_or(0) == 0 {
            self.undo.pop();
        }
        self.find_next();
    }

    pub fn replace_all(&mut self) {
        let (q, r, case) = (self.feat.find.clone(), self.feat.replace.clone(), self.feat.match_case);
        if q.is_empty() {
            return;
        }
        self.checkpoint();
        let mut n = 0;
        for p in &mut self.doc.pages {
            for s in &mut p.shapes {
                n += replace_in(&mut s.text, &q, &r, case);
                for d in &mut s.data {
                    n += replace_in(&mut d.value, &q, &r, case);
                }
            }
            for c in &mut p.connectors {
                n += replace_in(&mut c.text, &q, &r, case);
            }
        }
        if n == 0 {
            self.undo.pop();
        }
        self.feat.find_note = format!("Replaced {n} time(s)");
        self.status = self.feat.find_note.clone();
    }

    fn find_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.find_open;
        crate::app::window("Find and Replace").open(&mut open).resizable(false).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            egui::Grid::new("findgrid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Find what:"));
                let r = ui.add(egui::TextEdit::singleline(&mut self.feat.find).desired_width(220.0));
                if r.changed() {
                    self.feat.find_cursor = 0;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.find_next();
                }
                ui.end_row();
                ui.label(&*crate::locale::t("Replace with:"));
                ui.add(egui::TextEdit::singleline(&mut self.feat.replace).desired_width(220.0));
                ui.end_row();
            });
            ui.checkbox(&mut self.feat.match_case, &*crate::locale::t("Match case"));
            ui.label(RichText::new(&*crate::locale::t("Searches shape text, connector labels and shape data on every page.")).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Find Next"))).clicked() {
                    self.find_next();
                }
                if ui.add(crate::app::primary_button(&*crate::locale::t("Replace"))).clicked() {
                    self.replace_current();
                }
                if ui.add(crate::app::primary_button(&*crate::locale::t("Replace All"))).clicked() {
                    self.replace_all();
                }
            });
            if !self.feat.find_note.is_empty() {
                ui.label(RichText::new(&self.feat.find_note).color(accent_ink()));
            }
        });
        self.feat.find_open = open;
    }

    /// Shape data rows for the Format panel.
    pub fn shape_data_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(mut data) = self.cur().shape(id).map(|s| s.data.clone()) else { return };
        let before = data.clone();
        let types_before = self.cur().shape(id).map(|s| s.data_types.clone()).unwrap_or_default();
        let mut types = types_before.clone();
        let mut remove = None;
        // The boxes share whatever width the panel has: wider panel, wider boxes.
        let (label_w, value_w) = data_box_widths(ui);
        // (a small box for the field's type sits between the name and the value)
        let value_w = (value_w - 52.0).max(48.0);
        // The name shown on the device, right here: it follows the Hostname when one is typed, and can be typed over for something else.
        if let Some(s) = self.cur().shape(id).filter(|s| crate::multifield::takes_data(s)) {
            let shown = crate::multifield::raw_first_line(s);
            let mut name = shown.clone();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = DATA_BOX_GAP;
                ui.add_sized([label_w, 18.0], egui::Label::new(&*crate::locale::t("Label")));
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(value_w).hint_text(&*crate::locale::t("The name shown on the device")))
                    .on_hover_text(&*crate::locale::t("The name shown on the device. It follows the Hostname below when you type one (the Model is the fallback); type here to show something else."));
            });
            if name != shown {
                let typing = ui.ctx().egui_wants_keyboard_input();
                if !typing || self.undo.is_empty() {
                    self.checkpoint();
                } else {
                    self.mark_changed();
                }
                if let Some(s) = self.cur_mut().shape_mut(id) {
                    crate::multifield::set_first_line(s, &name);
                }
            }
        }
        // Which fields the page shows under its shapes (Data tab > Data Graphics): a tick beside each field turns one on or off here too.
        let shown_now = self.cur().data_graphics.clone();
        let mut show_toggle: Option<(String, bool)> = None;
        for (i, d) in data.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = DATA_BOX_GAP;
                let mut shown = shown_now.contains(&d.label);
                if ui.add_enabled(!d.label.trim().is_empty(), egui::Checkbox::without_text(&mut shown)).on_hover_text(&*crate::locale::t("Show this field under the shapes on this page (the same as Data tab > Data Graphics)")).changed() {
                    show_toggle = Some((d.label.clone(), shown));
                }
                ui.add(egui::TextEdit::singleline(&mut d.label).desired_width(label_w).hint_text(&*crate::locale::t("Field")));
                let ty = types.get(&d.label).copied().unwrap_or_default();
                let mut new_ty = ty;
                egui::ComboBox::from_id_salt(("data-type", id, i)).selected_text(ty.short()).width(40.0).show_ui(ui, |ui| {
                    for t in crate::datatypes::DataType::ALL {
                        ui.selectable_value(&mut new_ty, t, t.name());
                    }
                });
                if new_ty != ty && !d.label.trim().is_empty() {
                    if new_ty == crate::datatypes::DataType::Text {
                        types.remove(&d.label);
                    } else {
                        types.insert(d.label.clone(), new_ty);
                        // Switching to a type tidies what is already there when it fits.
                        if let Ok(t) = new_ty.tidy(&d.value) {
                            d.value = t;
                        }
                    }
                }
                let ty = new_ty;
                if ty == crate::datatypes::DataType::YesNo {
                    let mut on = d.value == "Yes";
                    let text = if d.value.is_empty() { "\u{2014}".to_string() } else { d.value.clone() };
                    if ui.add_sized([value_w, 18.0], egui::Checkbox::new(&mut on, text.as_str())).on_hover_text(&*crate::locale::t("Yes or no")).changed() {
                        d.value = if on { "Yes".into() } else { "No".into() };
                    }
                } else {
                    let problem = ty.tidy(&d.value).err();
                    let mut edit = egui::TextEdit::singleline(&mut d.value).desired_width(value_w).hint_text(&*crate::locale::t("Value"));
                    if problem.is_some() {
                        edit = edit.text_color(Color32::from_rgb(0xD9, 0x3B, 0x3B));
                    }
                    let r = ui.add(edit);
                    if let Some(p) = problem {
                        r.clone().on_hover_text(&*crate::locale::t(p));
                    }
                    // Leaving the box tidies the value (a date becomes 2026-11-09).
                    if r.lost_focus()
                        && let Ok(t) = ty.tidy(&d.value)
                    {
                        d.value = t;
                    }
                }
                if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Remove field")).clicked() {
                    remove = Some(i);
                }
            });
        }
        // A field renamed keeps its type.
        for (i, d) in data.iter().enumerate() {
            if let Some(old) = before.get(i).map(|b| &b.label).filter(|l| **l != d.label)
                && let Some(t) = types.remove(old)
                && !d.label.trim().is_empty()
            {
                types.insert(d.label.clone(), t);
            }
        }
        if let Some(i) = remove {
            if let Some(d) = data.get(i) {
                types.remove(&d.label);
            }
            data.remove(i);
        }
        if let Some((label, on)) = show_toggle {
            self.checkpoint();
            let dg = &mut self.cur_mut().data_graphics;
            dg.retain(|x| *x != label);
            if on {
                dg.push(label);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            ui.menu_button(&*crate::locale::t("+ Add field"), |ui| {
                for p in DATA_PRESETS {
                    if !data.iter().any(|d| d.label == p) && ui.button(p).clicked() {
                        data.push(DataField { label: p.into(), value: String::new() });
                        ui.close();
                    }
                }
                ui.separator();
                if ui.add(crate::app::primary_button(&*crate::locale::t("Custom field"))).clicked() {
                    data.push(DataField { label: "Field".into(), value: String::new() });
                    ui.close();
                }
            });
        });
        if data != before || types != types_before {
            // Typing into a field shouldn't create an undo step per letter.
            let typing = ui.ctx().egui_wants_keyboard_input() && data.len() == before.len();
            if !typing || self.undo.is_empty() {
                self.checkpoint();
            } else {
                self.mark_changed();
            }
            let old_host = before.iter().find(|d| d.label.eq_ignore_ascii_case("Hostname")).map(|d| d.value.clone()).unwrap_or_default();
            let had_ip = before.iter().any(|d| d.label.trim().eq_ignore_ascii_case("ip address") && !d.value.trim().is_empty());
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.data = data;
                s.data_types = types.into_iter().filter(|(_, t)| *t != crate::datatypes::DataType::Text).collect();
                // The device is named by its hostname.
                crate::multifield::name_from_hostname(s, &old_host);
            }
            if self.cur_mut().show_first_ip(id, had_ip) {
                self.status = "The IP address is now shown under the shapes (Data tab > Data Graphics changes what is shown)".into();
            }
            self.sync_stack_mates(id);
        }
    }

    /// Shape data of every shape on every page as CSV (a simple "shape report").
    pub fn export_shape_report(&mut self) {
        let Some(path) = crate::dialog::FileDialog::new().add_filter("CSV spreadsheet", &["csv"]).set_file_name(format!("{} shape data.csv", self.doc_title().trim_start_matches(SYM_DOT).trim())).save_file() else { return };
        match std::fs::write(&path, crate::pictureio::shape_data_csv(&self.doc)) {
            Ok(()) => self.status = "Exported the shape data report".into(),
            Err(e) => self.status = format!("Couldn't export: {e}"),
        }
    }

    // ---- Comments ----------------------------------------------------------------------

    pub fn add_comment(&mut self) {
        self.checkpoint();
        let pos = match self.selected_shapes().first().and_then(|id| self.cur().shape(*id)) {
            Some(s) => s.bounds().right_top() + vec2(6.0, -6.0),
            // Nothing selected: a comment on the page as a whole. Its marker goes in the top-right corner (not on whatever shape lies in the
            // middle), and the next ones stack below it.
            None => page_comment_spot(self.cur()),
        };
        let id = self.doc.alloc_id();
        // No name is filled in from the Mac account: a new comment is anonymous until the person types an author.
        let author = String::new();
        let date = today();
        self.cur_mut().comments.push(Comment { id, pos, text: String::new(), author, date, resolved: false });
        self.feat.comments_open = true;
        self.feat.show_comments = true;
        self.feat.active_comment = Some(id);
    }

    fn comments_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.comments_open;
        let mut remove = None;
        let mut changed = false;
        crate::app::window("Comments").open(&mut open).default_width(300.0).default_pos(pos2(1000.0, 180.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("+ New Comment"))).clicked() {
                    self.add_comment();
                }
                ui.checkbox(&mut self.feat.show_comments, &*crate::locale::t("Show on page"));
            });
            ui.separator();
            let page = self.page;
            if self.doc.pages[page].comments.is_empty() {
                ui.label(RichText::new(&*crate::locale::t("No comments on this page yet.")).color(Color32::from_gray(110)));
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                let active = self.feat.active_comment;
                for c in &mut self.doc.pages[page].comments {
                    let frame = egui::Frame::new()
                        .fill(if Some(c.id) == active { Color32::from_rgb(0xFF, 0xF6, 0xD5) } else { Color32::from_gray(248) })
                        .stroke(Stroke::new(1.0, border()))
                        .corner_radius(4)
                        .inner_margin(6);
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if c.author.is_empty() { crate::locale::t("Comment").into_owned() } else { c.author.clone() }).strong());
                            ui.label(RichText::new(&c.date).size(10.5).color(Color32::from_gray(120)));
                        });
                        let r = ui.add(egui::TextEdit::multiline(&mut c.text).desired_rows(2).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("Write a comment\u{2026}")));
                        if Some(c.id) == active && c.text.is_empty() {
                            r.request_focus();
                        }
                        changed |= r.changed();
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut c.resolved, &*crate::locale::t("Resolved")).changed();
                            if ui.small_button(&*crate::locale::t("Delete")).clicked() {
                                remove = Some(c.id);
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        });
        if let Some(id) = remove {
            self.checkpoint();
            self.cur_mut().comments.retain(|c| c.id != id);
        }
        if changed {
            self.mark_changed();
        }
        if !open {
            self.feat.active_comment = None;
        }
        self.feat.comments_open = open;
    }

    // ---- Layers ------------------------------------------------------------------------

    fn layers_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.layers_open;
        let mut action: Option<(&str, u32)> = None;
        crate::app::window("Layers").open(&mut open).default_width(320.0).default_pos(pos2(980.0, 220.0)).show(ctx, |ui| {
            let page = self.page;
            let counts = |id: u32, p: &Page| p.shapes.iter().filter(|s| s.layer == Some(id)).count() + p.connectors.iter().filter(|c| c.layer == Some(id)).count();
            egui::Grid::new("layers").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new(&*crate::locale::t("Name")).strong());
                ui.label(RichText::new(&*crate::locale::t("Visible")).strong());
                ui.label(RichText::new(&*crate::locale::t("Lock")).strong());
                ui.label(RichText::new(&*crate::locale::t("Shapes")).strong());
                ui.label(&*crate::locale::t(""));
                ui.end_row();
                let n = self.doc.pages[page].layers.len();
                for i in 0..n {
                    let id = self.doc.pages[page].layers[i].id;
                    let count = counts(id, &self.doc.pages[page]);
                    let l = &mut self.doc.pages[page].layers[i];
                    if ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(110.0)).changed() {
                        action = Some(("dirty", id));
                    }
                    if ui.checkbox(&mut l.visible, &*crate::locale::t("")).changed() {
                        action = Some(("dirty", id));
                    }
                    if ui.checkbox(&mut l.locked, &*crate::locale::t("")).changed() {
                        action = Some(("dirty", id));
                    }
                    ui.label(count.to_string());
                    ui.horizontal(|ui| {
                        if ui.small_button(&*crate::locale::t("Assign")).on_hover_text(&*crate::locale::t("Put the selected shapes on this layer")).clicked() {
                            action = Some(("assign", id));
                        }
                        if ui.small_button(&*crate::locale::t("Select")).on_hover_text(&*crate::locale::t("Select everything on this layer")).clicked() {
                            action = Some(("select", id));
                        }
                        if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Delete layer (its shapes stay)")).clicked() {
                            action = Some(("delete", id));
                        }
                    });
                    ui.end_row();
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.feat.new_layer).hint_text(&*crate::locale::t("New layer name")).desired_width(160.0));
                if ui.add(crate::app::primary_button(&*crate::locale::t("Add Layer"))).clicked() {
                    action = Some(("add", 0));
                }
            });
            if ui.button(&*crate::locale::t("Remove selection from layers")).clicked() {
                action = Some(("unassign", 0));
            }
            ui.label(RichText::new(&*crate::locale::t("Hidden layers aren't drawn; locked layers can't be selected.")).size(11.0).color(Color32::from_gray(110)));
        });
        self.feat.layers_open = open;
        let Some((what, id)) = action else { return };
        match what {
            "dirty" => self.mark_changed(),
            "add" => {
                self.checkpoint();
                let page = self.cur_mut();
                let next = page.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
                let name = if self.feat.new_layer.trim().is_empty() { format!("Layer {next}") } else { self.feat.new_layer.trim().to_string() };
                self.cur_mut().layers.push(Layer { id: next, name, visible: true, locked: false });
                self.feat.new_layer.clear();
            }
            "delete" => {
                self.checkpoint();
                let page = self.cur_mut();
                page.layers.retain(|l| l.id != id);
                for s in &mut page.shapes {
                    if s.layer == Some(id) {
                        s.layer = None;
                    }
                }
                for c in &mut page.connectors {
                    if c.layer == Some(id) {
                        c.layer = None;
                    }
                }
            }
            "assign" | "unassign" => {
                self.checkpoint();
                let target = if what == "assign" { Some(id) } else { None };
                let (shapes, conns) = (self.selected_shapes(), self.selected_conns());
                let page = self.cur_mut();
                for s in page.shapes.iter_mut().filter(|s| shapes.contains(&s.id)) {
                    s.layer = target;
                }
                for c in page.connectors.iter_mut().filter(|c| conns.contains(&c.id)) {
                    c.layer = target;
                }
            }
            "select" => {
                let page = self.cur();
                self.selection = page
                    .shapes
                    .iter()
                    .filter(|s| s.layer == Some(id))
                    .map(|s| Sel::Shape(s.id))
                    .chain(page.connectors.iter().filter(|c| c.layer == Some(id)).map(|c| Sel::Conn(c.id)))
                    .collect();
            }
            _ => {}
        }
    }

    /// Floating windows for these features; call once per frame.
    pub fn feature_windows(&mut self, ctx: &egui::Context) {
        if self.feat.array.open {
            self.array_window(ctx);
        }
        if self.feat.servers.inv_open {
            self.inventory_window(ctx);
        }
        if self.feat.servers.drift_open {
            self.drift_window(ctx);
        }
        if self.feat.servers.deps_open {
            self.dependencies_window(ctx);
        }
        if self.feat.servers.cap_open {
            self.capacity_window(ctx);
        }
        if self.feat.find_open {
            self.find_window(ctx);
        }
        if self.feat.tags_open {
            self.tags_window(ctx);
        }
        if self.feat.phases_open || self.feat.process_open {
            self.crossfunc_windows(ctx);
        }
        if self.feat.plan_open {
            self.planning_window(ctx);
        }
        if self.feat.sched_open {
            self.schedules_window(ctx);
        }
        if self.feat.textlayout_open {
            self.text_layout_window(ctx);
        }
        if self.feat.isa_open || self.feat.bom_open || self.feat.net_open {
            self.engineering_windows(ctx);
        }
        if self.feat.comments_open {
            self.comments_window(ctx);
        }
        if self.feat.layers_open {
            self.layers_window(ctx);
        }
        if self.feat.undo_open {
            self.undo_window(ctx);
        }
        if self.feat.cmd_open {
            self.command_window(ctx);
        }
        if self.feat.crop_open {
            self.crop_window(ctx);
        }
        if self.feat.views_open {
            self.views_window(ctx);
        }
        if self.feat.tour_open {
            self.tour_window(ctx);
        }
        if self.feat.num_open {
            self.number_window(ctx);
        }
        if self.feat.info_open {
            self.info_window(ctx);
        }
        if self.feat.grid_open {
            self.grid_window(ctx);
        }
        if self.feat.adj_open {
            self.adjust_window(ctx);
        }
    }
}

/// Comment markers drawn on the page.
pub fn draw_comment_markers(app: &App, painter: &Painter, view: &View) {
    if !app.feat.show_comments {
        return;
    }
    for (n, c) in app.cur().comments.iter().enumerate() {
        let p = view.to_screen(c.pos);
        let r = Rect::from_center_size(p, vec2(22.0, 18.0));
        let col = if c.resolved { Color32::from_gray(185) } else if Some(c.id) == app.feat.active_comment { Color32::from_rgb(0xF0, 0x8C, 0x00) } else { Color32::from_rgb(0xF5, 0xB8, 0x2E) };
        painter.rect(r, 4.0, col, Stroke::new(1.0, Color32::from_rgb(0x9A, 0x6A, 0x00)), egui::StrokeKind::Inside);
        painter.add(egui::Shape::convex_polygon(vec![r.left_bottom() + vec2(4.0, -1.0), r.left_bottom() + vec2(11.0, -1.0), r.left_bottom() + vec2(4.0, 6.0)], col, Stroke::NONE));
        painter.text(r.center(), Align2::CENTER_CENTER, (n + 1).to_string(), FontId::proportional(11.0), Color32::WHITE);
    }
}

/// The comment marker under a screen position.
pub fn comment_at(app: &App, view: &View, screen: Pos2) -> Option<u64> {
    if !app.feat.show_comments {
        return None;
    }
    app.cur().comments.iter().rev().find(|c| Rect::from_center_size(view.to_screen(c.pos), vec2(22.0, 18.0)).contains(screen)).map(|c| c.id)
}

pub fn today() -> String {
    let (y, m, d) = crate::wizards::today_ymd();
    format!("{y}-{m:02}-{d:02}")
}

