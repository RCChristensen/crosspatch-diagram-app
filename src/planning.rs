// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Lifecycle and planning, worked out from the shape data of a drawing:
//!
//! * **Status overlays**: a coloured ring on every device by its **lifecycle** (the earliest of its End of Support, End of Life, EoS or EoL dates: red once past,
//!   amber within a year, green after that) or by its **compliance** (a Compliance field saying pass, fail or warning). Switched on and off in the Planning window.
//! * **Maintenance windows**: a start and a length given to devices, listed in order, with a warning when two devices that are joined by a line are down at the
//!   same time.
//! * **Arrange in tiers**: devices laid out in rows by how many lines they are from the core (or from the devices selected).
//! * **Capacity what-if**: move a virtual machine to another host on paper and see what that does to each host and to the N+1 check, before deciding.

use crate::app::*;
use crate::model::*;
use crate::render::View;
use crate::servers::{Capacity, analyze};
use crate::wizards::{civil_from_days, days_from_civil, parse_date, today_ymd};
use eframe::egui::{self, Color32, Painter, RichText, Stroke, pos2, vec2};
use std::collections::{HashMap, HashSet, VecDeque};

pub const LIFECYCLE_FIELDS: [&str; 5] = ["End of Support", "End of Life", "EoS", "EoL", "End of Sale"];
pub const COMPLIANCE_FIELDS: [&str; 3] = ["Compliance", "Config status", "Compliant"];
pub const MAINT_START: &str = "Maintenance start";
pub const MAINT_HOURS: &str = "Maintenance hours";
/// The days ahead that count as "soon" for an end date.
pub const SOON_DAYS: i64 = 365;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Red,
    Amber,
    Green,
}

impl Health {
    pub fn color(self) -> Color32 {
        match self {
            Health::Red => Color32::from_rgb(0xD9, 0x3A, 0x2F),
            Health::Amber => Color32::from_rgb(0xE8, 0x9B, 0x16),
            Health::Green => Color32::from_rgb(0x3C, 0xA9, 0x4F),
        }
    }
}

fn field<'a>(s: &'a Shape, labels: &[&str]) -> Option<&'a str> {
    labels.iter().find_map(|l| s.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case(l) && !d.value.trim().is_empty())).map(|d| d.value.trim())
}

pub fn today_days() -> i64 {
    let (y, m, d) = today_ymd();
    days_from_civil(y, m, d)
}

fn is_device(s: &Shape) -> bool {
    !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Container | ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

/// A shape's lifecycle: the earliest end date it names against `today`, with a few words (None when it names no readable date).
pub fn lifecycle_health(s: &Shape, today: i64) -> Option<(Health, String)> {
    let end = LIFECYCLE_FIELDS.iter().filter_map(|l| s.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case(l)).and_then(|d| parse_date(&d.value))).min()?;
    let (y, m, d) = civil_from_days(end);
    let left = end - today;
    Some(if left < 0 {
        (Health::Red, format!("ended {y}-{m:02}-{d:02}"))
    } else if left <= SOON_DAYS {
        (Health::Amber, format!("ends in {left} days ({y}-{m:02}-{d:02})"))
    } else {
        (Health::Green, format!("supported until {y}-{m:02}-{d:02}"))
    })
}

/// A shape's compliance from its Compliance field: pass, fail or something in between (None for any other words).
pub fn compliance_health(s: &Shape) -> Option<(Health, String)> {
    let v = field(s, &COMPLIANCE_FIELDS)?;
    let w = v.to_lowercase();
    let is = |ws: &[&str]| ws.iter().any(|x| w == *x || w.starts_with(&format!("{x} ")) || w.starts_with(&format!("{x}:")));
    let h = if is(&["pass", "passed", "compliant", "ok", "yes", "true", "in compliance"]) {
        Health::Green
    } else if is(&["fail", "failed", "non-compliant", "noncompliant", "no", "false", "critical", "out of compliance"]) {
        Health::Red
    } else if is(&["warn", "warning", "partial", "drift", "review", "pending", "minor"]) {
        Health::Amber
    } else {
        return None;
    };
    Some((h, v.to_string()))
}

