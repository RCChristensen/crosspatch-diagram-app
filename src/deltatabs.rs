// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Compare Tabs: keep the planned design, the as-built drawing and the current (actual) network each in its own tab, then make a **new tab**
//! that shows the difference. It is not only for networks: a shape is the same shape when it has the same hostname or, failing that, the same
//! first line of label, and a line is the same line when it joins the same two shapes with the same end labels (ports, for a network),
//! and every shape data field and line data field is compared, whatever it is called. (To compare something else later, change `identity`
//! below or the facts compared: `device_facts` and `link_facts`.) So, so a cable moved to another port is a line taken out and a
//! line put in. The new tab is a copy of the latest version chosen, with what is missing from it put back (a red dashed outline) and each
//! difference colored:
//!
//! * red dashed: in an earlier version but not in the latest one (planned and not built, or gone since)
//! * green: in the latest version but not in the earliest (built without being planned, or new)
//! * amber: in all of them but written differently (model, address, speed, VLANs...)
//!
//! The first page lists every difference. The tabs compared are only read; nothing in them is changed.

use crate::app::*;
use crate::model::*;
use crate::netcheck::identity;
use crate::topology::canonical_port;
use eframe::egui::{self, Align2, Color32, RichText, pos2, vec2};
use std::collections::{BTreeMap, HashMap};

/// The three versions, in the order they happen.
pub const ROLES: [&str; 3] = ["Planned", "As-built", "Actual"];

/// Most differences written on the summary page (all are marked on the drawing).
pub const MAX_LISTED: usize = 300;
/// Most missing items put back into the delta drawing.
pub const MAX_GHOSTS: usize = 3000;

const RED: Color32 = Color32::from_rgb(0xD9, 0x3B, 0x3B);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x5B);
const AMBER: Color32 = Color32::from_rgb(0xE0, 0x9A, 0x1B);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delta {
    Same,
    /// In an earlier version, not in the latest.
    Gone,
    /// In the latest, not in the earliest.
    Added,
    /// Missing from one in between.
    Gap,
    /// In all, written differently.
    Changed,
}

/// Which of the chosen versions have an item: `present[v]` for each version in order, only counting the chosen ones (`chosen`).
fn classify(present: &[bool], chosen: &[usize]) -> Delta {
    let have: Vec<bool> = chosen.iter().map(|v| present[*v]).collect();
    match (have.first().copied(), have.last().copied()) {
        _ if have.iter().all(|h| *h) => Delta::Same,
        (_, Some(false)) => Delta::Gone,
        (Some(false), _) => Delta::Added,
        _ => Delta::Gap,
    }
}

/// "In Planned and As-built, not in Actual", or the plain phrase for the usual pairs.
fn describe(delta: Delta, present: &[bool], chosen: &[usize], what: &str) -> String {
    let names = |want: bool| chosen.iter().filter(|v| present[**v] == want).map(|v| ROLES[*v]).collect::<Vec<_>>().join(" and ");
    match delta {
        Delta::Gone if chosen.last() == Some(&1) => format!("{what}: planned, not built"),
        Delta::Added if chosen.first() == Some(&0) && chosen.contains(&1) && !present[0] && present[1] => format!("{what}: built, not planned"),
        _ => format!("{what}: in {}, not in {}", names(true), names(false)),
    }
}

struct Device {
    name: String,
    /// Each version's copy: (page, shape).
    at: [Option<(usize, u64)>; 3],
}

struct Link {
    a: String,
    b: String,
    pa: String,
    pb: String,
    at: [Option<(usize, u64)>; 3],
}

/// Everything about one version that the comparison needs.
struct Seen {
    devices: BTreeMap<String, Device>,
    links: BTreeMap<(String, String, String, String, usize), Link>,
}

fn is_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

