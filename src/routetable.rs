// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Right-click > Device tools > Network devices > Add routing table (and, in the same window, Add VLAN table): paste a layer-3 device's `show ip route` and keep its routes in the device's data (a
//! "Routing table" field), one short line per route. The path features can then follow what the router would really do. Only the routes
//! are read and kept (prefix, how it was learned, next hop, exit interface); nothing else in the paste is stored.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};
use std::net::Ipv4Addr;

/// The data field the routes are kept in.
pub const FIELD: &str = "Routing table";
/// Most routes read from one paste.
pub const MAX_ROUTES: usize = 5000;

#[derive(Clone, Debug, PartialEq)]
pub struct RouteLine {
    /// C connected, L local, S static, O OSPF, D EIGRP, R RIP, B BGP, i IS-IS, ? anything else.
    pub code: char,
    pub prefix: String,
    pub next_hop: Option<String>,
    pub exit: String,
}

impl RouteLine {
    pub fn text(&self) -> String {
        match (&self.next_hop, self.exit.is_empty()) {
            (Some(nh), true) => format!("{} {} via {nh}", self.code, self.prefix),
            (Some(nh), false) => format!("{} {} via {nh} {}", self.code, self.prefix, self.exit),
            (None, _) => format!("{} {} connected {}", self.code, self.prefix, self.exit).trim_end().to_string(),
        }
    }
}

fn code_of(token: &str) -> char {
    match token.chars().next() {
        Some(c @ ('C' | 'L' | 'S' | 'O' | 'D' | 'R' | 'B' | 'i')) => c,
        Some('E') => 'D',
        Some('I') => 'i',
        _ => '?',
    }
}

pub(crate) fn is_address(s: &str) -> bool {
    s.parse::<Ipv4Addr>().is_ok()
}

/// "10.1.1.0/24" (or "10.1.1.0" with a length from a "subnetted" heading) as text.
pub(crate) fn prefix_of(token: &str, heading_len: Option<u8>) -> Option<String> {
    let t = token.trim_end_matches(',');
    match t.split_once('/') {
        Some((a, l)) if is_address(a) && l.parse::<u8>().is_ok_and(|l| l <= 32) => Some(t.to_string()),
        None if is_address(t) => heading_len.map(|l| format!("{t}/{l}")),
        _ => None,
    }
}

fn looks_like_interface(s: &str) -> bool {
    let s = s.trim();
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s.chars().any(|c| c.is_ascii_digit()) && !s.contains(':') && !s.contains(' ') && !s.starts_with('[')
        // "2d03h" and "1w2d" are ages, not interfaces
        && !(s.chars().next().is_some_and(|c| c.is_ascii_digit()))
}

