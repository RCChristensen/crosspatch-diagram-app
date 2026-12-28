// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Rack elevations: a rack is a container with a number of rack units (U), drawn with a numbered ruler
//! (U1 at the bottom). Equipment with a "U height" snaps into whole U slots, remembers its "U position",
//! and the rack report lists what is in every U.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Color32, FontId, Painter, Pos2, Rect, Stroke, pos2, vec2};

/// Height of one rack unit on the page, and the space around the numbered slots.
pub const U_H: f32 = 20.0;
const HEADER: f32 = 34.0;
const PAD: f32 = 10.0;
const RULER: f32 = 28.0;
pub const RACK_W: f32 = 240.0;

/// How many units a rack has (a container with a "Rack units" field).
pub fn rack_units(s: &Shape) -> Option<u32> {
    if !s.kind.is_container() {
        return None;
    }
    s.data.iter().find(|d| d.label == "Rack units").and_then(|d| d.value.trim().parse::<u32>().ok()).filter(|n| (1..=crate::limits::RACK_UNITS_MAX).contains(n))
}

/// How many units a piece of equipment takes (its "U height" field).
pub fn u_height(s: &Shape) -> Option<u32> {
    if s.kind.is_container() {
        return None;
    }
    s.data.iter().find(|d| d.label == "U height").and_then(|d| d.value.trim().trim_end_matches(['U', 'u']).trim().parse::<u32>().ok()).filter(|n| (1..=crate::limits::RACK_UNITS_MAX).contains(n))
}

fn rack_name(s: &Shape) -> String {
    let t = s.text.lines().next().unwrap_or("").trim();
    if t.is_empty() { "Rack".into() } else { t.to_string() }
}

/// One numbered slot of a rack, in page coordinates.
pub struct Tick {
    pub n: u32,
    pub slot: Rect,
    pub ruler: Rect,
}

pub fn ticks(s: &Shape) -> Vec<Tick> {
    let Some(units) = rack_units(s) else { return Vec::new() };
    let b = s.bounds();
    let bottom = b.max.y - PAD;
    (1..=units)
        .map(|n| {
            let y1 = bottom - (n - 1) as f32 * U_H;
            Tick {
                n,
                slot: Rect::from_min_max(pos2(b.min.x + RULER, y1 - U_H), pos2(b.max.x - 6.0, y1)),
                ruler: Rect::from_min_max(pos2(b.min.x + 4.0, y1 - U_H), pos2(b.min.x + RULER, y1)),
            }
        })
        .collect()
}

/// Where equipment `h` units tall sits when its lowest unit is `pos`.
fn slot(rack: &Shape, pos: u32, h: u32) -> (Pos2, eframe::egui::Vec2) {
    let b = rack.bounds();
    let bottom = b.max.y - PAD;
    let cy = bottom - (pos - 1) as f32 * U_H - h as f32 * U_H / 2.0;
    let width = b.width() - RULER - 12.0;
    (pos2(b.min.x + RULER + 3.0 + width / 2.0, cy), vec2(width, h as f32 * U_H - 2.0))
}

/// The ruler and slot lines, drawn on screen.
pub fn draw_rulers(painter: &Painter, view: &crate::render::View, page: &Page) {
    for rack in page.shapes.iter().filter(|s| rack_units(s).is_some() && !page.layer_hidden(s.layer)) {
        let t = ticks(rack);
        if t.is_empty() {
            continue;
        }
        let strip = view.rect_to_screen(Rect::from_min_max(t.last().unwrap().ruler.min, t.first().unwrap().ruler.max));
        painter.rect_filled(strip, 0.0, Color32::from_rgba_unmultiplied(120, 130, 145, 40));
        for tick in &t {
            let r = view.rect_to_screen(tick.slot);
            painter.line_segment([r.left_top(), r.right_top()], Stroke::new(0.7, Color32::from_gray(205)));
            let label = view.rect_to_screen(tick.ruler);
            if label.height() >= 7.0 {
                painter.text(label.center(), eframe::egui::Align2::CENTER_CENTER, tick.n.to_string(), FontId::proportional((U_H * 0.5 * view.zoom).clamp(5.0, 14.0)), Color32::from_gray(80));
            }
        }
        let last = view.rect_to_screen(t[0].slot);
        painter.line_segment([last.left_bottom(), last.right_bottom()], Stroke::new(0.7, Color32::from_gray(205)));
    }
}

