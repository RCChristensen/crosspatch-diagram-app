// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Network Planner (Network tab): three helpers that work from the drawing.
//!
//! * **IP planner**: what subnets the drawing uses and where the next free block of a size you ask for is, inside a range you give.
//! * **Config lines**: `interface` / `description` lines for every device, written from the port names on the lines of the drawing
//!   (the reverse of From Config), ready to paste into a device so the network says what the drawing says (Cisco IOS style).
//! * **Drift check**: compares the drawing with pasted `show cdp / lldp neighbors` output and running configs (the text in the From
//!   Neighbors and From Config windows): devices and cables only in the drawing, and only on the network.
//!
//! The drawing and the pasted text are only read; nothing leaves the program.

use crate::app::{App, Sel};
use crate::ipcheck::{Cidr, container_subnet, device_cidrs, subnet_fields};
use crate::model::*;
use crate::netcheck::{Net, Spot};
use eframe::egui::{self, Align2, Color32, RichText};
use std::net::Ipv4Addr;

/// Most lines shown in any list.
pub const MAX_LINES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Ip,
    Config,
    Reach,
    Drift,
}

/// The planner's tabs in the order they are shown, in the window and in the same order as the buttons in Network > Plan and Compare (a test
/// keeps the two lists the same).
pub const TABS: [(Tab, &str); 4] = [(Tab::Ip, "IP planner"), (Tab::Config, "Config lines"), (Tab::Reach, "Reachability"), (Tab::Drift, "Drift check")];

#[derive(Default)]
pub struct PlanState {
    pub open: bool,
    pub tab: Tab,
    pub parent: String,
    pub size: u8,
    pub ip_lines: Vec<String>,
    pub device: String,
    pub config_text: String,
    pub drift: Vec<(Option<Spot>, String, Color32)>,
    pub note: String,
    pub reach_from: String,
    pub reach_to: String,
    pub reach_lines: Vec<String>,
}

// ---------------------------------------------------------------- IP planner

/// A subnet as (first address, prefix length).
pub type Block = (u32, u8);

/// A cable as (device a, port a, device b, port b), each name in its one standard form.
type LinkKey = (String, String, String, String);

fn mask(len: u8) -> u32 {
    crate::limits::prefix_mask(len)
}

fn size_of(len: u8) -> u64 {
    1u64 << (32 - len.min(32) as u32)
}

fn overlaps(a: Block, b: Block) -> bool {
    let len = a.1.min(b.1);
    a.0 & mask(len) == b.0 & mask(len)
}

fn text_of(b: Block) -> String {
    format!("{}/{}", Ipv4Addr::from(b.0), b.1)
}

/// "10.1.0.0/16" (or "10.1.0.0 255.255.0.0") as a block, with the address rounded down to the start of the block.
pub fn parse_block(text: &str) -> Result<Block, String> {
    let hint = "Type a range like 10.1.0.0/16 (or 10.1.0.0 255.255.0.0)";
    let t = text.trim();
    let (addr, len) = if let Some((a, l)) = t.split_once('/') {
        (a.trim(), l.trim().parse::<u8>().map_err(|_| hint.to_string())?)
    } else {
        let mut it = t.split_whitespace();
        let (a, m) = (it.next().ok_or(hint)?, it.next().ok_or(hint)?);
        let m = u32::from(m.parse::<Ipv4Addr>().map_err(|_| hint.to_string())?);
        if m.leading_ones() != m.count_ones() {
            return Err(hint.into());
        }
        (a, m.count_ones() as u8)
    };
    let addr: Ipv4Addr = addr.parse().map_err(|_| hint.to_string())?;
    if len > 32 {
        return Err(hint.into());
    }
    Ok((u32::from(addr) & mask(len), len))
}