fn scan(docs: &[Option<&Document>; 3]) -> Seen {
    let mut seen = Seen { devices: BTreeMap::new(), links: BTreeMap::new() };
    for (v, doc) in docs.iter().enumerate() {
        let Some(doc) = doc else { continue };
        for (pi, p) in doc.pages.iter().enumerate().filter(|(_, p)| p.generated.is_none() && !p.is_background) {
            let mut idents: HashMap<u64, String> = HashMap::new();
            for s in p.shapes.iter().filter(|s| is_device(s)) {
                let ident = identity(pi, s);
                idents.insert(s.id, ident.clone());
                let name = crate::model::name_of(s);
                seen.devices.entry(ident).or_insert_with(|| Device { name, at: [None; 3] }).at[v].get_or_insert((pi, s.id));
            }
            // The same line drawn twice (on two pages) counts once; parallel lines with no port names are told apart by their number.
            let mut counted: HashMap<(String, String, String, String), usize> = HashMap::new();
            for c in &p.connectors {
                let (Some(x), Some(y)) = (c.from.glued_shape().and_then(|i| idents.get(&i)), c.to.glued_shape().and_then(|i| idents.get(&i))) else { continue };
                if x == y {
                    continue;
                }
                let (px, py) = (canonical_port(&c.start_label).to_lowercase(), canonical_port(&c.end_label).to_lowercase());
                let ((a, pa), (b, pb)) = if x <= y { ((x, px), (y, py)) } else { ((y, py), (x, px)) };
                let base = (a.clone(), b.clone(), pa.clone(), pb.clone());
                let n = counted.entry(base.clone()).or_insert(0);
                let k = if pa.is_empty() && pb.is_empty() { *n } else { 0 };
                *n += 1;
                // The key ignores case; what is shown keeps the port's own spelling.
                let shown = |label: &str| canonical_port(label);
                let (sa, sb) = if x <= y { (shown(&c.start_label), shown(&c.end_label)) } else { (shown(&c.end_label), shown(&c.start_label)) };
                seen.links.entry((a.clone(), b.clone(), pa.clone(), pb.clone(), k)).or_insert_with(|| Link { a: a.clone(), b: b.clone(), pa: sa, pb: sb, at: [None; 3] }).at[v].get_or_insert((pi, c.id));
            }
        }
    }
    seen
}

/// The fields of a device that mean something when they differ, as label -> value.
fn device_facts(s: &Shape) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, String> = s.data.iter().filter(|d| d.label != "Delta" && !d.value.trim().is_empty()).map(|d| (d.label.clone(), d.value.trim().to_string())).collect();
    m.insert("Kind".into(), s.kind.label().to_string());
    m
}

fn link_facts(c: &Connector) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, String> = c.data.iter().filter(|d| d.label != "Delta" && !d.value.trim().is_empty()).map(|d| (d.label.clone(), d.value.trim().to_string())).collect();
    if let Some(t) = c.link_type {
        m.insert("Link type".into(), t.label().to_string());
    }
    if !c.text.trim().is_empty() {
        m.insert("Label".into(), c.text.trim().to_string());
    }
    m
}

/// What differs between the versions' facts, in words ("Model: C9300 \u{2192} C9500; Speed: 1G \u{2192} 10G"), empty if nothing.
fn differences(facts: &[(usize, BTreeMap<String, String>)]) -> String {
    let mut out = Vec::new();
    let labels: std::collections::BTreeSet<&String> = facts.iter().flat_map(|(_, m)| m.keys()).collect();
    for l in labels {
        let values: Vec<(usize, Option<&String>)> = facts.iter().map(|(v, m)| (*v, m.get(l))).collect();
        if values.windows(2).any(|w| w[0].1 != w[1].1) {
            let shown: Vec<String> = values.iter().map(|(_, v)| v.map(|s| s.chars().take(40).collect::<String>()).unwrap_or_else(|| "none".into())).collect();
            out.push(format!("{l}: {}", shown.join(" \u{2192} ")));
        }
    }
    out.truncate(4);
    out.join("; ")
}

/// What making the delta drawing found.
#[derive(Debug, Default)]
pub struct DeltaReport {
    pub same: usize,
    pub gone: usize,
    pub added: usize,
    pub changed: usize,
    pub gap: usize,
    /// One line per difference, devices first.
    pub lines: Vec<(Delta, String)>,
}

impl DeltaReport {
    fn count(&mut self, delta: Delta) {
        match delta {
            Delta::Same => self.same += 1,
            Delta::Gone => self.gone += 1,
            Delta::Added => self.added += 1,
            Delta::Changed => self.changed += 1,
            Delta::Gap => self.gap += 1,
        }
    }
}