/// The routes in `show ip route` output (IOS, IOS-XE, NX-OS style). Anything that is not a route line is ignored.
pub fn parse(text: &str) -> Vec<RouteLine> {
    let mut out = Vec::new();
    let mut heading_len: Option<u8> = None;
    let mut pending: Option<String> = None;
    for raw in text.lines() {
        if out.len() >= MAX_ROUTES {
            break;
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        // "10.0.0.0/24 is subnetted, 3 subnets" and "10.0.0.0/8 is variably subnetted, 5 subnets, 3 masks".
        if words.len() >= 3 && words[1] == "is" && words[2].contains("subnetted") {
            heading_len = words[0].split_once('/').and_then(|(_, l)| l.parse().ok()).filter(|l| *l <= 32).filter(|_| !words[2].starts_with("variably"));
            continue;
        }
        // NX-OS: "10.1.1.0/24, ubest/mbest: 1/0, attached" then "*via 10.1.1.1, Vlan10, [0/0], 1w, direct".
        if words[0].ends_with(',') && prefix_of(words[0], None).is_some() && line.contains("ubest/mbest") {
            pending = prefix_of(words[0], None);
            continue;
        }
        if let (Some(prefix), Some(rest)) = (&pending, line.strip_prefix("*via ").or_else(|| line.strip_prefix("via "))) {
            let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
            let nh = parts.first().copied().filter(|p| is_address(p));
            let exit = parts.iter().skip(1).find(|p| looks_like_interface(p)).copied().unwrap_or("").to_string();
            let proto = parts.last().copied().unwrap_or("");
            let code = match proto.split(['-', ' ']).next().unwrap_or("") {
                "direct" => 'C',
                "local" => 'L',
                "static" => 'S',
                "ospf" => 'O',
                "eigrp" => 'D',
                "bgp" => 'B',
                "rip" => 'R',
                "isis" => 'i',
                _ => '?',
            };
            out.push(RouteLine { code, prefix: prefix.clone(), next_hop: if code == 'C' || code == 'L' { None } else { nh.map(str::to_string) }, exit });
            continue;
        }
        // IOS: a code (one to three words), the prefix, then "is directly connected, X" or "[1/0] via A, ..., X".
        let Some(at) = words.iter().take(4).position(|w| prefix_of(w, heading_len).is_some()) else { continue };
        if at == 0 || !words[..at].iter().all(|w| w.len() <= 3 && !w.contains('.') && !w.contains('/')) {
            continue;
        }
        let Some(prefix) = prefix_of(words[at], heading_len) else { continue };
        let rest = words[at + 1..].join(" ");
        let code = code_of(words[0]);
        let route = if rest.contains("directly connected") {
            let exit = rest.rsplit(',').next().unwrap_or("").trim().to_string();
            RouteLine { code, prefix, next_hop: None, exit }
        } else if let Some((_, after)) = rest.split_once("via ") {
            let parts: Vec<&str> = after.split(',').map(str::trim).collect();
            let nh = parts.first().and_then(|p| p.split_whitespace().next()).filter(|p| is_address(p)).map(str::to_string);
            let exit = parts.iter().skip(1).rev().find(|p| looks_like_interface(p)).copied().unwrap_or("").to_string();
            RouteLine { code, prefix, next_hop: nh, exit }
        } else {
            continue;
        };
        out.push(route);
    }
    // Aruba CX, Juniper and MikroTik layouts (see `vendortables.rs`).
    out.extend(crate::vendortables::routes(text));
    out.truncate(MAX_ROUTES);
    out
}

/// Plain-words counts of what was read, for the window.
pub fn summary(routes: &[RouteLine]) -> String {
    if routes.is_empty() {
        return "No routes recognized yet. Paste the output of show ip route.".into();
    }
    let n = |c: char| routes.iter().filter(|r| r.code == c).count();
    let mut parts = Vec::new();
    for (c, name) in [('C', "connected"), ('L', "local"), ('S', "static"), ('O', "OSPF"), ('D', "EIGRP"), ('B', "BGP"), ('R', "RIP"), ('i', "IS-IS"), ('?', "other")] {
        if n(c) > 0 {
            parts.push(format!("{} {name}", n(c)));
        }
    }
    let defaults = routes.iter().filter(|r| r.prefix == "0.0.0.0/0").count();
    if defaults > 0 {
        parts.push("a default route".into());
    }
    format!("Read {} route{}: {}.", routes.len(), if routes.len() == 1 { "" } else { "s" }, parts.join(", "))
}

/// Keep the routes on a device: its "Routing table" data field, one line per route.
pub fn put_routes(shape: &mut Shape, routes: &[RouteLine]) {
    let value = routes.iter().map(RouteLine::text).collect::<Vec<_>>().join("\n");
    match shape.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(FIELD)) {
        Some(d) => d.value = value,
        None => shape.data.push(DataField { label: FIELD.into(), value }),
    }
}

/// What the paste window is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PasteKind {
    #[default]
    Routes,
    Vlans,
}

#[derive(Default)]
pub struct PasteWin {
    pub open: bool,
    pub kind: PasteKind,
    /// The device it is for.
    pub device: Option<u64>,
    pub text: String,
    was_open: bool,
    /// What the text was last read as, and which text and kind that was (reading a long paste on every screen refresh made typing sluggish).
    read: Option<PasteRead>,
}

/// A paste read as routes or as VLANs, with the number of the text and kind it came from.
#[derive(Clone, Default)]
struct PasteRead {
    key: u64,
    routes: Vec<RouteLine>,
    vlans: Vec<(u16, String)>,
}

/// A number that changes when the text or what it is read as changes.
fn text_key(text: &str, kind: PasteKind) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    (kind == PasteKind::Vlans).hash(&mut h);
    h.finish()
}

fn paste_id() -> egui::Id {
    egui::Id::unique("route-paste")
}

