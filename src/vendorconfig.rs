// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Configs from other vendors for From Config: Arista EOS, Aruba (AOS-CX and the older ArubaOS-Switch), Juniper Junos (the `set` form and the braces
//! form), MikroTik RouterOS, FortiGate and FortiSwitch (FortiOS). Each is turned into the Cisco-style text the From Config reader already understands
//! (hostname, VLANs, interfaces with description, address, trunk or access settings, speed and static routes), so the links between devices, the VLAN
//! and IP views, the drift check and Reachability all work on them without knowing which vendor a device is.
//!
//! The reader never fails: a line it does not understand is skipped, and text that is not one of these vendors goes through unchanged (Cisco IOS,
//! IOS-XE, NX-OS and ASA are read directly). Several devices pasted together are told apart by the headers each vendor's export starts with.
//!
//! What is read, per vendor, is what a running configuration states: names, descriptions, addresses, VLANs, access and trunk ports, port-channel
//! membership where the vendor numbers its channels, speed set by hand, and static routes. What a config does not say (what a port negotiated, what
//! is plugged in) is not guessed.

use std::collections::BTreeMap;

/// One interface, in the terms the reader knows.
#[derive(Default, Clone)]
struct If {
    name: String,
    description: String,
    /// "10.0.0.1/24"
    addrs: Vec<String>,
    /// "access" or "trunk"
    mode: Option<&'static str>,
    access: Option<u16>,
    native: Option<u16>,
    allowed: Option<String>,
    tag: Option<u16>,
    channel: Option<u32>,
    shutdown: bool,
    speed: Option<u32>,
    duplex: Option<&'static str>,
    routed: bool,
}

/// One device, ready to be written out as Cisco-style text.
#[derive(Default)]
struct Dev {
    host: String,
    firewall: bool,
    vlans: BTreeMap<u16, String>,
    ifaces: Vec<If>,
    /// Where each interface is in `ifaces`, by name (so a very large config is read in one pass, not by scanning).
    index: std::collections::HashMap<String, usize>,
    /// ("10.1.0.0/16", "10.0.0.2")
    routes: Vec<(String, String)>,
}

impl Dev {
    fn iface(&mut self, name: &str) -> &mut If {
        let at = match self.index.get(name) {
            Some(i) => *i,
            // Past the limit, further interfaces are gathered on the last one instead of added (the Cisco-style reader has the same limit).
            None if self.ifaces.len() >= crate::runconfig::MAX_INTERFACES => self.ifaces.len() - 1,
            None => {
                self.ifaces.push(If { name: name.to_string(), ..Default::default() });
                self.index.insert(name.to_string(), self.ifaces.len() - 1);
                self.ifaces.len() - 1
            }
        };
        &mut self.ifaces[at]
    }

    fn is_empty(&self) -> bool {
        self.host.is_empty() && self.ifaces.is_empty() && self.vlans.is_empty()
    }

    /// The Cisco-style text for this device.
    fn render(&self) -> String {
        let mut o = String::new();
        if self.firewall {
            o += "!crosspatch firewall\n";
        }
        if !self.host.is_empty() {
            o += &format!("hostname {}\n", self.host);
        }
        for (id, name) in &self.vlans {
            o += &format!("vlan {id}\n");
            if !name.is_empty() {
                o += &format!(" name {name}\n");
            }
        }
        for i in &self.ifaces {
            o += &format!("interface {}\n", i.name);
            if !i.description.is_empty() {
                o += &format!(" description {}\n", i.description);
            }
            if i.routed {
                o += " no switchport\n";
            }
            for a in &i.addrs {
                o += &format!(" ip address {a}\n");
            }
            if let Some(m) = i.mode {
                o += &format!(" switchport mode {m}\n");
            }
            if let Some(v) = i.access {
                o += &format!(" switchport access vlan {v}\n");
            }
            if let Some(v) = i.native {
                o += &format!(" switchport trunk native vlan {v}\n");
            }
            if let Some(l) = &i.allowed {
                o += &format!(" switchport trunk allowed vlan {l}\n");
            }
            if let Some(v) = i.tag {
                o += &format!(" encapsulation dot1Q {v}\n");
            }
            if let Some(c) = i.channel {
                o += &format!(" channel-group {c} mode active\n");
            }
            if let Some(s) = i.speed {
                o += &format!(" speed {s}\n");
            }
            if let Some(d) = i.duplex {
                o += &format!(" duplex {d}\n");
            }
            if i.shutdown {
                o += " shutdown\n";
            }
        }
        for (net, gw) in &self.routes {
            o += &format!("ip route {net} {gw}\n");
        }
        o + "end\n"
    }
}

// ---- helpers ----------------------------------------------------------------------------------------------------------------------------------

/// Words of a line, with "double quoted words" kept whole and the quotes taken off.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn vlan_id(s: &str) -> Option<u16> {
    crate::limits::vlan_from_text(s)
}

/// "255.255.255.0" as a prefix length.
fn mask_len(mask: &str) -> Option<u8> {
    let m: std::net::Ipv4Addr = mask.parse().ok()?;
    let b = u32::from(m);
    (b.leading_ones() == b.count_ones()).then_some(b.count_ones() as u8)
}

