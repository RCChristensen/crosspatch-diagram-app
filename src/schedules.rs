// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Schedules worked out from the drawing, for cabling and rack work:
//!
//! * **Cable schedule**: every line between two shapes, with both ends' devices and ports, the cable's type, speed and length (from the line's own data), and
//!   a cable number (the line's Cable ID, or a number made in reading order).
//! * **Port budget**: for each device, how many ports it has (its Ports field, or its named ports), how many are used by lines and how many are free.
//! * **Power budget**: the draw of the devices in each rack against what the rack or its feed can supply, and for every device with a Capacity (a UPS or
//!   PDU) the draw of what is joined to it.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeMap;

fn data<'a>(s: &'a Shape, labels: &[&str]) -> &'a str {
    labels.iter().find_map(|l| s.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case(l) && !d.value.trim().is_empty())).map(|d| d.value.trim()).unwrap_or("")
}

fn cdata<'a>(c: &'a Connector, labels: &[&str]) -> &'a str {
    labels.iter().find_map(|l| c.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case(l) && !d.value.trim().is_empty())).map(|d| d.value.trim()).unwrap_or("")
}

/// The first number in a text, with kilo and mega understood ("350 W" is 350, "1.2 kW" is 1200); None when there is none.
pub fn number_in(text: &str) -> Option<f64> {
    let t = text.trim();
    let start = t.find(|c: char| c.is_ascii_digit() || c == '.')?;
    let rest = &t[start..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(rest.len());
    let n: f64 = rest[..end].replace(',', "").parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    let unit = rest[end..].trim_start().to_lowercase();
    Some(if unit.starts_with("kw") || unit.starts_with("kva") { n * 1000.0 } else if unit.starts_with("mw") { n * 1_000_000.0 } else { n })
}

fn is_cable(c: &Connector) -> bool {
    !c.dimension && !c.data.iter().any(|d| d.label == crate::lineroles::FLOW_FIELD) && !c.data.iter().any(|d| d.label == crate::crossfunc::PHASE_BAND)
}

/// A table: its headings and rows.
pub type Table = (Vec<String>, Vec<Vec<String>>);

pub fn cable_schedule(page: &Page) -> Table {
    let headers = ["Cable", "From device", "From port", "To device", "To port", "Type", "Speed", "Length", "Notes"].map(String::from).to_vec();
    let mut rows: Vec<(f32, f32, Vec<String>)> = Vec::new();
    for c in page.connectors.iter().filter(|c| is_cable(c)) {
        let (Some(a), Some(b)) = (c.from.glued_shape().and_then(|id| page.shape(id)), c.to.glued_shape().and_then(|id| page.shape(id))) else { continue };
        let kind = { let t = cdata(c, &["Cable type", "Media", "Type"]); if t.is_empty() { c.link_type.map_or("", |l| l.label()) } else { t } };
        let id = cdata(c, &["Cable ID", "Cable"]).to_string();
        let mid = page.connector_path(c).first().copied().unwrap_or(a.center);
        rows.push((mid.y, mid.x, vec![id, crate::model::name_of(a), c.start_label.trim().into(), crate::model::name_of(b), c.end_label.trim().into(), kind.into(), cdata(c, &["Speed", "Bandwidth"]).into(), cdata(c, &["Length"]).into(), c.text.trim().replace('\n', " ")]));
    }
    // Reading order (rows of about 60 pixels, left to right), then numbers for the cables that have none.
    rows.sort_by(|x, y| (x.0 / 60.0).round().total_cmp(&(y.0 / 60.0).round()).then(x.1.total_cmp(&y.1)));
    let taken: std::collections::HashSet<String> = rows.iter().map(|r| r.2[0].clone()).filter(|s| !s.is_empty()).collect();
    let mut n = 0;
    let body = rows
        .into_iter()
        .map(|(_, _, mut r)| {
            if r[0].is_empty() {
                loop {
                    n += 1;
                    let id = format!("C{n:03}");
                    if !taken.contains(&id) {
                        r[0] = id;
                        break;
                    }
                }
            }
            r
        })
        .collect();
    (headers, body)
}

/// How many ports a device has: its Ports field ("48", "48x1G"), else its named ports, else unknown.
fn port_total(s: &Shape) -> Option<usize> {
    number_in(data(s, &["Ports", "Port count", "Number of ports"])).map(|n| n as usize).or_else(|| (!s.custom_points.is_empty()).then_some(s.custom_points.len()))
}

pub fn port_budget(page: &Page) -> Table {
    let headers = ["Device", "Ports", "Used", "Free", "Used %", "Note"].map(String::from).to_vec();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for s in page.shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Container | ShapeKind::Text | ShapeKind::Note)) {
        let mut names: std::collections::BTreeSet<String> = Default::default();
        let mut unnamed = 0usize;
        for c in page.connectors.iter().filter(|c| is_cable(c)) {
            for (end, label) in [(&c.from, &c.start_label), (&c.to, &c.end_label)] {
                if end.glued_shape() == Some(s.id) {
                    if label.trim().is_empty() {
                        unnamed += 1;
                    } else {
                        names.insert(label.trim().to_lowercase());
                    }
                }
            }
        }
        let used = names.len() + unnamed;
        let total = port_total(s);
        if total.is_none() && used == 0 {
            continue;
        }
        let (free, pct, note) = match total {
            Some(t) if t > 0 => {
                let p = used as f64 * 100.0 / t as f64;
                (t.saturating_sub(used).to_string(), format!("{p:.0}"), if used > t { "More lines than ports".to_string() } else if p >= 90.0 { "Nearly full".to_string() } else if unnamed > 0 { "Some lines have no port name, counted one each".into() } else { String::new() })
            }
            _ => (String::new(), String::new(), "Ports not given: add a Ports field".into()),
        };
        rows.push(vec![crate::model::name_of(s), total.map_or(String::new(), |t| t.to_string()), used.to_string(), free, pct, note]);
    }
    (headers, rows)
}

