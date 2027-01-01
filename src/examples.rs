// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A ready-made example network for trying the app without pulling configs from real switches: File > From Template > Demo Templates > Example network.
//! 27 devices on four pages (core and distribution; two access buildings; branch sites), with port names, speeds, link types, roles,
//! addresses, and some deliberate mistakes for the checks to find (a single uplink, unbundled parallel links, a port used twice, an island,
//! a hub with a one-link spoke, a distribution switch written with two different addresses on two pages). `examples/` in the source folder also holds the same drawing as files, running configs for every
//! device (paste them into From Config to try Reachability, the access-port filter and Drift Check) and `show cdp neighbors` text.

use crate::model::*;
use eframe::egui::{Pos2, pos2, vec2};
use std::collections::HashMap;

struct Page1<'a> {
    doc: &'a mut Document,
    page: usize,
    ids: HashMap<String, u64>,
}

impl Page1<'_> {
    fn dev(&mut self, name: &str, kind: ShapeKind, at: Pos2, ip: &str, role: &str, model: &str) {
        let id = self.doc.alloc_id();
        let mut s = Shape::new(id, kind, at);
        s.text = name.into();
        s.data = vec![DataField { label: "Hostname".into(), value: name.into() }, DataField { label: "IP address".into(), value: ip.into() }, DataField { label: "Role".into(), value: role.into() }, DataField { label: "Model".into(), value: model.into() }];
        s.size = vec2(80.0, 56.0);
        self.doc.pages[self.page].shapes.push(s);
        self.ids.insert(name.into(), id);
    }

    /// A line from `a` (port `pa`) to `b` (port `pb`), with its speed and kind; `channel` marks it as part of a port-channel.
    #[allow(clippy::too_many_arguments)] // a plain list of the facts about one cable; a struct would only move the same list elsewhere
    fn link(&mut self, a: &str, pa: &str, b: &str, pb: &str, speed: &str, kind: LinkType, channel: Option<u32>) {
        let (ia, ib) = (self.ids[a], self.ids[b]);
        let id = self.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: ia }, End::Shape { shape: ib }, Routing::Straight);
        c.start_label = pa.into();
        c.end_label = pb.into();
        c.end_arrow = ArrowHead::None;
        c.link_type = Some(kind);
        let (col, w, pat) = kind.look();
        c.style.line = col;
        c.style.line_width = w;
        c.style.pattern = pat;
        c.data.push(DataField { label: "Speed".into(), value: speed.into() });
        if let Some(n) = channel {
            c.data.push(DataField { label: "Channel group".into(), value: n.to_string() });
        }
        self.doc.pages[self.page].connectors.push(c);
    }
}

fn new_page(doc: &mut Document, name: &str, design: &str, first: bool) -> usize {
    if !first {
        doc.pages.push(Page::new(name.to_string()));
    }
    let i = doc.pages.len() - 1;
    let p = &mut doc.pages[i];
    p.name = name.into();
    p.design = design.into();
    p.landscape = true;
    p.custom_size = Some(vec2(1400.0, 860.0));
    p.show_legend = true;
    i
}

/// The addresses of the devices that are drawn on more than one page: the same text on every page, so the drawing opens with nothing to ask about
/// (one deliberate exception is planted on the Building B page).
const EDGE_IP: &str = "203.0.113.1/30";
const DIST_IPS: [(&str, &str); 4] = [("dist1", "10.255.0.11/24, 10.10.1.1/24"), ("dist2", "10.255.0.12/24, 10.10.2.1/24"), ("dist3", "10.255.0.13/24, 10.20.3.1/24"), ("dist4", "10.255.0.14/24, 10.20.4.1/24")];