/// "10.0.0.1" and "255.255.255.0" as "10.0.0.1/24".
fn cidr(addr: &str, mask: &str) -> Option<String> {
    addr.parse::<std::net::Ipv4Addr>().ok()?;
    Some(format!("{addr}/{}", mask_len(mask)?))
}

/// A speed in Mbit/s from the ways the vendors write it: 1000, "10g", "1Gbps", "10000full", "1000full".
fn speed_mbps(s: &str) -> Option<u32> {
    let l = s.to_lowercase();
    let l = l.trim_end_matches("full").trim_end_matches("half").trim_end_matches("-duplex");
    let l = l.trim_end_matches("bps");
    if let Some(g) = l.strip_suffix('g') {
        return g.parse::<u32>().ok().map(|n| n.saturating_mul(1000)).filter(|n| *n > 0);
    }
    if let Some(m) = l.strip_suffix('m') {
        return m.parse::<u32>().ok().filter(|n| *n > 0);
    }
    l.parse::<u32>().ok().filter(|n| *n > 0)
}

fn duplex_of(s: &str) -> Option<&'static str> {
    let l = s.to_lowercase();
    if l.contains("full") {
        Some("full")
    } else if l.contains("half") {
        Some("half")
    } else {
        None
    }
}

/// "10,20,30-40" or "10 20 30" as a trunk's allowed list text; None when nothing in it is a VLAN.
fn vlan_list(parts: &[String]) -> Option<String> {
    let mut out: Vec<String> = Vec::new();
    for p in parts.iter().flat_map(|p| p.split([',', ' '])) {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        if p == "all" {
            return Some("all".into());
        }
        let ok = match p.split_once('-') {
            Some((a, b)) => vlan_id(a).is_some() && vlan_id(b).is_some(),
            None => vlan_id(p).is_some(),
        };
        if ok {
            out.push(p.to_string());
        }
    }
    (!out.is_empty()).then(|| out.join(","))
}

/// Lines with a trailing "\" joined to the next one (how RouterOS wraps long lines).
fn join_continued(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut carry = String::new();
    for line in text.lines() {
        let t = line.trim_end();
        if let Some(head) = t.strip_suffix('\\') {
            carry.push_str(head.trim());
            carry.push(' ');
            continue;
        }
        if carry.is_empty() {
            out.push(t.to_string());
        } else {
            carry.push_str(t.trim_start());
            out.push(std::mem::take(&mut carry));
        }
    }
    if !carry.is_empty() {
        out.push(carry);
    }
    out
}

// ---- recognizing a vendor ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    /// Cisco-style text (IOS, IOS-XE, NX-OS, ASA, and Arista EOS, which is the same language): read as it is.
    Cisco,
    ArubaCx,
    ArubaOsSwitch,
    Juniper,
    MikroTik,
    FortiGate,
    FortiSwitch,
}

/// Which vendor's language a piece of text is written in.
pub fn detect(text: &str) -> Vendor {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let has = |f: &dyn Fn(&str) -> bool| lines.iter().any(|l| f(l));
    // FortiOS: "config system ..." blocks closed by "end".
    if has(&|l| l.starts_with("config system ") || l.starts_with("config switch ") || l.starts_with("config firewall ") || l.starts_with("#config-version=")) {
        let switch = has(&|l| l.starts_with("config switch interface") || l.starts_with("config switch vlan") || l.starts_with("config switch trunk") || l.starts_with("#config-version=FS"));
        let gate = has(&|l| l.starts_with("config firewall ") || l.starts_with("config vpn ") || l.starts_with("config router static") || l.starts_with("#config-version=FG") || l.contains("set vdom"));
        if switch && !gate {
            return Vendor::FortiSwitch;
        }
        return Vendor::FortiGate;
    }
    if has(&|l| l.starts_with("/interface") || l.starts_with("/ip address") || l.starts_with("/system identity") || l.contains("by RouterOS")) {
        return Vendor::MikroTik;
    }
    if has(&|l| l.starts_with("set interfaces ") || l.starts_with("set system host-name") || l.starts_with("set vlans ") || l.starts_with("set routing-options"))
        || (has(&|l| l == "interfaces {" || l.starts_with("system {") || l.starts_with("host-name ")) && has(&|l| l.contains("family inet") || l.starts_with("unit ") || l.starts_with("host-name ")))
    {
        return Vendor::Juniper;
    }
    if has(&|l| l.starts_with("!Version ArubaOS-CX") || l.starts_with("interface lag ") || l.starts_with("vlan access ") || l.starts_with("vlan trunk allowed ") || l.starts_with("vlan trunk native ")) {
        return Vendor::ArubaCx;
    }
    if has(&|l| l.starts_with("; J") && l.contains("Configuration Editor")) || (has(&|l| l.starts_with("untagged ") || l.starts_with("tagged ")) && has(&|l| l.starts_with("vlan "))) {
        return Vendor::ArubaOsSwitch;
    }
    Vendor::Cisco
}

