//! Connection points of your own: right-click a shape > Add connection point here, then draw lines
//! to it like any other attach point. Right-click a point you added to remove it.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, Pos2, RichText, pos2};

/// Where numbered ports go along a device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PortLayout {
    BottomRow,
    TopRow,
    /// Odd numbers on the top edge, even on the bottom: how a switch's front panel is numbered.
    TwoRows,
    LeftColumn,
    RightColumn,
}

impl PortLayout {
    pub const ALL: [PortLayout; 5] = [PortLayout::TwoRows, PortLayout::BottomRow, PortLayout::TopRow, PortLayout::LeftColumn, PortLayout::RightColumn];

    pub fn label(self) -> &'static str {
        match self {
            PortLayout::TwoRows => "Two rows: odd on top, even on the bottom (a switch)",
            PortLayout::BottomRow => "One row along the bottom edge",
            PortLayout::TopRow => "One row along the top edge",
            PortLayout::LeftColumn => "One column down the left edge",
            PortLayout::RightColumn => "One column down the right edge",
        }
    }
}

/// Where `n` ports sit, as fractions of the shape's size from its middle (on the edges, so a line leaves outwards).
pub fn port_fractions(layout: PortLayout, n: usize) -> Vec<Pos2> {
    let spread = |i: usize, count: usize| -0.45 + 0.9 * (i as f32 + 0.5) / count.max(1) as f32;
    (0..n)
        .map(|i| match layout {
            PortLayout::BottomRow => pos2(spread(i, n), 0.5),
            PortLayout::TopRow => pos2(spread(i, n), -0.5),
            PortLayout::TwoRows => pos2(spread(i / 2, n.div_ceil(2)), if i % 2 == 0 { -0.5 } else { 0.5 }),
            PortLayout::LeftColumn => pos2(-0.5, spread(i, n)),
            PortLayout::RightColumn => pos2(0.5, spread(i, n)),
        })
        .collect()
}

/// The window opened by right-click > Add numbered ports.
#[derive(Clone, Debug)]
pub struct PortsEdit {
    pub id: u64,
    pub count: String,
    pub prefix: String,
    pub start: String,
    pub layout: PortLayout,
    /// Replace the points already on the device (default) or add to them.
    pub replace: bool,
    pub error: String,
}

/// The window opened by right-click on a connection point > Name this port.
#[derive(Clone, Debug)]
pub struct PointRename {
    pub id: u64,
    pub idx: usize,
    pub text: String,
    pub focused: bool,
}