/// The example drawing.
pub fn example_network() -> Document {
    let mut doc = Document::blank();
    let (sw, rt, fw) = (ShapeKind::Switch, ShapeKind::Router, ShapeKind::Firewall);
    let (fiber, trunk, wan) = (LinkType::Fiber, LinkType::Trunk, LinkType::Wan);

    // ---- Page 1: the core and distribution layer.
    let p = new_page(&mut doc, "Core and distribution", "three-tier", true);
    let mut b = Page1 { doc: &mut doc, page: p, ids: HashMap::new() };
    b.dev("isp-edge", rt, pos2(700.0, 70.0), EDGE_IP, "edge", "ISR4331");
    b.dev("fw1", fw, pos2(700.0, 190.0), "203.0.113.2/30, 10.0.10.2/30, 10.0.11.2/30", "edge", "FortiGate-100F");
    b.dev("core1", sw, pos2(500.0, 330.0), "10.255.0.1/24, 10.0.10.1/30, 10.0.9.1/30", "core", "C9500-24Y4C");
    b.dev("core2", sw, pos2(900.0, 330.0), "10.255.0.2/24, 10.0.11.1/30, 10.0.9.2/30", "core", "C9500-24Y4C");
    for (i, (name, ip)) in DIST_IPS.into_iter().enumerate() {
        b.dev(name, sw, pos2(280.0 + i as f32 * 280.0, 540.0), ip, "distribution", "C9300-48P");
    }
    b.dev("dc-sw1", sw, pos2(600.0, 740.0), "10.255.0.21/24", "access", "N9K-C93180YC");
    b.dev("dc-sw2", sw, pos2(800.0, 740.0), "10.255.0.22/24", "access", "N9K-C93180YC");
    b.link("isp-edge", "Gi0/0", "fw1", "Gi0/0", "1G", wan, None);
    b.link("fw1", "Gi0/1", "core1", "Te1/0/10", "10G", fiber, None);
    b.link("fw1", "Gi0/2", "core2", "Te1/0/10", "10G", fiber, None);
    b.link("core1", "Hu1/0/1", "core2", "Hu1/0/1", "100G", fiber, Some(1));
    b.link("core1", "Hu1/0/2", "core2", "Hu1/0/2", "100G", fiber, Some(1));
    for (d, k) in [("dist1", 1), ("dist2", 2), ("dist3", 3)] {
        b.link("core1", &format!("Te1/0/{k}"), d, "Te1/0/1", "10G", fiber, None);
        b.link("core2", &format!("Te1/0/{k}"), d, "Te1/0/2", "10G", fiber, None);
    }
    b.link("core2", "Te1/0/4", "dist4", "Te1/0/1", "10G", fiber, None); // dist4 has only one uplink
    b.link("dc-sw1", "Te1/0/1", "core1", "Te1/0/20", "10G", fiber, None);
    b.link("dc-sw1", "Te1/0/2", "core2", "Te1/0/20", "10G", fiber, None);
    b.link("dc-sw2", "Te1/0/1", "core1", "Te1/0/21", "10G", fiber, None); // dc-sw2 has only one uplink

    // ---- Pages 2 and 3: the two access buildings (the distribution switches are the same devices as on page 1).
    for (page_name, d1, d2, tag) in [("Building A access", "dist1", "dist2", "a"), ("Building B access", "dist3", "dist4", "b")] {
        let p = new_page(&mut doc, page_name, "three-tier", false);
        let mut b = Page1 { doc: &mut doc, page: p, ids: HashMap::new() };
        let ip = |n: u32| if tag == "a" { format!("10.255.0.{}/24", 100 + n) } else { format!("10.255.0.{}/24", 120 + n) };
        let dist_ip = |n: &str| DIST_IPS.iter().find(|(d, _)| *d == n).map(|(_, ip)| *ip).unwrap_or("");
        b.dev(d1, sw, pos2(500.0, 100.0), dist_ip(d1), "distribution", "C9300-48P");
        // Planted: dist4 is written with another address here than on the core page (Trace Path and the other checks ask you to check they are the same device).
        b.dev(d2, sw, pos2(900.0, 100.0), if d2 == "dist4" { "10.255.0.40/24" } else { dist_ip(d2) }, "distribution", "C9300-48P");
        for n in 1..=6u32 {
            let name = format!("acc-{tag}{n}");
            b.dev(&name, sw, pos2(130.0 + (n - 1) as f32 * 228.0, 480.0), &ip(n), "access", "C9200-48P");
        }
        for n in 1..=4u32 {
            let name = format!("acc-{tag}{n}");
            b.link(d1, &format!("Gi1/0/{n}"), &name, "Gi1/0/48", "1G", trunk, None);
            b.link(d2, &format!("Gi1/0/{n}"), &name, "Gi1/0/47", "1G", trunk, None);
        }
        let n5 = format!("acc-{tag}5");
        if tag == "a" {
            b.link(d1, "Gi1/0/5", &n5, "Gi1/0/48", "1G", trunk, None); // one uplink only
            let n6 = format!("acc-{tag}6");
            b.link(d2, "Gi1/0/6", &n6, "Gi1/0/47", "1G", trunk, None); // two parallel links, not bundled
            b.link(d2, "Gi1/0/7", &n6, "Gi1/0/48", "1G", trunk, None);
        } else {
            b.link(d2, "Gi1/0/5", &n5, "Gi1/0/48", "1G", trunk, None); // one uplink only
            let n6 = format!("acc-{tag}6");
            b.link(d1, "Gi1/0/10", &n6, "Gi1/0/48", "1G", trunk, None); // the same port on dist3 used for two cables
            b.link(d1, "Gi1/0/10", &n6, "Gi1/0/47", "1G", trunk, None);
            b.dev("lab-sw1", sw, pos2(250.0, 720.0), "10.255.0.141/24", "access", "C2960X-24");
            b.dev("lab-sw2", sw, pos2(520.0, 720.0), "10.255.0.142/24", "access", "C2960X-24");
            b.link("lab-sw1", "Gi1/0/1", "lab-sw2", "Gi1/0/1", "1G", trunk, None); // an island: joined to each other, to nothing else
        }
    }

    // ---- Page 4: branch sites on a hub-and-spoke WAN (the hub is the same isp-edge router as on page 1).
    let p = new_page(&mut doc, "Branch sites", "hub-spoke", false);
    let mut b = Page1 { doc: &mut doc, page: p, ids: HashMap::new() };
    b.dev("isp-edge", rt, pos2(700.0, 150.0), EDGE_IP, "hub", "ISR4331");
    for (i, (name, ip)) in [("br1", "10.255.1.1/24"), ("br2", "10.255.2.1/24"), ("br3", "10.255.3.1/24")].into_iter().enumerate() {
        b.dev(name, rt, pos2(300.0 + i as f32 * 400.0, 480.0), ip, "spoke", "ISR1100");
    }
    b.link("isp-edge", "Gi0/1", "br1", "Gi0/0", "100M", wan, Some(1)); // bundled
    b.link("isp-edge", "Gi0/2", "br1", "Gi0/1", "100M", wan, Some(1));
    b.link("isp-edge", "Gi0/3", "br2", "Gi0/0", "100M", wan, None); // a single link
    b.link("isp-edge", "Gi0/4", "br3", "Gi0/0", "100M", wan, None); // two links, not bundled
    b.link("isp-edge", "Gi0/5", "br3", "Gi0/1", "100M", wan, None);
    // "Page 1 of 4" in the middle of the footer, so a printout (and a PDF with its link buttons) says where it is.
    let numbers = crate::fields::SimpleHf { page_on: true, page_slot: 4, page_style: crate::fields::PageNumberStyle::PageOf, ..Default::default() }.to_header_footer();
    for p in &mut doc.pages {
        p.header_footer = numbers.clone();
    }
    add_vlans(&mut doc);
    add_routing(&mut doc);
    doc
}