// ---- Aruba AOS-CX -----------------------------------------------------------------------------------------------------------------------------

fn aruba_cx(text: &str) -> Dev {
    let mut d = Dev::default();
    enum In {
        None,
        Vlan(u16),
        Iface(String),
    }
    let mut cur = In::None;
    for raw in text.lines() {
        let line = raw.trim_end();
        let t = line.trim();
        if t.is_empty() || t.starts_with('!') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        let w = words(t);
        if !indented {
            cur = In::None;
            match w[0].as_str() {
                "hostname" if w.len() > 1 => d.host = w[1].clone(),
                "vlan" if w.len() > 1 => {
                    if let Some(id) = vlan_id(&w[1]) {
                        d.vlans.entry(id).or_default();
                        cur = In::Vlan(id);
                    }
                }
                "interface" if w.len() > 1 => {
                    let name = match w[1].as_str() {
                        "lag" if w.len() > 2 => format!("Port-channel{}", w[2]),
                        "vlan" if w.len() > 2 => format!("Vlan{}", w[2]),
                        "loopback" if w.len() > 2 => format!("Loopback{}", w[2]),
                        other => other.to_string(),
                    };
                    d.iface(&name);
                    cur = In::Iface(name);
                }
                "ip" if w.len() > 3 && w[1] == "route" => d.routes.push((w[2].clone(), w[3].clone())),
                _ => {}
            }
            continue;
        }
        match &cur {
            In::Vlan(id) => {
                if w[0] == "name" && w.len() > 1 {
                    d.vlans.insert(*id, w[1].clone());
                }
            }
            In::Iface(name) => {
                let f = d.iface(name);
                let l = t.to_lowercase();
                if w[0] == "description" {
                    f.description = w[1..].join(" ");
                } else if l == "shutdown" {
                    f.shutdown = true;
                } else if l == "no shutdown" {
                    f.shutdown = false;
                } else if w[0] == "ip" && w.len() > 2 && w[1] == "address" {
                    f.addrs.push(w[2].clone());
                } else if l.starts_with("vlan access ") {
                    f.mode = Some("access");
                    f.access = w.get(2).and_then(|v| vlan_id(v));
                } else if l.starts_with("vlan trunk native ") && w.len() > 3 && w[3] != "tag" {
                    f.mode = Some("trunk");
                    f.native = vlan_id(&w[3]);
                } else if l.starts_with("vlan trunk allowed ") {
                    f.mode = Some("trunk");
                    f.allowed = vlan_list(&w[3..]);
                } else if w[0] == "lag" && w.len() > 1 {
                    f.channel = w[1].parse().ok();
                } else if w[0] == "speed" && w.len() > 1 {
                    f.speed = speed_mbps(&w[1]);
                }
            }
            In::None => {}
        }
    }
    // An interface with an address and no switching settings is a routed port.
    for f in &mut d.ifaces {
        if !f.addrs.is_empty() && f.mode.is_none() && !f.name.starts_with("Vlan") && !f.name.starts_with("Loopback") {
            f.routed = true;
        }
    }
    d
}

// ---- ArubaOS-Switch (the older ProCurve style) ------------------------------------------------------------------------------------------------

/// "1-4,A1-A3,7" as the port names in it.
fn port_list(spec: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.split_once('-') {
            Some((a, b)) => {
                let stem: String = a.chars().take_while(|c| c.is_alphabetic()).collect();
                let (Ok(x), Ok(y)) = (a[stem.len()..].parse::<u32>(), b.trim_start_matches(|c: char| c.is_alphabetic()).parse::<u32>()) else { continue };
                for n in x..=y.min(x.saturating_add(255)) {
                    out.push(format!("{stem}{n}"));
                }
            }
            None => out.push(part.to_string()),
        }
    }
    out
}