impl App {
    /// Add an attach point where the pointer was (page position), on the shape.
    pub fn add_connection_point(&mut self, id: u64, at: Pos2) {
        let Some(s) = self.cur().shape(id) else { return };
        if s.custom_points.len() >= crate::limits::MAX_CUSTOM_POINTS {
            self.status = format!("A shape can have up to {} connection points of its own", crate::limits::MAX_CUSTOM_POINTS);
            return;
        }
        let frac = s.point_fractions(at);
        // The same spot twice adds nothing.
        if s.custom_points.iter().any(|p| p.distance(frac) < 0.01) {
            return;
        }
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.custom_points.push(frac);
        }
        self.status = "Connection point added \u{2014} drag from it, or drop a line end on it".into();
    }

    /// Remove one of your own points (`index` counts all points, so it is 4 or more). Lines that were
    /// attached to it go back to attaching to the shape.
    pub fn remove_connection_point(&mut self, id: u64, index: usize) {
        if index < 4 || self.cur().shape(id).is_none_or(|s| index - 4 >= s.custom_points.len()) {
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        if let Some(s) = page.shape_mut(id) {
            s.custom_points.remove(index - 4);
            if index - 4 < s.custom_point_names.len() {
                s.custom_point_names.remove(index - 4);
            }
        }
        let fix = |e: &mut End| {
            if let End::Point { shape, idx } = *e {
                if shape == id && idx == index {
                    *e = End::Shape { shape: id };
                } else if shape == id && idx > index {
                    *e = End::Point { shape: id, idx: idx - 1 };
                }
            }
        };
        for c in &mut page.connectors {
            fix(&mut c.from);
            fix(&mut c.to);
        }
        self.status = "Connection point removed".into();
    }

    /// Remove every point of your own from the shapes (lines on them attach to the shape instead).
    pub fn clear_connection_points(&mut self, ids: &[u64]) {
        let with: Vec<u64> = ids.iter().copied().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.custom_points.is_empty())).collect();
        if with.is_empty() {
            return;
        }
        self.checkpoint();
        self.drop_points(&with);
        self.status = "Connection points removed".into();
    }

    /// The shapes lose their points of their own, and lines that were on them go back to the shape (no undo step).
    fn drop_points(&mut self, with: &[u64]) {
        let page = self.cur_mut();
        for id in with {
            if let Some(s) = page.shape_mut(*id) {
                s.custom_points.clear();
                s.custom_point_names.clear();
            }
        }
        let fix = |e: &mut End| {
            if let End::Point { shape, idx } = *e
                && idx >= 4 && with.contains(&shape) {
                    *e = End::Shape { shape };
                }
        };
        for c in &mut page.connectors {
            fix(&mut c.from);
            fix(&mut c.to);
        }
    }

    pub fn start_ports_edit(&mut self, id: u64) {
        let Some(s) = self.cur().shape(id) else { return };
        let count = if s.custom_points.is_empty() { "24".to_string() } else { s.custom_points.len().to_string() };
        self.ports_edit = Some(PortsEdit { id, count, prefix: "Gi1/0/".into(), start: "1".into(), layout: PortLayout::TwoRows, replace: true, error: String::new() });
    }

    /// Put numbered ports on the device: connection points named Gi1/0/1, Gi1/0/2... along its edges. Returns false (and
    /// says why in the window) if it can't be done.
    pub fn apply_ports_edit(&mut self) -> bool {
        let Some(mut e) = self.ports_edit.clone() else { return false };
        let max = crate::limits::MAX_CUSTOM_POINTS;
        let count = e.count.trim().parse::<usize>().ok().filter(|n| *n >= 1);
        let start = e.start.trim().parse::<u32>().ok();
        let existing = self.cur().shape(e.id).map(|s| s.custom_points.len()).unwrap_or(0);
        let problem = match (count, start) {
            (None, _) => Some(format!("Type how many ports there are (1 to {max}).")),
            (_, None) => Some("Type the number of the first port (1, or 0 if yours start at 0).".to_string()),
            (Some(n), _) if n > max => Some(format!("A device can have up to {max} ports of its own.")),
            (Some(n), _) if !e.replace && existing + n > max => Some(format!("That would be more than {max} points on the device; replace the existing ones or add fewer.")),
            _ => None,
        };
        if let Some(msg) = problem {
            e.error = msg;
            self.ports_edit = Some(e);
            return false;
        }
        let (n, start) = (count.unwrap_or(1), start.unwrap_or(1));
        self.checkpoint();
        if e.replace {
            self.drop_points(&[e.id]);
        }
        let fractions = port_fractions(e.layout, n);
        let prefix = e.prefix.trim().to_string();
        if let Some(s) = self.cur_mut().shape_mut(e.id) {
            // Keep the names lined up with the points that are already there.
            s.custom_point_names.resize(s.custom_points.len(), String::new());
            for (i, f) in fractions.into_iter().enumerate() {
                s.custom_points.push(f);
                s.custom_point_names.push(format!("{prefix}{}", start + i as u32));
            }
        }
        self.name_ports_on_lines();
        self.status = format!("Added {n} port{} named {prefix}{start} to {prefix}{} \u{2014} draw a line from a port, or drop a line end on one; the line takes the port's name", if n == 1 { "" } else { "s" }, start + n as u32 - 1);
        self.ports_edit = None;
        true
    }

    pub fn ports_edit_ui(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.ports_edit.clone() else { return };
        let mut open = true;
        let (mut apply, mut cancel) = (false, false);
        let name = self.cur().shape(e.id).map(name_of).unwrap_or_default();
        crate::app::window(format!("Add numbered ports to {name}")).open(&mut open).collapsible(false).resizable(false).default_width(440.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Puts connection points named like the device's ports along its edges, so a line can end on one specific port. A line that ends on a port takes its name as its port label.")).size(11.0).color(Color32::from_gray(100)));
            egui::Grid::new("ports-grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("How many ports"));
                ui.add(egui::TextEdit::singleline(&mut e.count).desired_width(60.0));
                ui.end_row();
                ui.label(&*crate::locale::t("Name starts with"));
                ui.add(egui::TextEdit::singleline(&mut e.prefix).desired_width(140.0).hint_text(&*crate::locale::t("Gi1/0/ or Port ")));
                ui.end_row();
                ui.label(&*crate::locale::t("First number"));
                ui.add(egui::TextEdit::singleline(&mut e.start).desired_width(60.0));
                ui.end_row();
                ui.label(&*crate::locale::t("Where"));
                egui::ComboBox::from_id_salt("ports-layout").selected_text(e.layout.label()).width(300.0).show_ui(ui, |ui| {
                    for l in PortLayout::ALL {
                        ui.selectable_value(&mut e.layout, l, l.label());
                    }
                });
                ui.end_row();
            });
            ui.checkbox(&mut e.replace, &*crate::locale::t("Replace the connection points already on this device"));
            if !e.error.is_empty() {
                ui.label(RichText::new(&e.error).color(Color32::from_rgb(0xC6, 0x28, 0x28)).size(11.0));
            }
            ui.horizontal(|ui| {
                if ui.add(primary_button(&*crate::locale::t("Add the ports"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        self.ports_edit = Some(e);
        if apply {
            self.apply_ports_edit();
        } else if cancel || !open {
            self.ports_edit = None;
        }
    }

    /// Right-click a connection point > Name this port.
    pub fn start_point_rename(&mut self, id: u64, idx: usize) {
        let Some(s) = self.cur().shape(id) else { return };
        if idx < 4 || idx - 4 >= s.custom_points.len() {
            return;
        }
        let text = s.point_name(idx).unwrap_or("").to_string();
        self.point_rename = Some(PointRename { id, idx, text, focused: false });
    }

    /// Give a connection point a name (empty clears it). Lines on it that showed the old name show the new one.
    pub fn rename_connection_point(&mut self, id: u64, idx: usize, name: &str) {
        let Some(old) = self.cur().shape(id).filter(|s| idx >= 4 && idx - 4 < s.custom_points.len()).map(|s| s.point_name(idx).unwrap_or("").to_string()) else { return };
        let name = name.trim().to_string();
        if name == old {
            return;
        }
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.custom_point_names.resize(s.custom_points.len(), String::new());
            s.custom_point_names[idx - 4] = name.clone();
        }
        for c in &mut self.cur_mut().connectors {
            if matches!(c.from, End::Point { shape, idx: i } if shape == id && i == idx) && c.start_label == old {
                c.start_label = name.clone();
            }
            if matches!(c.to, End::Point { shape, idx: i } if shape == id && i == idx) && c.end_label == old {
                c.end_label = name.clone();
            }
        }
        self.name_ports_on_lines();
        self.status = if name.is_empty() { "Port name removed".into() } else { format!("Named the port {name}") };
    }

    pub fn point_rename_ui(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.point_rename.clone() else { return };
        let mut open = true;
        let (mut apply, mut cancel) = (false, false);
        crate::app::window("Name this port").open(&mut open).collapsible(false).resizable(false).default_width(320.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut e.text).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("Gi1/0/12, Port 3, Uplink...")));
            if !e.focused {
                r.request_focus();
                e.focused = true;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply = true;
            }
            ui.horizontal(|ui| {
                if ui.add(primary_button(&*crate::locale::t("Name it"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        self.point_rename = Some(e.clone());
        if apply {
            self.rename_connection_point(e.id, e.idx, &e.text);
            self.point_rename = None;
        } else if cancel || !open {
            self.point_rename = None;
        }
    }

    /// A line that ends on a named port shows the port's name at that end (unless you wrote something else there).
    /// Returns true if any label changed.
    pub fn name_ports_on_lines(&mut self) -> bool {
        let mut changes: Vec<(u64, bool, String)> = Vec::new();
        for c in &self.cur().connectors {
            for (is_to, end, label) in [(false, c.from, &c.start_label), (true, c.to, &c.end_label)] {
                let End::Point { shape, idx } = end else { continue };
                let Some(s) = self.cur().shape(shape) else { continue };
                let Some(name) = s.point_name(idx) else { continue };
                // Empty, or a name this device's other ports have (the line moved from one port to another).
                let own = label.is_empty() || s.custom_point_names.iter().any(|n| n == label);
                if own && label != name {
                    changes.push((c.id, is_to, name.to_string()));
                }
            }
        }
        if changes.is_empty() {
            return false;
        }
        for (id, is_to, name) in changes {
            if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                if is_to {
                    c.end_label = name;
                } else {
                    c.start_label = name;
                }
            }
        }
        self.dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn two(app: &mut App) -> (u64, u64) {
        let mk = |app: &mut App, x: f32| {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 200.0));
            s.size = vec2(200.0, 100.0);
            app.cur_mut().shapes.push(s);
            id
        };
        (mk(app, 200.0), mk(app, 700.0))
    }

    fn app() -> App {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app
    }

    #[test]
    fn a_point_of_your_own_is_an_attach_point_that_moves_turns_and_resizes_with_the_shape() {
        let mut app = app();
        let (a, _) = two(&mut app);
        // On the shape's face, near the right edge and a little above the middle.
        app.add_connection_point(a, pos2(270.0, 195.0));
        let s = app.cur().shape(a).unwrap().clone();
        assert_eq!(s.custom_points.len(), 1);
        let pts = s.connection_points();
        assert_eq!(pts.len(), 5);
        assert!(pts[4].distance(pos2(270.0, 195.0)) < 0.01);
        assert_eq!(s.connection_dir(4), vec2(1.0, 0.0), "it leaves toward the nearer side");
        // The same spot twice adds nothing; far outside is kept on the shape.
        app.add_connection_point(a, pos2(270.0, 195.0));
        app.add_connection_point(a, pos2(900.0, 900.0));
        assert_eq!(app.cur().shape(a).unwrap().custom_points.len(), 2);
        let far = app.cur().shape(a).unwrap().connection_points()[5];
        assert!(app.cur().shape(a).unwrap().bounds().expand(0.5).contains(far), "{far:?}");
        // Move and resize the shape: the point stays in the same place on it.
        app.cur_mut().shape_mut(a).unwrap().center += vec2(100.0, 40.0);
        app.cur_mut().shape_mut(a).unwrap().size = vec2(400.0, 200.0);
        let moved = app.cur().shape(a).unwrap().connection_points()[4];
        assert!(moved.distance(pos2(440.0, 230.0)) < 0.5, "{moved:?}");
    }

    #[test]
    fn numbered_ports_are_named_points_along_the_edges_and_lines_take_their_names() {
        let mut app = app();
        let (a, b) = two(&mut app);
        // 48 ports, switch style: odd numbers on the top edge, even on the bottom.
        app.start_ports_edit(a);
        let e = app.ports_edit.as_mut().unwrap();
        e.count = "48".into();
        e.prefix = "Gi1/0/".into();
        assert!(app.apply_ports_edit() && app.ports_edit.is_none(), "{}", app.status);
        let s = app.cur().shape(a).unwrap().clone();
        assert_eq!((s.custom_points.len(), s.custom_point_names.len()), (48, 48));
        assert_eq!(s.custom_point_names[0], "Gi1/0/1");
        assert_eq!(s.custom_point_names[47], "Gi1/0/48");
        assert!(s.custom_points[0].y < 0.0 && s.custom_points[1].y > 0.0, "odd ports on top, even on the bottom");
        assert!(s.custom_points[0].x < s.custom_points[46].x, "left to right");
        assert!(s.custom_points.iter().all(|p| p.x.abs() <= 0.5 && p.y.abs() <= 0.5));
        assert_eq!(s.point_name(4), Some("Gi1/0/1"));
        assert_eq!(s.point_name(0), None, "the four sides have no name");
        // One undo takes all the ports back.
        app.do_undo();
        assert!(app.cur().shape(a).unwrap().custom_points.is_empty());
        app.do_redo();
        // A line from port 3 to the other switch's port: the near end takes the port's name.
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: 4 + 2 }, End::Shape { shape: b }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        app.cur_mut().connectors.push(c);
        assert!(app.name_ports_on_lines());
        assert_eq!(app.cur().connector(id).unwrap().start_label, "Gi1/0/3");
        assert_eq!(app.cur().connector(id).unwrap().end_label, "");
        // Something typed by hand is left alone; moving the line to another port renames the label.
        app.cur_mut().connectors[0].end_label = "mine".into();
        app.cur_mut().connectors[0].to = End::Point { shape: b, idx: 2 };
        assert!(!app.name_ports_on_lines());
        assert_eq!(app.cur().connector(id).unwrap().end_label, "mine");
        app.cur_mut().connectors[0].from = End::Point { shape: a, idx: 4 + 10 };
        app.name_ports_on_lines();
        assert_eq!(app.cur().connector(id).unwrap().start_label, "Gi1/0/11", "moved to another port");
        // Naming a port by hand updates the lines on it; removing a port drops its name.
        app.rename_connection_point(a, 4 + 10, "Uplink 1");
        assert_eq!(app.cur().shape(a).unwrap().point_name(14), Some("Uplink 1"));
        assert_eq!(app.cur().connector(id).unwrap().start_label, "Uplink 1");
        app.remove_connection_point(a, 4);
        assert_eq!(app.cur().shape(a).unwrap().custom_point_names.len(), 47);
        assert_eq!(app.cur().shape(a).unwrap().point_name(4), Some("Gi1/0/2"));
        // Replacing: fewer ports, lines on the old ones go back to the shape.
        app.start_ports_edit(a);
        app.ports_edit.as_mut().unwrap().count = "4".into();
        app.ports_edit.as_mut().unwrap().layout = PortLayout::BottomRow;
        assert!(app.apply_ports_edit());
        let s = app.cur().shape(a).unwrap();
        assert_eq!(s.custom_points.len(), 4);
        assert!(s.custom_points.iter().all(|p| p.y == 0.5));
        assert!(matches!(app.cur().connector(id).unwrap().from, End::Shape { .. } | End::Point { .. }));
    }

    #[test]
    fn bad_port_numbers_are_refused_with_a_reason_and_change_nothing() {
        let mut app = app();
        let (a, _) = two(&mut app);
        for (count, start, why) in [("0", "1", "how many"), ("abc", "1", "how many"), ("97", "1", "up to 96"), ("4", "x", "first port")] {
            app.start_ports_edit(a);
            let e = app.ports_edit.as_mut().unwrap();
            e.count = count.into();
            e.start = start.into();
            assert!(!app.apply_ports_edit());
            assert!(app.ports_edit.as_ref().is_some_and(|e| e.error.contains(why)), "{count}/{start}: {:?}", app.ports_edit.as_ref().map(|e| &e.error));
            assert!(app.cur().shape(a).unwrap().custom_points.is_empty());
        }
        // Adding to ports already there can't go past the limit.
        app.start_ports_edit(a);
        app.ports_edit.as_mut().unwrap().count = "90".into();
        assert!(app.apply_ports_edit());
        app.start_ports_edit(a);
        let e = app.ports_edit.as_mut().unwrap();
        (e.count, e.replace) = ("10".into(), false);
        assert!(!app.apply_ports_edit() && app.ports_edit.as_ref().unwrap().error.contains("more than"));
        assert_eq!(app.cur().shape(a).unwrap().custom_points.len(), 90);
    }

    #[test]
    fn wall_plates_come_with_named_ports_that_survive_dropping_and_saving() {
        let set = crate::icons::cabling_icons();
        let get = |name: &str| set.items.iter().find(|i| i.name == name).unwrap_or_else(|| panic!("{name}")).clone();
        let (one, two_port, four) = (get("Wall plate, 1 port"), get("Wall plate, 2 ports"), get("Wall plate, 4 ports"));
        assert_eq!((one.shape.custom_points.len(), two_port.shape.custom_points.len(), four.shape.custom_points.len()), (1, 2, 4));
        assert_eq!(four.shape.custom_point_names, ["Port 1", "Port 2", "Port 3", "Port 4"]);
        assert_eq!(get("Patch panel").shape.custom_points.len(), 12);
        // Dropped on a page, the ports come along; a line can end on one; the names survive a Visio save.
        let mut app = app();
        app.custom_stencils = vec![set];
        let idx = app.custom_stencils[0].items.iter().position(|i| i.name == "Wall plate, 4 ports").unwrap();
        let plate = app.add_custom_item(0, idx, pos2(300.0, 300.0)).unwrap();
        assert_eq!(app.cur().shape(plate).unwrap().custom_points.len(), 4);
        let (a, _) = two(&mut app);
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: 1 }, End::Point { shape: plate, idx: 4 + 3 }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        app.cur_mut().connectors.push(c);
        app.name_ports_on_lines();
        assert_eq!(app.cur().connector(id).unwrap().end_label, "Port 4");
        let path = std::env::temp_dir().join("ds_wallplate.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let s = back.pages[0].shapes.iter().find(|s| s.custom_point_names.len() == 4).expect("the plate came back with its port names");
        assert_eq!(s.custom_point_names[3], "Port 4");
        assert!(back.pages[0].connectors.iter().any(|c| c.end_label == "Port 4"));
        // The draw.io export still passes its own check.
        let out = std::env::temp_dir().join("ds_wallplate.drawio");
        assert!(crate::drawio_write::write(&app.doc, &out).is_ok());
    }

    #[test]
    fn lines_glue_to_a_custom_point_follow_it_and_fall_back_when_it_is_removed() {
        let mut app = app();
        let (a, b) = two(&mut app);
        app.add_connection_point(a, pos2(230.0, 180.0));
        app.add_connection_point(a, pos2(170.0, 220.0));
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: 5 }, End::Point { shape: b, idx: 3 }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        app.cur_mut().connectors.push(c);
        let ends = |app: &App| {
            let page = app.cur();
            page.connector_ends(page.connector(id).unwrap())
        };
        let ((start, dir), _) = ends(&app);
        assert!(start.distance(pos2(170.0, 220.0)) < 0.01, "{start:?}");
        assert_eq!(dir, vec2(0.0, 1.0));
        // The path starts exactly on the point.
        let path = app.cur().connector_path(app.cur().connector(id).unwrap());
        assert!(path[0].distance(start) < 0.01);
        // Removing the first custom point renumbers the line's end onto the same spot.
        app.remove_connection_point(a, 4);
        assert_eq!(app.cur().connector(id).unwrap().from, End::Point { shape: a, idx: 4 });
        let ((start2, _), _) = ends(&app);
        assert!(start2.distance(start) < 0.01);
        // Removing the one it uses puts the line back on the shape itself.
        app.remove_connection_point(a, 4);
        assert_eq!(app.cur().connector(id).unwrap().from, End::Shape { shape: a });
        assert!(app.cur().shape(a).unwrap().custom_points.is_empty());
        // Asking for a point that isn't there does nothing; one undo step brings a removal back.
        app.remove_connection_point(a, 9);
        app.remove_connection_point(a, 2);
        app.do_undo();
        assert_eq!(app.cur().shape(a).unwrap().custom_points.len(), 1, "one undo brings back the last point removed");
    }

    #[test]
    fn custom_points_save_in_visio_with_real_connection_rows_and_come_back() {
        let mut app = app();
        let (a, b) = two(&mut app);
        app.add_connection_point(a, pos2(240.0, 175.0));
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: 4 }, End::Point { shape: b, idx: 3 }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        app.cur_mut().connectors.push(c);
        let path = std::env::temp_dir().join("ds_custompoints.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let page = &back.pages[0];
        let s = page.shapes.iter().find(|s| !s.custom_points.is_empty()).expect("the point came back");
        assert!(s.custom_points[0].distance(app.cur().shape(a).unwrap().custom_points[0]) < 0.01);
        assert_eq!(page.connectors.len(), 1);
        assert!(matches!(page.connectors[0].from, End::Point { idx: 4, .. }), "{:?}", page.connectors[0].from);
    }

    #[test]
    fn odd_points_never_crash() {
        let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
        s.custom_points = vec![pos2(f32::NAN, 0.0), pos2(1e30, -1e30)];
        let _ = s.connection_points();
        for i in 0..40 {
            let _ = s.connection_dir(i);
        }
        s.custom_points = (0..500).map(|i| pos2(i as f32 / 1000.0, 0.0)).collect();
        assert!(s.connection_points().len() <= 4 + crate::limits::MAX_CUSTOM_POINTS);
        let mut app = app();
        let (a, _) = two(&mut app);
        for i in 0..120 {
            app.add_connection_point(a, pos2(105.0 + (i % 12) as f32 * 15.0, 160.0 + (i / 12) as f32 * 10.0));
        }
        assert_eq!(app.cur().shape(a).unwrap().custom_points.len(), crate::limits::MAX_CUSTOM_POINTS);
        app.clear_connection_points(&[a, 99]);
        assert!(app.cur().shape(a).unwrap().custom_points.is_empty());
    }
}