impl App {
    /// Right-click > Add network settings > Routing table.
    pub fn open_routes_for(&mut self, id: u64) {
        crate::privacy::wipe(&mut self.paste.text);
        self.paste.device = Some(id);
        self.paste.kind = PasteKind::Routes;
        self.paste.open = true;
    }

    /// Right-click > Device tools > Network devices > Add VLAN table.
    pub fn open_vlans_for(&mut self, id: u64) {
        crate::privacy::wipe(&mut self.paste.text);
        self.paste.device = Some(id);
        self.paste.kind = PasteKind::Vlans;
        self.paste.open = true;
    }

    pub fn paste_window(&mut self, ctx: &egui::Context) {
        if !self.paste.open {
            if std::mem::take(&mut self.paste.was_open) {
                crate::privacy::wipe(&mut self.paste.text);
                self.paste.read = None;
                self.paste.device = None;
                crate::privacy::forget_text_state(ctx, paste_id());
            }
            return;
        }
        self.paste.was_open = true;
        let name = self.paste.device.and_then(|id| self.cur().shape(id)).map(name_of);
        let Some(name) = name else {
            self.paste.open = false;
            return;
        };
        let kind = self.paste.kind;
        let key = text_key(&self.paste.text, kind);
        if self.paste.read.as_ref().is_none_or(|r| r.key != key) {
            let routes = if kind == PasteKind::Routes { parse(&self.paste.text) } else { Vec::new() };
            let vlans = if kind == PasteKind::Vlans { crate::vlantable::parse(&self.paste.text) } else { Vec::new() };
            self.paste.read = Some(PasteRead { key, routes, vlans });
        }
        let (routes, vlans) = self.paste.read.as_ref().map(|r| (r.routes.clone(), r.vlans.clone())).unwrap_or_default();
        let found = if kind == PasteKind::Routes { routes.len() } else { vlans.len() };
        let (title, hint, sample, noun) = match kind {
            PasteKind::Routes => (format!("Add the routing table of {name}"), "Paste the output of show ip route from this layer-3 device. Only the routes are kept, on the device (a \"Routing table\" field).", "core-sw1#show ip route\nC   10.1.0.0/24 is directly connected, Vlan10\nS   10.2.0.0/16 [1/0] via 10.1.0.2\nO   10.3.0.0/24 [110/20] via 10.1.0.2, 00:10:00, Vlan10\nS*  0.0.0.0/0 [1/0] via 10.0.0.1", "route"),
            PasteKind::Vlans => (format!("Add the VLAN table of {name}"), "Paste the output of show vlan brief. Only the VLAN numbers and names are kept, on the device (the VLANs and VLAN names fields), so the VLAN view can include it.", "sw1#show vlan brief\nVLAN Name        Status    Ports\n---- ----------- --------- ---------------\n1    default     active    Gi1/0/1\n10   Users       active    Gi1/0/5\n20   Voice       active    Gi1/0/7", "VLAN"),
        };
        let mut open = true;
        let mut add = false;
        crate::app::window(title).id(egui::Id::unique(("paste-window", kind == PasteKind::Vlans))).open(&mut open).collapsible(false).resizable(false).default_width(520.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(hint).size(11.0).color(Color32::from_gray(100)));
            egui::ScrollArea::vertical().id_salt("route-text").max_height(220.0).auto_shrink([false, false]).scroll([false, self.paste.text.lines().count() > 12]).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.paste.text).id(paste_id()).desired_rows(11).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(sample));
            });
            ui.horizontal(|ui| {
                ui.label(if kind == PasteKind::Routes { summary(&routes) } else { crate::vlantable::summary(&vlans) });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(found > 0, egui::Button::new(RichText::new(&*crate::locale::t("Add to the device")).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                        add = true;
                    }
                });
            });
        });
        if add && let Some(id) = self.paste.device {
            self.checkpoint();
            if let Some(s) = self.cur_mut().shape_mut(id) {
                match kind {
                    PasteKind::Routes => put_routes(s, &routes),
                    PasteKind::Vlans => crate::vlantable::put_vlans(s, &vlans),
                }
            }
            self.status = format!("Added {found} {noun}{} to {name}. The pasted text was cleared.", if found == 1 { "" } else { "s" });
            open = false;
        }
        self.paste.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IOS: &str = "core-sw1#show ip route