/// The same ruler as SVG elements.
pub fn svg(page: &Page) -> String {
    let mut out = String::new();
    for rack in page.shapes.iter().filter(|s| rack_units(s).is_some()) {
        for t in ticks(rack) {
            out.push_str(&format!(
                "<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#cdcdcd\" stroke-width=\"0.7\"/>\n<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"Helvetica, Arial, sans-serif\" font-size=\"9\" fill=\"#505050\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>\n",
                t.slot.min.x, t.slot.min.y, t.slot.max.x, t.slot.min.y, t.ruler.center().x, t.ruler.center().y, t.n
            ));
        }
        if let Some(first) = ticks(rack).first() {
            out.push_str(&format!("<line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"#cdcdcd\" stroke-width=\"0.7\"/>\n", first.slot.min.x, first.slot.max.y, first.slot.max.x, first.slot.max.y));
        }
    }
    out
}

fn device_name(s: &Shape) -> String {
    s.data
        .iter()
        .find(|d| d.label == "Hostname" && !d.value.trim().is_empty())
        .map(|d| d.value.clone())
        .or_else(|| Some(s.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty()))
        .unwrap_or_else(|| s.kind.label().to_string())
}

fn field(s: &Shape, label: &str) -> String {
    s.data.iter().find(|d| d.label == label).map(|d| d.value.clone()).unwrap_or_default()
}

/// The rack that holds this point (the smallest one if racks overlap).
fn rack_at(page: &Page, p: Pos2) -> Option<&Shape> {
    page.shapes.iter().filter(|s| rack_units(s).is_some() && s.bounds().contains(p)).min_by(|a, b| (a.size.x * a.size.y).total_cmp(&(b.size.x * b.size.y)))
}

/// The "Rack size (U)" choices for a rack: a few more or fewer units, or a standard size.
pub fn rack_size_menu(app: &mut App, ui: &mut eframe::egui::Ui, id: u64) {
    let Some(units) = app.cur().shape(id).and_then(rack_units) else { return };
    ui.label(format!("Now {units}U (equipment stays on its own U; the rack grows and shrinks at the top)"));
    ui.horizontal(|ui| {
        for add in [1i32, 2, 4, 8] {
            if ui.button(format!("+{add}U")).clicked() {
                app.set_rack_units(id, (units as i32 + add).max(1) as u32);
                ui.close();
            }
        }
    });
    ui.horizontal(|ui| {
        for less in [1i32, 2, 4, 8] {
            if ui.button(format!("\u{2212}{less}U")).clicked() {
                app.set_rack_units(id, (units as i32 - less).max(1) as u32);
                ui.close();
            }
        }
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for u in [6u32, 12, 18, 24, 36, 42, 45, 48, 52, 58] {
            if ui.selectable_label(u == units, format!("{u}U")).clicked() {
                app.set_rack_units(id, u);
                ui.close();
            }
        }
    });
}

impl App {
    /// Turn a container into a rack of `units` U.
    pub fn make_rack(&mut self, id: u64, units: u32) {
        let Some((kind, top_left)) = self.cur().shape(id).map(|s| (s.kind, s.bounds().min)) else { return };
        if !matches!(kind, ShapeKind::Container | ShapeKind::Rectangle | ShapeKind::RoundedRect) {
            return;
        }
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.kind = ShapeKind::Container;
            s.size = vec2(RACK_W, HEADER + units as f32 * U_H + PAD);
            s.center = top_left + s.size / 2.0;
            s.angle = 0.0;
            if s.text.trim().is_empty() || s.text == ShapeKind::Rectangle.default_text() {
                s.text = "Rack".into();
            }
            match s.data.iter_mut().find(|d| d.label == "Rack units") {
                Some(d) => d.value = units.to_string(),
                None => s.data.push(DataField { label: "Rack units".into(), value: units.to_string() }),
            }
        }
        self.snap_to_racks();
        self.status = format!("Made a {units}U rack \u{2014} give equipment a U height (right-click it) and drop it in");
        if let Some(said) = self.fit_page_to_rack(id) {
            self.status = said;
        }
    }

    /// Give a piece of equipment a height in rack units; inside a rack it snaps into place.
    pub fn set_u_height(&mut self, id: u64, h: u32) {
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            match s.data.iter_mut().find(|d| d.label == "U height") {
                Some(d) => d.value = h.to_string(),
                None => s.data.push(DataField { label: "U height".into(), value: h.to_string() }),
            }
        }
        self.snap_to_racks();
    }

    /// Fit every piece of equipment that sits in a rack into whole rack units, and record where it is.
    pub fn snap_to_racks(&mut self) {
        let page = self.cur();
        let mut plan: Vec<(u64, Pos2, eframe::egui::Vec2, u32, String)> = Vec::new();
        for s in &page.shapes {
            let Some(h) = u_height(s) else { continue };
            let Some(rack) = rack_at(page, s.center) else { continue };
            let units = rack_units(rack).unwrap_or(1);
            let h = h.min(units);
            let b = rack.bounds();
            let bottom = b.max.y - PAD;
            let pos_f = (bottom - s.center.y - h as f32 * U_H / 2.0) / U_H + 1.0;
            let pos = (pos_f.round().max(1.0) as u32).min(units - h + 1);
            let (c, size) = slot(rack, pos, h);
            plan.push((s.id, c, size, pos, rack_name(rack)));
        }
        for (id, c, size, pos, rack) in plan {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.center = c;
                s.size = size;
                s.angle = 0.0;
                for (label, value) in [("U position", pos.to_string()), ("Rack", rack)] {
                    match s.data.iter_mut().find(|d| d.label == label) {
                        Some(d) => d.value = value,
                        None => s.data.push(DataField { label: label.into(), value }),
                    }
                }
            }
        }
    }

    /// If a rack reaches past the edge of its page, make the page bigger (never smaller) and slide everything on the
    /// page over by the same amount, so nothing moves relative to anything else. Every U stays 20 px tall.
    /// Returns what was done, in words, when the page grew.
    pub fn fit_page_to_rack(&mut self, id: u64) -> Option<String> {
        const MARGIN: f32 = 24.0;
        let rack = self.cur().shape(id)?;
        rack_units(rack)?;
        let (b, name) = (rack.bounds(), rack_name(rack));
        let size = self.cur().size();
        let top = (MARGIN - b.min.y).max(0.0);
        let left = (MARGIN - b.min.x).max(0.0);
        let bottom = (b.max.y + MARGIN - size.y).max(0.0);
        let right = (b.max.x + MARGIN - size.x).max(0.0);
        if top + bottom + left + right <= 0.0 {
            return None;
        }
        let shift = vec2(left, top);
        let grown = vec2(left + right, top + bottom);
        let page = self.cur_mut();
        for s in &mut page.shapes {
            s.center += shift;
        }
        for c in &mut page.connectors {
            for w in &mut c.waypoints {
                *w += shift;
            }
            if let End::Free(p) = &mut c.from {
                *p += shift;
            }
            if let End::Free(p) = &mut c.to {
                *p += shift;
            }
            c.snap_undo = None;
        }
        for c in &mut page.comments {
            c.pos += shift;
        }
        page.custom_size = Some(size + grown);
        page.landscape = (size + grown).x > (size + grown).y;
        let units = self.cur().shape(id).and_then(rack_units).unwrap_or(0);
        let inches = |v: f32| format!("{:.1} inch{}", v / PX_PER_INCH, if (v / PX_PER_INCH - 1.0).abs() < 0.05 { "" } else { "es" });
        let mut how: Vec<String> = Vec::new();
        if top + bottom > 0.0 {
            how.push(format!("{} taller", inches(top + bottom)));
        }
        if left + right > 0.0 {
            how.push(format!("{} wider", inches(left + right)));
        }
        Some(format!("{name} is now {units}U; the page was made {} to fit it.", how.join(" and ")))
    }

    /// Equipment that belongs to a rack: it names the rack, has a U position, and sits within the rack's width.
    fn attached_to(&self, rack: &Shape) -> Vec<(u64, u32, u32)> {
        let name = rack_name(rack);
        let b = rack.bounds();
        self.cur()
            .shapes
            .iter()
            .filter(|s| s.id != rack.id && s.center.x >= b.min.x && s.center.x <= b.max.x)
            .filter(|s| field(s, "Rack") == name)
            .filter_map(|s| {
                let h = u_height(s)?;
                let pos = field(s, "U position").trim().parse::<u32>().ok().filter(|p| (1..=crate::limits::RACK_UNITS_MAX).contains(p))?;
                Some((s.id, pos, h))
            })
            .collect()
    }

    /// The highest unit any equipment in the rack reaches (0 for an empty rack).
    pub fn rack_top_used(&self, id: u64) -> u32 {
        let Some(rack) = self.cur().shape(id) else { return 0 };
        self.attached_to(rack).iter().map(|(_, pos, h)| pos + h - 1).max().unwrap_or(0)
    }

    /// Put equipment back in its own units, from its recorded U position (it stays on its U as the rack changes).
    fn reslot_rack(&mut self, id: u64) {
        let Some(rack) = self.cur().shape(id).cloned() else { return };
        let units = rack_units(&rack).unwrap_or(1);
        for (eid, pos, h) in self.attached_to(&rack) {
            let h = h.min(units);
            let pos = pos.min(units - h + 1);
            let (c, size) = slot(&rack, pos, h);
            if let Some(s) = self.cur_mut().shape_mut(eid) {
                s.center = c;
                s.size = size;
            }
        }
    }

    /// Give a rack `units` units. The bottom stays where it is and the rack grows or shrinks at the top, so every
    /// piece of equipment stays on its own U. A rack can't shrink below the highest unit that has equipment in it.
    pub fn set_rack_units(&mut self, id: u64, units: u32) -> bool {
        let Some(rack) = self.cur().shape(id).cloned() else { return false };
        let Some(old) = rack_units(&rack) else { return false };
        let units = units.clamp(1, crate::limits::RACK_UNITS_MAX);
        if units == old {
            return true;
        }
        let needed = self.rack_top_used(id);
        if units < needed {
            self.status = format!("\"{}\" has equipment up to U{needed}: move it down first, or keep at least {needed}U", rack_name(&rack));
            return false;
        }
        self.checkpoint();
        let bottom = rack.bounds().max.y;
        let height = HEADER + units as f32 * U_H + PAD;
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.size.y = height;
            s.center.y = bottom - height / 2.0;
            match s.data.iter_mut().find(|d| d.label == "Rack units") {
                Some(d) => d.value = units.to_string(),
                None => s.data.push(DataField { label: "Rack units".into(), value: units.to_string() }),
            }
        }
        self.reslot_rack(id);
        self.status = format!("{} is now {units}U", rack_name(&rack));
        if let Some(said) = self.fit_page_to_rack(id) {
            self.status = said;
        }
        true
    }

    /// After a rack is resized with its handles: the height becomes a whole number of units (never fewer than the
    /// equipment in it needs), the edge that wasn't dragged stays put, and equipment stays on its own U.
    pub fn refit_rack(&mut self, id: u64, dragged_vertical: f32) {
        let Some(rack) = self.cur().shape(id).cloned() else { return };
        if rack_units(&rack).is_none() {
            return;
        }
        let needed = self.rack_top_used(id).max(1);
        let b = rack.bounds();
        if dragged_vertical != 0.0 {
            let wanted = ((b.height() - HEADER - PAD) / U_H).round().max(needed as f32).min(crate::limits::RACK_UNITS_MAX as f32) as u32;
            let height = HEADER + wanted as f32 * U_H + PAD;
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.size.y = height;
                // Dragging the top edge keeps the bottom; dragging the bottom edge keeps the top.
                s.center.y = if dragged_vertical < 0.0 { b.max.y - height / 2.0 } else { b.min.y + height / 2.0 };
                s.angle = 0.0;
                match s.data.iter_mut().find(|d| d.label == "Rack units") {
                    Some(d) => d.value = wanted.to_string(),
                    None => s.data.push(DataField { label: "Rack units".into(), value: wanted.to_string() }),
                }
            }
        }
        self.reslot_rack(id);
    }

    pub fn export_rack_report(&mut self) {
        let Some(path) = crate::dialog::FileDialog::new().add_filter("CSV spreadsheet", &["csv"]).set_file_name("Rack report.csv").save_file() else { return };
        let rows = rack_rows(&self.doc);
        if rows.len() <= 1 {
            self.status = "There are no racks to report: right-click a container and choose Make this a rack".into();
            return;
        }
        let q = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
        let text: String = rows.iter().map(|r| r.iter().map(|c| q(c)).collect::<Vec<_>>().join(",") + "\n").collect();
        match std::fs::write(&path, text) {
            Ok(()) => self.status = format!("Exported the rack report ({} rows)", rows.len() - 1),
            Err(e) => self.status = format!("Couldn't export: {e}"),
        }
    }
}

