//! Connection points of your own: right-click a shape > Add connection point here, then draw lines
//! to it like any other attach point. Right-click a point you added to remove it.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, Pos2, RichText, Vec2, pos2};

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

/// How far to shift along one axis, and where the line of alignment then runs.
pub type PortAlign = Option<(f32, f32)>;

/// While shapes are dragged by `delta` (`orig`: each moving shape's centre when the drag began), how far to shift so that a port of a moving shape lines up, across or
/// down, with the port it is joined to on a shape that stays where it is: within `thr` the port lands exactly in line, so the line between them is dead straight
/// instead of jogging. Each answer is (the shift, the x or y of the line the two ports then share, for the alignment guide drawn across the page). Only lines
/// that end on one of your own ports count, and an axis already held to something else (`held`) is left alone.
pub fn align_joined_ports(page: &Page, orig: &[(u64, Pos2)], moving: &[u64], delta: Vec2, thr: f32, held: (bool, bool)) -> (PortAlign, PortAlign) {
    let moved_port = |shape: u64, idx: usize| -> Option<Pos2> {
        let s = page.shape(shape)?;
        let start = orig.iter().find(|o| o.0 == shape)?.1;
        Some(*s.connection_points().get(idx)? + (start + delta - s.center))
    };
    let fixed_port = |shape: u64, idx: usize| -> Option<Pos2> { page.shape(shape)?.connection_points().get(idx).copied() };
    let (mut best_x, mut best_y): (PortAlign, PortAlign) = (None, None);
    for c in &page.connectors {
        for (mine, other) in [(&c.from, &c.to), (&c.to, &c.from)] {
            let (End::Point { shape: sm, idx: im }, End::Point { shape: so, idx: io }) = (mine, other) else { continue };
            if !moving.contains(sm) || moving.contains(so) || (*im < 4 && *io < 4) {
                continue;
            }
            let (Some(a), Some(b)) = (moved_port(*sm, *im), fixed_port(*so, *io)) else { continue };
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            if !held.0 && dx.abs() < thr && best_x.is_none_or(|(x, _)| dx.abs() < x.abs()) {
                best_x = Some((dx, b.x));
            }
            if !held.1 && dy.abs() < thr && best_y.is_none_or(|(y, _)| dy.abs() < y.abs()) {
                best_y = Some((dy, b.y));
            }
        }
    }
    (best_x, best_y)
}

/// Where `n` ports sit, as fractions of the shape's size from its middle (on the edges, so a line leaves outwards). The rows are spread over only part of the width: from `from` to `to` (0 is the left edge, 1 the right), for a module on one side of a device
/// (the 4 uplink ports of a 48-port switch, say). The columns still run the whole height.
pub fn port_fractions(layout: PortLayout, n: usize, from: f32, to: f32) -> Vec<Pos2> {
    let (from, to) = (from.clamp(0.0, 1.0), to.clamp(0.0, 1.0));
    let (from, to) = if to - from < 0.02 { (0.0, 1.0) } else { (from, to) };
    let across = |i: usize, count: usize| -0.5 + from + (to - from) * 0.95 * (i as f32 + 0.5) / count.max(1) as f32 + (to - from) * 0.025;
    let spread = |i: usize, count: usize| -0.45 + 0.9 * (i as f32 + 0.5) / count.max(1) as f32;
    (0..n)
        .map(|i| match layout {
            PortLayout::BottomRow => pos2(across(i, n), 0.5),
            PortLayout::TopRow => pos2(across(i, n), -0.5),
            PortLayout::TwoRows => pos2(across(i / 2, n.div_ceil(2)), if i % 2 == 0 { -0.5 } else { 0.5 }),
            PortLayout::LeftColumn => pos2(-0.5, spread(i, n)),
            PortLayout::RightColumn => pos2(0.5, spread(i, n)),
        })
        .collect()
}

