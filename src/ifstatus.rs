// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Link speeds from `show interfaces status`: the speed a port really settled on (a 25G port with a 10G optic shows 10G), which a running-config
//! cannot say for a port left to negotiate. Paste the output of one switch (right-click it > Device tools > Network devices > Add interface
//! status) or of many (Network > Topology > Link Speeds, each starting with its prompt line, `core1#show interfaces status`), and every drawn
//! line whose port is on a **connected** port gets that Speed. Only the port name, its state and its speed are read; descriptions, VLANs and
//! the optic's type in the paste are not kept.

use crate::app::*;
use crate::model::*;
use crate::topology::canonical_port;
use eframe::egui::{self, Color32, RichText};
use std::collections::{HashMap, HashSet};

/// Most ports read from one paste (a stack of the largest switches has a few hundred).
pub const MAX_PORTS: usize = 50_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    /// In short form: Gi1/0/1, Te1/1/1, Eth1/1.
    pub port: String,
    /// connected, notconnect, err-disabled, disabled...
    pub status: String,
    /// What it runs at, in Mbit/s, when it is connected and the output says.
    pub speed: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceStatus {
    /// From the prompt line; empty when the paste has none.
    pub name: String,
    pub ports: Vec<Port>,
}

const STATES: [&str; 14] = ["connected", "notconnect", "notconnected", "disabled", "err-disabled", "errdisabled", "inactive", "suspended", "monitoring", "xcvrabsen", "xcvrabsent", "sfpabsent", "linkflaperrdi", "sfp-config-mismatch"];
/// Words some switches use for the state that a person might also type as a port's name, so they only count when no other state is there.
const WEAK_STATES: [&str; 2] = ["up", "down"];

/// "a-1000", "1000", "10G", "a-25G", "100" in Mbit/s; "auto" and anything else is None.
pub fn parse_speed(token: &str) -> Option<u32> {
    let t = token.trim().to_lowercase();
    let t = t.strip_prefix("a-").unwrap_or(&t);
    let (digits, unit) = match t.find(|c: char| !c.is_ascii_digit() && c != '.') {
        Some(i) => t.split_at(i),
        None => (t, ""),
    };
    let n: f64 = digits.parse().ok().filter(|n: &f64| n.is_finite() && *n > 0.0)?;
    let mbps = match unit {
        "" | "m" | "mb" | "mbps" => n,
        "g" | "gb" | "gbps" => n * 1000.0,
        _ => return None,
    };
    (mbps <= 1_600_000.0).then_some(mbps.round() as u32)
}

/// The name in a prompt line such as `core1#show interfaces status` (also `sh int status`, `show interface status`).
fn prompt_name(line: &str) -> Option<String> {
    let (host, command) = line.split_once(['#', '>'])?;
    let words: Vec<String> = command.split_whitespace().map(str::to_lowercase).collect();
    let is_status = matches!(words.first().map(String::as_str), Some("show" | "sh")) && words.get(1).is_some_and(|w| w.starts_with("int")) && words.get(2).is_some_and(|w| w == "status");
    let host = host.trim();
    (is_status && !host.is_empty() && !host.contains(char::is_whitespace)).then(|| host.to_string())
}

fn looks_like_interface(tok: &str) -> bool {
    tok.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && tok.chars().any(|c| c.is_ascii_digit()) && tok.len() <= 40
}