fn aruba_os_switch(text: &str) -> Dev {
    let mut d = Dev::default();
    let mut vlan: Option<u16> = None;
    let mut iface: Option<String> = None;
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with(';') {
            continue;
        }
        let w = words(t);
        let indented = raw.starts_with(' ') || raw.starts_with('\t');
        if !indented {
            vlan = None;
            iface = None;
            match w[0].as_str() {
                "hostname" if w.len() > 1 => d.host = w[1].clone(),
                "vlan" if w.len() > 1 => {
                    if let Some(id) = vlan_id(&w[1]) {
                        d.vlans.entry(id).or_default();
                        vlan = Some(id);
                    }
                }
                "interface" if w.len() > 1 => {
                    d.iface(&w[1]);
                    iface = Some(w[1].clone());
                }
                "ip" if w.len() > 3 && w[1] == "route" => d.routes.push((w[2].clone(), w[3].clone())),
                _ => {}
            }
            continue;
        }
        if let Some(id) = vlan {
            let rest = t.split_once(char::is_whitespace).map(|x| x.1).unwrap_or("").trim().to_string();
            match w[0].as_str() {
                "name" => {
                    d.vlans.insert(id, w.get(1).cloned().unwrap_or_default());
                }
                "untagged" => {
                    for p in port_list(&rest) {
                        let f = d.iface(&p);
                        f.mode = Some("access");
                        f.access = Some(id);
                    }
                }
                "tagged" => {
                    for p in port_list(&rest) {
                        let f = d.iface(&p);
                        f.mode = Some("trunk");
                        let list = format!("{}{id}", f.allowed.as_ref().map(|a| format!("{a},")).unwrap_or_default());
                        f.allowed = Some(list);
                    }
                }
                "ip" if w.len() > 2 && w[1] == "address" => {
                    let a = match (w.get(2), w.get(3)) {
                        (Some(a), Some(m)) => cidr(a, m),
                        (Some(a), None) if a.contains('/') => Some(a.clone()),
                        _ => None,
                    };
                    if let Some(a) = a {
                        d.iface(&format!("Vlan{id}")).addrs.push(a);
                    }
                }
                _ => {}
            }
        } else if let Some(name) = &iface {
            let f = d.iface(name);
            match w[0].as_str() {
                "name" => f.description = w[1..].join(" "),
                "disable" => f.shutdown = true,
                "speed-duplex" if w.len() > 1 => {
                    f.speed = speed_mbps(&w[1]);
                    f.duplex = duplex_of(&w[1]);
                }
                _ => {}
            }
        }
    }
    // A port that is untagged in one VLAN and tagged in others is a trunk with a native VLAN.
    for f in &mut d.ifaces {
        if f.mode == Some("trunk")
            && let Some(a) = f.access.take()
        {
            f.native = Some(a);
        }
    }
    d
}

// ---- Juniper Junos ----------------------------------------------------------------------------------------------------------------------------

/// A Junos config as `set` paths, whichever way it was written: `set a b c` lines, or the braces form ("a { b c; }") flattened the way
/// `show | display set` does it. A "[ a b ]" list becomes one path per word.
fn junos_paths(text: &str) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut stack: Vec<Vec<String>> = Vec::new();
    let mut in_comment = false;
    for raw in text.lines() {
        let t = raw.trim();
        if in_comment {
            if t.contains("*/") {
                in_comment = false;
            }
            continue;
        }
        if t.starts_with("/*") {
            in_comment = !t.contains("*/");
            continue;
        }
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("set ") {
            let w = words(rest);
            // "... members [ 10 20 ]" in the set form is one path per member, as in the braces form.
            if let (Some(open), Some(close)) = (w.iter().position(|x| x == "["), w.iter().position(|x| x == "]"))
                && open < close
            {
                for item in &w[open + 1..close] {
                    let mut p: Vec<String> = w[..open].to_vec();
                    p.push(item.clone());
                    out.push(p);
                }
                continue;
            }
            if !w.is_empty() {
                out.push(w);
            }
            continue;
        }
        if t.starts_with("deactivate ") || t.starts_with("delete ") || (t.starts_with("version ") && t.ends_with(';')) {
            continue;
        }
        let t = t.strip_prefix("inactive: ").unwrap_or(t);
        if t == "}" {
            stack.pop();
            continue;
        }
        if let Some(head) = t.strip_suffix('{') {
            stack.push(words(head.trim()));
            continue;
        }
        let w = words(t.trim_end_matches(';').trim());
        if w.is_empty() {
            continue;
        }
        let base: Vec<String> = stack.iter().flatten().cloned().collect();
        // "members [ v10 v20 ]": one path per member.
        if let (Some(open), Some(close)) = (w.iter().position(|x| x == "["), w.iter().position(|x| x == "]"))
            && open < close
        {
            for item in &w[open + 1..close] {
                let mut p = base.clone();
                p.extend(w[..open].iter().cloned());
                p.push(item.clone());
                out.push(p);
            }
            continue;
        }
        let mut p = base;
        p.extend(w);
        out.push(p);
    }
    out
}

/// The port-channel number of a Junos aggregated Ethernet interface: the reader numbers channels from 1, and Junos from 0, so "ae0" is channel 1 ("ae12" is 13).
/// (The channel keeps its Junos name in its description, so the two can be matched up.) None for any other name.
fn ae_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("ae")?;
    let n: u32 = (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then(|| digits.parse().ok()).flatten()?;
    n.checked_add(1)
}