/// What each overlay finds on a page: (red, amber, green, devices with nothing readable).
pub fn overlay_counts(page: &Page, overlay: u8, today: i64) -> (usize, usize, usize, usize) {
    let mut c = (0, 0, 0, 0);
    for s in page.shapes.iter().filter(|s| is_device(s)) {
        let h = if overlay == 1 { lifecycle_health(s, today) } else { compliance_health(s) };
        match h {
            Some((Health::Red, _)) => c.0 += 1,
            Some((Health::Amber, _)) => c.1 += 1,
            Some((Health::Green, _)) => c.2 += 1,
            None => c.3 += 1,
        }
    }
    c
}

/// The coloured rings, drawn over the page when an overlay is on.
pub fn draw_overlay(app: &App, painter: &Painter, view: &View) {
    let overlay = app.feat.overlay;
    if overlay == 0 {
        return;
    }
    let today = today_days();
    let page = app.cur();
    for s in page.shapes.iter().filter(|s| is_device(s) && !page.layer_hidden(s.layer)) {
        let h = if overlay == 1 { lifecycle_health(s, today) } else { compliance_health(s) };
        if let Some((health, _)) = h {
            let r = view.rect_to_screen(s.bounds()).expand(4.0);
            painter.rect_stroke(r, 5.0, Stroke::new(3.0, health.color()), egui::StrokeKind::Outside);
            painter.circle(r.right_top(), 5.5, health.color(), Stroke::new(1.5, Color32::WHITE));
        }
    }
}

// ---------------------------------------------------------------- Maintenance windows

/// Minutes since 1970 of "2027-01-10 22:30" (or a date alone: midnight).
pub fn parse_when(text: &str) -> Option<i64> {
    let t = text.trim();
    let (date, time) = match t.split_once([' ', 'T']) {
        Some((d, tm)) => (d, tm.trim()),
        None => (t, ""),
    };
    let days = parse_date(date)?;
    let minutes = if time.is_empty() {
        0
    } else {
        let (h, m) = time.split_once(':')?;
        let (h, m): (i64, i64) = (h.trim().parse().ok()?, m.trim().chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()?);
        if !(0..24).contains(&h) || !(0..60).contains(&m) {
            return None;
        }
        h * 60 + m
    };
    Some(days * 1440 + minutes)
}