/// The ports in `show interfaces status` output (IOS, IOS-XE, NX-OS), split per device at each prompt line.
pub fn parse(text: &str) -> Vec<DeviceStatus> {
    // Aruba and Juniper layouts have their own reader (the Cisco one would take the Juniper admin column for the link state).
    if let Some(devs) = crate::vendortables::interface_status(text) {
        return devs;
    }
    let mut out: Vec<DeviceStatus> = vec![DeviceStatus::default()];
    let mut total = 0;
    for line in text.lines() {
        if total >= MAX_PORTS {
            break;
        }
        if let Some(name) = prompt_name(line) {
            if out.last().is_some_and(|d| d.name.is_empty() && d.ports.is_empty()) {
                out.pop();
            }
            out.push(DeviceStatus { name, ports: Vec::new() });
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        // The state is the one fixed word in the row: the port is before it (the name may be blank or have spaces), VLAN, duplex and speed after it.
        let find = |set: &[&str]| words.iter().skip(1).position(|w| set.contains(&w.to_lowercase().as_str())).map(|i| i + 1);
        let Some(at) = find(&STATES).or_else(|| find(&WEAK_STATES)) else { continue };
        if !looks_like_interface(words[0]) {
            continue;
        }
        let status = words[at].to_lowercase();
        let speed = if matches!(status.as_str(), "connected" | "up") { words.get(at + 3).and_then(|w| parse_speed(w)) } else { None };
        if let Some(d) = out.last_mut() {
            d.ports.push(Port { port: canonical_port(words[0]), status, speed });
            total += 1;
        }
    }
    out.retain(|d| !d.ports.is_empty());
    out
}

pub fn summary(devs: &[DeviceStatus]) -> String {
    let ports: usize = devs.iter().map(|d| d.ports.len()).sum();
    if ports == 0 {
        return crate::locale::t("No ports recognized yet. Paste the output of show interfaces status.").into_owned();
    }
    let with_speed = devs.iter().flat_map(|d| &d.ports).filter(|p| p.speed.is_some()).count();
    format!("Read {ports} port{} on {} device{}; {with_speed} connected with a speed.", if ports == 1 { "" } else { "s" }, devs.len(), if devs.len() == 1 { "" } else { "s" })
}

/// What applying a paste to the drawing did.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Lines given a speed.
    pub set: usize,
    /// Lines whose two ends were both read and disagree (the slower is used).
    pub disagree: usize,
    /// Drawn lines on a port that is not connected (the speed is left alone): "device port (state)".
    pub down: Vec<String>,
    /// Devices in the paste that are not drawn.
    pub not_drawn: Vec<String>,
    /// A block with no prompt line and no device to give it to.
    pub nameless: bool,
}

/// Give every drawn line on a connected port its speed. `only` is the identity (lower-case hostname) of the one device an unnamed paste is for.
pub fn apply(doc: &mut Document, devs: &[DeviceStatus], only: Option<&str>) -> Report {
    let mut report = Report::default();
    let mut by_device: HashMap<String, HashMap<String, &Port>> = HashMap::new();
    for d in devs {
        let key = if d.name.is_empty() { only.map(str::to_lowercase) } else { Some(d.name.to_lowercase()) };
        match key {
            Some(k) => by_device.entry(k).or_default().extend(d.ports.iter().map(|p| (p.port.to_lowercase(), p))),
            None => report.nameless = true,
        }
    }
    let drawn: HashSet<String> = doc.pages.iter().enumerate().flat_map(|(pi, p)| p.shapes.iter().map(move |s| crate::netcheck::identity(pi, s))).collect();
    report.not_drawn = by_device.keys().filter(|k| !drawn.contains(*k)).cloned().collect();
    report.not_drawn.sort();
    for (pi, page) in doc.pages.iter_mut().enumerate() {
        let idents: HashMap<u64, String> = page.shapes.iter().map(|s| (s.id, crate::netcheck::identity(pi, s))).collect();
        for c in &mut page.connectors {
            let mut speeds: Vec<u32> = Vec::new();
            for (end, label) in [(&c.from, &c.start_label), (&c.to, &c.end_label)] {
                let Some(ident) = end.glued_shape().and_then(|s| idents.get(&s)) else { continue };
                let Some(port) = by_device.get(ident).and_then(|m| m.get(&canonical_port(label).to_lowercase())) else { continue };
                match port.speed {
                    Some(s) => speeds.push(s),
                    None if port.status != "connected" && port.status != "up" => report.down.push(format!("{ident} {} ({})", port.port, port.status)),
                    None => {}
                }
            }
            let Some(&slowest) = speeds.iter().min() else { continue };
            if speeds.len() == 2 && speeds[0] != speeds[1] {
                report.disagree += 1;
            }
            c.data.retain(|d| !d.label.eq_ignore_ascii_case("speed"));
            c.data.push(DataField { label: "Speed".into(), value: crate::runconfig::speed_text(slowest) });
            report.set += 1;
        }
    }
    report.down.sort();
    report.down.dedup();
    report
}