pub(crate) const OVERLAP_VLAN_NAMES: &str = "20=Hosts; 30=Virtual machines";

/// The network page of the small "network and servers" demo (the servers page is built in `servers/example.rs`): two core, two distribution and two access switches.
/// `acc1` has a single uplink, so it is a weak point for the network checks; the switch names are the ones the servers page writes in its `Depends on` fields.
pub(crate) fn overlap_network_page(doc: &mut Document) {
    let sw = ShapeKind::Switch;
    let (fiber, trunk) = (LinkType::Fiber, LinkType::Trunk);
    let p = new_page(doc, "Network", "three-tier", true);
    let mut b = Page1 { doc, page: p, ids: HashMap::new() };
    b.dev("core1", sw, pos2(480.0, 230.0), "10.1.0.1/24", "core", "C9500-24Y4C");
    b.dev("core2", sw, pos2(920.0, 230.0), "10.1.0.2/24", "core", "C9500-24Y4C");
    b.dev("dist1", sw, pos2(480.0, 420.0), "10.1.0.11/24", "distribution", "C9300-48P");
    b.dev("dist2", sw, pos2(920.0, 420.0), "10.1.0.12/24", "distribution", "C9300-48P");
    b.dev("acc1", sw, pos2(330.0, 620.0), "10.1.0.21/24", "access", "C9200-48P");
    b.dev("acc2", sw, pos2(800.0, 620.0), "10.1.0.22/24", "access", "C9200-48P");
    b.dev("isp-edge", ShapeKind::Router, pos2(700.0, 70.0), "203.0.113.1/30", "edge", "ISR4331");
    b.link("isp-edge", "Gi0/0", "core1", "Te1/0/24", "10G", LinkType::Wan, None);
    b.link("isp-edge", "Gi0/1", "core2", "Te1/0/24", "10G", LinkType::Wan, None);
    b.link("core1", "Hu1/0/1", "core2", "Hu1/0/1", "100G", fiber, None);
    b.link("core1", "Te1/0/1", "dist1", "Te1/0/1", "10G", fiber, None);
    b.link("core2", "Te1/0/1", "dist1", "Te1/0/2", "10G", fiber, None);
    b.link("core1", "Te1/0/2", "dist2", "Te1/0/1", "10G", fiber, None);
    b.link("core2", "Te1/0/2", "dist2", "Te1/0/2", "10G", fiber, None);
    b.link("dist1", "Gi1/0/1", "acc1", "Gi1/0/48", "1G", trunk, None); // acc1 has only this one uplink
    b.link("dist1", "Gi1/0/2", "acc2", "Gi1/0/48", "1G", trunk, None);
    b.link("dist2", "Gi1/0/2", "acc2", "Gi1/0/47", "1G", trunk, None);
    // Two VLANs: 20 for the virtualization hosts, 30 for the virtual machines on them. Every switch carries both and every link between switches is a trunk allowing both.
    for s in doc.pages[p].shapes.iter_mut() {
        s.data.push(DataField { label: "VLANs".into(), value: "20,30".into() });
        s.data.push(DataField { label: "VLAN names".into(), value: OVERLAP_VLAN_NAMES.into() });
    }
    for c in doc.pages[p].connectors.iter_mut() {
        c.data.push(DataField { label: "Mode".into(), value: "trunk".into() });
        c.data.push(DataField { label: "Allowed VLANs".into(), value: "20,30".into() });
    }
    let mut note = Shape::new(doc.alloc_id(), ShapeKind::Text, pos2(1150.0, 640.0));
    note.size = vec2(300.0, 150.0);
    note.text = "Two checks, one drawing. Network > Find Weak Points says acc1 has one uplink. Servers > Dependencies, choosing acc1 under \"If this fails\", says what stops with it: the host esx1 on the next page and the machines on it. The hosts plug into acc1 and acc2; what those switches need to reach isp-edge is worked out from the lines.".into();
    note.style.text_color = eframe::egui::Color32::from_gray(90);
    note.style.font_size = 11.0;
    doc.pages[p].shapes.push(note);
}