fn watts(w: f64) -> String {
    if w.fract().abs() < 0.05 { format!("{w:.0}") } else { format!("{w:.1}") }
}

pub fn power_budget(page: &Page) -> Table {
    let headers = ["Kind", "Name", "Devices", "Draw (W)", "Capacity (W)", "Headroom (W)", "Used %", "Note"].map(String::from).to_vec();
    let draw = |s: &Shape| number_in(data(s, &["Power (W)", "Power draw", "Power", "Watts", "Draw (W)"]));
    let capacity = |s: &Shape| number_in(data(s, &["Power capacity (W)", "Capacity (W)", "Capacity", "Supply (W)"]));
    let mut rows: Vec<Vec<String>> = Vec::new();
    let line = |kind: &str, name: String, n: usize, d: f64, cap: Option<f64>, missing: usize| {
        let (head, pct, note) = match cap {
            Some(c) if c > 0.0 => (watts(c - d), format!("{:.0}", d * 100.0 / c), if d > c { "Over capacity".to_string() } else if d * 100.0 / c >= 80.0 { "Over 80% of capacity".into() } else if missing > 0 { format!("{missing} without a draw") } else { String::new() }),
            _ => (String::new(), String::new(), if missing > 0 { format!("{missing} without a draw") } else { "No capacity given".into() }),
        };
        vec![kind.to_string(), name, n.to_string(), watts(d), cap.map_or(String::new(), watts), head, pct, note]
    };
    // By rack (or location): the draw of its devices against the capacity of the devices that supply it.
    let mut racks: BTreeMap<String, (usize, f64, f64, usize, bool)> = BTreeMap::new();
    for s in page.shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Container | ShapeKind::Text | ShapeKind::Note)) {
        let rack = data(s, &["Rack", "Location"]);
        let (d, c) = (draw(s), capacity(s));
        if d.is_none() && c.is_none() {
            continue;
        }
        let e = racks.entry(if rack.is_empty() { "(no rack)".into() } else { rack.to_string() }).or_default();
        if let Some(d) = d {
            e.0 += 1;
            e.1 += d;
        } else {
            e.3 += 1;
        }
        if let Some(c) = c {
            e.2 += c;
            e.4 = true;
        }
    }
    for (name, (n, d, c, missing, has_cap)) in racks {
        rows.push(line("Rack", name, n, d, has_cap.then_some(c), missing));
    }
    // By feed: a device with a capacity, and the draw of every device a line joins to it.
    for s in page.shapes.iter().filter(|s| capacity(s).is_some()) {
        let cap = capacity(s);
        let mut d = 0.0;
        let mut n = 0;
        let mut missing = 0;
        let mut seen = std::collections::HashSet::new();
        for c in page.connectors.iter().filter(|c| is_cable(c)) {
            let other = if c.from.glued_shape() == Some(s.id) { c.to.glued_shape() } else if c.to.glued_shape() == Some(s.id) { c.from.glued_shape() } else { None };
            if let Some(o) = other.and_then(|o| page.shape(o)).filter(|o| seen.insert(o.id)) {
                match draw(o) {
                    Some(w) => {
                        d += w;
                        n += 1;
                    }
                    None => missing += 1,
                }
            }
        }
        rows.push(line("Feed", crate::model::name_of(s), n, d, cap, missing));
    }
    (headers, rows)
}