/// The window opened by right-click > Add numbered ports.
#[derive(Clone, Debug)]
pub struct PortsEdit {
    pub id: u64,
    /// Every device the ports go on (the one right-clicked, or all the selected ones; `id` is the first).
    pub ids: Vec<u64>,
    /// The part of the device's width the ports are spread over, in percent (0 to 100): a module on one side takes only its part.
    pub width_from: String,
    pub width_to: String,
    /// The port count came from the device's own Model or Access ports data (shown as a note in the window).
    pub from_data: bool,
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
        // The lines that ended on one of these points go with them (they would otherwise be left hanging from the middle of the device).
        let on_point = |e: &End| matches!(*e, End::Point { shape, idx } if idx >= 4 && with.contains(&shape));
        let doomed: Vec<u64> = self.cur().connectors.iter().filter(|c| on_point(&c.from) || on_point(&c.to)).map(|c| c.id).collect();
        let page_idx = self.page;
        let ends: Vec<(u64, Pos2, Pos2)> = {
            let page = &self.doc.pages[page_idx];
            page.connectors.iter().map(|c| {
                let ((a, _), (b, _)) = page.connector_ends(c);
                (c.id, a, b)
            }).collect()
        };
        {
            let page = &mut self.doc.pages[page_idx];
            for c in &mut page.connectors {
                let Some(&(_, a, b)) = ends.iter().find(|u| u.0 == c.id) else { continue };
                // A line that was joined to a line being removed stays where it ended.
                if c.from.glued_line().is_some_and(|h| doomed.contains(&h)) {
                    c.from = End::Free(a);
                }
                if c.to.glued_line().is_some_and(|h| doomed.contains(&h)) {
                    c.to = End::Free(b);
                }
            }
            page.connectors.retain(|c| !doomed.contains(&c.id));
        }
        self.selection.retain(|s| !matches!(s, Sel::Conn(id) if doomed.contains(id)));
        self.drop_points(&with);
        self.status = if doomed.is_empty() { "Connection points removed".into() } else { crate::locale::tf("Connection points removed, with the {} line(s) that were on them", &[&doomed.len()]) };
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

    pub fn start_ports_edit(&mut self, ids: &[u64]) {
        let Some(&id) = ids.first() else { return };
        let Some(s) = self.cur().shape(id) else { return };
        // A switch that says what it has (Access ports 48x1G, or a model such as C9300-48P) gets that many ports offered.
        let known = if s.custom_points.is_empty() { crate::netcheck::access_ports(s).map(|(n, _)| n) } else { None };
        let count = match known {
            Some(n) => n.to_string(),
            None if s.custom_points.is_empty() => "24".to_string(),
            None => s.custom_points.len().to_string(),
        };
        self.ports_edit = Some(PortsEdit { id, ids: ids.to_vec(), width_from: "0".into(), width_to: "100".into(), from_data: known.is_some(), count, prefix: "Gi1/0/".into(), start: "1".into(), layout: PortLayout::TwoRows, replace: true, error: String::new() });
    }