/// A routing table on each core and distribution switch (what `show ip route` would give), so Trace Path's Routed logic and the Reachability test have
/// routes to follow: the distribution switches send everything to core1, and core1 knows which distribution switch holds each user subnet.
fn add_routing(doc: &mut Document) {
    let dist: [(&str, &str, &str); 4] = [("dist1", "10.10.1.0/24", "10.255.0.11"), ("dist2", "10.10.2.0/24", "10.255.0.12"), ("dist3", "10.20.3.0/24", "10.255.0.13"), ("dist4", "10.20.4.0/24", "10.255.0.14")];
    for p in &mut doc.pages {
        for s in &mut p.shapes {
            let name = s.data.iter().find(|d| d.label == "Hostname").map(|d| d.value.clone()).unwrap_or_default();
            let table = if let Some((_, net, _)) = dist.iter().find(|d| d.0 == name) {
                format!("C 10.255.0.0/24 connected Vlan1\nC {net} connected Vlan10\nS 0.0.0.0/0 via 10.255.0.1")
            } else if name == "core1" || name == "core2" {
                let up = if name == "core1" { "10.0.10.2" } else { "10.0.11.2" };
                let mut t = String::from("C 10.255.0.0/24 connected Vlan1");
                for (_, net, via) in dist {
                    t += &format!("\nS {net} via {via}");
                }
                t + &format!("\nS 0.0.0.0/0 via {up}")
            } else {
                continue;
            };
            s.data.retain(|d| d.label != "Routing table");
            s.data.push(DataField { label: "Routing table".into(), value: table });
        }
    }
}

const VLAN_NAMES: &str = "10=Users; 20=Voice; 30=Servers; 40=Storage";

/// Which VLANs each switch carries (by its role and name), and the trunks between switches carrying the ones both ends have, so the VLAN view has something to show.
fn add_vlans(doc: &mut Document) {
    fn vlans_of(role: &str, name: &str) -> Option<&'static str> {
        match role {
            "core" => Some("10,20,30,40"),
            "distribution" => Some("10,20,30"),
            "access" if name.starts_with("dc-") => Some("30,40"),
            "access" if name.starts_with("lab-") => Some("10"),
            "access" => Some("10,20"),
            _ => None,
        }
    }
    for p in &mut doc.pages {
        let mut have: HashMap<u64, std::collections::BTreeSet<u16>> = HashMap::new();
        for s in p.shapes.iter_mut() {
            let field = |label: &str| s.data.iter().find(|d| d.label == label).map(|d| d.value.clone()).unwrap_or_default();
            let (role, name) = (field("Role"), field("Hostname"));
            if let Some(v) = vlans_of(&role, &name) {
                s.data.push(DataField { label: "VLANs".into(), value: v.into() });
                s.data.push(DataField { label: "VLAN names".into(), value: VLAN_NAMES.into() });
                have.insert(s.id, crate::vlanview::parse_vlans(v).unwrap_or_default());
            }
        }
        for c in &mut p.connectors {
            let (Some(a), Some(b)) = (c.from.glued_shape().and_then(|i| have.get(&i)), c.to.glued_shape().and_then(|i| have.get(&i))) else { continue };
            let both: Vec<String> = a.intersection(b).map(|v| v.to_string()).collect();
            if !both.is_empty() && matches!(c.link_type, Some(LinkType::Trunk | LinkType::Fiber)) {
                c.data.push(DataField { label: "Mode".into(), value: "trunk".into() });
                c.data.push(DataField { label: "Allowed VLANs".into(), value: both.join(",") });
            }
        }
    }
}

/// One `interface` block.
fn iface(name: &str, desc: &str, extra: &[&str]) -> String {
    let mut s = format!("interface {name}\n");
    if !desc.is_empty() {
        s += &format!(" description {desc}\n");
    }
    for e in extra {
        s += &format!(" {e}\n");
    }
    s + "!\n"
}

fn routed(name: &str, desc: &str, ip: &str, mask: &str) -> String {
    iface(name, desc, &["no switchport", &format!("ip address {ip} {mask}")])
}