impl App {
    pub fn schedules_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let tables = [("Cable schedule", cable_schedule(self.cur())), ("Port budget", port_budget(self.cur())), ("Power budget", power_budget(self.cur()))];
        let which = (self.feat.sched_tab as usize).min(2);
        let (title, (headers, rows)) = (tables[which].0, tables[which].1.clone());
        let (mut csv, mut xlsx) = (false, false);
        window("Cable, Port and Power Schedules").open(&mut open).collapsible(false).resizable(true).default_width(760.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (k, (name, _)) in tables.iter().enumerate() {
                    ui.selectable_value(&mut self.feat.sched_tab, k as u8, &*crate::locale::t(name));
                }
            });
            ui.label(RichText::new(&*crate::locale::t(match which {
                0 => "Every line between two shapes: both ends' devices and ports, with the cable's type, speed and length from the line's own data (Cable ID, Cable type, Speed, Length).",
                1 => "Ports each device has (its Ports field, or its named ports) against the ports its lines use.",
                _ => "Device draw (a Power (W) field) against capacity (a Capacity (W) field), by Rack, and for each device with a capacity, what is joined to it.",
            })).size(11.0).color(Color32::from_gray(100)));
            ui.label(format!("{} {}", rows.len(), crate::locale::t("rows")));
            egui::ScrollArea::both().max_height(300.0).show(ui, |ui| {
                egui::Grid::new(format!("sched{which}")).striped(true).num_columns(headers.len()).spacing([10.0, 3.0]).show(ui, |ui| {
                    for h in &headers {
                        ui.label(RichText::new(&*crate::locale::t(h)).strong());
                    }
                    ui.end_row();
                    for r in rows.iter().take(300) {
                        for c in r {
                            ui.label(c);
                        }
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!rows.is_empty(), primary_button(&*crate::locale::t("Save CSV..."))).clicked() {
                    csv = true;
                }
                if ui.add_enabled(!rows.is_empty(), egui::Button::new(&*crate::locale::t("Save Excel..."))).clicked() {
                    xlsx = true;
                }
            });
        });
        if csv || xlsx {
            crate::engdocs::save_table(self, &headers, &rows, title, xlsx);
        }
        self.feat.sched_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn app() -> App {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn dev(a: &mut App, name: &str, at: (f32, f32), data: &[(&str, &str)]) -> u64 {
        let id = a.add_shape(ShapeKind::Switch, pos2(at.0, at.1));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.text = name.into();
        for (l, v) in data {
            s.data.push(DataField { label: (*l).into(), value: (*v).into() });
        }
        id
    }

    fn cable(a: &mut App, x: u64, xp: &str, y: u64, yp: &str, data: &[(&str, &str)]) {
        let id = a.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: x }, End::Shape { shape: y }, Routing::RightAngle);
        c.start_label = xp.into();
        c.end_label = yp.into();
        for (l, v) in data {
            c.data.push(DataField { label: (*l).into(), value: (*v).into() });
        }
        a.cur_mut().connectors.push(c);
    }

    #[test]
    fn numbers_are_read_with_their_units() {
        assert_eq!(number_in("350 W"), Some(350.0));
        assert_eq!(number_in("1.2 kW"), Some(1200.0));
        assert_eq!(number_in("48x1G"), Some(48.0));
        assert_eq!(number_in("1,500"), Some(1500.0));
        assert_eq!(number_in("none"), None);
        assert_eq!(number_in(""), None);
        assert_eq!(number_in("-5"), Some(5.0), "a minus sign is not read: a draw is never negative");
    }

    #[test]
    fn the_cable_schedule_lists_every_cable_with_ports_type_and_a_number() {
        let mut a = app();
        let (sw, srv, fw) = (dev(&mut a, "sw1", (100.0, 100.0), &[]), dev(&mut a, "srv1", (400.0, 100.0), &[]), dev(&mut a, "fw1", (100.0, 300.0), &[]));
        cable(&mut a, sw, "Gi1/0/1", srv, "eth0", &[("Cable type", "Cat6a"), ("Speed", "10G"), ("Length", "3 m")]);
        cable(&mut a, sw, "Gi1/0/2", fw, "port1", &[("Cable ID", "C002")]);
        let free_end = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(free_end, End::Shape { shape: sw }, End::Free(pos2(0.0, 0.0)), Routing::Straight));
        let (h, rows) = cable_schedule(a.cur());
        assert_eq!(h.len(), rows[0].len());
        assert_eq!(rows.len(), 2, "a line that ends nowhere is not a cable");
        let first = rows.iter().find(|r| r[2] == "Gi1/0/1").unwrap();
        assert_eq!(&first[1..], ["sw1", "Gi1/0/1", "srv1", "eth0", "Cat6a", "10G", "3 m", ""]);
        assert_eq!(first[0], "C001", "numbered, skipping the number already taken");
        assert_eq!(rows.iter().find(|r| r[2] == "Gi1/0/2").unwrap()[0], "C002");
    }

    #[test]
    fn the_port_budget_counts_ports_used_free_and_warns() {
        let mut a = app();
        let sw = dev(&mut a, "sw1", (100.0, 100.0), &[("Ports", "4")]);
        let others: Vec<u64> = (0..5).map(|i| dev(&mut a, &format!("h{i}"), (300.0 + 100.0 * i as f32, 300.0), &[])).collect();
        for (i, o) in others.iter().enumerate().take(4) {
            cable(&mut a, sw, &format!("Gi1/0/{}", i + 1), *o, "eth0", &[]);
        }
        // Two lines on the same named port count once.
        cable(&mut a, sw, "Gi1/0/1", others[4], "eth0", &[]);
        let (_, rows) = port_budget(a.cur());
        let r = rows.iter().find(|r| r[0] == "sw1").unwrap();
        assert_eq!((r[1].as_str(), r[2].as_str(), r[3].as_str(), r[4].as_str()), ("4", "4", "0", "100"));
        assert_eq!(r[5], "Nearly full");
        // Hosts with a line but no port count are listed and say what is missing.
        let h = rows.iter().find(|r| r[0] == "h0").unwrap();
        assert!(h[5].contains("Ports not given"));
        // A device with named ports uses those as its total.
        let mut b = app();
        let d = dev(&mut b, "patch", (100.0, 100.0), &[]);
        b.cur_mut().shape_mut(d).unwrap().custom_points = vec![pos2(0.1, 0.0), pos2(0.2, 0.0), pos2(0.3, 0.0)];
        assert_eq!(port_budget(b.cur()).1[0][1], "3");
    }

    #[test]
    fn the_power_budget_adds_draw_by_rack_and_by_feed_and_flags_overload() {
        let mut a = app();
        let ups = dev(&mut a, "ups1", (100.0, 100.0), &[("Capacity (W)", "1 kW"), ("Rack", "A1")]);
        let s1 = dev(&mut a, "sw1", (300.0, 100.0), &[("Power (W)", "400"), ("Rack", "A1")]);
        let s2 = dev(&mut a, "srv1", (500.0, 100.0), &[("Power (W)", "550 W"), ("Rack", "A1")]);
        let s3 = dev(&mut a, "srv2", (700.0, 100.0), &[("Rack", "B2")]);
        let _ = s3;
        cable(&mut a, ups, "", s1, "", &[]);
        cable(&mut a, ups, "", s2, "", &[]);
        let (h, rows) = power_budget(a.cur());
        assert_eq!(h.len(), rows[0].len());
        let rack = rows.iter().find(|r| r[0] == "Rack" && r[1] == "A1").unwrap();
        assert_eq!((rack[2].as_str(), rack[3].as_str(), rack[4].as_str(), rack[5].as_str(), rack[6].as_str()), ("2", "950", "1000", "50", "95"));
        assert_eq!(rack[7], "Over 80% of capacity");
        let feed = rows.iter().find(|r| r[0] == "Feed").unwrap();
        assert_eq!((feed[1].as_str(), feed[2].as_str(), feed[3].as_str()), ("ups1", "2", "950"));
        // A rack with no draw numbers is not listed; adding more load shows an overload.
        assert!(rows.iter().all(|r| r[1] != "B2"));
        a.cur_mut().shape_mut(s1).unwrap().data.iter_mut().find(|d| d.label == "Power (W)").unwrap().value = "700".into();
        let over = power_budget(a.cur()).1.into_iter().find(|r| r[0] == "Feed").unwrap();
        assert_eq!(over[7], "Over capacity");
    }

    #[test]
    fn the_window_draws_on_every_tab() {
        let mut h = crate::tests::harness::Harness::new();
        h.app.feat.sched_open = true;
        for t in 0..3 {
            h.app.feat.sched_tab = t;
            h.frame();
        }
    }
}