fn junos(text: &str) -> Dev {
    let paths = junos_paths(text);
    let mut d = Dev::default();
    // VLAN names to numbers.
    let mut by_name: BTreeMap<String, u16> = BTreeMap::new();
    for p in &paths {
        if p.len() >= 4
            && p[0] == "vlans"
            && p[2] == "vlan-id"
            && let Some(id) = vlan_id(&p[3])
        {
            by_name.insert(p[1].clone(), id);
            d.vlans.entry(id).or_insert_with(|| p[1].clone());
        }
    }
    let resolve = |s: &str| -> Option<String> {
        if s == "all" {
            return Some("all".into());
        }
        if let Some(id) = by_name.get(s) {
            return Some(id.to_string());
        }
        vlan_list(&[s.to_string()])
    };
    let mut members: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &paths {
        match p.first().map(String::as_str) {
            Some("system") if p.len() >= 3 && p[1] == "host-name" => d.host = p[2].clone(),
            Some("routing-options") if p.len() >= 6 && p[1] == "static" && p[2] == "route" && p[4] == "next-hop" => d.routes.push((p[3].clone(), p[5].clone())),
            Some("interfaces") if p.len() >= 3 => {
                // An aggregated Ethernet interface (ae0) is a port-channel: its own settings go on Port-channel0, and the interfaces that name it are its members.
                let phys = ae_number(&p[1]).map_or_else(|| p[1].clone(), |n| format!("Port-channel{n}"));
                let rest = &p[2..];
                match rest[0].as_str() {
                    "gigether-options" | "ether-options" if rest.len() >= 3 && rest[1] == "802.3ad" => {
                        if let Some(n) = ae_number(&rest[2]) {
                            d.iface(&phys).channel = Some(n);
                            d.iface(&format!("Port-channel{n}"));
                        }
                    }
                    "description" if rest.len() > 1 => d.iface(&phys).description = rest[1..].join(" "),
                    "disable" => d.iface(&phys).shutdown = true,
                    "speed" if rest.len() > 1 => d.iface(&phys).speed = speed_mbps(&rest[1]),
                    "link-mode" if rest.len() > 1 => d.iface(&phys).duplex = duplex_of(&rest[1]),
                    "native-vlan-id" if rest.len() > 1 => d.iface(&phys).native = vlan_id(&rest[1]),
                    "unit" if rest.len() >= 3 => {
                        let unit = rest[1].clone();
                        let body = &rest[2..];
                        // irb.N is the routed interface of VLAN N; other units sit on the physical interface (unit 0) or are tagged sub-interfaces.
                        let target = if phys == "irb" || phys == "vlan" {
                            format!("Vlan{unit}")
                        } else if unit == "0" {
                            phys.clone()
                        } else {
                            format!("{phys}.{unit}")
                        };
                        match body[0].as_str() {
                            "description" if body.len() > 1 => d.iface(&target).description = body[1..].join(" "),
                            "vlan-id" if body.len() > 1 => d.iface(&target).tag = vlan_id(&body[1]),
                            "family" if body.len() >= 4 && body[1] == "inet" && body[2] == "address" => {
                                let f = d.iface(&target);
                                f.addrs.push(body[3].clone());
                                if !target.starts_with("Vlan") && !phys.starts_with("lo") {
                                    f.routed = true;
                                }
                            }
                            "family" if body.len() >= 4 && body[1] == "ethernet-switching" => match body[2].as_str() {
                                "interface-mode" => d.iface(&target).mode = if body[3] == "trunk" { Some("trunk") } else { Some("access") },
                                "native-vlan-id" => d.iface(&target).native = vlan_id(&body[3]),
                                "vlan" if body.len() >= 5 && body[3] == "members" => members.entry(target.clone()).or_default().push(body[4].clone()),
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // A port-channel that was given no description of its own is known by the Junos name it came from.
    for f in d.ifaces.iter_mut().filter(|f| f.description.is_empty()) {
        if let Some(n) = f.name.strip_prefix("Port-channel").and_then(|n| n.parse::<u32>().ok()) {
            f.description = format!("ae{}", n.saturating_sub(1));
        }
    }
    for (name, list) in members {
        let items: Vec<String> = list.iter().filter_map(|m| resolve(m)).collect();
        let f = d.iface(&name);
        let trunk = f.mode == Some("trunk") || items.len() > 1 || items.first().is_some_and(|i| i.contains(['-', ',']) || i == "all");
        if trunk {
            f.mode = Some("trunk");
            f.allowed = vlan_list(&items);
        } else {
            f.mode = Some("access");
            f.access = items.first().and_then(|i| vlan_id(i));
        }
    }
    d
}

// ---- MikroTik RouterOS ------------------------------------------------------------------------------------------------------------------------

/// `key=value` words of a RouterOS line, with quoted values kept whole.
fn ros_args(line: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for w in words(line) {
        if let Some((k, v)) = w.split_once('=') {
            m.insert(k.to_string(), v.to_string());
        }
    }
    m
}

/// What a RouterOS export says that is gathered across sections before it can be applied.
#[derive(Default)]
struct Ros {
    d: Dev,
    /// RouterOS names to the names used here (a VLAN on a bridge is a routed VLAN interface, a VLAN on a port is a tagged sub-interface).
    alias: BTreeMap<String, String>,
    bridge_vlans: Vec<BTreeMap<String, String>>,
    ports: Vec<BTreeMap<String, String>>,
    addresses: Vec<BTreeMap<String, String>>,
}

impl Ros {
    fn name_of(&self, n: &str) -> String {
        self.alias.get(n).cloned().unwrap_or_else(|| n.to_string())
    }

    fn line(&mut self, section: &str, is_add: bool, a: &BTreeMap<String, String>) {
        match section {
            "/system identity" => {
                if let Some(n) = a.get("name") {
                    self.d.host = n.clone();
                }
            }
            "/interface ethernet" | "/interface bonding" | "/interface wireless" | "/interface bridge" => {
                let Some(name) = a.get("name").or_else(|| a.get("default-name")) else { return };
                if let (Some(def), Some(new)) = (a.get("default-name"), a.get("name")) {
                    self.alias.insert(def.clone(), new.clone());
                }
                let f = self.d.iface(name);
                if let Some(c) = a.get("comment") {
                    f.description = c.clone();
                }
                if a.get("disabled").is_some_and(|v| v == "yes") {
                    f.shutdown = true;
                }
                if let Some(s) = a.get("speed") {
                    f.speed = speed_mbps(s);
                }
            }
            "/interface vlan" if is_add => {
                if let (Some(name), Some(id), Some(parent)) = (a.get("name"), a.get("vlan-id").and_then(|v| vlan_id(v)), a.get("interface")) {
                    let emitted = if parent.starts_with("bridge") { format!("Vlan{id}") } else { format!("{parent}.{id}") };
                    self.alias.insert(name.clone(), emitted.clone());
                    let f = self.d.iface(&emitted);
                    if let Some(c) = a.get("comment") {
                        f.description = c.clone();
                    }
                    if !parent.starts_with("bridge") {
                        f.tag = Some(id);
                    }
                    self.d.vlans.entry(id).or_default();
                }
            }
            "/interface bridge port" if is_add => self.ports.push(a.clone()),
            "/interface bridge vlan" if is_add => self.bridge_vlans.push(a.clone()),
            "/ip address" if is_add => self.addresses.push(a.clone()),
            "/ip route" if is_add => {
                if let Some(gw) = a.get("gateway")
                    && a.get("disabled").is_none_or(|v| v != "yes")
                {
                    self.d.routes.push((a.get("dst-address").cloned().unwrap_or_else(|| "0.0.0.0/0".into()), gw.clone()));
                }
            }
            _ => {}
        }
    }
}

fn mikrotik(text: &str) -> Dev {
    let mut r = Ros::default();
    let mut section = String::new();
    for line in join_continued(text) {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if t.starts_with('/') {
            // "/interface ethernet" alone, or with a command after it ("/ip address add address=...").
            let (path, cmd) = match t.find(" add ").or_else(|| t.find(" set ")) {
                Some(at) => (&t[..at], t[at + 1..].trim()),
                None => (t, ""),
            };
            section = path.trim().to_string();
            if !cmd.is_empty() {
                r.line(&section, cmd.starts_with("add"), &ros_args(cmd));
            }
            continue;
        }
        let is_add = t.starts_with("add ") || t == "add";
        if is_add || t.starts_with("set ") {
            r.line(&section, is_add, &ros_args(t));
        }
    }
    let addresses = std::mem::take(&mut r.addresses);
    for a in addresses {
        if a.get("disabled").is_some_and(|v| v == "yes") {
            continue;
        }
        if let (Some(addr), Some(i)) = (a.get("address"), a.get("interface")) {
            let n = r.name_of(i);
            let f = r.d.iface(&n);
            f.addrs.push(addr.clone());
            if !n.starts_with("Vlan") && !n.contains('.') && !i.starts_with("bridge") && !i.starts_with("lo") {
                f.routed = true;
            }
        }
    }
    let ports = std::mem::take(&mut r.ports);
    for p in ports {
        if let Some(i) = p.get("interface") {
            let n = r.name_of(i);
            let f = r.d.iface(&n);
            if let Some(pvid) = p.get("pvid").and_then(|v| vlan_id(v)) {
                f.mode = Some("access");
                f.access = Some(pvid);
            }
        }
    }
    let bridge_vlans = std::mem::take(&mut r.bridge_vlans);
    for b in bridge_vlans {
        let ids = vlan_list(&[b.get("vlan-ids").cloned().unwrap_or_default()]);
        let tagged: Vec<String> = b.get("tagged").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default();
        let untagged: Vec<String> = b.get("untagged").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default();
        for port in tagged.iter().filter(|p| !p.is_empty() && !p.starts_with("bridge")) {
            let n = r.name_of(port);
            let f = r.d.iface(&n);
            f.mode = Some("trunk");
            if let Some(ids) = &ids {
                f.allowed = Some(match f.allowed.take() {
                    Some(a) => format!("{a},{ids}"),
                    None => ids.clone(),
                });
            }
        }
        for port in untagged.iter().filter(|p| !p.is_empty() && !p.starts_with("bridge")) {
            let n = r.name_of(port);
            let f = r.d.iface(&n);
            if f.access.is_none() {
                f.mode = Some("access");
                f.access = ids.as_ref().and_then(|i| vlan_id(i.split([',', '-']).next().unwrap_or("")));
            }
        }
    }
    r.d
}

// ---- FortiGate and FortiSwitch (FortiOS) ------------------------------------------------------------------------------------------------------

/// One `edit` entry of a `config` block: the section it is in ("system interface"), its name, and its `set` lines (key, values).
struct Edit {
    section: String,
    name: String,
    sets: Vec<(String, Vec<String>)>,
}

/// FortiOS text as its entries. `set` lines directly under a `config` line (the global settings) come as an entry with an empty name.
fn forti_entries(text: &str) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    let mut sections: Vec<String> = Vec::new();
    let mut cur: Option<Edit> = None;
    let keep = |e: Option<Edit>, out: &mut Vec<Edit>| {
        if let Some(e) = e
            && !(e.name.is_empty() && e.sets.is_empty())
        {
            out.push(e);
        }
    };
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let w = words(t);
        match w[0].as_str() {
            "config" if w.len() > 1 => {
                keep(cur.take(), &mut out);
                sections.push(w[1..].join(" "));
                cur = Some(Edit { section: sections.last().cloned().unwrap_or_default(), name: String::new(), sets: Vec::new() });
            }
            "edit" if w.len() > 1 => {
                keep(cur.take(), &mut out);
                cur = Some(Edit { section: sections.last().cloned().unwrap_or_default(), name: w[1].clone(), sets: Vec::new() });
            }
            "next" => keep(cur.take(), &mut out),
            "end" => {
                keep(cur.take(), &mut out);
                sections.pop();
            }
            "set" if w.len() > 1 => {
                if let Some(e) = cur.as_mut() {
                    e.sets.push((w[1].clone(), w[2..].to_vec()));
                }
            }
            _ => {}
        }
    }
    keep(cur.take(), &mut out);
    out
}

fn get<'a>(e: &'a Edit, key: &str) -> Option<&'a Vec<String>> {
    e.sets.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn forti(text: &str, switch: bool) -> Dev {
    let mut d = Dev { firewall: !switch, ..Default::default() };
    let mut trunk_no = 0u32;
    let mut taken: std::collections::HashSet<u32> = Default::default();
    for e in &forti_entries(text) {
        match e.section.as_str() {
            "system global" => {
                if let Some(h) = get(e, "hostname").and_then(|v| v.first()) {
                    d.host = h.clone();
                }
            }
            "system interface" if !e.name.is_empty() => {
                let kind = get(e, "type").and_then(|v| v.first()).map(String::as_str).unwrap_or("physical");
                let vlan = get(e, "vlanid").and_then(|v| v.first()).and_then(|v| vlan_id(v));
                // An aggregate (LACP) or redundant interface is a port-channel: its members join channel N, N being the number in its name (or the next free one).
                let channel = matches!(kind, "aggregate" | "redundant").then(|| {
                    let named = e.name.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok().filter(|n| *n > 0 && !taken.contains(n));
                    let n = named.unwrap_or_else(|| {
                        // The next number nothing else has.
                        loop {
                            trunk_no += 1;
                            if !taken.contains(&trunk_no) {
                                break trunk_no;
                            }
                        }
                    });
                    taken.insert(n);
                    n
                });
                // On a FortiSwitch a VLAN interface is the switch's own address in that VLAN.
                let name = match (channel, vlan) {
                    (Some(n), _) => format!("Port-channel{n}"),
                    (None, Some(v)) if switch => format!("Vlan{v}"),
                    _ => e.name.clone(),
                };
                if let Some(n) = channel {
                    for m in get(e, "member").cloned().unwrap_or_default() {
                        d.iface(&m).channel = Some(n);
                    }
                }
                let f = d.iface(&name);
                if channel.is_some() && f.description.is_empty() {
                    f.description = e.name.clone();
                }
                if let Some(a) = get(e, "ip").filter(|v| v.len() >= 2).and_then(|v| cidr(&v[0], &v[1]))
                    && !a.starts_with("0.0.0.0/")
                {
                    f.addrs.push(a);
                }
                if let Some(desc) = get(e, "description").or_else(|| get(e, "alias")) {
                    f.description = desc.join(" ");
                }
                if kind == "vlan" || vlan.is_some() {
                    f.tag = vlan;
                }
                if get(e, "status").and_then(|v| v.first()).is_some_and(|s| s == "down") {
                    f.shutdown = true;
                }
                if let Some(s) = get(e, "speed").and_then(|v| v.first()) {
                    f.speed = speed_mbps(s);
                    f.duplex = duplex_of(s);
                }
                if !switch && !f.addrs.is_empty() && kind != "loopback" {
                    f.routed = true;
                }
                if let Some(v) = vlan {
                    d.vlans.entry(v).or_default();
                }
            }
            "switch interface" if !e.name.is_empty() => {
                let f = d.iface(&e.name);
                if let Some(desc) = get(e, "description") {
                    f.description = desc.join(" ");
                }
                if get(e, "status").and_then(|v| v.first()).is_some_and(|s| s == "down") {
                    f.shutdown = true;
                }
                if let Some(s) = get(e, "speed").and_then(|v| v.first()) {
                    f.speed = speed_mbps(s);
                    f.duplex = duplex_of(s);
                }
                let native = get(e, "native-vlan").and_then(|v| v.first()).and_then(|v| vlan_id(v));
                if let Some(a) = get(e, "allowed-vlans").and_then(|v| vlan_list(v)) {
                    f.mode = Some("trunk");
                    f.allowed = Some(a);
                    f.native = native;
                } else if let Some(n) = native {
                    f.mode = Some("access");
                    f.access = Some(n);
                }
            }
            "switch vlan" if !e.name.is_empty() => {
                if let Some(id) = vlan_id(&e.name) {
                    d.vlans.insert(id, get(e, "description").map(|v| v.join(" ")).unwrap_or_default());
                }
            }
            "switch trunk" if !e.name.is_empty() => {
                // A trunk (link aggregation group): its members join port-channel N, N being the number in its name (or the next free one).
                let n = e.name.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok().filter(|n| *n > 0).unwrap_or_else(|| {
                    trunk_no += 1;
                    trunk_no
                });
                for m in get(e, "members").cloned().unwrap_or_default() {
                    d.iface(&m).channel = Some(n);
                }
                d.iface(&format!("Port-channel{n}")).description = e.name.clone();
            }
            "router static" if !e.name.is_empty() => {
                let gw = get(e, "gateway").and_then(|v| v.first()).cloned();
                let dst = match get(e, "dst") {
                    Some(v) if v.len() >= 2 => cidr(&v[0], &v[1]),
                    Some(v) if v.len() == 1 && v[0].contains('/') => Some(v[0].clone()),
                    _ => Some("0.0.0.0/0".to_string()),
                };
                if let (Some(gw), Some(dst)) = (gw, dst) {
                    d.routes.push((dst, gw));
                }
            }
            _ => {}
        }
    }
    // A FortiSwitch trunk's VLAN settings are on the "switch interface" entry of the same name: copy them to its channel.
    if switch {
        let copies: Vec<If> = d.ifaces.iter().filter(|f| f.name.starts_with("trunk")).cloned().collect();
        for src in copies {
            let n = src.name.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().unwrap_or(0);
            if let Some(ch) = d.ifaces.iter_mut().find(|f| f.name == format!("Port-channel{n}")) {
                ch.mode = src.mode;
                ch.allowed = src.allowed;
                ch.native = src.native;
                ch.access = src.access;
            }
        }
    }
    d
}

// ---- putting it together ----------------------------------------------------------------------------------------------------------------------

/// Arista (and other IOS-like) speed lines: "speed forced 10000full", "speed forced 25gfull" become "speed 10000" and "duplex full".
fn tidy_ios_speed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let lower = line.trim().to_lowercase();
        if let Some(rest) = lower.strip_prefix("speed forced ") {
            let tok = rest.split_whitespace().next().unwrap_or("");
            let indent = &line[..line.len() - line.trim_start().len()];
            if let Some(s) = speed_mbps(tok) {
                out += &format!("{indent}speed {s}\n");
                if let Some(du) = duplex_of(tok) {
                    out += &format!("{indent}duplex {du}\n");
                }
                continue;
            }
        }
        out += line;
        out.push('\n');
    }
    out
}

/// Where each device of a multi-device paste begins: the header lines the vendors' exports start with.
fn is_device_start(line: &str) -> bool {
    let t = line.trim();
    // The first lines a device's config starts with when no header was kept: Cisco-style and Aruba "hostname", FortiOS "config system global", Junos
    // "set system host-name" or "system {" (all at the left edge, where they begin a device).
    line.starts_with("hostname ") || line.starts_with("config system global") || line.starts_with("set system host-name") || line == "system {"
        || t.starts_with("#config-version=") || (t.starts_with('#') && t.contains("by RouterOS")) || t.starts_with("## Last commit") || t.starts_with("!Version ArubaOS-CX") || (t.starts_with("; J") && t.contains("Configuration Editor"))
}

/// Nothing yet but blank lines and comment lines (a header waiting for the device it belongs to).
fn only_comments(text: &str) -> bool {
    text.lines().map(str::trim).all(|l| l.is_empty() || l.starts_with('#') || l.starts_with('!') || l.starts_with(';') || l.starts_with("//"))
}

fn chunks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        if is_device_start(line) && !only_comments(&cur) {
            out.push(std::mem::take(&mut cur));
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// The Cisco-style text for a config written in another vendor's language (or with Arista-style speed lines), or None when there is nothing to change.
pub fn translate(text: &str) -> Option<String> {
    let tidy = tidy_ios_speed(text);
    let mut changed = tidy.trim_end() != text.trim_end().replace("\r\n", "\n");
    let mut out = String::new();
    for chunk in chunks(&tidy) {
        let dev = match detect(&chunk) {
            Vendor::Cisco => {
                out += &chunk;
                if !chunk.ends_with('\n') {
                    out.push('\n');
                }
                continue;
            }
            Vendor::ArubaCx => aruba_cx(&chunk),
            Vendor::ArubaOsSwitch => aruba_os_switch(&chunk),
            Vendor::Juniper => junos(&chunk),
            Vendor::MikroTik => mikrotik(&chunk),
            Vendor::FortiGate => forti(&chunk, false),
            Vendor::FortiSwitch => forti(&chunk, true),
        };
        changed = true;
        if !dev.is_empty() {
            out += &dev.render();
        }
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests;
