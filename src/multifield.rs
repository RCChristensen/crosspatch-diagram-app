// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Right-click > "Set a data field on all N...": one field (VLAN, Location, Owner...) given the same value on every
//! selected shape at once. The subnet window already does this for subnets; this is the same idea for any other field.

use crate::app::*;
use crate::findlayers::DATA_PRESETS;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};

/// The window opened by right-click > Set a data field on all.
#[derive(Clone, Debug)]
pub struct MultiField {
    pub ids: Vec<u64>,
    pub label: String,
    pub value: String,
    pub focused: bool,
    pub error: String,
}

/// Shapes that carry data: not text boxes, notes or containers.
pub fn takes_data(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note)
}

/// Give `label` the value `value` on one shape: an existing field of that name (any capitals) is changed, otherwise
/// it is added. Returns true if the shape changed.
pub fn set_field(s: &mut Shape, label: &str, value: &str) -> bool {
    match s.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(label)) {
        Some(d) if d.value == value => false,
        Some(d) => {
            d.value = value.to_string();
            true
        }
        None => {
            s.data.push(DataField { label: label.to_string(), value: value.to_string() });
            true
        }
    }
}

/// The Hostname written on a shape (empty if none).
pub fn hostname_of(s: &Shape) -> String {
    s.data.iter().find(|d| d.label.eq_ignore_ascii_case("Hostname")).map(|d| d.value.trim().to_string()).unwrap_or_default()
}

/// A device is named by its hostname: when the Hostname changed from `old` to what the shape has now, the first line of its label becomes the hostname
/// (the other lines stay). With the hostname emptied, the label goes back to the Model if the shape has one (it keeps what it says otherwise), but only
/// if it was still showing the old hostname. Returns true if the label changed.
pub fn name_from_hostname(s: &mut Shape, old: &str) -> bool {
    let new = hostname_of(s);
    let old = old.trim();
    if new == old || !takes_data(s) {
        return false;
    }
    let first = s.text.lines().next().unwrap_or("").trim().to_string();
    let name = if !new.is_empty() {
        new
    } else {
        if first != old {
            return false;
        }
        match s.data.iter().find(|d| d.label.eq_ignore_ascii_case("Model")).map(|d| d.value.trim().to_string()).filter(|v| !v.is_empty()) {
            Some(model) => model,
            None => return false,
        }
    };
    if first == name {
        return false;
    }
    set_first_line(s, &name);
    true
}

/// The name shown on a shape: the first line of its label, trimmed.
#[cfg(test)]
pub fn first_line(s: &Shape) -> String {
    s.text.lines().next().unwrap_or("").trim().to_string()
}

/// The first line of the shape's label exactly as it is (spaces at its ends kept), for a box being typed into.
pub fn raw_first_line(s: &Shape) -> String {
    s.text.lines().next().unwrap_or("").to_string()
}

/// Put `name` as the first line of the shape's label (any other lines stay).
pub fn set_first_line(s: &mut Shape, name: &str) {
    let rest: Vec<&str> = s.text.lines().skip(1).collect();
    s.text = std::iter::once(name).chain(rest).collect::<Vec<_>>().join("\n");
    // Formatting by letter no longer lines up with the new text.
    s.rich.clear();
}