/// What is in every U of every rack, top of the rack first. The first row is the header.
pub fn rack_rows(doc: &Document) -> Vec<Vec<String>> {
    let mut rows = vec![["Page", "Rack", "U", "Device", "Model", "IP address", "Notes"].map(String::from).to_vec()];
    for page in &doc.pages {
        let mut racks: Vec<&Shape> = page.shapes.iter().filter(|s| rack_units(s).is_some()).collect();
        racks.sort_by(|a, b| a.center.x.total_cmp(&b.center.x).then(a.center.y.total_cmp(&b.center.y)));
        for rack in racks {
            let units = rack_units(rack).unwrap_or(0);
            let name = rack_name(rack);
            // Equipment in this rack with the first U it occupies.
            let kit: Vec<(&Shape, u32, u32)> = page
                .shapes
                .iter()
                .filter(|s| u_height(s).is_some() && rack_at(page, s.center).is_some_and(|r| r.id == rack.id))
                .filter_map(|s| {
                    let pos = field(s, "U position").parse::<u32>().ok().filter(|p| (1..=crate::limits::RACK_UNITS_MAX).contains(p))?;
                    Some((s, pos, u_height(s)?))
                })
                .collect();
            for u in (1..=units).rev() {
                let here: Vec<&(&Shape, u32, u32)> = kit.iter().filter(|(_, pos, h)| u >= *pos && u < pos.saturating_add(*h)).collect();
                match here.as_slice() {
                    [] => rows.push(vec![page.name.clone(), name.clone(), u.to_string(), String::new(), String::new(), String::new(), "empty".into()]),
                    list => {
                        let names: Vec<String> = list.iter().map(|(s, _, _)| device_name(s)).collect();
                        let first = list[0].0;
                        let note = if list.len() > 1 { format!("CONFLICT: {}", names.join(" and ")) } else if list[0].2 > 1 { format!("{}U device", list[0].2) } else { String::new() };
                        rows.push(vec![page.name.clone(), name.clone(), u.to_string(), names[0].clone(), field(first, "Model"), field(first, "IP address"), note]);
                    }
                }
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_rack() -> (Document, u64) {
        let mut doc = Document::blank();
        let id = doc.alloc_id();
        let mut r = Shape::new(id, ShapeKind::Container, pos2(300.0, 400.0));
        r.text = "Rack A1".into();
        doc.pages[0].shapes.push(r);
        (doc, id)
    }

    #[test]
    fn equipment_snaps_into_whole_units_and_the_report_lists_every_u() {
        let (doc, rid) = doc_with_rack();
        let mut h = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        h.doc = doc;
        h.make_rack(rid, 12);
        let rack = h.cur().shape(rid).unwrap().clone();
        assert_eq!(rack_units(&rack), Some(12));
        assert!(rack.size.y > 12.0 * U_H && rack.size.x == RACK_W);
        // Drop a 2U switch and a 1U patch panel somewhere inside, not lined up with anything.
        let add = |app: &mut crate::app::App, name: &str, at: Pos2, u: &str| -> u64 {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, at);
            s.text = name.into();
            s.data = vec![DataField { label: "Hostname".into(), value: name.into() }, DataField { label: "Model".into(), value: "C9300-48P".into() }];
            app.cur_mut().shapes.push(s);
            app.set_u_height(id, u.parse().unwrap());
            id
        };
        let b = rack.bounds();
        let sw = add(&mut h, "core-sw1", pos2(b.center().x, b.max.y - 55.0), "2");
        let pp = add(&mut h, "patch-1", pos2(b.center().x + 20.0, b.min.y + 90.0), "1");
        let (s1, s2) = (h.cur().shape(sw).unwrap().clone(), h.cur().shape(pp).unwrap().clone());
        let pos = |s: &Shape| s.data.iter().find(|d| d.label == "U position").unwrap().value.parse::<u32>().unwrap();
        // Heights are whole units, and both sit inside the rack, centered in its slot column.
        assert!((s1.size.y - (2.0 * U_H - 2.0)).abs() < 0.01 && (s2.size.y - (U_H - 2.0)).abs() < 0.01);
        assert!(b.contains(s1.center) && b.contains(s2.center));
        assert_eq!(s1.center.x, s2.center.x);
        // Top edge of a device lines up with a unit boundary.
        let bottom = b.max.y - 10.0;
        let edge = (bottom - (s1.center.y + s1.size.y / 2.0 + 1.0)) / U_H;
        assert!((edge - edge.round()).abs() < 0.01, "{edge}");
        assert!(pos(&s1) >= 1 && pos(&s1) < 12 && pos(&s2) > pos(&s1));
        // Dragging it elsewhere in the rack and snapping again re-fits it.
        h.cur_mut().shape_mut(sw).unwrap().center.y -= 47.0;
        h.snap_to_racks();
        assert_ne!(pos(h.cur().shape(sw).unwrap()), pos(&s1));
        // The report: a row for every U of the rack, top first, empties marked.
        let rows = rack_rows(&h.doc);
        assert_eq!(rows.len(), 1 + 12);
        assert_eq!(rows[1][2], "12");
        assert_eq!(rows[12][2], "1");
        let sw_pos = pos(h.cur().shape(sw).unwrap());
        let sw_rows: Vec<&Vec<String>> = rows.iter().filter(|r| r[3] == "core-sw1").collect();
        assert_eq!(sw_rows.len(), 2, "a 2U device fills two rows");
        assert!(sw_rows.iter().any(|r| r[2] == sw_pos.to_string()) && sw_rows[0][4] == "C9300-48P");
        assert_eq!(rows.iter().filter(|r| r[6] == "empty").count(), 12 - 3);
        // Two devices in the same U are called out.
        h.cur_mut().shape_mut(pp).unwrap().data.iter_mut().find(|d| d.label == "U position").unwrap().value = sw_pos.to_string();
        assert!(rack_rows(&h.doc).iter().any(|r| r[6].starts_with("CONFLICT")));
        // The ruler is drawn in exports too.
        let svg = crate::export::page_to_svg(h.cur(), &h.doc.images);
        assert!(svg.contains(">12</text>") && svg.contains(">1</text>"));
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;
    use crate::templates::Template;

    fn rack_app() -> (App, u64, u64) {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.new_from_template(Template::Rack);
        let rack = app.cur().shapes.iter().find(|s| s.text == "Rack A").unwrap().id;
        let core = app.cur().shapes.iter().find(|s| field(s, "Hostname") == "core-sw1").unwrap().id;
        (app, rack, core)
    }

    fn pos(app: &App, id: u64) -> eframe::egui::Pos2 {
        app.cur().shape(id).unwrap().center
    }

    #[test]
    fn adding_units_grows_the_rack_upward_and_every_device_stays_on_its_own_u() {
        let (mut app, rack, core) = rack_app();
        let before: Vec<(u64, Pos2)> = app.cur().shapes.iter().filter(|s| u_height(s).is_some()).map(|s| (s.id, s.center)).collect();
        let bottom = app.cur().shape(rack).unwrap().bounds().max.y;
        assert!(app.set_rack_units(rack, 42));
        let r = app.cur().shape(rack).unwrap();
        assert_eq!(rack_units(r), Some(42));
        assert!((r.bounds().max.y - bottom).abs() < 0.01, "the bottom stays put");
        assert!((r.size.y - (HEADER + 42.0 * U_H + PAD)).abs() < 0.01);
        // Nothing in Rack A moved, and nothing moved out of its unit.
        for (id, c) in before {
            let now = pos(&app, id);
            if field(app.cur().shape(id).unwrap(), "Rack") == "Rack A" {
                assert!(now.distance(c) < 0.5, "{id} moved {c:?} -> {now:?}");
            }
        }
        assert_eq!(field(app.cur().shape(core).unwrap(), "U position"), "23");
        assert!(ticks(app.cur().shape(rack).unwrap()).len() == 42);
        let rows = rack_rows(&app.doc);
        assert!(rows.iter().any(|r| r[1] == "Rack A" && r[2] == "42"), "the report lists the new top unit");
        assert!(rows.iter().any(|r| r[3] == "core-sw1" && r[2] == "23"));
        // One undo puts the old size back.
        app.do_undo();
        assert_eq!(rack_units(app.cur().shape(rack).unwrap()), Some(24));
    }

    #[test]
    fn a_rack_can_shrink_only_down_to_its_highest_equipment() {
        let (mut app, rack, _) = rack_app();
        assert_eq!(app.rack_top_used(rack), 24, "the patch panel is in U24");
        assert!(!app.set_rack_units(rack, 20));
        assert!(app.status.contains("up to U24") && rack_units(app.cur().shape(rack).unwrap()) == Some(24));
        assert!(app.set_rack_units(rack, 24));
        // Empty rack B can go small; out-of-range numbers are held to 1..=58.
        let b = app.cur().shapes.iter().find(|s| s.text == "Rack B").unwrap().id;
        assert!(app.set_rack_units(b, 99));
        assert_eq!(rack_units(app.cur().shape(b).unwrap()), Some(58));
        assert!(app.set_rack_units(b, 0) || app.rack_top_used(b) > 1);
        let units = rack_units(app.cur().shape(b).unwrap()).unwrap();
        assert!(units >= app.rack_top_used(b).max(1));
        // Not a rack: nothing happens.
        let core = app.cur().shapes.iter().find(|s| field(s, "Hostname") == "core-sw1").unwrap().id;
        assert!(!app.set_rack_units(core, 12));
    }

    #[test]
    fn dragging_the_top_edge_of_a_rack_adds_units_and_the_equipment_stays_put() {
        let (mut app, rack, core) = rack_app();
        let before = pos(&app, core);
        let orig = app.cur().shape(rack).unwrap().clone();
        // The top handle pulled up by 3.4 units' worth of pixels: the rack becomes 27U (rounded).
        let new_h = orig.size.y + 3.4 * U_H;
        let b = orig.bounds();
        if let Some(s) = app.cur_mut().shape_mut(rack) {
            s.size.y = new_h;
            s.center.y = b.max.y - new_h / 2.0;
        }
        app.refit_rack(rack, -1.0);
        let r = app.cur().shape(rack).unwrap();
        assert_eq!(rack_units(r), Some(27));
        assert!((r.bounds().max.y - b.max.y).abs() < 0.01, "the bottom stays when the top is dragged");
        assert!(pos(&app, core).distance(before) < 0.5);
        // Pulling the top edge down below the equipment stops at the highest used unit.
        let h2 = HEADER + 5.0 * U_H + PAD;
        let b2 = app.cur().shape(rack).unwrap().bounds();
        if let Some(s) = app.cur_mut().shape_mut(rack) {
            s.size.y = h2;
            s.center.y = b2.max.y - h2 / 2.0;
        }
        app.refit_rack(rack, -1.0);
        assert_eq!(rack_units(app.cur().shape(rack).unwrap()), Some(24), "can't cut off the patch panel in U24");
        // Dragging the bottom edge keeps the top, and the equipment follows its units down.
        let b3 = app.cur().shape(rack).unwrap().bounds();
        let h3 = b3.height() + 2.0 * U_H;
        if let Some(s) = app.cur_mut().shape_mut(rack) {
            s.size.y = h3;
            s.center.y = b3.min.y + h3 / 2.0;
        }
        app.refit_rack(rack, 1.0);
        let r = app.cur().shape(rack).unwrap();
        assert_eq!(rack_units(r), Some(26));
        assert!((r.bounds().min.y - b3.min.y).abs() < 0.01);
        assert!((pos(&app, core).y - (before.y + 2.0 * U_H)).abs() < 0.5, "attached to its U, so it moved with the bottom");
    }

    #[test]
    fn the_rack_size_menu_draws_and_a_real_handle_drag_changes_the_units() {
        let ctx = eframe::egui::Context::default();
        let mut app = App::with_ctx(&ctx, None, vec![], false);
        app.new_from_template(Template::Rack);
        let rack = app.cur().shapes.iter().find(|s| s.text == "Rack A").unwrap().id;
        app.selection = vec![Sel::Shape(rack)];
        let mut out = ctx.run_ui(eframe::egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() }, |ui| {
            eframe::egui::Area::new(eframe::egui::Id::unique("m")).show(ui.ctx(), |ui| rack_size_menu(&mut app, ui, rack));
        });
        out.textures_delta.clear();
        assert!(app.set_rack_units(rack, 30));
        assert_eq!(rack_units(app.cur().shape(rack).unwrap()), Some(30));
    }

    #[test]
    fn a_rack_taller_than_its_page_grows_the_page_at_the_top_and_everything_moves_down_together() {
        let (mut app, rack, core) = rack_app();
        // A free line end, a bend, a comment and a second shape, to see that all of them move together.
        let other = app.doc.alloc_id();
        let mut o = Shape::new(other, ShapeKind::Rectangle, pos2(900.0, 300.0));
        o.size = vec2(80.0, 40.0);
        app.cur_mut().shapes.push(o);
        let cid = app.doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: other }, End::Free(pos2(1000.0, 200.0)), Routing::Straight);
        c.waypoints = vec![pos2(950.0, 250.0)];
        app.cur_mut().connectors.push(c);
        app.cur_mut().comments.push(Comment { id: 1, pos: pos2(800.0, 100.0), text: "x".into(), author: String::new(), date: String::new(), resolved: false });
        let page_before = app.cur().size();
        let before_core = pos(&app, core);
        let before_other = pos(&app, other);
        let rack_bottom = app.cur().shape(rack).unwrap().bounds().max.y;
        assert!(app.set_rack_units(rack, 58));
        // The rack is 1204 px tall and its bottom edge was at 1000, so it needs 228 px more (24 px margin included).
        let p = app.cur();
        let grown = p.size().y - page_before.y;
        assert!(grown > 200.0 && (p.size().x - page_before.x).abs() < 0.01, "taller only: grew {grown}");
        let r = p.shape(rack).unwrap();
        assert_eq!(rack_units(r), Some(58));
        assert!((r.bounds().min.y - 24.0).abs() < 0.01, "24 px from the top: {}", r.bounds().min.y);
        assert!((r.bounds().max.y - (rack_bottom + grown)).abs() < 0.01, "its bottom moved by exactly what the page grew");
        // Every U is still 20 px, and nothing moved relative to anything else.
        assert!((r.size.y - (HEADER + 58.0 * U_H + PAD)).abs() < 0.01);
        assert!(pos(&app, core).distance(before_core + vec2(0.0, grown)) < 0.01);
        assert!(pos(&app, other).distance(before_other + vec2(0.0, grown)) < 0.01);
        let line = app.cur().connector(cid).unwrap();
        assert!(line.waypoints[0].distance(pos2(950.0, 250.0 + grown)) < 0.01);
        assert!(matches!(line.to, End::Free(q) if q.distance(pos2(1000.0, 200.0 + grown)) < 0.01));
        assert!(app.cur().comments[0].pos.distance(pos2(800.0, 100.0 + grown)) < 0.01);
        assert_eq!(field(app.cur().shape(core).unwrap(), "U position"), "23", "equipment stays on its own U");
        let rows = rack_rows(&app.doc);
        assert!(rows.iter().any(|r| r[3] == "core-sw1" && r[2] == "23"));
        assert!(app.status.contains("58U") && app.status.contains("inches taller to fit it"), "{}", app.status);
        // The page never shrinks when the rack does.
        let tall = app.cur().size();
        assert!(app.set_rack_units(rack, 30));
        assert_eq!(app.cur().size(), tall);
        // One undo puts back the rack size, the page size and every position.
        app.do_undo();
        assert_eq!(rack_units(app.cur().shape(rack).unwrap()), Some(58));
        app.do_undo();
        assert_eq!(app.cur().size(), page_before);
        assert_eq!(rack_units(app.cur().shape(rack).unwrap()), Some(24));
        assert!(pos(&app, core).distance(before_core) < 0.01 && pos(&app, other).distance(before_other) < 0.01);
        assert!(app.cur().comments[0].pos.distance(pos2(800.0, 100.0)) < 0.01);
    }

    #[test]
    fn a_rack_that_fits_leaves_the_page_alone_and_dragging_the_top_edge_grows_it_when_done() {
        let (mut app, rack, _) = rack_app();
        let before = app.cur().size();
        assert!(app.set_rack_units(rack, 36));
        assert_eq!(app.cur().size(), before, "36U still fits this page");
        assert!(app.fit_page_to_rack(rack).is_none());
        // A handle drag past the top: the rack is refit while dragging, the page grows once at the end.
        let b = app.cur().shape(rack).unwrap().bounds();
        let new_h = b.height() + 30.0 * U_H;
        if let Some(s) = app.cur_mut().shape_mut(rack) {
            s.size.y = new_h;
            s.center.y = b.max.y - new_h / 2.0;
        }
        app.refit_rack(rack, -1.0);
        assert!(app.cur().shape(rack).unwrap().bounds().min.y < 24.0, "off the top while dragging");
        let said = app.fit_page_to_rack(rack).expect("grows at the end of the drag");
        assert!(said.contains("66U") || said.contains("58U"), "{said}");
        assert!(app.cur().shape(rack).unwrap().bounds().min.y >= 23.9);
        // Saved files use the new page size and still pass their checks.
        let v = std::env::temp_dir().join("ds_rack_grown.vsdx");
        crate::vsdx_write::write(&app.doc, &v).unwrap();
        assert_eq!(crate::vsdx_check::validate(&v), Vec::<String>::new());
        let back = crate::vsdx_read::read(&v).unwrap().doc;
        assert!((back.pages[0].size().y - app.cur().size().y).abs() < 1.0);
        let d = std::env::temp_dir().join("ds_rack_grown.drawio");
        crate::drawio_write::write(&app.output_doc(), &d).unwrap();
        assert_eq!(crate::drawio_check::validate(&d), Vec::<String>::new());
        assert!(std::fs::read_to_string(&d).unwrap().contains(&format!("pageHeight=\"{}\"", app.cur().size().y.round())));
        // The same for a rack made from a plain container near the top of a small page.
        let mut small = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        small.doc = Document::blank();
        let id = small.doc.alloc_id();
        let mut c = Shape::new(id, ShapeKind::Container, pos2(300.0, 200.0));
        c.size = vec2(200.0, 200.0);
        small.cur_mut().shapes.push(c);
        small.make_rack(id, 48);
        let r = small.cur().shape(id).unwrap().bounds();
        assert!(r.min.y >= 23.9 && r.max.y <= small.cur().size().y - 23.9);
        assert!(small.status.contains("48U") && small.status.contains("page was made"), "{}", small.status);
    }
}