/// Every subnet the drawing uses (devices' own addresses with a prefix, subnet fields, containers standing for a subnet) on every ordinary
/// page, each once, with what uses it.
pub fn used_subnets(doc: &Document) -> Vec<(Block, String)> {
    let mut out: Vec<(Block, String)> = Vec::new();
    let mut add = |c: &Cidr, who: String| {
        if let Some(len) = c.len.filter(|l| *l <= 32) {
            let b: Block = (u32::from(c.addr) & mask(len), len);
            if !out.iter().any(|(x, _)| *x == b) {
                out.push((b, who));
            }
        }
    };
    for p in doc.pages.iter().filter(|p| p.generated.is_none() && !p.is_background) {
        for s in &p.shapes {
            let who = name_of(s);
            for c in device_cidrs(s).iter().chain(subnet_fields(s).iter()) {
                add(c, who.clone());
            }
            if s.kind.is_container()
                && let Some(c) = container_subnet(s)
            {
                add(&c, who.clone());
            }
        }
    }
    out.sort_by_key(|(b, _)| *b);
    out
}

/// The first `want` free blocks of prefix length `len` inside `parent` that overlap none of the used subnets (at most 200,000 candidates are
/// looked at, so an enormous range with a tiny block size still answers).
pub fn free_blocks(parent: Block, len: u8, used: &[Block], want: usize) -> Vec<Block> {
    if len < parent.1 || len > 32 {
        return Vec::new();
    }
    let step = size_of(len);
    let end = parent.0 as u64 + size_of(parent.1);
    let mut at = parent.0 as u64;
    let mut out = Vec::new();
    let mut looked = 0u32;
    while at < end && out.len() < want && looked < 200_000 {
        looked += 1;
        let b: Block = (at as u32, len);
        match used.iter().find(|u| overlaps(**u, b)) {
            // Jump past the used subnet that is in the way.
            Some(u) if u.1 >= len => at = (u.0 as u64 + size_of(u.1)).max(at + step),
            Some(_) => at += step,
            None => {
                out.push(b);
                at += step;
            }
        }
    }
    out
}

/// What the planner says for a range and a block size.
pub fn plan_lines(doc: &Document, parent_text: &str, len: u8) -> Result<Vec<String>, String> {
    let parent = parse_block(parent_text)?;
    if !(parent.1..=32).contains(&len) {
        return Err(format!("A /{len} block does not fit inside {}", text_of(parent)));
    }
    let used = used_subnets(doc);
    let inside: Vec<&(Block, String)> = used.iter().filter(|(b, _)| overlaps(*b, parent)).collect();
    let blocks: Vec<Block> = used.iter().map(|(b, _)| *b).collect();
    let free = free_blocks(parent, len, &blocks, 10);
    let mut out = vec![format!("Range {} ({} addresses)", text_of(parent), size_of(parent.1))];
    if inside.is_empty() {
        out.push("Nothing in the drawing uses this range yet.".into());
    } else {
        out.push(format!("Used in the drawing ({}):", inside.len()));
        for (b, who) in inside.iter().take(MAX_LINES) {
            out.push(format!("   {}   {who}", text_of(*b)));
        }
    }
    // Subnets that sit inside each other (not the same range) are listed as overlaps to look at.
    let nested: Vec<String> = inside
        .iter()
        .enumerate()
        .flat_map(|(i, (a, wa))| inside.iter().skip(i + 1).filter(|(b, _)| overlaps(*a, *b) && a.1 != b.1).map(move |(b, wb)| format!("   {} ({wa}) contains {} ({wb})", text_of(if a.1 < b.1 { *a } else { *b }), text_of(if a.1 < b.1 { *b } else { *a }))))
        .take(20)
        .collect();
    if !nested.is_empty() {
        out.push("Subnets inside other subnets (check these are meant):".into());
        out.extend(nested);
    }
    if free.is_empty() {
        out.push(format!("No free /{len} block is left inside {}.", text_of(parent)));
    } else {
        out.push(crate::locale::tf("Next free /{} blocks ({} addresses each):", &[&len, &size_of(len)]));
        out.extend(free.iter().map(|b| format!("   {}", text_of(*b))));
    }
    Ok(out)
}

// ---------------------------------------------------------------- config lines