pub fn when_text(minutes: i64) -> String {
    let (y, m, d) = civil_from_days(minutes.div_euclid(1440));
    let rem = minutes.rem_euclid(1440);
    format!("{y}-{m:02}-{d:02} {:02}:{:02}", rem / 60, rem % 60)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaintWindow {
    pub shape: u64,
    pub name: String,
    pub start: i64,
    pub end: i64,
}

pub fn maintenance_windows(page: &Page) -> Vec<MaintWindow> {
    let mut out: Vec<MaintWindow> = page
        .shapes
        .iter()
        .filter_map(|s| {
            let start = parse_when(field(s, &[MAINT_START])?)?;
            let hours: f64 = field(s, &[MAINT_HOURS]).and_then(crate::schedules::number_in).unwrap_or(1.0).clamp(0.0, 24.0 * 30.0);
            Some(MaintWindow { shape: s.id, name: crate::model::name_of(s), start, end: start + (hours * 60.0).round() as i64 })
        })
        .collect();
    out.sort_by_key(|w| (w.start, w.name.clone()));
    out
}

/// Devices that are joined by a line (or a Depends On line) and are down at the same time.
pub fn maintenance_conflicts(page: &Page) -> Vec<String> {
    let w = maintenance_windows(page);
    let joined = |a: u64, b: u64| page.connectors.iter().any(|c| matches!((c.from.glued_shape(), c.to.glued_shape()), (Some(x), Some(y)) if (x == a && y == b) || (x == b && y == a)));
    let mut out = Vec::new();
    for (i, a) in w.iter().enumerate() {
        for b in &w[i + 1..] {
            let (lo, hi) = (a.start.max(b.start), a.end.min(b.end));
            if lo < hi && joined(a.shape, b.shape) {
                out.push(format!("{} and {} are joined by a line and both down from {} to {}", a.name, b.name, when_text(lo), when_text(hi)));
            }
        }
    }
    out
}

// ---------------------------------------------------------------- Tiers

const TIER_GAP: f32 = 170.0;
const TIER_SPACING: f32 = 170.0;

impl App {
    /// Lay the devices out in rows by distance from the core: the selected devices, or else the device with the most lines. Returns how many were placed.
    pub fn arrange_in_tiers(&mut self) -> usize {
        let page = self.cur();
        let degree = |id: u64| page.connectors.iter().filter(|c| c.from.glued_shape() == Some(id) || c.to.glued_shape() == Some(id)).count();
        let devices: Vec<u64> = page.shapes.iter().filter(|s| is_device(s) && degree(s.id) > 0 && !s.lock.pos).map(|s| s.id).collect();
        if devices.len() < 2 {
            self.status = "Arrange in Tiers: the page needs two or more devices joined by lines".into();
            return 0;
        }
        let selected: Vec<u64> = self.selected_shapes().into_iter().filter(|id| devices.contains(id)).collect();
        let roots: Vec<u64> = if !selected.is_empty() { selected } else { vec![*devices.iter().max_by_key(|id| (degree(**id), std::cmp::Reverse((page.shape(**id).map_or(0.0, |s| s.center.y) * 10.0) as i64))).unwrap_or(&devices[0])] };
        let mut tier: HashMap<u64, usize> = roots.iter().map(|r| (*r, 0)).collect();
        let mut queue: VecDeque<u64> = roots.iter().copied().collect();
        while let Some(v) = queue.pop_front() {
            for c in &page.connectors {
                let other = if c.from.glued_shape() == Some(v) { c.to.glued_shape() } else if c.to.glued_shape() == Some(v) { c.from.glued_shape() } else { None };
                if let Some(o) = other.filter(|o| devices.contains(o) && !tier.contains_key(o)) {
                    tier.insert(o, tier[&v] + 1);
                    queue.push_back(o);
                }
            }
        }
        let deepest = tier.values().copied().max().unwrap_or(0);
        for d in &devices {
            tier.entry(*d).or_insert(deepest + 1);
        }
        let top = devices.iter().filter_map(|id| page.shape(*id)).map(|s| s.center.y).fold(f32::MAX, f32::min);
        let mut rows: Vec<Vec<u64>> = vec![Vec::new(); deepest + 2];
        for d in &devices {
            rows[tier[d]].push(*d);
        }
        let mut order: Vec<(u64, Pos2Pair)> = Vec::new();
        let widest = rows.iter().map(Vec::len).max().unwrap_or(1) as f32;
        let width = (page.size().x - 120.0).max(widest * TIER_SPACING);
        for (t, row) in rows.iter_mut().enumerate() {
            row.sort_by(|a, b| page.shape(*a).map_or(0.0, |s| s.center.x).total_cmp(&page.shape(*b).map_or(0.0, |s| s.center.x)));
            let n = row.len() as f32;
            for (k, id) in row.iter().enumerate() {
                order.push((*id, (60.0 + (k as f32 + 0.5) * width / n.max(1.0), top + t as f32 * TIER_GAP)));
            }
        }
        self.checkpoint();
        let placed: HashSet<u64> = order.iter().map(|o| o.0).collect();
        for (id, (x, y)) in order {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.center = pos2(x, y);
            }
        }
        // Old bends no longer fit the new places.
        for c in self.cur_mut().connectors.iter_mut().filter(|c| c.from.glued_shape().is_some_and(|s| placed.contains(&s)) && c.to.glued_shape().is_some_and(|s| placed.contains(&s))) {
            c.waypoints.clear();
        }
        let need_x = 60.0 + width + 60.0;
        let need_y = top + (rows.iter().rposition(|r| !r.is_empty()).unwrap_or(0) as f32) * TIER_GAP + 120.0;
        let size = self.cur().size();
        if need_x > size.x || need_y > size.y {
            self.cur_mut().custom_size = Some(vec2(size.x.max(need_x), size.y.max(need_y)));
            self.need_fit = true;
        }
        self.status = format!("Arranged {} devices in {} tier{}", placed.len(), rows.iter().filter(|r| !r.is_empty()).count(), if rows.iter().filter(|r| !r.is_empty()).count() == 1 { "" } else { "s" });
        placed.len()
    }

    /// Give the selected devices a maintenance window.
    pub fn set_maintenance_window(&mut self, start: &str, hours: &str) -> Result<usize, String> {
        let when = parse_when(start).ok_or("the start is a date and time such as 2027-01-10 22:00")?;
        let h = crate::schedules::number_in(hours).filter(|h| *h > 0.0 && *h <= 24.0 * 30.0).ok_or("the length is a number of hours, such as 2 or 0.5")?;
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(is_device)).collect();
        if ids.is_empty() {
            return Err("select the devices to give the window to first".into());
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            for (label, value) in [(MAINT_START, when_text(when)), (MAINT_HOURS, format!("{h}"))] {
                match s.data.iter_mut().find(|d| d.label == label) {
                    Some(d) => d.value = value,
                    None => s.data.push(DataField { label: label.into(), value }),
                }
            }
        }
        Ok(ids.len())
    }

    pub fn clear_maintenance_windows(&mut self) -> usize {
        let ids: Vec<u64> = self.selected_shapes();
        let all = ids.is_empty();
        let has = |s: &Shape| s.data.iter().any(|d| d.label == MAINT_START || d.label == MAINT_HOURS);
        let n = self.cur().shapes.iter().filter(|s| has(s) && (all || ids.contains(&s.id))).count();
        if n == 0 {
            return 0;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| all || ids.contains(&s.id)) {
            s.data.retain(|d| d.label != MAINT_START && d.label != MAINT_HOURS);
        }
        n
    }
}