/// The running configs of every device of the example (routers and layer-3 switches with addresses and static routes; access switches with
/// trunk uplinks and access ports), as one paste for From Config.
pub fn example_configs() -> String {
    let (m30, m24) = ("255.255.255.252", "255.255.255.0");
    let mut out = String::new();
    let mut dev = |host: &str, body: Vec<String>, routes: &[&str]| {
        out += &format!("hostname {host}\n!\n");
        for b in body {
            out += &b;
        }
        for r in routes {
            out += &format!("ip route {r}\n");
        }
        out += "end\n\n";
    };
    dev("isp-edge", vec![routed("GigabitEthernet0/0", "to fw1 Gi0/0", "203.0.113.1", m30), iface("GigabitEthernet0/1", "to br1 Gi0/0", &[]), iface("GigabitEthernet0/3", "to br2 Gi0/0", &[]), iface("GigabitEthernet0/4", "to br3 Gi0/0", &[])], &["10.0.0.0 255.0.0.0 203.0.113.2", "0.0.0.0 0.0.0.0 203.0.113.254"]);
    dev("fw1", vec![routed("GigabitEthernet0/0", "to isp-edge Gi0/0", "203.0.113.2", m30), routed("GigabitEthernet0/1", "to core1 Te1/0/10", "10.0.10.2", m30), routed("GigabitEthernet0/2", "to core2 Te1/0/10", "10.0.11.2", m30)], &["10.0.0.0 255.0.0.0 10.0.10.1", "0.0.0.0 0.0.0.0 203.0.113.1"]);
    dev(
        "core1",
        vec![
            routed("TenGigabitEthernet1/0/10", "to fw1 Gi0/1", "10.0.10.1", m30),
            routed("TenGigabitEthernet1/0/1", "to dist1 Te1/0/1", "10.0.1.1", m30),
            routed("TenGigabitEthernet1/0/2", "to dist2 Te1/0/1", "10.0.3.1", m30),
            routed("TenGigabitEthernet1/0/3", "to dist3 Te1/0/1", "10.0.5.1", m30),
            routed("HundredGigE1/0/1", "to core2 Hu1/0/1", "10.0.9.1", m30),
            iface("TenGigabitEthernet1/0/20", "to dc-sw1 Te1/0/1", &["switchport mode trunk"]),
            iface("TenGigabitEthernet1/0/21", "to dc-sw2 Te1/0/1", &["switchport mode trunk"]),
        ],
        &["10.10.1.0 255.255.255.0 10.0.1.2", "10.10.2.0 255.255.255.0 10.0.3.2", "10.20.3.0 255.255.255.0 10.0.5.2", "10.20.4.0 255.255.255.0 10.0.9.2", "0.0.0.0 0.0.0.0 10.0.10.2"],
    );
    dev(
        "core2",
        vec![
            routed("TenGigabitEthernet1/0/10", "to fw1 Gi0/2", "10.0.11.1", m30),
            routed("TenGigabitEthernet1/0/1", "to dist1 Te1/0/2", "10.0.2.1", m30),
            routed("TenGigabitEthernet1/0/2", "to dist2 Te1/0/2", "10.0.4.1", m30),
            routed("TenGigabitEthernet1/0/3", "to dist3 Te1/0/2", "10.0.6.1", m30),
            routed("TenGigabitEthernet1/0/4", "to dist4 Te1/0/1", "10.0.8.1", m30),
            routed("HundredGigE1/0/1", "to core1 Hu1/0/1", "10.0.9.2", m30),
            iface("TenGigabitEthernet1/0/20", "to dc-sw1 Te1/0/2", &["switchport mode trunk"]),
        ],
        &["10.10.1.0 255.255.255.0 10.0.2.2", "10.10.2.0 255.255.255.0 10.0.4.2", "10.20.3.0 255.255.255.0 10.0.6.2", "10.20.4.0 255.255.255.0 10.0.8.2", "0.0.0.0 0.0.0.0 10.0.11.2"],
    );
    // Distribution: user subnets, uplinks, and a trunk to each access switch it serves.
    struct Dist<'a> {
        name: &'a str,
        svi: &'a str,
        /// (address, description) of the first uplink and, if it has one, the second.
        up1: (&'a str, &'a str),
        up2: Option<(&'a str, &'a str)>,
        gateway: &'a str,
        building: &'a str,
    }
    let dists = [
        Dist { name: "dist1", svi: "10.10.1.1", up1: ("10.0.1.2", "to core1 Te1/0/1"), up2: Some(("10.0.2.2", "to core2 Te1/0/1")), gateway: "10.0.1.1", building: "a" },
        Dist { name: "dist2", svi: "10.10.2.1", up1: ("10.0.3.2", "to core1 Te1/0/2"), up2: Some(("10.0.4.2", "to core2 Te1/0/2")), gateway: "10.0.3.1", building: "a" },
        Dist { name: "dist3", svi: "10.20.3.1", up1: ("10.0.5.2", "to core1 Te1/0/3"), up2: Some(("10.0.6.2", "to core2 Te1/0/3")), gateway: "10.0.5.1", building: "b" },
        Dist { name: "dist4", svi: "10.20.4.1", up1: ("10.0.8.2", "to core2 Te1/0/4"), up2: None, gateway: "10.0.8.1", building: "b" },
    ];
    for d in dists {
        let mut body = vec![iface("Vlan10", "users", &[&format!("ip address {} {m24}", d.svi)]), routed("TenGigabitEthernet1/0/1", d.up1.1, d.up1.0, m30)];
        if let Some((ip, desc)) = d.up2 {
            body.push(routed("TenGigabitEthernet1/0/2", desc, ip, m30));
        }
        let first = d.name == "dist1" || d.name == "dist3";
        for n in 1..=4 {
            body.push(iface(&format!("GigabitEthernet1/0/{n}"), &format!("to acc-{}{n} Gi1/0/{}", d.building, if first { 48 } else { 47 }), &["switchport mode trunk"]));
        }
        dev(d.name, body, &[&format!("0.0.0.0 0.0.0.0 {}", d.gateway)]);
    }
    // Access switches: two trunk uplinks, ports 1-4 access (printers, phones, PCs).
    for (tag, d1, d2) in [("a", "dist1", "dist2"), ("b", "dist3", "dist4")] {
        for n in 1..=6u32 {
            let name = format!("acc-{tag}{n}");
            let mut body = vec![iface("GigabitEthernet1/0/48", &format!("to {d1} Gi1/0/{n}"), &["switchport mode trunk"]), iface("GigabitEthernet1/0/47", &format!("to {d2} Gi1/0/{n}"), &["switchport mode trunk"])];
            for (port, what) in [(1, "printer-1"), (2, "phone-lab"), (3, "pc-front-desk"), (4, "badge-reader")] {
                body.push(iface(&format!("GigabitEthernet1/0/{port}"), &format!("{what}-{tag}{n}"), &["switchport mode access", "switchport access vlan 10"]));
            }
            // The management address of each access switch, on a routed management interface.
            body.push(iface("Vlan1", "management", &[&format!("ip address 10.255.0.{} {m24}", if tag == "a" { 100 + n } else { 120 + n })]));
            dev(&name, body, &[]);
        }
    }
    // Data center and lab switches.
    dev("dc-sw1", vec![iface("TenGigabitEthernet1/0/1", "to core1 Te1/0/20", &["switchport mode trunk"]), iface("TenGigabitEthernet1/0/2", "to core2 Te1/0/20", &["switchport mode trunk"]), iface("Vlan1", "management", &[&format!("ip address 10.255.0.21 {m24}")])], &[]);
    dev("dc-sw2", vec![iface("TenGigabitEthernet1/0/1", "to core1 Te1/0/21", &["switchport mode trunk"]), iface("Vlan1", "management", &[&format!("ip address 10.255.0.22 {m24}")])], &[]);
    dev("lab-sw1", vec![iface("GigabitEthernet1/0/1", "to lab-sw2 Gi1/0/1", &["switchport mode trunk"]), iface("GigabitEthernet1/0/2", "test-pc-1", &["switchport mode access", "switchport access vlan 10"])], &[]);
    dev("lab-sw2", vec![iface("GigabitEthernet1/0/1", "to lab-sw1 Gi1/0/1", &["switchport mode trunk"]), iface("GigabitEthernet1/0/2", "test-pc-2", &["switchport mode access", "switchport access vlan 10"])], &[]);
    // Branch routers on the WAN.
    for (name, wan_ip, lan, hub) in [("br1", "198.51.100.2", "10.255.1.1", "198.51.100.1"), ("br2", "198.51.100.6", "10.255.2.1", "198.51.100.5"), ("br3", "198.51.100.10", "10.255.3.1", "198.51.100.9")] {
        dev(name, vec![routed("GigabitEthernet0/0", "to isp-edge", wan_ip, m30), routed("GigabitEthernet0/2", "lan", lan, m24)], &[&format!("0.0.0.0 0.0.0.0 {hub}")]);
    }
    out
}