/// `interface` and `description` lines for one device, from the lines drawn to it. Lines with no port name at this end are skipped.
pub fn config_for(net: &Net, doc: &Document, device: usize) -> String {
    let mut rows: Vec<(String, String)> = Vec::new();
    for (name_here, port, peer, peer_port) in net.ports_of(device) {
        if port.is_empty() {
            continue;
        }
        let tail = if peer_port.is_empty() { String::new() } else { format!(" {peer_port}") };
        rows.push((port, format!("to {peer}{tail}")));
        let _ = &name_here;
    }
    let _ = doc;
    rows.sort();
    let mut out = String::new();
    for (port, desc) in rows {
        out.push_str(&format!("interface {port}\n description {}\n!\n", desc.replace('\n', " ")));
    }
    out
}

// ---------------------------------------------------------------- drift

/// A port name in one standard short form, so `Gi1/0/1`, `GigabitEthernet1/0/1` and `gigabitethernet 1/0/1` are the same.
pub fn norm_port(p: &str) -> String {
    let t: String = p.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let split = t.find(|c: char| c.is_ascii_digit()).unwrap_or(t.len());
    let (prefix, rest) = t.split_at(split);
    let short = match prefix {
        "gigabitethernet" | "gigethernet" | "gige" | "gi" | "gig" => "gi",
        "tengigabitethernet" | "tengige" | "tengig" | "te" | "ten" => "te",
        "twentyfivegige" | "twentyfivegigabitethernet" | "twe" => "twe",
        "fortygigabitethernet" | "fortygige" | "fo" => "fo",
        "hundredgige" | "hundredgigabitethernet" | "hu" => "hu",
        "fastethernet" | "fa" => "fa",
        "ethernet" | "eth" | "et" => "eth",
        "port-channel" | "portchannel" | "po" => "po",
        "loopback" | "lo" => "lo",
        "management" | "mgmt" | "mg" => "mgmt",
        other => other,
    };
    format!("{short}{rest}")
}

/// A device name in one form: lower case, without the domain after the first dot (unless it is an address).
pub fn norm_device(n: &str) -> String {
    let t = n.trim().to_lowercase();
    if t.parse::<Ipv4Addr>().is_ok() { t } else { t.split('.').next().unwrap_or("").to_string() }
}

/// The differences between the drawing and what the network said, as (where to go in the drawing, text, color).
pub fn drift(net: &Net, topo: &crate::topology::Topology) -> Vec<(Option<Spot>, String, Color32)> {
    use std::collections::{BTreeMap, BTreeSet};
    let red = Color32::from_rgb(0xC6, 0x28, 0x28);
    let amber = Color32::from_rgb(0xB2, 0x6A, 0x00);
    let mut out = Vec::new();
    let drawn_devices: BTreeMap<String, (String, usize)> = (0..net.device_count()).map(|d| (norm_device(net.device_name(d)), (net.device_name(d).to_string(), d))).collect();
    let live_devices: BTreeSet<String> = topo.devices.iter().map(|d| norm_device(&d.name)).collect();
    for (key, (shown, d)) in &drawn_devices {
        if !live_devices.contains(key) {
            out.push((Some(net.spot_of(*d)), format!("{shown} is in the drawing but not in the pasted network output"), amber));
        }
    }
    for d in &topo.devices {
        if !drawn_devices.contains_key(&norm_device(&d.name)) {
            out.push((None, format!("{} is on the network but not in the drawing", d.name), red));
        }
    }
    // Links: (device a, port a, device b, port b), each pair in a fixed order.
    let key = |a: &str, pa: &str, b: &str, pb: &str| -> LinkKey {
        let (a, pa, b, pb) = (norm_device(a), norm_port(pa), norm_device(b), norm_port(pb));
        if (a.as_str(), pa.as_str()) <= (b.as_str(), pb.as_str()) { (a, pa, b, pb) } else { (b, pb, a, pa) }
    };
    let drawn: Vec<(LinkKey, usize, String)> = net
        .link_list()
        .into_iter()
        .map(|(a, pa, b, pb, edge)| (key(&a, &pa, &b, &pb), edge, format!("{a} {pa} \u{2013} {b} {pb}")))
        .collect();
    let live: Vec<LinkKey> = topo.links.iter().map(|l| key(&l.a, &l.a_port, &l.b, &l.b_port)).collect();
    // A port name missing at one end of a drawn line matches any port at that end of a live line between the same two devices.
    let matches = |d: &LinkKey, l: &LinkKey| -> bool { d.0 == l.0 && d.2 == l.2 && (d.1.is_empty() || d.1 == l.1) && (d.3.is_empty() || d.3 == l.3) };
    for (k, edge, shown) in &drawn {
        // Only lines whose both devices are in the pasted output can be judged.
        if live_devices.contains(&k.0) && live_devices.contains(&k.2) && !live.iter().any(|l| matches(k, l)) {
            out.push((Some(net.edge_spot(*edge)), format!("Cable in the drawing but not on the network: {}", shown.trim()), amber));
        }
    }
    for (l, link) in live.iter().zip(&topo.links) {
        if drawn_devices.contains_key(&l.0) && drawn_devices.contains_key(&l.2) && !drawn.iter().any(|(k, _, _)| matches(k, l)) {
            out.push((None, format!("Cable on the network but not in the drawing: {} {} \u{2013} {} {}", link.a, link.a_port, link.b, link.b_port), red));
        }
    }
    out.truncate(MAX_LINES);
    out
}