type Pos2Pair = (f32, f32);

// ---------------------------------------------------------------- Capacity what-if

/// The answer to "what if this VM ran on that host".
#[derive(Clone, Debug, PartialEq)]
pub struct WhatIf {
    pub lines: Vec<String>,
    pub new_problems: Vec<String>,
    pub fixed: Vec<String>,
    pub survives_before: bool,
    pub survives_after: bool,
}

fn host_line(cap: &Capacity, name: &str) -> String {
    match cap.hosts.iter().find(|h| h.name == name) {
        Some(h) => format!("{}: {} VMs, {:.0} vCPU{}, {:.0}{} GB memory{}", h.name, h.vms.len(), h.vcpu, h.cores.map_or(String::new(), |c| format!(" on {c:.0} cores")), h.vm_ram, h.ram_gb.map_or(String::new(), |r| format!(" of {r:.0}")), h.disk_gb.map_or(String::new(), |d| format!(", disk {:.0} of {d:.0} GB", h.vm_disk))),
        None => name.to_string(),
    }
}

fn all_warnings(cap: &Capacity) -> HashSet<String> {
    cap.hosts.iter().flat_map(|h| h.warnings().into_iter().map(move |w| format!("{}: {w}", h.name))).collect()
}

/// Move the VM `vm` (a shape on page `page`) to the host named `host` in a copy of the drawing and compare the capacity before and after.
pub fn what_if_move(doc: &Document, page: usize, vm: u64, host: &str) -> Result<WhatIf, String> {
    let before = analyze(doc);
    let mut copy = doc.clone();
    let s = copy.pages.get_mut(page).and_then(|p| p.shape_mut(vm)).ok_or("that machine is not on this page")?;
    if s.data.iter().all(|d| d.label != crate::servers::VCPU && d.label != crate::servers::HOST_OF) {
        return Err("that shape is not a virtual machine (it needs a vCPU or Host field)".into());
    }
    let from = before.hosts.iter().find(|h| h.page == page && h.vms.iter().any(|n| *n == crate::model::name_of(s))).map(|h| h.name.clone()).unwrap_or_else(|| "(no host)".into());
    if !before.hosts.iter().any(|h| h.name == host) {
        return Err(format!("{host} is not a host in this drawing"));
    }
    match s.data.iter_mut().find(|d| d.label == crate::servers::HOST_OF) {
        Some(d) => d.value = host.to_string(),
        None => s.data.push(DataField { label: crate::servers::HOST_OF.into(), value: host.to_string() }),
    }
    let after = analyze(&copy);
    let (wb, wa) = (all_warnings(&before), all_warnings(&after));
    let mut lines = Vec::new();
    for name in [from.as_str(), host] {
        lines.push(format!("Before  {}", host_line(&before, name)));
        lines.push(format!("After   {}", host_line(&after, name)));
    }
    let mut new_problems: Vec<String> = wa.difference(&wb).cloned().collect();
    let mut fixed: Vec<String> = wb.difference(&wa).cloned().collect();
    new_problems.sort();
    fixed.sort();
    Ok(WhatIf { lines, new_problems, fixed, survives_before: before.clusters.iter().all(|c| c.survives()), survives_after: after.clusters.iter().all(|c| c.survives()) })
}

impl App {
    /// Put the VM on the host for real (its Host field).
    pub fn move_vm(&mut self, vm: u64, host: &str) -> bool {
        let Some(s) = self.cur_mut().shape_mut(vm) else { return false };
        match s.data.iter_mut().find(|d| d.label == crate::servers::HOST_OF) {
            Some(d) => d.value = host.to_string(),
            None => s.data.push(DataField { label: crate::servers::HOST_OF.into(), value: host.to_string() }),
        }
        true
    }

