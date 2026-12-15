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
        for id in &e.ids {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                if set_field(s, &label, &value) {
                    changed += 1;
                }
                ids_done.push(*id);
            }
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