impl App {
    pub fn open_planner(&mut self, tab: Tab) {
        if self.plan.size == 0 {
            self.plan.size = 24;
        }
        if self.plan.parent.is_empty() {
            self.plan.parent = "10.0.0.0/16".into();
        }
        self.plan.tab = tab;
        self.plan.open = true;
        match tab {
            Tab::Config => self.refresh_config_lines(),
            Tab::Drift => self.run_drift(),
            Tab::Reach => self.run_reach(),
            Tab::Ip => self.run_plan(),
        }
    }

    fn plan_net(&self) -> Net {
        Net::build(&self.doc, None)
    }

    pub fn run_plan(&mut self) {
        match plan_lines(&self.doc, &self.plan.parent, self.plan.size) {
            Ok(l) => {
                self.plan.ip_lines = l;
                self.plan.note.clear();
            }
            Err(e) => {
                self.plan.ip_lines.clear();
                self.plan.note = e;
            }
        }
    }

    pub fn refresh_config_lines(&mut self) {
        let net = self.plan_net();
        let names: Vec<String> = (0..net.device_count()).map(|d| net.device_name(d).to_string()).collect();
        if names.is_empty() {
            self.plan.config_text.clear();
            self.plan.note = "No device has a line drawn to another device yet.".into();
            return;
        }
        if !names.contains(&self.plan.device) {
            self.plan.device = names[0].clone();
        }
        let d = names.iter().position(|n| *n == self.plan.device).unwrap_or(0);
        self.plan.config_text = config_for(&net, &self.doc, d);
        self.plan.note = if self.plan.config_text.is_empty() { format!("{} has no port names on its lines: add them (Format panel, port names) and try again.", self.plan.device) } else { String::new() };
    }

    /// Can one address reach another, from the configs pasted in From Config?
    pub fn run_reach(&mut self) {
        // The configs from the From Config window, or the ones in the second box of From Neighbors.
        let text = if self.net.cfg.text.trim().is_empty() { self.net.topo.extra_text.clone() } else { self.net.cfg.text.clone() };
        let mut devs = crate::reachability::read(&text);
        // Devices with a Routing table on the drawing (right-click > Add routing table) count too, and their table is what they really use.
        crate::reachability::merge_drawing(&mut devs, &self.doc);
        let mut lines: Vec<String> = Vec::new();
        match (self.plan.reach_from.trim().parse::<std::net::Ipv4Addr>(), self.plan.reach_to.trim().parse::<std::net::Ipv4Addr>()) {
            (Ok(a), Ok(b)) => {
                lines = crate::reachability::check(&devs, a, b);
                lines.push(String::new());
            }
            _ => self.plan.note = crate::locale::t("Type two IPv4 addresses (the source and the destination) and press Check.").into_owned(),
        }
        lines.push(crate::locale::t("Devices read from the pasted configs:").into_owned());
        lines.extend(crate::reachability::summary(&devs).into_iter().map(|l| format!("   {l}")));
        self.plan.reach_lines = lines;
        if self.plan.reach_from.trim().parse::<std::net::Ipv4Addr>().is_ok() && self.plan.reach_to.trim().parse::<std::net::Ipv4Addr>().is_ok() {
            self.plan.note.clear();
        }
    }