fn mark_shape(s: &mut Shape, color: Color32, delta: Delta, text: &str) {
    s.style.line = color;
    s.style.line_width = 3.5;
    s.style.no_line = false;
    if matches!(delta, Delta::Gone | Delta::Gap) {
        s.style.pattern = LinePattern::Dash;
    }
    s.data.retain(|d| d.label != "Delta");
    s.data.push(DataField { label: "Delta".into(), value: text.into() });
}

fn mark_link(c: &mut Connector, color: Color32, delta: Delta, text: &str) {
    c.style.line = color;
    c.style.line_width = 3.5;
    c.style.pattern = if matches!(delta, Delta::Gone | Delta::Gap) { LinePattern::Dash } else { LinePattern::Solid };
    c.data.retain(|d| d.label != "Delta");
    c.data.push(DataField { label: "Delta".into(), value: text.into() });
}

fn color_of(d: Delta) -> Color32 {
    match d {
        Delta::Gone | Delta::Gap => RED,
        Delta::Added => GREEN,
        Delta::Changed => AMBER,
        Delta::Same => Color32::from_gray(120),
    }
}

/// The delta drawing for the versions given (a version that is None is not used; at least two are needed).
pub fn make_delta(docs: [Option<&Document>; 3]) -> Result<(Document, DeltaReport), String> {
    let chosen: Vec<usize> = (0..3).filter(|v| docs[*v].is_some()).collect();
    if chosen.len() < 2 {
        return Err("Choose at least two tabs to compare".into());
    }
    let latest = *chosen.last().unwrap_or(&0);
    let Some(base_doc) = docs[latest] else { return Err("Choose at least two tabs to compare".into()) };
    let seen = scan(&docs);
    let mut out = base_doc.clone();
    let mut report = DeltaReport::default();
    let present_of = |at: &[Option<(usize, u64)>; 3]| [at[0].is_some(), at[1].is_some(), at[2].is_some()];

    // ---- Devices.
    let mut device_lines: Vec<(Delta, String)> = Vec::new();
    // Page of the latest version where an identity is drawn, and its shape there.
    let mut placed: HashMap<(usize, String), u64> = HashMap::new();
    for (pi, p) in out.pages.iter().enumerate() {
        for s in p.shapes.iter().filter(|s| is_device(s)) {
            placed.insert((pi, identity(pi, s)), s.id);
        }
    }
    for (ident, d) in &seen.devices {
        let present = present_of(&d.at);
        let mut delta = classify(&present, &chosen);
        let mut text = describe(delta, &present, &chosen, &d.name);
        if delta == Delta::Same {
            let facts: Vec<(usize, BTreeMap<String, String>)> = chosen.iter().filter_map(|v| d.at[*v].and_then(|(pi, id)| docs[*v].and_then(|doc| doc.pages.get(pi)).and_then(|p| p.shape(id))).map(|s| (*v, device_facts(s)))).collect();
            let diff = differences(&facts);
            if !diff.is_empty() {
                delta = Delta::Changed;
                text = format!("{} \u{2014} {diff}", d.name);
            }
        }
        report.count(delta);
        if delta == Delta::Same {
            continue;
        }
        device_lines.push((delta, text.clone()));
        let color = color_of(delta);
        if let Some(at) = d.at[latest] {
            // Drawn in the latest version: color it where it is.
            if let Some(s) = out.pages.get_mut(at.0).and_then(|p| p.shapes.iter_mut().find(|s| s.id == at.1)) {
                mark_shape(s, color, delta, &text);
            }
        } else if report.gone + report.gap <= MAX_GHOSTS {
            // Not in the latest: put a copy back where the version that had it drew it.
            let Some((v, (pi, id))) = chosen.iter().rev().find_map(|v| d.at[*v].map(|a| (*v, a))) else { continue };
            let Some(src) = docs[v].and_then(|doc| doc.pages.get(pi)).and_then(|p| p.shape(id)).cloned() else { continue };
            let page_name = docs[v].and_then(|doc| doc.pages.get(pi)).map(|p| p.name.clone()).unwrap_or_default();
            let target = out.pages.iter().position(|p| p.name == page_name).unwrap_or(0);
            let mut ghost = src;
            ghost.id = out.alloc_id();
            ghost.group = None;
            ghost.page_link = None;
            mark_shape(&mut ghost, color, delta, &text);
            placed.insert((target, ident.clone()), ghost.id);
            if let Some(p) = out.pages.get_mut(target) {
                p.shapes.push(ghost);
            }
        }
    }

    // ---- Lines.
    let mut link_lines: Vec<(Delta, String)> = Vec::new();
    let name_of_dev = |ident: &str| seen.devices.get(ident).map(|d| d.name.clone()).unwrap_or_else(|| ident.to_string());
    for l in seen.links.values() {
        let present = present_of(&l.at);
        let what = format!("Line {}{} \u{2013} {}{}", name_of_dev(&l.a), if l.pa.is_empty() { String::new() } else { format!(" {}", l.pa) }, name_of_dev(&l.b), if l.pb.is_empty() { String::new() } else { format!(" {}", l.pb) });
        let mut delta = classify(&present, &chosen);
        let mut text = describe(delta, &present, &chosen, &what);
        if delta == Delta::Same {
            let facts: Vec<(usize, BTreeMap<String, String>)> = chosen.iter().filter_map(|v| l.at[*v].and_then(|(pi, id)| docs[*v].and_then(|doc| doc.pages.get(pi)).and_then(|p| p.connector(id))).map(|c| (*v, link_facts(c)))).collect();
            let diff = differences(&facts);
            if !diff.is_empty() {
                delta = Delta::Changed;
                text = format!("{what} \u{2014} {diff}");
            }
        }
        report.count(delta);
        if delta == Delta::Same {
            continue;
        }
        link_lines.push((delta, text.clone()));
        let color = color_of(delta);
        if let Some(at) = l.at[latest] {
            if let Some(c) = out.pages.get_mut(at.0).and_then(|p| p.connectors.iter_mut().find(|c| c.id == at.1)) {
                mark_link(c, color, delta, &text);
            }
        } else if report.gone + report.gap <= MAX_GHOSTS {
            let Some((v, (pi, id))) = chosen.iter().rev().find_map(|v| l.at[*v].map(|a| (*v, a))) else { continue };
            let Some(src) = docs[v].and_then(|doc| doc.pages.get(pi)).and_then(|p| p.connector(id)).cloned() else { continue };
            let page_name = docs[v].and_then(|doc| doc.pages.get(pi)).map(|p| p.name.clone()).unwrap_or_default();
            let target = out.pages.iter().position(|p| p.name == page_name).unwrap_or(0);
            // Both ends must be drawn on that page of the delta drawing (they are, unless a device is on another page there).
            let (Some(&ea), Some(&eb)) = (placed.get(&(target, l.a.clone())), placed.get(&(target, l.b.clone()))) else { continue };
            let src_from_is_a = docs[v].and_then(|doc| doc.pages.get(pi)).and_then(|p| src.from.glued_shape().and_then(|s| p.shape(s))).is_some_and(|s| identity(pi, s) == l.a);
            let (from, to) = if src_from_is_a { (ea, eb) } else { (eb, ea) };
            let mut ghost = Connector::new(out.alloc_id(), End::Shape { shape: from }, End::Shape { shape: to }, src.routing);
            ghost.start_label = src.start_label.clone();
            ghost.end_label = src.end_label.clone();
            ghost.data = src.data.clone();
            ghost.link_type = src.link_type;
            ghost.end_arrow = ArrowHead::None;
            ghost.start_arrow = ArrowHead::None;
            mark_link(&mut ghost, color, delta, &text);
            if let Some(p) = out.pages.get_mut(target) {
                p.connectors.push(ghost);
            }
        }
    }
    device_lines.sort_by(|a, b| a.1.cmp(&b.1));
    link_lines.sort_by(|a, b| a.1.cmp(&b.1));
    report.lines = device_lines.into_iter().chain(link_lines).collect();

    // ---- The summary page, first.
    let titles: Vec<&str> = chosen.iter().map(|v| ROLES[*v]).collect();
    let mut text = vec![format!("Delta: {}", titles.join(", compared with ")), String::new(), format!("Same in all: {}    Changed: {}    Gone / missing: {}    Added: {}", report.same, report.changed, report.gone + report.gap, report.added), "Red dashed: in an earlier version, not in the latest. Green: in the latest only. Amber: in all, written differently.".to_string(), String::new()];
    for (_, l) in report.lines.iter().take(MAX_LISTED) {
        text.push(l.clone());
    }
    if report.lines.len() > MAX_LISTED {
        text.push(format!("... and {} more (all are marked on the drawing)", report.lines.len() - MAX_LISTED));
    }
    if report.lines.is_empty() {
        text.push("No differences found.".into());
    }
    let mut summary = Page::new("Delta summary".to_string());
    let mut note = Shape::new(out.alloc_id(), ShapeKind::Text, pos2(0.0, 0.0));
    let height = text.len() as f32 * 17.0 + 20.0;
    note.size = vec2(1100.0, height);
    note.center = pos2(40.0 + 550.0, 40.0 + height / 2.0);
    note.text = text.join("\n");
    note.style.font_size = 12.0;
    note.style.align = HAlign::Left;
    note.style.text_color = Color32::from_gray(40);
    summary.shapes.push(note);
    summary.custom_size = Some(vec2(1240.0, (height + 100.0).max(8.5 * PX_PER_INCH)));
    summary.landscape = true;
    out.pages.insert(0, summary);
    Ok((out, report))
}