/// What `show cdp neighbors detail` on core1 (and on acc-a1) might say today: dist1, dist2 and dist3 are as drawn, dist4 is not a neighbor of core1 (and so is not
/// listed), the firewall is on a different port than drawn, and a switch that is not in the drawing is plugged in.
pub fn example_neighbors() -> String {
    let nb = |dev: &str, local: &str, remote: &str, ip: &str, plat: &str| format!("-------------------------\nDevice ID: {dev}\nIP address: {ip}\nPlatform: cisco {plat},  Capabilities: Switch IGMP\nInterface: {local},  Port ID (outgoing port): {remote}\n\n");
    let mut s = String::from("core1#show cdp neighbors detail\n");
    s += &nb("dist1", "TenGigabitEthernet1/0/1", "TenGigabitEthernet1/0/1", "10.255.0.11", "C9300-48P");
    s += &nb("dist2", "TenGigabitEthernet1/0/2", "TenGigabitEthernet1/0/1", "10.255.0.12", "C9300-48P");
    s += &nb("dist3", "TenGigabitEthernet1/0/3", "TenGigabitEthernet1/0/1", "10.255.0.13", "C9300-48P");
    s += &nb("fw1", "TenGigabitEthernet1/0/11", "GigabitEthernet0/1", "10.255.0.5", "FortiGate-100F");
    s += &nb("rogue-sw", "TenGigabitEthernet1/0/30", "GigabitEthernet1/0/1", "10.255.0.99", "C2960X-24");
    // And acc-a1: its two uplinks and the printer, phone, PC and badge reader on its access ports (what the access-port filter is for).
    s += "\nacc-a1#show cdp neighbors detail\n";
    s += &nb("dist1", "GigabitEthernet1/0/48", "GigabitEthernet1/0/1", "10.255.0.11", "C9300-48P");
    s += &nb("dist2", "GigabitEthernet1/0/47", "GigabitEthernet1/0/1", "10.255.0.12", "C9300-48P");
    for (dev, port, ip, plat) in [("printer-1-a1", "GigabitEthernet1/0/1", "10.10.1.201", "HP-LaserJet"), ("phone-lab-a1", "GigabitEthernet1/0/2", "10.10.1.202", "IP-Phone"), ("pc-front-desk-a1", "GigabitEthernet1/0/3", "10.10.1.203", "Workstation"), ("badge-reader-a1", "GigabitEthernet1/0/4", "10.10.1.204", "Reader")] {
        s += &nb(dev, port, "eth0", ip, plat);
    }
    s
}

#[cfg(test)]
pub const README: &str = "Crosspatch example network
============================