    pub fn run_drift(&mut self) {
        let config = if self.net.cfg.text.trim().is_empty() { self.net.topo.extra_text.clone() } else { self.net.cfg.text.clone() };
        let neighbors = if self.net.topo.text.trim().is_empty() { self.net.cfg.extra_text.clone() } else { self.net.topo.text.clone() };
        if neighbors.trim().is_empty() && config.trim().is_empty() {
            self.plan.drift.clear();
            self.plan.note = crate::locale::t("Paste show cdp / lldp neighbors output into From Neighbors, or a running config into From Config, then check again: the drawing is compared with what you pasted.").into_owned();
            return;
        }
        let topo = crate::topology::parse_both(&neighbors, &config, "");
        let net = self.plan_net();
        self.plan.drift = drift(&net, &topo);
        self.plan.note = if self.plan.drift.is_empty() { "The drawing matches the pasted network output.".into() } else { format!("{} difference{} between the drawing and the pasted network output.", self.plan.drift.len(), if self.plan.drift.len() == 1 { "" } else { "s" }) };
    }

    pub fn planner_window(&mut self, ctx: &egui::Context) {
        if !self.plan.open {
            return;
        }
        let mut open = true;
        let (mut run_ip, mut refresh, mut run_drift, mut run_reach) = (false, false, false, false);
        let mut go: Option<Spot> = None;
        let mut copy: Option<String> = None;
        crate::app::window("Network Planner").open(&mut open).resizable(true).default_width(560.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (t, name) in TABS {
                    if ui.selectable_value(&mut self.plan.tab, t, &*crate::locale::t(name)).changed() {
                        match t {
                            Tab::Ip => run_ip = true,
                            Tab::Config => refresh = true,
                            Tab::Drift => run_drift = true,
                            Tab::Reach => run_reach = true,
                        }
                    }
                }
            });
            ui.separator();
            match self.plan.tab {
                Tab::Ip => {
                    ui.label(RichText::new(&*crate::locale::t("Where is the next free block? Give a range and a block size.")).size(11.0).color(Color32::from_gray(100)));
                    ui.horizontal(|ui| {
                        ui.label(&*crate::locale::t("Range"));
                        run_ip |= ui.add(egui::TextEdit::singleline(&mut self.plan.parent).desired_width(150.0)).lost_focus();
                        ui.label(&*crate::locale::t("Block size /"));
                        run_ip |= ui.add(egui::DragValue::new(&mut self.plan.size).range(1..=32)).changed();
                        if ui.button(&*crate::locale::t("Find")).clicked() {
                            run_ip = true;
                        }
                    });
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for l in &self.plan.ip_lines {
                            ui.label(RichText::new(l).monospace().size(12.0));
                        }
                    });
                }
                Tab::Config => {
                    ui.label(RichText::new(&*crate::locale::t("interface and description lines for a device, written from the port names on its lines (Cisco IOS style). Paste them into the device so it says what the drawing says.")).size(11.0).color(Color32::from_gray(100)));
                    let net = self.plan_net();
                    let names: Vec<String> = (0..net.device_count()).map(|d| net.device_name(d).to_string()).collect();
                    let before = self.plan.device.clone();
                    egui::ComboBox::from_id_salt("plandevice").selected_text(self.plan.device.clone()).show_ui(ui, |ui| {
                        for n in &names {
                            ui.selectable_value(&mut self.plan.device, n.clone(), n);
                        }
                    });
                    if self.plan.device != before {
                        refresh = true;
                    }
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut self.plan.config_text.as_str()).code_editor().desired_width(f32::INFINITY).desired_rows(12));
                    });
                    if ui.add_enabled(!self.plan.config_text.is_empty(), egui::Button::new(&*crate::locale::t("Copy"))).clicked() {
                        copy = Some(self.plan.config_text.clone());
                    }
                }
                Tab::Reach => {
                    ui.label(RichText::new(&*crate::locale::t("Can one address reach another? Uses the running configs pasted in From Config. It needs the config of every router and layer-3 switch on the way (layer-2 switches in between need none); where a config is missing it says so and stops, rather than guessing.")).size(11.0).color(Color32::from_gray(100)));
                    ui.horizontal(|ui| {
                        ui.label(&*crate::locale::t("From"));
                        ui.add(egui::TextEdit::singleline(&mut self.plan.reach_from).desired_width(110.0).hint_text(&*crate::locale::t("10.1.1.10")));
                        ui.label(&*crate::locale::t("to"));
                        ui.add(egui::TextEdit::singleline(&mut self.plan.reach_to).desired_width(110.0).hint_text(&*crate::locale::t("10.2.2.20")));
                        if ui.button(&*crate::locale::t("Check")).clicked() {
                            run_reach = true;
                        }
                    });
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for l in &self.plan.reach_lines {
                            let color = if l.starts_with("Verdict: reachable") { Color32::from_rgb(0x2E, 0x7D, 0x32) } else if l.starts_with("Verdict: NOT") { Color32::from_rgb(0xC6, 0x28, 0x28) } else if l.starts_with("Verdict") { Color32::from_rgb(0xB2, 0x6A, 0x00) } else { Color32::from_gray(40) };
                            ui.label(RichText::new(l).monospace().size(11.5).color(color));
                        }
                    });
                }
                Tab::Drift => {
                    ui.label(RichText::new(&*crate::locale::t("Compares the drawing with the output pasted in From Neighbors and From Config. Click a line to go to it in the drawing.")).size(11.0).color(Color32::from_gray(100)));
                    if ui.button(&*crate::locale::t("Check again")).clicked() {
                        run_drift = true;
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (spot, text, color) in &self.plan.drift {
                            if ui.add(egui::Button::new(RichText::new(text).color(*color)).frame(false)).clicked() {
                                go = *spot;
                            }
                        }
                    });
                }
            }
            if !self.plan.note.is_empty() {
                ui.label(RichText::new(&self.plan.note).size(11.0).color(Color32::from_gray(90)));
            }
        });
        if run_ip {
            self.run_plan();
        }
        if refresh {
            self.refresh_config_lines();
        }
        if run_drift {
            self.run_drift();
        }
        if run_reach {
            self.run_reach();
        }
        if let Some(t) = copy {
            ctx.copy_text(t);
            self.status = "Copied the config lines".into();
        }
        if let Some(s) = go
            && s.page < self.doc.pages.len()
            && self.doc.pages[s.page].shape(s.shape).is_some()
        {
            self.switch_page(s.page);
            self.selection = vec![Sel::Shape(s.shape)];
        }
        self.plan.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn device(id: u64, name: &str, ip: &str) -> Shape {
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(id as f32 * 100.0, 100.0));
        s.text = name.into();
        if !ip.is_empty() {
            s.data.push(DataField { label: "IP address".into(), value: ip.into() });
        }
        s
    }

    fn line(id: u64, a: u64, pa: &str, b: u64, pb: &str) -> Connector {
        let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        c.start_label = pa.into();
        c.end_label = pb.into();
        c
    }

    fn doc() -> Document {
        let mut d = Document::blank();
        let p = &mut d.pages[0];
        p.shapes = vec![device(1, "core1", "10.1.0.1/24"), device(2, "dist1", "10.1.1.1/24"), device(3, "acc1", "10.1.2.1/25"), device(4, "acc2", "10.1.3.5/24")];
        p.connectors = vec![line(10, 1, "Gi1/0/1", 2, "Gi1/0/48"), line(11, 2, "Gi1/0/1", 3, "Gi1/0/48"), line(12, 2, "Gi1/0/2", 4, "")];
        d
    }

    #[test]
    fn the_planner_finds_used_subnets_and_the_next_free_blocks() {
        let d = doc();
        let used: Vec<Block> = used_subnets(&d).into_iter().map(|(b, _)| b).collect();
        assert_eq!(used.len(), 4);
        let parent = parse_block("10.1.0.0/16").unwrap();
        let free = free_blocks(parent, 24, &used, 3);
        // 10.1.0/24, 10.1.1/24, 10.1.2/25 (so the 10.1.2/24 is not free) and 10.1.3/24 are used.
        assert_eq!(free.iter().map(|b| text_of(*b)).collect::<Vec<_>>(), vec!["10.1.4.0/24", "10.1.5.0/24", "10.1.6.0/24"]);
        assert_eq!(free_blocks(parent, 25, &used, 2).iter().map(|b| text_of(*b)).collect::<Vec<_>>(), vec!["10.1.2.128/25", "10.1.4.0/25"]);
        // A block bigger than the range, a range with nothing free, a huge range with tiny blocks.
        assert!(free_blocks(parent, 8, &used, 3).is_empty());
        assert!(free_blocks(parse_block("10.1.0.0/22").unwrap(), 24, &used, 3).is_empty());
        assert_eq!(free_blocks(parse_block("0.0.0.0/0").unwrap(), 32, &used, 5).len(), 5);
        let lines = plan_lines(&d, "10.1.0.0/16", 24).unwrap();
        assert!(lines.iter().any(|l| l.contains("10.1.4.0/24")) && lines.iter().any(|l| l.contains("core1")), "{lines:?}");
        assert!(plan_lines(&d, "banana", 24).is_err());
        assert!(plan_lines(&d, "10.1.0.0/24", 16).is_err());
        // An address in the middle of a block is rounded down to the block.
        assert_eq!(text_of(parse_block("10.1.7.77/24").unwrap()), "10.1.7.0/24");
    }

    #[test]
    fn config_lines_come_from_the_port_names_on_the_lines() {
        let d = doc();
        let net = Net::build(&d, None);
        let dist = (0..net.device_count()).find(|i| net.device_name(*i) == "dist1").unwrap();
        let text = config_for(&net, &d, dist);
        assert_eq!(text, "interface Gi1/0/1\n description to acc1 Gi1/0/48\n!\ninterface Gi1/0/2\n description to acc2\n!\ninterface Gi1/0/48\n description to core1 Gi1/0/1\n!\n");
    }

    #[test]
    fn port_and_device_names_are_compared_in_one_form() {
        for (a, b) in [("Gi1/0/1", "GigabitEthernet1/0/1"), ("gigabitethernet 1/0/1", "gi1/0/1"), ("Te1/1/1", "TenGigabitEthernet1/1/1"), ("Eth1/1", "Ethernet1/1"), ("Po1", "Port-channel1"), ("Fa0/1", "FastEthernet0/1")] {
            assert_eq!(norm_port(a), norm_port(b), "{a} / {b}");
        }
        assert_ne!(norm_port("Gi1/0/1"), norm_port("Gi1/0/2"));
        assert_eq!(norm_device("SW1.example.com"), "sw1");
        assert_eq!(norm_device("10.0.0.1"), "10.0.0.1");
    }

    #[test]
    fn the_drift_check_lists_what_the_drawing_and_the_network_disagree_about() {
        let d = doc();
        let net = Net::build(&d, None);
        // The network says: core1 and dist1 are cabled as drawn (different spelling), dist1 also reaches acc1 on a different port,
        // acc2 is not there at all, and there is a device the drawing lacks.
        let mut topo = crate::topology::Topology::default();
        for n in ["core1.lab.local", "dist1", "acc1", "newbox"] {
            topo.devices.push(crate::topology::Device { name: n.into(), ..Default::default() });
        }
        let link = |a: &str, ap: &str, b: &str, bp: &str| crate::topology::Link { a: a.into(), a_port: ap.into(), b: b.into(), b_port: bp.into(), ..Default::default() };
        topo.links = vec![link("core1", "GigabitEthernet1/0/1", "dist1", "GigabitEthernet1/0/48"), link("dist1", "Gi1/0/5", "acc1", "Gi1/0/48"), link("dist1", "Gi1/0/9", "newbox", "Gi0/1")];
        let found: Vec<String> = drift(&net, &topo).into_iter().map(|(_, t, _)| t).collect();
        assert!(found.iter().any(|t| t.contains("acc2 is in the drawing but not in the pasted")), "{found:?}");
        assert!(found.iter().any(|t| t.contains("newbox is on the network but not in the drawing")), "{found:?}");
        assert!(found.iter().any(|t| t.contains("Cable in the drawing but not on the network") && t.contains("acc1")), "{found:?}");
        assert!(found.iter().any(|t| t.contains("Cable on the network but not in the drawing") && t.contains("Gi1/0/5")), "{found:?}");
        assert!(!found.iter().any(|t| t.contains("core1") && t.contains("Cable")), "the core1 to dist1 cable matches however it is spelled: {found:?}");
        // Identical drawing and network: nothing.
        let mut same = crate::topology::Topology::default();
        for n in ["core1", "dist1", "acc1", "acc2"] {
            same.devices.push(crate::topology::Device { name: n.into(), ..Default::default() });
        }
        same.links = vec![link("core1", "Gi1/0/1", "dist1", "Gi1/0/48"), link("dist1", "Gi1/0/1", "acc1", "Gi1/0/48"), link("dist1", "Gi1/0/2", "acc2", "Gi0/1")];
        assert!(drift(&net, &same).is_empty(), "{:?}", drift(&net, &same).into_iter().map(|x| x.1).collect::<Vec<_>>());
    }

    #[test]
    fn the_planner_window_actions_run_without_a_panic() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = doc();
        app.open_planner(Tab::Ip);
        assert!(app.plan.ip_lines.iter().any(|l| l.contains("Next free")));
        app.open_planner(Tab::Config);
        assert!(app.plan.config_text.contains("interface"), "{}", app.plan.config_text);
        app.open_planner(Tab::Drift);
        assert!(app.plan.note.contains("Paste"));
        app.net.topo.text = "Device ID: dist1\nInterface: Gi1/0/1, Port ID (outgoing port): Gi1/0/48\nPlatform: cisco WS-C3850, Capabilities: Switch\nIP address: 10.1.1.1\n".into();
        app.run_drift();
        assert!(!app.plan.drift.is_empty());
        // Reachability reads the From Config paste.
        app.net.cfg.text = "hostname R1\ninterface Gi0/0\n ip address 10.1.1.1 255.255.255.0\ninterface Gi0/1\n ip address 10.0.0.1 255.255.255.252\nip route 10.2.2.0 255.255.255.0 10.0.0.2\nend\n".into();
        app.plan.reach_from = "10.1.1.10".into();
        app.plan.reach_to = "10.2.2.20".into();
        app.open_planner(Tab::Reach);
        assert!(app.plan.reach_lines.iter().any(|l| l.contains("cannot be decided")), "{:?}", app.plan.reach_lines);
        assert!(app.plan.reach_lines.iter().any(|l| l.contains("R1:")), "the devices read are listed");
        app.plan.reach_to = "banana".into();
        app.run_reach();
        assert!(app.plan.note.contains("two IPv4 addresses"));
        app.plan.parent = "nonsense".into();
        app.run_plan();
        assert!(app.plan.ip_lines.is_empty() && !app.plan.note.is_empty());
    }

    #[test]
    fn the_planner_tabs_come_in_the_same_order_as_the_ribbon_buttons_that_open_them() {
        let ribbon = include_str!("ribbon/network.rs");
        let mut at = 0;
        for (_, name) in TABS {
            // "IP planner" is the button "IP Planner", "Drift check" is "Drift Check"...
            let button = name.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ");
            let found = ribbon[at..].find(&format!("\"{button}\"")).unwrap_or_else(|| panic!("the ribbon has no {button} button after the one before it"));
            at += found + button.len();
        }
    }
}