impl App {
    /// How many selected shapes a data field can be set on.
    pub fn data_targets(&self) -> Vec<u64> {
        self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(takes_data)).collect()
    }

    pub fn start_multi_field(&mut self) {
        let ids = self.data_targets();
        if ids.len() < 2 {
            return;
        }
        self.multi_field = Some(MultiField { ids, label: "VLAN".into(), value: String::new(), focused: false, error: String::new() });
    }

    /// Set the typed field on every shape in the window. Returns false (and says why) if it can't be done.
    pub fn apply_multi_field(&mut self) -> bool {
        let Some(mut e) = self.multi_field.clone() else { return false };
        let label = e.label.trim().to_string();
        if label.is_empty() {
            e.error = "Give the field a name (VLAN, Location, Owner...).".into();
            self.multi_field = Some(e);
            return false;
        }
        let value = e.value.trim().to_string();
        self.checkpoint();
        let (mut changed, mut ids_done) = (0, Vec::new());
        // The first address on the page starts being shown under the shapes (see `Page::show_first_ip`).
        let page_had_ip = self.cur().shapes.iter().any(|s| crate::findlayers::ip_field(s).is_some());
        for id in &e.ids {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                let old_host = hostname_of(s);
                if set_field(s, &label, &value) {
                    changed += 1;
                }
                name_from_hostname(s, &old_host);
                ids_done.push(*id);
            }
        }
        if !page_had_ip
            && let Some(label) = ids_done.iter().find_map(|id| self.cur().shape(*id).and_then(crate::findlayers::ip_field).map(|(l, _)| l.to_string()))
            && !self.cur().data_graphics.iter().any(|g| g.eq_ignore_ascii_case(&label)) {
                self.cur_mut().data_graphics.push(label);
            }
        for id in &ids_done {
            self.sync_stack_mates(*id);
        }
        let n = ids_done.len();
        self.status = if value.is_empty() {
            format!("Cleared {label} on {n} shape{}", if n == 1 { "" } else { "s" })
        } else {
            format!("Set {label} to {value} on {n} shape{} ({changed} changed)", if n == 1 { "" } else { "s" })
        };
        self.multi_field = None;
        true
    }

    pub fn multi_field_ui(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.multi_field.clone() else { return };
        let mut open = true;
        let (mut apply, mut cancel) = (false, false);
        crate::app::window("Set a data field on the selected shapes").open(&mut open).collapsible(false).resizable(false).default_width(420.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(format!("Gives one field the same value on all {} selected shapes. A shape that already has the field gets the new value; the others get the field added.", e.ids.len())).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("Field"));
                ui.add(egui::TextEdit::singleline(&mut e.label).desired_width(160.0).hint_text(&*crate::locale::t("VLAN, Location, Owner...")));
                ui.menu_button(&*crate::locale::t("Common fields"), |ui| {
                    for p in DATA_PRESETS {
                        if ui.button(p).clicked() {
                            e.label = p.to_string();
                            ui.close();
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("Value"));
                let r = ui.add(egui::TextEdit::singleline(&mut e.value).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("leave empty to clear the field")));
                if !e.focused {
                    r.request_focus();
                    e.focused = true;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
            });
            if !e.error.is_empty() {
                ui.label(RichText::new(&e.error).color(Color32::from_rgb(0xC6, 0x28, 0x28)).size(11.0));
            }
            ui.horizontal(|ui| {
                if ui.add(primary_button(format!("Set on {} shapes", e.ids.len()))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        self.multi_field = Some(e);
        if apply {
            self.apply_multi_field();
        } else if cancel || !open {
            self.multi_field = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn a_device_is_named_by_its_hostname_with_the_model_as_the_fallback() {
        let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
        s.text = "PA-1420\n10.0.0.1".into();
        s.data = vec![DataField { label: "Model".into(), value: "PA-1420".into() }];
        s.rich = vec![CharStyle::default(); s.text.chars().count()];
        // No hostname: the label stays the model.
        assert!(!name_from_hostname(&mut s, ""));
        assert_eq!(s.text, "PA-1420\n10.0.0.1");
        // A hostname typed: the name changes, the other lines stay, the letter-by-letter formatting is dropped.
        set_field(&mut s, "Hostname", "fw-edge-1");
        assert!(name_from_hostname(&mut s, ""));
        assert_eq!(s.text, "fw-edge-1\n10.0.0.1");
        assert!(s.rich.is_empty());
        // Changed again: follows.
        set_field(&mut s, "hostname", "fw-edge-2");
        assert!(name_from_hostname(&mut s, "fw-edge-1"));
        assert_eq!(s.text, "fw-edge-2\n10.0.0.1");
        // The hostname emptied: back to the model.
        set_field(&mut s, "Hostname", "");
        assert!(name_from_hostname(&mut s, "fw-edge-2"));
        assert_eq!(s.text, "PA-1420\n10.0.0.1");
        // A name typed over by hand is not taken away when the hostname is later cleared.
        set_field(&mut s, "Hostname", "fw-edge-3");
        name_from_hostname(&mut s, "");
        set_first_line(&mut s, "Palo HA pair");
        set_field(&mut s, "Hostname", "");
        assert!(!name_from_hostname(&mut s, "fw-edge-3"));
        assert_eq!(first_line(&s), "Palo HA pair");
        // A free text box is not a device and is left alone; a device with no label at all gets its hostname as the label.
        let mut t = Shape::new(2, ShapeKind::Text, pos2(0.0, 0.0));
        set_field(&mut t, "Hostname", "x");
        assert!(!name_from_hostname(&mut t, ""));
        let mut bare = Shape::new(3, ShapeKind::Switch, pos2(0.0, 0.0));
        set_field(&mut bare, "Hostname", "sw9");
        assert!(name_from_hostname(&mut bare, ""));
        assert_eq!(bare.text, "sw9");
    }

    #[test]
    fn the_first_ip_address_typed_on_a_page_is_shown_under_the_shapes_and_a_choice_to_hide_it_sticks() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let a = app.add_shape(ShapeKind::Switch, pos2(100.0, 100.0));
        let b = app.add_shape(ShapeKind::Switch, pos2(300.0, 100.0));
        assert!(app.cur().data_graphics.is_empty());
        // A Hostname alone shows nothing under the shape.
        set_field(app.cur_mut().shape_mut(a).unwrap(), "Hostname", "fw1");
        assert!(!app.cur_mut().show_first_ip(a, false));
        // The first address typed turns the display on, under the label the person used.
        set_field(app.cur_mut().shape_mut(a).unwrap(), "IP Address", "10.0.0.1");
        assert!(app.cur_mut().show_first_ip(a, false));
        assert_eq!(app.cur().data_graphics, ["IP Address"]);
        let lines = crate::datalink::data_lines(app.cur(), app.cur().shape(a).unwrap());
        assert_eq!(lines, ["IP Address: 10.0.0.1"]);
        // Editing the same address again changes nothing.
        assert!(!app.cur_mut().show_first_ip(a, true));
        // Turned off by the person, it stays off when the next device gets an address.
        app.cur_mut().data_graphics.clear();
        set_field(app.cur_mut().shape_mut(b).unwrap(), "IP Address", "10.0.0.2");
        assert!(!app.cur_mut().show_first_ip(b, false));
        assert!(app.cur().data_graphics.is_empty());
        // The several-shapes window does the same on a fresh page.
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let (a, b) = (app.add_shape(ShapeKind::Switch, pos2(100.0, 100.0)), app.add_shape(ShapeKind::Switch, pos2(300.0, 100.0)));
        app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        app.start_multi_field();
        let e = app.multi_field.as_mut().unwrap();
        e.label = "IP address".into();
        e.value = "10.9.9.9".into();
        assert!(app.apply_multi_field());
        assert_eq!(app.cur().data_graphics, ["IP address"]);
    }

    #[test]
    fn a_name_typed_into_the_label_box_keeps_its_spaces_as_it_is_typed() {
        let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
        s.text = "core\n10.0.0.1".into();
        // Typing "core " then "core s" then "core sw": at each step the box shows exactly what was typed, trailing space and all.
        for typed in ["core ", "core s", "core sw"] {
            set_first_line(&mut s, typed);
            assert_eq!(raw_first_line(&s), typed);
        }
        assert_eq!(s.text, "core sw\n10.0.0.1", "the other lines stay");
        assert_eq!(first_line(&s), "core sw");
    }

    #[test]
    fn setting_the_hostname_on_several_shapes_at_once_renames_each() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let a = app.add_shape(ShapeKind::Switch, pos2(100.0, 100.0));
        let b = app.add_shape(ShapeKind::Switch, pos2(300.0, 100.0));
        for id in [a, b] {
            app.cur_mut().shape_mut(id).unwrap().text = "PA-1420".into();
        }
        app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        app.start_multi_field();
        let e = app.multi_field.as_mut().unwrap();
        e.label = "Hostname".into();
        e.value = "fw-pair".into();
        assert!(app.apply_multi_field());
        for id in [a, b] {
            assert_eq!(app.cur().shape(id).unwrap().text, "fw-pair");
        }
    }

    #[test]
    fn one_field_is_set_on_every_selected_shape_with_one_undo() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let mut ids = Vec::new();
        for (i, kind) in [ShapeKind::Switch, ShapeKind::Router, ShapeKind::Switch, ShapeKind::Text].into_iter().enumerate() {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, kind, pos2(100.0 + i as f32 * 100.0, 100.0));
            if i == 0 {
                s.data = vec![DataField { label: "vlan".into(), value: "5".into() }];
            }
            app.cur_mut().shapes.push(s);
            ids.push(id);
        }
        app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        assert_eq!(app.data_targets().len(), 3, "the text box can't take data");
        app.start_multi_field();
        let e = app.multi_field.as_mut().unwrap();
        e.label = "VLAN".into();
        e.value = "10".into();
        assert!(app.apply_multi_field() && app.multi_field.is_none(), "{}", app.status);
        let value = |app: &App, id: u64| app.cur().shape(id).unwrap().data.iter().find(|d| d.label.eq_ignore_ascii_case("vlan")).map(|d| (d.label.clone(), d.value.clone()));
        assert_eq!(value(&app, ids[0]), Some(("vlan".into(), "10".into())), "an existing field keeps its own spelling and takes the new value");
        assert_eq!(value(&app, ids[1]), Some(("VLAN".into(), "10".into())));
        assert_eq!(value(&app, ids[2]), Some(("VLAN".into(), "10".into())));
        assert!(app.cur().shape(ids[3]).unwrap().data.is_empty());
        assert!(app.status.contains("3 shapes"), "{}", app.status);
        // One Undo takes it all back.
        app.do_undo();
        assert_eq!(value(&app, ids[0]), Some(("vlan".into(), "5".into())));
        assert_eq!(value(&app, ids[1]), None);
        // A missing name is refused and changes nothing; fewer than two shapes doesn't open the window.
        app.start_multi_field();
        app.multi_field.as_mut().unwrap().label = "  ".into();
        assert!(!app.apply_multi_field() && app.multi_field.as_ref().is_some_and(|e| !e.error.is_empty()));
        app.multi_field = None;
        app.selection = vec![Sel::Shape(ids[0])];
        app.start_multi_field();
        assert!(app.multi_field.is_none());
    }

    #[test]
    fn typing_just_a_mask_or_a_subnet_applies_to_every_selected_device() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let mut ids = Vec::new();
        for (i, ip) in ["10.1.0.5", "10.1.0.6", "10.1.0.7"].iter().enumerate() {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(100.0 + i as f32 * 100.0, 100.0));
            s.data = vec![DataField { label: "IP address".into(), value: ip.to_string() }];
            app.cur_mut().shapes.push(s);
            ids.push(id);
        }
        app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        // Just a mask: each device's address gets it.
        app.start_subnet_edit();
        assert_eq!(app.subnet_edit.as_ref().map(|e| e.ids.len()), Some(3));
        app.subnet_edit.as_mut().unwrap().text = "/24".into();
        assert!(app.apply_subnet_edit(), "{}", app.status);
        let get = |app: &App, id: u64, label: &str| app.cur().shape(id).unwrap().data.iter().find(|d| d.label == label).map(|d| d.value.clone());
        for (id, ip) in ids.iter().zip(["10.1.0.5/24", "10.1.0.6/24", "10.1.0.7/24"]) {
            assert_eq!(get(&app, *id, "IP address").as_deref(), Some(ip));
            assert_eq!(get(&app, *id, "Subnet").as_deref(), Some("10.1.0.0/24"));
        }
        assert!(app.status.contains("3 devices"), "{}", app.status);
        // A full subnet works the same way, and one Undo takes back all three.
        app.start_subnet_edit();
        app.subnet_edit.as_mut().unwrap().text = "10.1.0.0/16".into();
        assert!(app.apply_subnet_edit(), "{}", app.status);
        assert_eq!(get(&app, ids[2], "Subnet").as_deref(), Some("10.1.0.0/16"));
        app.do_undo();
        assert_eq!(get(&app, ids[2], "Subnet").as_deref(), Some("10.1.0.0/24"));
    }
}