    pub fn planning_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let today = today_days();
        let page_idx = self.page;
        let tabs = ["Status overlays", "Maintenance windows", "Capacity what-if"];
        window("Planning").open(&mut open).collapsible(false).resizable(true).default_width(560.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (k, name) in tabs.iter().enumerate() {
                    ui.selectable_value(&mut self.feat.plan_tab, k as u8, &*crate::locale::t(name));
                }
            });
            ui.separator();
            match self.feat.plan_tab {
                0 => {
                    ui.label(RichText::new(&*crate::locale::t("Colour every device by its lifecycle (its End of Support, End of Life, EoS or EoL date) or by its Compliance field (pass, fail, warning).")).size(11.0).color(Color32::from_gray(100)));
                    ui.horizontal(|ui| {
                        for (k, name) in ["Off", "Lifecycle", "Compliance"].iter().enumerate() {
                            ui.radio_value(&mut self.feat.overlay, k as u8, &*crate::locale::t(name));
                        }
                    });
                    if self.feat.overlay != 0 {
                        let (r, a, g, none) = overlay_counts(self.cur(), self.feat.overlay, today);
                        let (rl, al) = if self.feat.overlay == 1 { ("past their end date", "ending within a year") } else { ("failing", "with a warning") };
                        ui.horizontal(|ui| {
                            ui.colored_label(Health::Red.color(), format!("{r} {}", crate::locale::t(rl)));
                            ui.colored_label(Health::Amber.color(), format!("{a} {}", crate::locale::t(al)));
                            ui.colored_label(Health::Green.color(), format!("{g} {}", crate::locale::t("fine")));
                            ui.label(format!("{none} {}", crate::locale::t("with nothing to read")));
                        });
                        if ui.button(&*crate::locale::t("Select the red ones")).clicked() {
                            let overlay = self.feat.overlay;
                            let ids: Vec<Sel> = self.cur().shapes.iter().filter(|s| is_device(s) && matches!(if overlay == 1 { lifecycle_health(s, today) } else { compliance_health(s) }, Some((Health::Red, _)))).map(|s| Sel::Shape(s.id)).collect();
                            self.status = format!("Selected {} device{}", ids.len(), if ids.len() == 1 { "" } else { "s" });
                            self.selection = ids;
                        }
                    }
                }
                1 => {
                    ui.label(RichText::new(&*crate::locale::t("Give the selected devices a maintenance window. Devices joined by a line that are down at the same time are flagged.")).size(11.0).color(Color32::from_gray(100)));
                    egui::Grid::new("maint").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label(&*crate::locale::t("Starts"));
                        ui.add(egui::TextEdit::singleline(&mut self.feat.maint_start).desired_width(150.0).hint_text("2027-01-10 22:00"));
                        ui.end_row();
                        ui.label(&*crate::locale::t("Hours"));
                        ui.add(egui::TextEdit::singleline(&mut self.feat.maint_hours).desired_width(60.0).hint_text("2"));
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if ui.add(primary_button(&*crate::locale::t("Set for selected devices"))).clicked() {
                            let (s, h) = (self.feat.maint_start.clone(), self.feat.maint_hours.clone());
                            self.feat.plan_note = match self.set_maintenance_window(&s, &h) {
                                Ok(n) => format!("Window set on {n} device{}", if n == 1 { "" } else { "s" }),
                                Err(e) => format!("Couldn't set it: {e}"),
                            };
                        }
                        if ui.button(&*crate::locale::t("Clear windows")).on_hover_text(&*crate::locale::t("Take the window off the selected devices, or off every device when none is selected")).clicked() {
                            let n = self.clear_maintenance_windows();
                            self.feat.plan_note = format!("Cleared {n} window{}", if n == 1 { "" } else { "s" });
                        }
                    });
                    if !self.feat.plan_note.is_empty() {
                        ui.label(RichText::new(&self.feat.plan_note).color(accent_ink()));
                    }
                    let windows = maintenance_windows(self.cur());
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        for w in &windows {
                            ui.label(format!("{} \u{2192} {}   {}", when_text(w.start), when_text(w.end), w.name));
                        }
                    });
                    for c in maintenance_conflicts(self.cur()) {
                        ui.colored_label(Health::Red.color(), c);
                    }
                }
                _ => {
                    ui.label(RichText::new(&*crate::locale::t("Select a virtual machine, pick a host, and see what moving it would do to each host and to the N+1 check, without changing the drawing.")).size(11.0).color(Color32::from_gray(100)));
                    let cap = analyze(&self.doc);
                    let vm = self.selected_shapes().into_iter().find(|id| self.cur().shape(*id).is_some_and(|s| s.data.iter().any(|d| d.label == crate::servers::VCPU || d.label == crate::servers::HOST_OF)));
                    match vm {
                        None => {
                            ui.label(&*crate::locale::t("Select a virtual machine first (a shape with a vCPU or Host field)."));
                        }
                        Some(vm_id) => {
                            ui.label(RichText::new(self.cur().shape(vm_id).map(crate::model::name_of).unwrap_or_default()).strong());
                            let mut picked: Option<String> = None;
                            ui.horizontal_wrapped(|ui| {
                                for h in &cap.hosts {
                                    if ui.selectable_label(self.feat.whatif_host == h.name, &h.name).clicked() {
                                        picked = Some(h.name.clone());
                                    }
                                }
                            });
                            if let Some(h) = picked {
                                self.feat.whatif_host = h;
                            }
                            let host = self.feat.whatif_host.clone();
                            if !host.is_empty() {
                                match what_if_move(&self.doc, page_idx, vm_id, &host) {
                                    Ok(w) => {
                                        for l in &w.lines {
                                            ui.label(RichText::new(l).monospace().size(11.0));
                                        }
                                        for p in &w.new_problems {
                                            ui.colored_label(Health::Red.color(), format!("{} {p}", crate::locale::t("New problem:")));
                                        }
                                        for p in &w.fixed {
                                            ui.colored_label(Health::Green.color(), format!("{} {p}", crate::locale::t("Solved:")));
                                        }
                                        ui.label(format!("{}: {} \u{2192} {}", crate::locale::t("Every cluster survives losing a host"), crate::locale::t(if w.survives_before { "yes" } else { "no" }), crate::locale::t(if w.survives_after { "yes" } else { "no" })));
                                        if ui.add(primary_button(&*crate::locale::t("Make this move"))).on_hover_text(&*crate::locale::t("Set the machine's Host field to this host")).clicked() {
                                            self.checkpoint();
                                            self.move_vm(vm_id, &host);
                                            self.status = format!("Moved to {host}");
                                        }
                                    }
                                    Err(e) => {
                                        ui.label(e);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        self.feat.plan_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn line(a: &mut App, x: u64, y: u64) {
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: x }, End::Shape { shape: y }, Routing::RightAngle));
    }

    fn day(y: i64, m: i64, d: i64) -> i64 {
        days_from_civil(y, m, d)
    }

    #[test]
    fn lifecycle_dates_become_red_amber_or_green_and_the_earliest_date_counts() {
        let today = day(2027, 6, 1);
        let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
        assert!(lifecycle_health(&s, today).is_none(), "no date, no colour");
        let set = |s: &mut Shape, label: &str, v: &str| s.data.push(DataField { label: label.into(), value: v.into() });
        set(&mut s, "End of Life", "2030-01-01");
        assert_eq!(lifecycle_health(&s, today).unwrap().0, Health::Green);
        set(&mut s, "EoS", "2027-12-31");
        let (h, t) = lifecycle_health(&s, today).unwrap();
        assert_eq!(h, Health::Amber, "{t}");
        assert!(t.contains("ends in 213 days"), "{t}");
        set(&mut s, "End of Support", "31/3/2027");
        let (h, t) = lifecycle_health(&s, today).unwrap();
        assert_eq!((h, t.as_str()), (Health::Red, "ended 2027-03-31"));
        s.data.clear();
        set(&mut s, "End of Life", "someday");
        assert!(lifecycle_health(&s, today).is_none());
        // Exactly a year away is still "soon"; a day later is not.
        s.data.clear();
        set(&mut s, "EoL", "2028-05-31");
        assert_eq!(lifecycle_health(&s, today).unwrap().0, Health::Amber, "365 days (2028 is a leap year)");
        s.data.clear();
        set(&mut s, "EoL", "2028-06-01");
        assert_eq!(lifecycle_health(&s, today).unwrap().0, Health::Green);
    }

    #[test]
    fn compliance_words_are_read_and_the_counts_and_the_overlay_draw() {
        let mut a = app();
        for (n, v) in [("a", "Pass"), ("b", "non-compliant"), ("c", "Drift: 3 lines"), ("d", "maybe"), ("e", "")] {
            dev(&mut a, n, (100.0, 100.0), &[("Compliance", v)]);
        }
        let colours: Vec<Option<Health>> = a.cur().shapes.iter().map(|s| compliance_health(s).map(|c| c.0)).collect();
        assert_eq!(colours, [Some(Health::Green), Some(Health::Red), Some(Health::Amber), None, None]);
        assert_eq!(overlay_counts(a.cur(), 2, 0), (1, 1, 1, 2));
        let mut h = crate::tests::harness::Harness::new();
        h.app.doc = a.doc.clone();
        h.app.feat.overlay = 2;
        h.frame();
        h.app.feat.overlay = 1;
        h.app.feat.plan_open = true;
        h.frame();
    }

    #[test]
    fn maintenance_windows_are_parsed_listed_in_order_and_conflicts_need_a_line_between() {
        assert_eq!(parse_when("2027-01-10 22:30"), Some(day(2027, 1, 10) * 1440 + 22 * 60 + 30));
        assert_eq!(parse_when("2027-01-10"), Some(day(2027, 1, 10) * 1440));
        assert_eq!(parse_when("2027-01-10T06:05"), Some(day(2027, 1, 10) * 1440 + 365));
        for bad in ["", "tomorrow", "2027-01-10 25:00", "2027-01-10 22:61", "2027-13-40 10:00"] {
            assert!(parse_when(bad).is_none(), "{bad}");
        }
        assert_eq!(when_text(parse_when("2027-01-10 22:30").unwrap()), "2027-01-10 22:30");
        let mut a = app();
        let (core, acc, other) = (dev(&mut a, "core", (100.0, 100.0), &[]), dev(&mut a, "acc", (300.0, 100.0), &[]), dev(&mut a, "far", (500.0, 100.0), &[]));
        line(&mut a, core, acc);
        a.selection = vec![Sel::Shape(core), Sel::Shape(other)];
        assert_eq!(a.set_maintenance_window("2027-01-10 22:00", "2").unwrap(), 2);
        a.selection = vec![Sel::Shape(acc)];
        a.set_maintenance_window("2027-01-10 23:00", "1").unwrap();
        let w = maintenance_windows(a.cur());
        assert_eq!(w.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["core", "far", "acc"], "by start, then name");
        let c = maintenance_conflicts(a.cur());
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].contains("core and acc") && c[0].contains("23:00 to 2027-01-11 00:00") || c[0].contains("2027-01-10 23:00"), "{}", c[0]);
        // The same times on two devices with no line between them are fine; a window that ends first is fine.
        a.selection = vec![Sel::Shape(acc)];
        a.set_maintenance_window("2027-01-11 08:00", "1").unwrap();
        assert!(maintenance_conflicts(a.cur()).is_empty());
        // Wrong input.
        assert!(a.set_maintenance_window("soon", "2").is_err() && a.set_maintenance_window("2027-01-10 22:00", "0").is_err() && a.set_maintenance_window("2027-01-10 22:00", "x").is_err());
        a.selection.clear();
        assert!(a.set_maintenance_window("2027-01-10 22:00", "2").unwrap_err().contains("select"));
        // Clearing.
        assert_eq!(a.clear_maintenance_windows(), 3);
        assert!(maintenance_windows(a.cur()).is_empty());
        assert_eq!(a.clear_maintenance_windows(), 0);
    }

    #[test]
    fn devices_are_arranged_in_rows_by_distance_from_the_core_and_lines_stay_joined() {
        let mut a = app();
        let core = dev(&mut a, "core", (700.0, 600.0), &[]);
        let (d1, d2) = (dev(&mut a, "d1", (200.0, 100.0), &[]), dev(&mut a, "d2", (900.0, 300.0), &[]));
        let (a1, a2, a3) = (dev(&mut a, "a1", (50.0, 500.0), &[]), dev(&mut a, "a2", (400.0, 500.0), &[]), dev(&mut a, "a3", (800.0, 500.0), &[]));
        for (x, y) in [(core, d1), (core, d2), (d1, a1), (d1, a2), (d2, a3)] {
            line(&mut a, x, y);
        }
        a.selection = vec![Sel::Shape(core)];
        assert_eq!(a.arrange_in_tiers(), 6);
        let y = |a: &App, id: u64| a.cur().shape(id).unwrap().center.y;
        let x = |a: &App, id: u64| a.cur().shape(id).unwrap().center.x;
        assert!(y(&a, core) < y(&a, d1) && (y(&a, d1) - y(&a, d2)).abs() < 0.5 && y(&a, d1) < y(&a, a1), "core on top, then distribution, then access");
        assert!((y(&a, a1) - y(&a, a3)).abs() < 0.5);
        assert!(x(&a, d1) < x(&a, d2) || x(&a, d2) < x(&a, d1), "side by side");
        assert!(x(&a, a1) < x(&a, a2) && x(&a, a2) < x(&a, a3), "the left to right order is kept");
        assert_eq!(a.cur().connectors.len(), 5, "lines are untouched");
        // With nothing selected the device with the most lines (d1) is the top.
        a.selection.clear();
        a.arrange_in_tiers();
        assert!(y(&a, d1) < y(&a, core), "d1 has the most lines");
        // Selected devices become the top row.
        a.selection = vec![Sel::Shape(a1)];
        a.arrange_in_tiers();
        assert!(y(&a, a1) < y(&a, d1) && y(&a, d1) < y(&a, core), "{} {} {}", y(&a, a1), y(&a, d1), y(&a, core));
        a.do_undo();
        // One device: a message.
        let mut one = app();
        dev(&mut one, "x", (100.0, 100.0), &[]);
        assert_eq!(one.arrange_in_tiers(), 0);
        assert!(one.status.contains("two or more"));
    }

    #[test]
    fn a_what_if_move_shows_before_and_after_new_problems_and_leaves_the_drawing_alone() {
        let mut a = app();
        let host = |a: &mut App, n: &str, x: f32| dev(a, n, (x, 100.0), &[("CPU cores", "8"), ("RAM GB", "64"), ("Disk GB", "1000"), ("Cluster", "prod")]);
        let (h1, _h2) = (host(&mut a, "esx1", 200.0), host(&mut a, "esx2", 600.0));
        let vm = |a: &mut App, n: &str, on: &str, ram: &str| dev(a, n, (200.0, 300.0), &[("vCPU", "4"), ("RAM GB", ram), ("Disk GB", "100"), ("Host", on)]);
        let big = vm(&mut a, "bigvm", "esx1", "48");
        vm(&mut a, "v2", "esx2", "40");
        let before = a.cur().shape(big).unwrap().clone();
        let w = what_if_move(&a.doc, 0, big, "esx2").unwrap();
        assert!(w.lines.iter().any(|l| l.starts_with("Before") && l.contains("esx1")) && w.lines.iter().any(|l| l.starts_with("After") && l.contains("esx2")), "{:?}", w.lines);
        assert!(w.new_problems.iter().any(|p| p.starts_with("esx2") && p.contains("memory")), "88 GB on a 64 GB host: {:?}", w.new_problems);
        assert!(w.fixed.is_empty());
        assert_eq!(a.cur().shape(big).unwrap().data.len(), before.data.len(), "nothing changed in the drawing");
        assert!(a.cur().shape(big).unwrap().data.iter().any(|d| d.label == "Host" && d.value == "esx1"));
        // Errors.
        assert!(what_if_move(&a.doc, 0, big, "nowhere").unwrap_err().contains("not a host"));
        assert!(what_if_move(&a.doc, 0, h1, "esx2").unwrap_err().contains("not a virtual machine"));
        assert!(what_if_move(&a.doc, 0, 9999, "esx2").is_err());
        // Making the move changes the Host field, and one undo takes it back.
        a.checkpoint();
        assert!(a.move_vm(big, "esx2"));
        assert!(a.cur().shape(big).unwrap().data.iter().any(|d| d.label == "Host" && d.value == "esx2"));
        let back = what_if_move(&a.doc, 0, big, "esx1").unwrap();
        assert!(!back.fixed.is_empty(), "moving back solves it: {:?}", back.fixed);
        a.do_undo();
        assert!(a.cur().shape(big).unwrap().data.iter().any(|d| d.value == "esx1"));
    }

    #[test]
    fn the_planning_window_draws_on_every_tab() {
        let mut h = crate::tests::harness::Harness::new();
        h.app.feat.plan_open = true;
        for t in 0..3 {
            h.app.feat.plan_tab = t;
            h.frame();
        }
    }
}