fn paste_id() -> egui::Id {
    egui::Id::unique("ifstatus-paste")
}

#[derive(Default)]
pub struct IfStatusWin {
    pub open: bool,
    /// The device the paste is for (right-click), or None for several devices at once.
    pub device: Option<u64>,
    pub text: String,
    was_open: bool,
    /// What the text was last read as, and a number for which text that was (it is read again only when it changes).
    read: Option<(u64, Vec<DeviceStatus>)>,
}

impl App {
    /// Network tab > Link Speeds: a paste of several devices' `show interfaces status`, each under its own prompt line.
    pub fn open_status_for_all(&mut self) {
        crate::privacy::wipe(&mut self.ifstatus.text);
        self.ifstatus.device = None;
        self.ifstatus.open = true;
    }

    /// Right-click > Device tools > Network devices > Add interface status.
    pub fn open_status_for(&mut self, id: u64) {
        crate::privacy::wipe(&mut self.ifstatus.text);
        self.ifstatus.device = Some(id);
        self.ifstatus.open = true;
    }

    pub fn ifstatus_window(&mut self, ctx: &egui::Context) {
        if !self.ifstatus.open {
            if std::mem::take(&mut self.ifstatus.was_open) {
                crate::privacy::wipe(&mut self.ifstatus.text);
                self.ifstatus.read = None;
                self.ifstatus.device = None;
                crate::privacy::forget_text_state(ctx, paste_id());
            }
            return;
        }
        self.ifstatus.was_open = true;
        let one = match self.ifstatus.device {
            Some(id) => match self.cur().shape(id) {
                Some(s) => Some((crate::netcheck::identity(self.page, s), name_of(s))),
                None => {
                    self.ifstatus.open = false;
                    return;
                }
            },
            None => None,
        };
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            self.ifstatus.text.hash(&mut h);
            h.finish()
        };
        if self.ifstatus.read.as_ref().is_none_or(|(k, _)| *k != key) {
            self.ifstatus.read = Some((key, parse(&self.ifstatus.text)));
        }
        let devs = self.ifstatus.read.as_ref().map(|(_, d)| d.clone()).unwrap_or_default();
        let title = match &one {
            Some((_, name)) => format!("Add the interface status of {name}"),
            None => crate::locale::t("Set link speeds from interface status").into_owned(),
        };
        let mut open = true;
        let mut apply_now = false;
        crate::app::window(title).id(egui::Id::unique("ifstatus-window")).open(&mut open).collapsible(false).resizable(false).default_width(560.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t(if one.is_some() { "Paste the output of show interfaces status from this switch. Every drawn line on one of its connected ports gets the speed the port is running at." } else { "Paste show interfaces status from one or several switches, each starting with its prompt line (core1#show interfaces status). Every drawn line on a connected port gets the speed it is running at." })).size(11.0).color(Color32::from_gray(100)));
            egui::ScrollArea::vertical().id_salt("ifstatus-text").max_height(240.0).auto_shrink([false, false]).scroll([false, self.ifstatus.text.lines().count() > 12]).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.ifstatus.text).id(paste_id()).desired_rows(12).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(&*crate::locale::t("core1#show interfaces status\nPort      Name        Status     Vlan  Duplex Speed Type\nTe1/1/1   to dist1    connected  trunk full   a-10G SFP-10GBase-SR\nGi1/0/1   to acc-a1   connected  trunk a-full a-1000 10/100/1000BaseTX\nGi1/0/2               notconnect 1     auto   auto  10/100/1000BaseTX")));
            });
            ui.horizontal(|ui| {
                ui.label(summary(&devs));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!devs.is_empty(), egui::Button::new(RichText::new(&*crate::locale::t("Set link speeds")).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                        apply_now = true;
                    }
                });
            });
            if one.is_none() && devs.iter().any(|d| d.name.is_empty()) {
                ui.label(RichText::new(&*crate::locale::t("Some of the paste has no prompt line, so it can't be given to a device. Right-click a device > Device tools > Network devices > Add interface status for that.")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            }
        });
        if apply_now {
            self.checkpoint();
            let r = apply(&mut self.doc, &devs, one.as_ref().map(|(i, _)| i.as_str()));
            let mut msg = format!("Set the speed of {} line{} from the connected ports", r.set, if r.set == 1 { "" } else { "s" });
            if r.disagree > 0 {
                msg += &format!("; {} had two different speeds at its ends (the slower was used)", r.disagree);
            }
            if !r.down.is_empty() {
                msg += &format!("; drawn on ports that are not connected: {}{}", r.down.iter().take(4).cloned().collect::<Vec<_>>().join(", "), if r.down.len() > 4 { ", ..." } else { "" });
            }
            if !r.not_drawn.is_empty() {
                msg += &format!("; not in the drawing: {}{}", r.not_drawn.iter().take(4).cloned().collect::<Vec<_>>().join(", "), if r.not_drawn.len() > 4 { ", ..." } else { "" });
            }
            if r.nameless {
                msg += "; part of the paste had no prompt line and was skipped";
            }
            self.status = msg;
            open = false;
        }
        self.ifstatus.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IOS: &str = "core1#show interfaces status