A made-up network of 27 devices for trying the app without pulling configs from real switches.

Files in this folder
  example-network.vsdx / .diagram   the drawing (four pages): open it from the File tab, or use File > From Template > Demo Templates > Example network.
  example-configs.txt               the running configs of every device: paste into Network > From Config.
  example-neighbors.txt             show cdp neighbors detail from core1 and acc-a1: paste into Network > From Neighbors.
  (No files needed: the From Neighbors and From Config windows have a \"Try the example network\" button that fills both boxes.)

Things to try (Network tab unless said otherwise)
  Find Weak Points        finds dist4 and dc-sw2 (one uplink), acc-a5 and acc-b5 (one uplink), the lab island, a port used twice (dist3 Gi1/0/10).
  Trace Path              select acc-a1 and core1 (they are on different pages: the path goes through dist1 onto the core page).
                          Choose Path logic: Spanning tree to see the tree path (gray lines are blocked links); right-click a device > Device tools > Network devices > Set as spanning tree root to pick the root bridge.
  VLAN view               Network > Network Views > VLAN view on the first page: boxes for VLAN 10 Users, 20 Voice, 30 Servers and 40 Storage (the data center switches are only in 30 and 40).
                          To give your own switch its VLANs: right-click it > Device tools > Network devices > Add VLAN table and paste show vlan brief.
  Same device on two pages   the switches drawn on more than one page (dist1 to dist4, isp-edge) carry the same address on every page and count as one device;\n                          dist4 is planted with a different address on the Building B page: any check starts with an amber \"Check:\" line about it.\n                          To see the question, clear the IP address of one copy of dist1 and run Trace Path: it asks whether it is the same device (Yes copies the address, No makes them separate devices).
  Failure Test            select dist1 or core1 and see who loses the way to the internet.
  Resilience Map          page 1: Three tier; page 2 and 3: Three tier; page 4: Hub and spoke (br1 is bundled, br2 has one link, br3 has two unbundled links).
  IP Planner              range 10.0.0.0/16, block /24: the next free subnets after the ones the drawing uses.
  Config Lines            pick a device to get interface and description lines from the port names on its lines.
  From Config             paste example-configs.txt; tick \"Leave out access ports\" and/or type 1/1/* in \"Only ports like\" to focus on the links between switches.
  Routed trace            Trace Path > Path logic: Routed (routing tables) between dist1 and dist4: the core and distribution switches carry a Routing table, so it follows them (the mgmt network 10.255.0.0/24 is shared, so the packet goes straight over the cores).
  Reachability            with example-configs.txt pasted in From Config: from 10.10.1.50 to 10.20.4.20 (dist1 to dist4 through the cores, both ways);
                          from 10.10.1.50 to 8.8.8.8 stops at isp-edge (its next hop, 203.0.113.254, is not in the configs: the answer is \"cannot be decided\").
  Drift Check             with example-neighbors.txt pasted in From Neighbors: it reports the firewall on another port, rogue-sw (on the network, not drawn),
                          and a long list of drawn devices it was not given output about (only core1 and acc-a1 were pasted).
  Leave out access ports  in From Neighbors with both example texts in the boxes: tick \"Leave out access ports\" and the printer, phone, PC and badge reader
                          on acc-a1 disappear; \"Only ports like 1/1/*\" keeps only the uplink-module ports.
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_has_27_devices_on_four_pages_with_the_planted_mistakes_found() {
        let doc = example_network();
        assert_eq!(doc.pages.len(), 4);
        let net = crate::netcheck::Net::build(&doc, None);
        assert_eq!(net.device_count(), 27, "devices across all pages (shared ones counted once)");
        // Devices drawn on several pages carry the same address everywhere, so nothing is asked; the one planted exception is warned about.
        assert!(net.ip_offers.is_empty(), "{:?}", net.ip_offers);
        assert_eq!(net.warnings.len(), 1, "{:?}", net.warnings);
        assert!(net.warnings[0].contains("dist4") && net.warnings[0].contains("different IP addresses"), "{:?}", net.warnings);
        // Every page says which page it is in the footer.
        assert!(doc.pages.iter().all(|p| p.header_footer.footer.iter().any(|f| f.contains("{page}"))), "{:?}", doc.pages[0].header_footer.footer);
        let (found, _) = crate::netcheck::weak_findings(&net, 0);
        let text: Vec<&str> = found.iter().map(|f| f.text.as_str()).collect();
        for want in ["dist4", "dc-sw2", "acc-a5", "acc-b5", "lab-sw1", "dist3 uses port Gi1/0/10"] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        // The trace across pages from page 2 up to the core on page 1.
        let (a, c) = (net.find_by_name("acc-a1").unwrap(), net.find_by_name("core1").unwrap());
        assert_eq!(crate::netcheck::trace_path(&net, &doc, a, c, true).map(|t| t.hops.len()), Some(2));
        // The hub-and-spoke page and the three-tier pages are judged for their design.
        let hub = crate::resilience::analyze(&crate::netcheck::Net::build(&doc, Some(3)), crate::resilience::Design::HubSpoke, 3);
        let level = |n: &str| hub.scores.iter().find(|s| s.name == n).unwrap().level;
        assert_eq!((level("br1"), level("br2"), level("br3")), (crate::resilience::Level::Green, crate::resilience::Level::Red, crate::resilience::Level::Amber));
        // Saves as Visio and comes back whole.
        let path = std::env::temp_dir().join("ds_example.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        assert_eq!(crate::vsdx_read::read(&path).unwrap().doc.pages.len(), 4);
    }

    #[test]
    fn what_a_device_needs_to_reach_the_way_out_is_worked_out_from_the_lines() {
        let doc = example_network();
        let net = crate::netcheck::Net::build(&doc, None);
        let up = crate::netcheck::upstream(&net, &doc);
        assert_eq!(up.exit, ["isp-edge"], "the firewall is a different kind of device, so it is not a way out of its own");
        let has = |a: &str, b: &str| up.needs.iter().any(|(x, y)| x == a && y == b);
        // A single uplink is a need; two ways up are not; the nearest device on the way is named, not everything above it.
        assert!(has("acc-a5", "dist1"), "{:?}", up.needs);
        assert!(has("dc-sw2", "core1"));
        assert!(!has("dist4", "core2"), "dist4 has one uplink of its own, but the access switches below it reach dist3 too");
        assert!(has("core1", "fw1") && has("fw1", "isp-edge"));
        assert!(has("acc-a1", "fw1") && !has("acc-a1", "dist1") && !has("acc-a1", "isp-edge"));
        // The island is joined to nothing, so it needs nothing (and is needed by nothing).
        assert!(!up.needs.iter().any(|(a, b)| a.starts_with("lab-sw") || b.starts_with("lab-sw")), "{:?}", up.needs);
    }

    #[test]
    fn the_example_configs_give_the_reachability_answers_the_readme_promises() {
        use crate::reachability::{Outcome, read, trace};
        let devs = read(&example_configs());
        assert_eq!(devs.len(), 27, "every device of the drawing has a config");
        let ip = |s: &str| s.parse::<std::net::Ipv4Addr>().unwrap();
        let p = trace(&devs, ip("10.10.1.50"), ip("10.20.4.20"));
        assert_eq!((p.outcome, p.hops), (Outcome::Reached, vec!["dist1".to_string(), "core1".to_string(), "core2".to_string(), "dist4".to_string()]));
        assert_eq!(trace(&devs, ip("10.20.4.20"), ip("10.10.1.50")).outcome, Outcome::Reached, "and back");
        let out = trace(&devs, ip("10.10.1.50"), ip("8.8.8.8"));
        assert_eq!(out.outcome, Outcome::Unknown);
        assert!(out.why.contains("203.0.113.254"), "{}", out.why);
    }

    #[test]
    fn the_example_configs_and_neighbors_draw_a_network_and_the_filters_keep_the_switch_links() {
        let topo = crate::topology::parse_both(&example_neighbors(), &example_configs(), "core1");
        assert!(topo.devices.len() >= 27, "{} devices", topo.devices.len());
        let mut filtered = crate::topology::parse_both(&example_neighbors(), &example_configs(), "core1");
        let all = filtered.links.len();
        assert!(filtered.devices.iter().any(|d| d.name.starts_with("printer-")), "the printer shows up before the filter");
        crate::topology::apply_port_filter(&mut filtered, true, "");
        assert!(filtered.links.len() < all, "the printers, phones and badge readers go: {} of {all} links left", filtered.links.len());
        assert!(!filtered.devices.iter().any(|d| d.name.starts_with("printer-") || d.name.starts_with("phone-") || d.name.starts_with("badge-")));
        assert!(filtered.devices.iter().any(|d| d.name == "dist1"));
        // "Only the uplink module" (1/1/*) leaves the 10G links between the core and distribution switches and nothing on 1/0/x.
        let mut uplinks = crate::topology::parse_both(&example_neighbors(), &example_configs(), "core1");
        crate::topology::apply_port_filter(&mut uplinks, false, "1/1/*");
        assert!(uplinks.links.iter().all(|l| l.a_port.is_empty() || l.a_port.contains("1/1/")), "{:?}", uplinks.links.iter().map(|l| &l.a_port).collect::<Vec<_>>());
        // The drift check against the neighbor text: rogue-sw is on the network, not in the drawing.
        let net = crate::netcheck::Net::build(&example_network(), None);
        let drift: Vec<String> = crate::netplan::drift(&net, &topo).into_iter().map(|d| d.1).collect();
        assert!(drift.iter().any(|t| t.contains("rogue-sw is on the network but not in the drawing")), "{drift:?}");
    }

    /// Writes the example files into `examples/` (run by hand: `cargo test make_example_files -- --ignored`).
    #[test]
    #[ignore = "writes the example files into the examples folder"]
    fn make_example_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        std::fs::create_dir_all(&dir).unwrap();
        let doc = example_network();
        crate::vsdx_write::write(&doc, &dir.join("example-network.vsdx")).unwrap();
        std::fs::write(dir.join("example-network.diagram"), serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        std::fs::write(dir.join("example-configs.txt"), example_configs()).unwrap();
        std::fs::write(dir.join("example-neighbors.txt"), example_neighbors()).unwrap();
        std::fs::write(dir.join("README-example.txt"), README).unwrap();
    }
}