    /// Put numbered ports on the device: connection points named Gi1/0/1, Gi1/0/2... along its edges. Returns false (and
    /// says why in the window) if it can't be done.
    pub fn apply_ports_edit(&mut self) -> bool {
        let Some(mut e) = self.ports_edit.clone() else { return false };
        let max = crate::limits::MAX_CUSTOM_POINTS;
        let count = e.count.trim().parse::<usize>().ok().filter(|n| *n >= 1);
        let start = e.start.trim().parse::<u32>().ok();
        let existing = e.ids.iter().filter_map(|id| self.cur().shape(*id)).map(|s| s.custom_points.len()).max().unwrap_or(0);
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
            self.drop_points(&e.ids);
        }
        let pct = |t: &str, d: f32| t.trim().parse::<f32>().ok().filter(|v| v.is_finite()).unwrap_or(d) / 100.0;
        let fractions = port_fractions(e.layout, n, pct(&e.width_from, 0.0), pct(&e.width_to, 100.0));
        let prefix = e.prefix.trim().to_string();
        for id in &e.ids {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                // Keep the names lined up with the points that are already there.
                s.custom_point_names.resize(s.custom_points.len(), String::new());
                for (i, f) in fractions.iter().enumerate() {
                    s.custom_points.push(*f);
                    s.custom_point_names.push(format!("{prefix}{}", start + i as u32));
                }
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
        let title = if e.ids.len() > 1 { crate::locale::tf("Add numbered ports to {} devices", &[&e.ids.len()]) } else { format!("Add numbered ports to {name}") };
        crate::app::window(title).open(&mut open).collapsible(false).resizable(false).default_width(440.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Puts connection points named like the device's ports along its edges, so a line can end on one specific port. A line that ends on a port takes its name as its port label.")).size(11.0).color(Color32::from_gray(100)));
            if e.from_data {
                ui.label(RichText::new(&*crate::locale::t("The number of ports comes from this device's Model or Access ports data.")).size(11.0).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            }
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
                ui.label(&*crate::locale::t("Along the width, from % to %"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.width_from).desired_width(40.0));
                    ui.label("\u{2013}");
                    ui.add(egui::TextEdit::singleline(&mut e.width_to).desired_width(40.0));
                    ui.label("%");
                })
                .response
                .on_hover_text(&*crate::locale::t("For a module on one side of the device, such as the 4 uplink ports of a 48-port switch: add the main ports over 0 to 80 %, then untick Replace and add the uplink ports over 82 to 100 %"));
                ui.end_row();
                ui.label(&*crate::locale::t("Where"));
                egui::ComboBox::from_id_salt("ports-layout").selected_text(e.layout.label()).width(300.0).show_ui(ui, |ui| {
                    for l in PortLayout::ALL {
                        ui.selectable_value(&mut e.layout, l, l.label());
                    }
                });
                ui.end_row();
            });
            if ui.button(&*crate::locale::t("Fill in for an uplink module (4 fiber ports, right side)")).on_hover_text(&*crate::locale::t("Sets 4 ports named Te1/1/1 to Te1/1/4 over the right-hand fifth of the device and keeps the ports already added; change the numbers if your module differs")).clicked() {
                e.count = "4".into();
                e.prefix = "Te1/1/".into();
                e.start = "1".into();
                e.width_from = "82".into();
                e.width_to = "100".into();
                e.layout = PortLayout::BottomRow;
                e.replace = false;
                e.from_data = false;
            }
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
    fn numbered_ports_go_on_every_selected_device_at_once_and_one_undo_takes_them_all_back() {
        let mut app = app();
        let (a, b) = two(&mut app);
        app.start_ports_edit(&[a, b]);
        let e = app.ports_edit.as_mut().unwrap();
        e.count = "12".into();
        assert!(app.apply_ports_edit(), "{}", app.status);
        for id in [a, b] {
            let s = app.cur().shape(id).unwrap();
            assert_eq!((s.custom_points.len(), s.custom_point_names.len()), (12, 12));
            assert_eq!(s.custom_point_names[0], "Gi1/0/1");
        }
        app.do_undo();
        assert!(app.cur().shape(a).unwrap().custom_points.is_empty() && app.cur().shape(b).unwrap().custom_points.is_empty());
    }

    #[test]
    fn a_second_block_of_ports_can_sit_on_one_side_for_an_uplink_module() {
        let mut app = app();
        let (a, _) = two(&mut app);
        app.start_ports_edit(&[a]);
        let e = app.ports_edit.as_mut().unwrap();
        e.count = "48".into();
        e.width_to = "80".into();
        assert!(app.apply_ports_edit(), "{}", app.status);
        app.start_ports_edit(&[a]);
        let e = app.ports_edit.as_mut().unwrap();
        e.count = "4".into();
        e.prefix = "Te1/1/".into();
        e.width_from = "82".into();
        e.layout = PortLayout::BottomRow;
        e.replace = false;
        assert!(app.apply_ports_edit(), "{}", app.status);
        let s = app.cur().shape(a).unwrap();
        assert_eq!(s.custom_points.len(), 52);
        assert!(s.custom_points[..48].iter().all(|p| p.x <= -0.5 + 0.8 + 0.001), "the main ports stay in the left 80 %");
        assert!(s.custom_points[48..].iter().all(|p| p.x >= -0.5 + 0.82 && p.y == 0.5), "the module's ports sit on the right");
        assert_eq!(s.custom_point_names[48], "Te1/1/1");
        assert_eq!(s.custom_point_names[51], "Te1/1/4");
    }

    #[test]
    fn a_switch_that_names_its_model_gets_that_many_ports_offered() {
        let mut app = app();
        let (a, b) = two(&mut app);
        app.cur_mut().shape_mut(a).unwrap().data.push(crate::model::DataField { label: "Model".into(), value: "C9300-48P".into() });
        app.start_ports_edit(&[a]);
        assert_eq!(app.ports_edit.as_ref().unwrap().count, "48");
        assert!(app.ports_edit.as_ref().unwrap().from_data);
        app.start_ports_edit(&[b]);
        assert_eq!(app.ports_edit.as_ref().unwrap().count, "24", "nothing known: the usual 24");
    }

    #[test]
    fn removing_all_connection_points_removes_the_lines_that_ended_on_them() {
        let mut app = app();
        let (a, b) = two(&mut app);
        app.start_ports_edit(&[a]);
        app.ports_edit.as_mut().unwrap().count = "8".into();
        assert!(app.apply_ports_edit());
        let (on_port, on_side, free_end) = (app.doc.alloc_id(), app.doc.alloc_id(), app.doc.alloc_id());
        let mut line = |id: u64, from: End, to: End| app.cur_mut().connectors.push(Connector::new(id, from, to, Routing::RightAngle));
        line(on_port, End::Point { shape: a, idx: 6 }, End::Shape { shape: b });
        line(on_side, End::Shape { shape: a }, End::Shape { shape: b });
        line(free_end, End::Free(pos2(0.0, 0.0)), End::Line { conn: on_port, t: 0.5 });
        app.clear_connection_points(&[a]);
        assert!(app.cur().connector(on_port).is_none(), "the line on a port is gone");
        assert!(app.cur().connector(on_side).is_some(), "a line on the device itself stays");
        let rest = app.cur().connector(free_end).expect("a line that was joined to the removed one stays");
        assert!(matches!(rest.to, End::Free(_)), "and now ends where it was");
        assert!(app.cur().shape(a).unwrap().custom_points.is_empty());
        assert!(app.status.contains('1'), "{}", app.status);
    }

    #[test]
    fn numbered_ports_are_named_points_along_the_edges_and_lines_take_their_names() {
        let mut app = app();
        let (a, b) = two(&mut app);
        // 48 ports, switch style: odd numbers on the top edge, even on the bottom.
        app.start_ports_edit(&[a]);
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
        app.start_ports_edit(&[a]);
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
            app.start_ports_edit(&[a]);
            let e = app.ports_edit.as_mut().unwrap();
            e.count = count.into();
            e.start = start.into();
            assert!(!app.apply_ports_edit());
            assert!(app.ports_edit.as_ref().is_some_and(|e| e.error.contains(why)), "{count}/{start}: {:?}", app.ports_edit.as_ref().map(|e| &e.error));
            assert!(app.cur().shape(a).unwrap().custom_points.is_empty());
        }
        // Adding to ports already there can't go past the limit.
        app.start_ports_edit(&[a]);
        app.ports_edit.as_mut().unwrap().count = "90".into();
        assert!(app.apply_ports_edit());
        app.start_ports_edit(&[a]);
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
    fn the_anchor_points_a_visio_shape_comes_with_are_usable_and_a_glued_line_lands_on_the_right_one() {
        use std::io::{Read, Write};
        let mut app = app();
        let (a, b) = two(&mut app);
        app.add_connection_point(a, pos2(240.0, 175.0));
        app.add_connection_point(a, pos2(330.0, 225.0));
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: 5 }, End::Shape { shape: b }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        app.cur_mut().connectors.push(c);
        let dir = std::env::temp_dir();
        let (mine, foreign) = (dir.join("ds_ownpts_a.vsdx"), dir.join("ds_ownpts_b.vsdx"));
        crate::vsdx_write::write(&app.doc, &mine).unwrap();
        // The same file as another program would have saved it: the real Connection rows, but none of Diagram++'s own hidden cells.
        let mut zin = zip::ZipArchive::new(std::fs::File::open(&mine).unwrap()).unwrap();
        let mut zout = zip::ZipWriter::new(std::fs::File::create(&foreign).unwrap());
        for i in 0..zin.len() {
            let mut f = zin.by_index(i).unwrap();
            let name = f.name().unwrap().to_string();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            if name.starts_with("visio/pages/") {
                data = String::from_utf8(data).unwrap().replace("dsPoint", "xxPoint").into_bytes();
            }
            zout.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zout.write_all(&data).unwrap();
        }
        zout.finish().unwrap();
        let back = crate::vsdx_read::read(&foreign).unwrap().doc;
        let page = &back.pages[0];
        let s = page.shapes.iter().find(|s| !s.custom_points.is_empty()).expect("the file's own connection points came in");
        assert_eq!(s.custom_points.len(), 2, "{:?}", s.custom_points);
        let want = app.cur().shape(a).unwrap().custom_points.clone();
        assert!(want.iter().all(|w| s.custom_points.iter().any(|p| p.distance(*w) < 0.01)), "{:?} vs {:?}", s.custom_points, want);
        let line = &page.connectors[0];
        assert!(matches!(line.from, End::Point { idx, .. } if idx >= 4), "the line is on one of those points: {:?}", line.from);
    }

    #[test]
    fn a_port_on_a_long_thin_device_leaves_through_the_near_edge_not_along_the_length() {
        let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
        s.size = vec2(800.0, 60.0);
        s.custom_points = vec![pos2(-0.4, 0.2), pos2(-0.4, -0.2), pos2(0.45, 0.0), pos2(-0.5, 0.1)];
        assert_eq!(s.connection_dir(4), vec2(0.0, 1.0), "a lower port goes down");
        assert_eq!(s.connection_dir(5), vec2(0.0, -1.0), "an upper port goes up");
        assert_eq!(s.connection_dir(7), vec2(-1.0, 0.0), "a port on the end edge still leaves through the end");
        // A squarer device keeps behaving as before.
        s.size = vec2(100.0, 100.0);
        s.custom_points = vec![pos2(0.4, 0.1)];
        assert_eq!(s.connection_dir(4), vec2(1.0, 0.0));
    }

    #[test]
    fn a_line_between_ports_of_devices_stacked_against_each_other_is_a_small_straight_direct_link() {
        let mut app = app();
        let (a, far) = two(&mut app);
        let stacked = app.doc.alloc_id();
        let mut s = Shape::new(stacked, ShapeKind::Switch, pos2(200.0, 300.0));
        s.size = vec2(200.0, 100.0);
        app.cur_mut().shapes.push(s);
        let pt = |shape: u64| End::Point { shape, idx: 2 };
        assert!(crate::ops::is_direct_pair(app.cur(), &pt(a), &pt(stacked)), "touching devices");
        assert!(!crate::ops::is_direct_pair(app.cur(), &pt(a), &pt(far)), "far apart: an ordinary routed line");
        assert!(!crate::ops::is_direct_pair(app.cur(), &End::Shape { shape: a }, &End::Shape { shape: stacked }), "only ports count");
        assert!(!crate::ops::is_direct_pair(app.cur(), &pt(a), &pt(a)));
        // The menu action turns an existing routed line into one.
        let id = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(id, pt(a), pt(stacked), Routing::RightAngle));
        app.selection = vec![Sel::Conn(id)];
        app.make_direct_link();
        let c = app.cur().connector(id).unwrap();
        assert_eq!((c.routing, c.start_arrow, c.end_arrow, c.arrow_size), (Routing::Straight, ArrowHead::Dot, ArrowHead::Dot, 0));
        app.do_undo();
        assert_eq!(app.cur().connector(id).unwrap().routing, Routing::RightAngle);
    }

    #[test]
    fn the_box_behind_a_lines_text_has_its_own_opacity_that_is_kept_and_reaches_the_exports() {
        let mut app = app();
        let (a, b) = two(&mut app);
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        c.text = "uplink".into();
        c.start_label = "Gi1/0/1".into();
        assert_eq!((c.label_box, c.label_box_color().a()), (92, 235), "as it always was");
        app.cur_mut().connectors.push(c);
        let plain = crate::export::page_to_svg(app.cur(), &Default::default());
        assert!(plain.contains("rgba(255,255,255,0.922)"), "the usual box is the 92 % white it always was");
        app.cur_mut().connectors.iter_mut().find(|c| c.id == id).unwrap().label_box = 30;
        let svg = crate::export::page_to_svg(app.cur(), &Default::default());
        assert!(svg.matches("rgba(255,255,255,0.302)").count() >= 2, "the text box and the port name box are both see-through: {}", svg.lines().filter(|l| l.contains("rgba")).collect::<Vec<_>>().join("\n"));
        let c = app.cur().connector(id).unwrap();
        assert_eq!(c.label_box_color().a(), 77);
        // A saved copy keeps it, and one that never had it reads as the usual.
        let json = serde_json::to_string(c).unwrap();
        assert!(json.contains("label_box"));
        assert_eq!(serde_json::from_str::<Connector>(&json).unwrap().label_box, 30);
        let usual = serde_json::to_string(&Connector::new(9, End::Free(pos2(0.0, 0.0)), End::Free(pos2(5.0, 5.0)), Routing::Straight)).unwrap();
        assert!(!usual.contains("label_box"), "nothing extra is saved for the usual box");
        assert_eq!(serde_json::from_str::<Connector>(&usual).unwrap().label_box, 92);
        // A damaged number never gives a wild color.
        let mut c2 = c.clone();
        c2.label_box = 250;
        assert_eq!(c2.label_box_color().a(), 255);
    }

    #[test]
    fn a_dot_on_one_of_your_ports_is_centred_on_the_port_and_a_dot_on_a_device_is_not() {
        let mut app = app();
        let (a, b) = two(&mut app);
        app.add_connection_point(a, pos2(240.0, 175.0));
        app.add_connection_point(b, pos2(740.0, 175.0));
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: 4 }, End::Point { shape: b, idx: 4 }, Routing::Straight);
        crate::ops::apply_port_link_look(&mut c);
        assert!(c.dot_on_port(true) && c.dot_on_port(false));
        let svg_of = |c: &Connector| {
            let mut page = app.cur().clone();
            page.connectors.push(c.clone());
            crate::export::page_to_svg(&page, &Default::default())
        };
        let svg = svg_of(&c);
        assert!(svg.contains("refX=\"5\""), "the marker is anchored at the dot's middle");
        assert!(!svg.contains("refX=\"9\"") && !svg.contains("refX=\"1\""));
        // The same dots on a line that ends on whole devices keep sitting just short of the shape.
        let mut plain = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        crate::ops::apply_port_link_look(&mut plain);
        assert!(!plain.dot_on_port(true) && !plain.dot_on_port(false));
        let svg = svg_of(&plain);
        assert!(svg.contains("refX=\"9\"") && svg.contains("refX=\"1\""));
        // A side of a device (not one of your ports) is not centred either.
        let side = Connector::new(id, End::Point { shape: a, idx: 1 }, End::Free(pos2(0.0, 0.0)), Routing::Straight);
        assert!(!side.dot_on_port(true));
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