Codes: L - local, C - connected, S - static, R - RIP, M - mobile, B - BGP
Gateway of last resort is 10.0.0.1 to network 0.0.0.0

S*    0.0.0.0/0 [1/0] via 10.0.0.1
      10.0.0.0/8 is variably subnetted, 6 subnets, 3 masks
C        10.1.0.0/24 is directly connected, Vlan10
L        10.1.0.1/32 is directly connected, Vlan10
S        10.2.0.0/16 [1/0] via 10.1.0.2
O        10.3.0.0/24 [110/20] via 10.1.0.2, 00:10:00, Vlan10
O IA     10.4.0.0/24 [110/30] via 10.1.0.3, 2d03h, GigabitEthernet1/0/1
      172.16.0.0/24 is subnetted, 2 subnets
C        172.16.1.0 is directly connected, Loopback1
S        172.16.2.0 [1/0] via 10.1.0.9
";

    #[test]
    fn show_ip_route_is_read_into_short_lines() {
        let r = parse(IOS);
        let t: Vec<String> = r.iter().map(RouteLine::text).collect();
        assert_eq!(r.len(), 8, "{t:?}");
        assert!(t.contains(&"S 0.0.0.0/0 via 10.0.0.1".to_string()));
        assert!(t.contains(&"C 10.1.0.0/24 connected Vlan10".to_string()));
        assert!(t.contains(&"S 10.2.0.0/16 via 10.1.0.2".to_string()));
        assert!(t.contains(&"O 10.3.0.0/24 via 10.1.0.2 Vlan10".to_string()));
        assert!(t.contains(&"O 10.4.0.0/24 via 10.1.0.3 GigabitEthernet1/0/1".to_string()), "an age is not an interface: {t:?}");
        assert!(t.contains(&"C 172.16.1.0/24 connected Loopback1".to_string()), "the length comes from the heading: {t:?}");
        assert!(t.contains(&"S 172.16.2.0/24 via 10.1.0.9".to_string()));
        let s = summary(&r);
        assert!(s.contains("8 routes") && s.contains("connected") && s.contains("default"), "{s}");
    }

    #[test]
    fn nx_os_routes_are_read_and_odd_text_is_ignored() {
        let nx = "10.1.1.0/24, ubest/mbest: 1/0, attached\n    *via 10.1.1.1, Vlan10, [0/0], 1w, direct\n10.9.0.0/16, ubest/mbest: 1/0\n    *via 10.1.1.254, [1/0], 1w, static\n";
        let t: Vec<String> = parse(nx).iter().map(RouteLine::text).collect();
        assert_eq!(t, vec!["C 10.1.1.0/24 connected Vlan10".to_string(), "S 10.9.0.0/16 via 10.1.1.254".to_string()]);
        assert!(parse("hello\n\u{0}\u{1}\n999.1.1.1/99 via nonsense\n").is_empty());
        assert!(summary(&[]).contains("No routes"));
    }

    #[test]
    fn routes_go_on_the_device_and_replace_the_earlier_ones() {
        let mut s = Shape::new(1, ShapeKind::Router, egui::pos2(0.0, 0.0));
        s.text = "core".into();
        put_routes(&mut s, &parse(IOS));
        assert_eq!(s.data.iter().filter(|d| d.label == FIELD).count(), 1);
        assert!(s.data[0].value.lines().count() == 8);
        put_routes(&mut s, &parse("S 10.9.0.0/16 [1/0] via 10.1.1.254"));
        assert_eq!(s.data.len(), 1);
        assert_eq!(s.data[0].value, "S 10.9.0.0/16 via 10.1.1.254");
    }

    #[test]
    fn the_window_adds_the_routes_and_forgets_the_paste() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Router, egui::pos2(400.0, 200.0));
        s.text = "core".into();
        h.app.cur_mut().shapes.push(s);
        h.app.open_routes_for(id);
        h.app.paste.text = IOS.into();
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.paste.open);
        // Closing without adding clears the paste.
        h.app.paste.open = false;
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.paste.text.is_empty() && h.app.paste.device.is_none());
        assert!(h.app.cur().shape(id).unwrap().data.is_empty());
    }
}