#[derive(Default)]
pub struct DeltaState {
    pub open: bool,
    /// The tab chosen for Planned, As-built and Actual (None: not used).
    pub tabs: [Option<usize>; 3],
}

impl App {
    /// The tab's drawing: the one on screen, or the one parked in its tab.
    fn tab_doc(&self, i: usize) -> Option<&Document> {
        if i == self.active_tab { Some(&self.doc) } else { self.tabs.get(i).and_then(|t| t.as_ref()).map(|t| &t.doc) }
    }

    /// Network tab > Plan and Compare > Compare Tabs.
    pub fn open_delta(&mut self) {
        let others: Vec<usize> = (0..self.tabs.len()).filter(|i| *i != self.active_tab).collect();
        self.delta.tabs = [others.first().copied(), None, Some(self.active_tab)];
        self.delta.open = true;
    }

    /// Make the delta tab from the tabs chosen.
    pub fn make_delta_tab(&mut self) {
        let picked: [Option<usize>; 3] = self.delta.tabs;
        let titles: Vec<String> = (0..self.tabs.len()).map(|i| self.tab_title(i).0).collect();
        let docs: [Option<&Document>; 3] = [0, 1, 2].map(|v| picked[v].and_then(|i| self.tab_doc(i)));
        let names: Vec<String> = (0..3).filter_map(|v| picked[v].and_then(|i| titles.get(i)).map(|t| format!("{} {t}", ROLES[v]))).collect();
        match make_delta(docs) {
            Ok((doc, report)) => {
                self.new_tab();
                self.doc = doc;
                self.page = 0;
                self.doc_name = format!("Delta ({})", names.join(", ").chars().take(60).collect::<String>());
                self.dirty = true;
                self.need_fit = true;
                self.status = format!("Delta tab made: {} changed, {} gone or missing, {} added ({} the same). The first page lists them; the tabs compared are unchanged.", report.changed, report.gone + report.gap, report.added, report.same);
            }
            Err(e) => self.status = e,
        }
    }