Port      Name               Status       Vlan       Duplex  Speed Type
Te1/1/1   to dist1           connected    trunk      full    a-10G SFP-10GBase-SR
Te1/1/2   to dist2           connected    trunk      full    10G   SFP-10GBase-LR
Gi1/0/1   to acc a1          connected    trunk      a-full  a-1000 10/100/1000BaseTX
Gi1/0/2                      notconnect   1          auto    auto  10/100/1000BaseTX
Gi1/0/3   spare              err-disabled 1          auto    auto  10/100/1000BaseTX
Gi1/0/4   to printer         connected    10         a-full  a-100 10/100/1000BaseTX
Po1       bundle             connected    trunk      a-full  a-20G
";

    #[test]
    fn show_interfaces_status_gives_each_connected_port_the_speed_it_runs_at() {
        let d = parse(IOS);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].name, "core1");
        let get = |p: &str| d[0].ports.iter().find(|x| x.port == p).unwrap_or_else(|| panic!("no {p}")).clone();
        assert_eq!(get("Te1/1/1").speed, Some(10_000));
        assert_eq!(get("Te1/1/2").speed, Some(10_000), "a hard-set 10G");
        assert_eq!(get("Gi1/0/1").speed, Some(1000), "a name with spaces, and an a- negotiated speed");
        assert_eq!(get("Gi1/0/4").speed, Some(100), "a 100M printer on a gig port");
        assert_eq!(get("Po1").speed, Some(20_000));
        assert_eq!((get("Gi1/0/2").speed, get("Gi1/0/2").status.as_str()), (None, "notconnect"), "a port that is not connected has no speed to take");
        assert_eq!(get("Gi1/0/3").status, "err-disabled");
        assert_eq!(d[0].ports.len(), 7, "the header line is not a port");
        assert!(summary(&d).contains("Read 7 ports on 1 device; 5 connected with a speed"), "{}", summary(&d));
    }

    #[test]
    fn nx_os_and_several_devices_and_odd_text() {
        let nx = "sw1#show interface status\n--------------------------------------------------------------------------------\nPort          Name               Status    Vlan      Duplex  Speed   Type\nEth1/1        uplink             connected trunk     full    25G     SFP-H25GB-CU3M\nEth1/2        --                 sfpAbsent 1         auto    auto    --\nsw2#sh int status\nEth1/1        --                 connected 1         full    10G     10Gbase-SR\n";
        let d = parse(nx);
        assert_eq!((d.len(), d[0].name.as_str(), d[1].name.as_str()), (2, "sw1", "sw2"));
        assert_eq!(d[0].ports[0].speed, Some(25_000));
        assert_eq!(d[0].ports[1].status, "sfpabsent");
        assert_eq!(d[1].ports[0].speed, Some(10_000));
        assert!(parse("hello\n\u{0}\u{1}\n999 connected\n").is_empty());
        for (t, want) in [("a-1000", Some(1000)), ("10G", Some(10_000)), ("a-2.5G", Some(2500)), ("auto", None), ("a-auto", None), ("1x", None), ("0", None), ("99999999999G", None), ("", None)] {
            assert_eq!(parse_speed(t), want, "{t}");
        }
    }

    fn drawing() -> Document {
        let mut doc = Document::blank();
        let mut ids = Vec::new();
        for (name, x) in [("core1", 100.0), ("dist1", 300.0), ("acc a1", 500.0)] {
            let id = doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, eframe::egui::pos2(x, 200.0));
            s.text = name.into();
            doc.pages[0].shapes.push(s);
            ids.push(id);
        }
        for (a, b, pa, pb) in [(0, 1, "TenGigabitEthernet1/1/1", "Te1/0/1"), (0, 2, "Gi1/0/1", "Gi1/0/48"), (0, 1, "Gi1/0/2", "Gi1/0/2"), (0, 1, "Te1/1/2", "Te1/0/2")] {
            let id = doc.alloc_id();
            let mut c = Connector::new(id, End::Shape { shape: ids[a] }, End::Shape { shape: ids[b] }, Routing::Straight);
            c.start_label = pa.into();
            c.end_label = pb.into();
            doc.pages[0].connectors.push(c);
        }
        doc
    }

    #[test]
    fn the_speeds_go_onto_the_drawn_lines_by_port_name_and_the_rest_is_reported() {
        let mut doc = drawing();
        let d = parse(&format!("{IOS}dist1#show interfaces status\nTe1/0/1  up  connected trunk full a-1000 SFP\nTe1/0/2 -- connected trunk full a-10G SFP\nghost9#show interfaces status\nGi1/0/1 x connected 1 full 1G x\n"));
        let r = apply(&mut doc, &d, None);
        let speed = |i: usize| doc.pages[0].connectors[i].data.iter().find(|x| x.label == "Speed").map(|x| x.value.clone());
        assert_eq!(speed(0).as_deref(), Some("1G"), "core1 says 10G, dist1 says 1G: the slower one is the real speed (a 1G optic at one end)");
        assert_eq!(speed(1).as_deref(), Some("1G"), "Gi1/0/1 on core1 reached by its short name; the other end has no paste");
        assert_eq!(speed(2), None, "a port that is not connected keeps whatever it had");
        assert_eq!(speed(3).as_deref(), Some("10G"));
        assert_eq!((r.set, r.disagree), (3, 1));
        assert_eq!(r.not_drawn, vec!["ghost9".to_string()]);
        assert!(r.down.iter().any(|x| x == "core1 Gi1/0/2 (notconnect)"), "{:?}", r.down);
        // Running it again replaces the speed rather than adding another field.
        apply(&mut doc, &d, None);
        assert!(doc.pages[0].connectors.iter().all(|c| c.data.iter().filter(|x| x.label == "Speed").count() <= 1));
        // A paste with no prompt goes to the device it was right-clicked on, or is skipped when there is none.
        let mut doc2 = drawing();
        let bare = parse("Te1/1/1 a connected trunk full a-10G SFP\n");
        assert!(apply(&mut doc2, &bare, None).nameless);
        assert_eq!(apply(&mut doc2, &bare, Some("core1")).set, 1);
    }

    #[test]
    fn the_window_and_the_right_click_set_speeds_forget_the_paste_and_undo() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = drawing();
        h.app.page = 0;
        h.app.open_status_for_all();
        h.app.ifstatus.text = IOS.into();
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.ifstatus.open);
        h.app.checkpoint();
        let r = apply(&mut h.app.doc, &parse(&h.app.ifstatus.text), None);
        assert_eq!(r.set, 3);
        h.app.ifstatus.open = false;
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.ifstatus.text.is_empty() && h.app.ifstatus.device.is_none());
        h.app.do_undo();
        assert!(h.app.doc.pages[0].connectors.iter().all(|c| c.data.is_empty()));
        let id = h.app.doc.pages[0].shapes[0].id;
        h.app.open_status_for(id);
        assert_eq!(h.app.ifstatus.device, Some(id));
        for _ in 0..2 {
            h.frame();
        }
    }
}