    pub fn delta_window(&mut self, ctx: &egui::Context) {
        if !self.delta.open {
            return;
        }
        let titles: Vec<String> = (0..self.tabs.len()).map(|i| self.tab_title(i).0).collect();
        let mut open = true;
        let mut make = false;
        crate::app::window("Compare Tabs").open(&mut open).collapsible(false).resizable(false).default_width(480.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Keep the planned design, the as-built drawing and the current network each in a tab, choose which tab is which, and a new tab is made that shows what differs. Shapes are matched by hostname or label, lines by the two shapes and the end labels (ports) they join, and every data field is compared. It works for any kind of drawing. The tabs are only read.")).size(11.0).color(Color32::from_gray(100)));
            ui.add_space(4.0);
            for (v, role) in ROLES.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{}:", crate::locale::t(role)));
                    let shown = self.delta.tabs[v].and_then(|i| titles.get(i).cloned()).unwrap_or_else(|| crate::locale::t("(not used)").into_owned());
                    egui::ComboBox::from_id_salt(("delta-role", v)).selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.delta.tabs[v], None, &*crate::locale::t("(not used)"));
                        for (i, t) in titles.iter().enumerate() {
                            ui.selectable_value(&mut self.delta.tabs[v], Some(i), t);
                        }
                    });
                });
            }
            let used = self.delta.tabs.iter().flatten().count();
            let distinct = self.delta.tabs.iter().flatten().collect::<std::collections::BTreeSet<_>>().len();
            if used < 2 {
                ui.label(RichText::new(&*crate::locale::t("Choose at least two tabs. Open a drawing in another tab first (File > Open opens each file in its own tab).")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            } else if distinct < used {
                ui.label(RichText::new(&*crate::locale::t("The same tab is chosen twice: that part will show no difference.")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            }
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(used >= 2, egui::Button::new(RichText::new(&*crate::locale::t("Make the delta tab")).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                    make = true;
                }
            });
        });
        if make {
            self.make_delta_tab();
            open = false;
        }
        self.delta.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing(devices: &[(&str, &str)], links: &[(&str, &str, &str, &str, &str)]) -> Document {
        let mut doc = Document::blank();
        for (i, (name, model)) in devices.iter().enumerate() {
            let id = doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(100.0 + 150.0 * i as f32, 200.0));
            s.text = (*name).into();
            if !model.is_empty() {
                s.data.push(DataField { label: "Model".into(), value: (*model).into() });
            }
            doc.pages[0].shapes.push(s);
        }
        for (a, b, pa, pb, speed) in links {
            let id = doc.alloc_id();
            let find = |n: &str| doc.pages[0].shapes.iter().find(|s| s.text == n).unwrap().id;
            let mut c = Connector::new(id, End::Shape { shape: find(a) }, End::Shape { shape: find(b) }, Routing::Straight);
            c.start_label = (*pa).into();
            c.end_label = (*pb).into();
            if !speed.is_empty() {
                c.data.push(DataField { label: "Speed".into(), value: (*speed).into() });
            }
            doc.pages[0].connectors.push(c);
        }
        doc
    }

    #[test]
    fn the_delta_shows_what_was_planned_not_built_built_unplanned_and_written_differently() {
        let planned = drawing(&[("core", "C9500"), ("dist1", "C9300"), ("dist2", "C9300"), ("acc1", "C9200")], &[("core", "dist1", "Te1/0", "Te1/1", "10G"), ("core", "dist2", "Te1/1", "Te1/1", "10G"), ("dist1", "acc1", "Gi1/0/1", "Gi1/0/48", "1G")]);
        let built = drawing(&[("core", "C9500"), ("dist1", "C9300"), ("dist2", "C9300"), ("acc1", "C9200"), ("acc2", "C9200")], &[("core", "dist1", "Te1/0", "Te1/1", "10G"), ("core", "dist2", "Te1/1", "Te1/1", "1G"), ("dist1", "acc1", "Gi1/0/2", "Gi1/0/48", "1G"), ("dist1", "acc2", "Gi1/0/3", "Gi1/0/48", "1G")]);
        let (doc, r) = make_delta([Some(&planned), Some(&built), None]).unwrap();
        // acc2 and its line were built without being planned; the dist1-acc1 cable moved from port 1 to port 2; the core-dist2 link is 1G not 10G.
        let lines: Vec<&str> = r.lines.iter().map(|(_, l)| l.as_str()).collect();
        assert!(lines.iter().any(|l| l.contains("acc2: built, not planned")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("Gi1/0/1") && l.contains("planned, not built")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("Gi1/0/2") && l.contains("built, not planned")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("Speed: 10G \u{2192} 1G")), "{lines:?}");
        assert_eq!((r.added, r.gone, r.changed), (3, 1, 1), "{lines:?}");
        // The drawing: a summary page first, then the as-built drawing with the differences marked.
        assert_eq!(doc.pages[0].name, "Delta summary");
        assert!(doc.pages[0].shapes[0].text.contains("acc2: built, not planned"));
        let page = &doc.pages[1];
        let acc2 = page.shapes.iter().find(|s| s.text == "acc2").unwrap();
        assert_eq!(acc2.style.line, GREEN);
        assert!(acc2.data.iter().any(|d| d.label == "Delta"));
        let planned_only = page.connectors.iter().find(|c| c.start_label == "Gi1/0/1").expect("the planned cable is put back");
        assert_eq!((planned_only.style.line, planned_only.style.pattern), (RED, LinePattern::Dash));
        assert!(planned_only.from.glued_shape().is_some() && planned_only.to.glued_shape().is_some());
        let slow = page.connectors.iter().find(|c| c.data.iter().any(|d| d.label == "Speed" && d.value == "1G") && c.style.line == AMBER);
        assert!(slow.is_some(), "the changed speed is amber");
        // Nothing in the versions compared was changed.
        assert!(planned.pages[0].shapes.iter().all(|s| s.data.iter().all(|d| d.label != "Delta")));
        assert_eq!(built.pages[0].connectors.len(), 4);
    }

    #[test]
    fn three_versions_a_device_gone_since_the_as_built_and_odd_choices() {
        let planned = drawing(&[("a", ""), ("b", "")], &[("a", "b", "", "", "")]);
        let built = drawing(&[("a", ""), ("b", ""), ("c", "")], &[("a", "b", "", "", ""), ("b", "c", "", "", "")]);
        let actual = drawing(&[("a", ""), ("b", "")], &[("a", "b", "", "", "")]);
        let (doc, r) = make_delta([Some(&planned), Some(&built), Some(&actual)]).unwrap();
        let lines: Vec<&str> = r.lines.iter().map(|(_, l)| l.as_str()).collect();
        assert!(lines.iter().any(|l| l.contains("c: in As-built, not in Planned and Actual")), "{lines:?}");
        let ghost = doc.pages[1].shapes.iter().find(|s| s.text == "c").expect("the device that is gone is put back");
        assert_eq!(ghost.style.line, RED);
        assert!(doc.pages[1].connectors.iter().any(|c| c.style.line == RED), "and the line to it");
        // Fewer than two tabs, and the same drawing twice, are handled.
        assert!(make_delta([Some(&planned), None, None]).is_err());
        let (_, same) = make_delta([Some(&planned), None, Some(&planned)]).unwrap();
        assert!(same.lines.is_empty() && same.same >= 3);
    }

    #[test]
    fn the_window_makes_a_new_tab_and_leaves_the_compared_tabs_alone() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = drawing(&[("a", ""), ("b", "")], &[("a", "b", "Gi1", "Gi1", "")]);
        h.app.new_tab();
        h.app.doc = drawing(&[("a", ""), ("b", ""), ("c", "")], &[("a", "b", "Gi1", "Gi1", ""), ("b", "c", "Gi2", "Gi1", "")]);
        let tabs = h.app.tabs.len();
        h.app.open_delta();
        assert_eq!(h.app.delta.tabs, [Some(0), None, Some(1)]);
        for _ in 0..3 {
            h.frame();
        }
        h.app.make_delta_tab();
        assert_eq!(h.app.tabs.len(), tabs + 1);
        assert!(h.app.doc_name.starts_with("Delta (Planned") && h.app.doc.pages[0].name == "Delta summary", "{}", h.app.doc_name);
        for p in 0..h.app.doc.pages.len() {
            h.app.switch_page(p);
            h.frame();
            h.frame();
        }
        // The two tabs it was made from still have their own drawings.
        h.app.switch_tab(0);
        assert_eq!(h.app.doc.pages[0].shapes.len(), 2);
        h.app.switch_tab(1);
        assert_eq!(h.app.doc.pages[0].shapes.len(), 3);
        // One tab chosen only: a message, no new tab.
        h.app.delta.tabs = [Some(0), None, None];
        let n = h.app.tabs.len();
        h.app.make_delta_tab();
        assert_eq!(h.app.tabs.len(), n);
        assert!(h.app.status.contains("at least two"));
    }
}
