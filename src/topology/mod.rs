// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Draw a network from neighbor data: pasted `show cdp neighbors` / `show lldp neighbors`
//! output (table or `detail` form, one device or many), or a CSV of device/port pairs.
//! Devices are placed in tiers (firewalls/routers on top, then what hangs off them) and every
//! link is drawn with its port names at both ends. Cisco-style output (IOS, IOS-XE, NX-OS) is read here; the layouts of Arista, Juniper, Aruba and MikroTik are
//! read in `vendors.rs`.

mod vendors;

#[cfg(test)]
mod vendor_tests;

use crate::app::*;
use crate::datalink::parse_csv;
use crate::model::*;
use eframe::egui::{self, Color32, Rect, RichText, pos2, vec2};
use std::collections::{BTreeMap, HashMap, VecDeque};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub name: String,
    pub ip: String,
    pub platform: String,
    /// Capability codes or words ("R S", "Router Switch").
    pub caps: String,
    /// Switch-stack members seen in this device's own interface names (the first number of 2/0/1 or 2/5/0/15).
    pub members: Vec<u32>,
    /// How many numbers its interfaces have (3 for 2/0/1, 4 for 2/5/0/15).
    pub port_numbers: usize,
    /// Set when this box is one member of a stack drawn as separate boxes: the stack's name.
    pub stack_name: String,
    /// What a pasted running-config said about this device (interfaces, VLANs, addresses).
    pub cfg: Option<crate::runconfig::DeviceConfig>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub a: String,
    pub a_port: String,
    pub b: String,
    pub b_port: String,
    /// Trunk / access, allowed and native VLANs, channel group... read from running configs.
    pub data: Vec<DataField>,
    pub link_type: Option<LinkType>,
}

#[derive(Default, Debug)]
pub struct Topology {
    /// Keyed by lower-case name, in first-seen order.
    pub devices: Vec<Device>,
    pub links: Vec<Link>,
    /// The device the output was taken from (the one running the show commands), if it's known.
    /// Neighbor output never describes it, so its model has to be supplied.
    pub root: Option<String>,
    /// Things the reader noticed that the person should know (a description that disagrees with a neighbor...).
    pub notes: Vec<String>,
}

impl Topology {
    pub(crate) fn device(&mut self, name: &str) -> &mut Device {
        let key = name.to_lowercase();
        match self.devices.iter().position(|d| d.name.to_lowercase() == key) {
            Some(i) => &mut self.devices[i],
            None => {
                self.devices.push(Device { name: name.to_string(), ..Default::default() });
                self.devices.last_mut().unwrap()
            }
        }
    }

    pub(crate) fn add_link(&mut self, a: &str, a_port: &str, b: &str, b_port: &str) {
        if a.is_empty() || b.is_empty() || a.eq_ignore_ascii_case(b) {
            return;
        }
        let (ap, bp) = (canonical_port(a_port), canonical_port(b_port));
        let key = |d: &str, p: &str| (d.to_lowercase(), p.to_lowercase());
        let seen = self.links.iter().any(|l| {
            let (x, y) = (key(&l.a, &l.a_port), key(&l.b, &l.b_port));
            let (m, n) = (key(a, &ap), key(b, &bp));
            let same = |p: &(String, String), q: &(String, String)| p.0 == q.0 && same_port(&p.1, &q.1);
            (same(&x, &m) && same(&y, &n)) || (same(&x, &n) && same(&y, &m))
        });
        if !seen {
            self.device(a);
            self.device(b);
            self.links.push(Link { a: a.to_string(), a_port: ap, b: b.to_string(), b_port: bp, ..Default::default() });
        }
    }
}

/// Same interface, even if one output abbreviates the type differently ("Fif2/5/0/10" / "FiftyGigE2/5/0/10").
fn same_port(a: &str, b: &str) -> bool {
    let split = |p: &str| {
        let at = p.find(|c: char| c.is_ascii_digit()).unwrap_or(p.len());
        (p[..at].to_lowercase(), p[at..].to_string())
    };
    let ((ka, na), (kb, nb)) = (split(a), split(b));
    na == nb && (ka.starts_with(&kb) || kb.starts_with(&ka))
}

/// The short form of an interface type as Cisco writes it in a description or a show command ("gigabitethernet" -> "Gi");
/// `None` if the word isn't an interface type. The one list that port-name reading shares.
pub fn port_kind_short(kind: &str) -> Option<&'static str> {
    Some(match kind.trim().to_lowercase().as_str() {
        "gigabitethernet" | "gig" | "gi" | "giga" => "Gi",
        "tengigabitethernet" | "ten" | "te" | "tengig" => "Te",
        "fastethernet" | "fas" | "fa" | "fast" => "Fa",
        "twentyfivegige" | "twe" | "twentyfivegigabitethernet" => "Twe",
        "fortygigabitethernet" | "fo" | "forty" | "fortygige" => "Fo",
        "hundredgige" | "hu" | "hundredgigabitethernet" => "Hu",
        "fiftygige" | "fif" | "fiftygigabitethernet" | "fi" => "Fi",
        "ethernet" | "eth" | "et" => "Eth",
        "port-channel" | "po" | "portchannel" => "Po",
        "management" | "mgmt" => "Mgmt",
        _ => return None,
    })
}

/// "GigabitEthernet1/0/1", "Gig 1/0/1" and "Gi1/0/1" all become "Gi1/0/1".
pub fn canonical_port(p: &str) -> String {
    let p = p.trim().trim_end_matches(',');
    let split = p.find(|c: char| c.is_ascii_digit()).unwrap_or(p.len());
    let (kind, rest) = p.split_at(split);
    match port_kind_short(kind) {
        Some(short) => format!("{short}{}", rest.replace(' ', "")),
        None if kind.trim().is_empty() => rest.replace(' ', ""),
        None => p.replace(' ', ""),
    }
}

fn short_name(id: &str) -> String {
    let id = id.trim().trim_end_matches(',');
    // Serial-number style IDs in brackets, e.g. "sw1(SAL1234)": keep the name.
    let id = id.split('(').next().unwrap_or(id);
    let parts: Vec<&str> = id.split('.').collect();
    if parts.len() > 1 && parts.iter().any(|p| p.chars().any(|c| c.is_ascii_alphabetic())) && !parts[0].is_empty() && !id.contains(':') && !is_mac(id) {
        parts[0].to_string()
    } else {
        id.to_string()
    }
}

fn is_mac(s: &str) -> bool {
    let h: String = s.chars().filter(|c| *c != '.' && *c != ':' && *c != '-').collect();
    h.len() == 12 && h.chars().all(|c| c.is_ascii_hexdigit())
}

fn looks_like_port(tok: &str) -> bool {
    tok.chars().any(|c| c.is_ascii_digit()) && tok.chars().all(|c| c.is_ascii_digit() || matches!(c, '/' | '.' | ':' | '-'))
}

fn is_caps(tok: &str) -> bool {
    !tok.is_empty() && tok.len() <= 9 && tok.split(',').all(|p| p.len() == 1 && p.chars().all(|c| c.is_ascii_alphabetic()))
}

/// The hostname in a prompt line like "core-sw1#show cdp neighbors".
fn prompt_host(line: &str) -> Option<String> {
    let l = line.trim();
    let at = l.find(['#', '>'])?;
    let (Some(host), Some(cmd)) = (l.get(..at), l.get(at + 1..).map(|c| c.trim().to_lowercase())) else { return None };
    if host.is_empty() || host.contains(char::is_whitespace) || !(cmd.starts_with("sh") || cmd.starts_with("do sh")) {
        return None;
    }
    Some(short_name(host))
}

fn parse_tables(text: &str, local_hint: &str, topo: &mut Topology) {
    let mut local = local_hint.trim().to_string();
    let mut cdp = false;
    let mut in_table = false;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if let Some(h) = prompt_host(line) {
            local = h;
            in_table = false;
            continue;
        }
        let low = line.to_lowercase();
        // (NX-OS writes the header as "Device-ID".)
        let header = low.replace('-', " ");
        if header.contains("device id") && (header.contains("local intf") || header.contains("local intrfce") || header.contains("local interface") || header.contains("local port")) {
            in_table = true;
            cdp = low.contains("platform");
            continue;
        }
        if !in_table {
            continue;
        }
        if line.trim().is_empty() || low.starts_with("total entries") || low.starts_with("total cdp") || low.contains("capability codes") {
            if line.trim().is_empty() || low.starts_with("total") {
                in_table = low.contains("capability codes");
            }
            continue;
        }
        let mut toks: Vec<&str> = line.split_whitespace().collect();
        // A long device ID wraps: the rest of the row is on the next, indented line.
        if toks.len() == 1 && i < lines.len() && lines[i].starts_with(char::is_whitespace) {
            toks.extend(lines[i].split_whitespace());
            i += 1;
        }
        if toks.len() < 3 {
            continue;
        }
        let dev = short_name(toks[0]);
        let mut idx = 1;
        let mut local_port = toks[idx].to_string();
        if idx + 1 < toks.len() && !local_port.chars().any(|c| c.is_ascii_digit()) && looks_like_port(toks[idx + 1]) {
            local_port = format!("{local_port}{}", toks[idx + 1]);
            idx += 1;
        }
        idx += 1;
        if idx < toks.len() && toks[idx].chars().all(|c| c.is_ascii_digit()) {
            idx += 1; // hold time
        }
        let mut caps: Vec<&str> = Vec::new();
        while idx < toks.len() && is_caps(toks[idx]) && idx + 1 < toks.len() {
            caps.push(toks[idx]);
            idx += 1;
        }
        let rest = &toks[idx.min(toks.len())..];
        if rest.is_empty() {
            continue;
        }
        let (platform, port) = if rest.len() >= 2 && !rest[rest.len() - 2].chars().any(|c| c.is_ascii_digit()) && looks_like_port(rest[rest.len() - 1]) {
            (rest[..rest.len() - 2].join(" "), format!("{}{}", rest[rest.len() - 2], rest[rest.len() - 1]))
        } else {
            (rest[..rest.len() - 1].join(" "), rest[rest.len() - 1].to_string())
        };
        if local.is_empty() {
            local = "local-device".into();
        }
        let d = topo.device(&dev);
        if cdp && d.platform.is_empty() {
            d.platform = platform;
        }
        if d.caps.is_empty() {
            d.caps = caps.join(" ");
        }
        topo.root.get_or_insert_with(|| local.clone());
        topo.add_link(&local.clone(), &local_port, &dev, &port);
    }
}

fn split_blocks(text: &str) -> Vec<Vec<&str>> {
    let mut blocks: Vec<Vec<&str>> = vec![Vec::new()];
    for line in text.lines() {
        let t = line.trim();
        if t.len() >= 5 && t.chars().all(|c| c == '-') {
            blocks.push(Vec::new());
        } else {
            blocks.last_mut().unwrap().push(line);
        }
    }
    blocks
}

fn value_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let l = line.trim();
    // `get` (not slicing) so a line with accents or symbols near the start can't cause a crash.
    match (l.get(..key.len()), l.get(key.len()..)) {
        (Some(head), Some(tail)) if head.eq_ignore_ascii_case(key) => Some(tail.trim()),
        _ => None,
    }
}

fn parse_details(text: &str, local_hint: &str, topo: &mut Topology) {
    let mut local = local_hint.trim().to_string();
    for line in text.lines() {
        if let Some(h) = prompt_host(line) {
            local = h;
        }
    }
    for block in split_blocks(text) {
        // CDP detail: "Device ID: x" / "Interface: Gi1/0/1,  Port ID (outgoing port): Gi1/0/24"
        let mut dev = String::new();
        let (mut ip, mut platform, mut caps) = (String::new(), String::new(), String::new());
        let (mut lport, mut rport) = (String::new(), String::new());
        let mut block_host: Option<String> = None;
        let mut system_name = String::new();
        let mut chassis = String::new();
        let mut in_mgmt = false;
        for line in &block {
            if let Some(h) = prompt_host(line) {
                block_host = Some(h);
            }
            if let Some(v) = value_after(line, "Device ID:") {
                dev = short_name(v);
            } else if let Some(v) = value_after(line, "System Name:") {
                system_name = short_name(v);
            } else if let Some(v) = value_after(line, "Chassis id:") {
                chassis = v.to_string();
            } else if let Some(v) = value_after(line, "Local Intf:").or_else(|| value_after(line, "Local Interface:")) {
                lport = v.to_string();
            } else if let Some(v) = value_after(line, "Port id:").or_else(|| value_after(line, "Port ID:")) {
                rport = v.to_string();
            } else if let Some(v) = value_after(line, "Interface:") {
                // "GigabitEthernet1/0/1,  Port ID (outgoing port): GigabitEthernet1/0/24"
                if let Some((l, r)) = v.split_once("Port ID (outgoing port):") {
                    lport = l.trim().trim_end_matches(',').to_string();
                    rport = r.trim().to_string();
                } else {
                    lport = v.to_string();
                }
            } else if let Some(v) = value_after(line, "Platform:") {
                let (p, c) = v.split_once("Capabilities:").unwrap_or((v, ""));
                platform = p.trim().trim_end_matches(',').trim_start_matches("cisco ").trim().to_string();
                caps = c.trim().to_string();
            } else if let Some(v) = value_after(line, "System Capabilities:") {
                caps = v.to_string();
            } else if let Some(v) = value_after(line, "IP address:").or_else(|| value_after(line, "IPv4 Address:")) {
                if ip.is_empty() {
                    ip = v.to_string();
                }
            } else if value_after(line, "Management Addresses").is_some() {
                in_mgmt = true;
            } else if in_mgmt
                && let Some(v) = value_after(line, "IP:") {
                    if ip.is_empty() {
                        ip = v.to_string();
                    }
                    in_mgmt = false;
                }
        }
        if dev.is_empty() {
            dev = if !system_name.is_empty() { system_name } else { chassis };
        }
        if dev.is_empty() || lport.is_empty() || rport.is_empty() {
            continue;
        }
        if let Some(h) = block_host {
            local = h;
        }
        if local.is_empty() {
            local = "local-device".into();
        }
        let d = topo.device(&dev);
        if d.ip.is_empty() {
            d.ip = ip.split_whitespace().next().unwrap_or("").to_string();
        }
        if d.platform.is_empty() {
            d.platform = platform;
        }
        if d.caps.is_empty() {
            d.caps = caps;
        }
        topo.root.get_or_insert_with(|| local.clone());
        topo.add_link(&local.clone(), &lport, &dev, &rport);
    }
}

fn parse_pairs(text: &str, topo: &mut Topology) {
    let rows = parse_csv(&text.replace('\t', ","));
    let words = ["device", "host", "port", "local", "remote", "neighbor", "neighbour", "from", "to", "source", "interface"];
    for (n, r) in rows.iter().enumerate() {
        if r.len() < 4 {
            continue;
        }
        if n == 0 && r.iter().any(|c| words.iter().any(|w| c.to_lowercase().contains(w))) {
            continue;
        }
        topo.add_link(&short_name(&r[0]), &r[1], &short_name(&r[2]), &r[3]);
    }
}

/// Everything that can be learned from the pasted text. Never panics: if reading some odd
/// text goes wrong, what was understood so far is dropped and the result is empty.
pub fn parse(text: &str, local_hint: &str) -> Topology {
    std::panic::catch_unwind(|| parse_inner(text, local_hint)).unwrap_or_default()
}

/// The numbers in an interface name: "Twe1/0/46" -> [1, 0, 46], "Fif2/5/0/10" -> [2, 5, 0, 10].
pub fn port_numbers(p: &str) -> Vec<u32> {
    let at = p.find(|c: char| c.is_ascii_digit()).unwrap_or(p.len());
    let rest = p[at..].split(['.', ':']).next().unwrap_or("");
    rest.split('/').map(|x| x.parse::<u32>().ok().filter(|n| *n <= crate::limits::INTERFACE_NUMBER_MAX)).collect::<Option<Vec<u32>>>().unwrap_or_default()
}

/// Cisco numbers a stack member first: with three or four numbers in the interface name,
/// the first one is the switch's position in the stack.
fn detect_stacks(topo: &mut Topology) {
    let mut seen: Vec<(String, Vec<u32>, usize)> = Vec::new();
    for l in &topo.links {
        for (dev, port) in [(&l.a, &l.a_port), (&l.b, &l.b_port)] {
            let nums = port_numbers(port);
            // The first number of Gi1/0/1 is the stack member: 1 to 9, nothing else is one.
            if nums.len() < 3 || !(1..=crate::limits::STACK_MEMBER_MAX).contains(&nums[0]) {
                continue;
            }
            let key = dev.to_lowercase();
            match seen.iter_mut().find(|s| s.0 == key) {
                Some(s) => {
                    if !s.1.contains(&nums[0]) {
                        s.1.push(nums[0]);
                    }
                    s.2 = s.2.max(nums.len());
                }
                None => seen.push((key, vec![nums[0]], nums.len())),
            }
        }
    }
    for (key, mut members, digits) in seen {
        members.sort();
        if let Some(d) = topo.devices.iter_mut().find(|d| d.name.to_lowercase() == key) {
            d.members = members;
            d.port_numbers = digits;
        }
    }
}

fn parse_inner(text: &str, local_hint: &str) -> Topology {
    let mut topo = Topology::default();
    parse_details(text, local_hint, &mut topo);
    parse_tables(text, local_hint, &mut topo);
    // Arista, Juniper, Aruba and MikroTik layouts (Cisco-style output is read above).
    vendors::parse_vendor_details(text, local_hint, &mut topo);
    vendors::parse_vendor_tables(text, local_hint, &mut topo);
    if topo.links.is_empty() {
        parse_pairs(text, &mut topo);
    }
    detect_stacks(&mut topo);
    topo
}

/// Everything that can be learned from pasted running-configs (kept apart from the neighbors builder,
/// whose CDP / LLDP data is live where interface descriptions may be out of date).
pub fn parse_config(text: &str, local_hint: &str) -> Topology {
    std::panic::catch_unwind(|| {
        let mut topo = Topology::default();
        crate::runconfig::merge(&mut topo, crate::runconfig::parse(text, local_hint));
        detect_stacks(&mut topo);
        topo
    })
    .unwrap_or_default()
}

/// Neighbor (CDP / LLDP) output and a running-config together. The links come from the neighbor data; a config adds
/// what its devices hold and only the links the neighbors don't already cover, and where an interface description
/// and a neighbor disagree the neighbor wins.
pub fn parse_both(neighbors: &str, config: &str, local_hint: &str) -> Topology {
    std::panic::catch_unwind(|| {
        let mut topo = parse(neighbors, local_hint);
        let locked = topo.links.len();
        crate::runconfig::merge_over(&mut topo, crate::runconfig::parse(config, local_hint), locked);
        detect_stacks(&mut topo);
        topo
    })
    .unwrap_or_default()
}

/// Give the root device (the one the output came from) a model so it can use its vendor stencil.
pub fn apply_root_model(topo: &mut Topology, model: &str) {
    let model = model.trim();
    if model.is_empty() {
        return;
    }
    if let Some(root) = topo.root.clone() {
        topo.device(&root).platform = model.to_string();
    }
}

/// Give the root device an address (neighbor output never lists the device it came from).
pub fn apply_root_ip(topo: &mut Topology, ip: &str) {
    let ip = ip.trim();
    if ip.is_empty() {
        return;
    }
    if let Some(root) = topo.root.clone() {
        topo.device(&root).ip = ip.to_string();
    }
}

/// A port name in a comparable form: lower case, no spaces, long type names shortened (GigabitEthernet1/0/1 is gi1/0/1).
fn short_port(p: &str) -> String {
    let t: String = p.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let split = t.find(|c: char| c.is_ascii_digit()).unwrap_or(t.len());
    let (prefix, rest) = t.split_at(split);
    let short = match prefix {
        "gigabitethernet" | "gigethernet" => "gi",
        "tengigabitethernet" | "tengige" => "te",
        "twentyfivegige" | "twentyfivegigabitethernet" => "twe",
        "fortygigabitethernet" | "fortygige" => "fo",
        "hundredgige" | "hundredgigabitethernet" => "hu",
        "fastethernet" => "fa",
        "ethernet" | "et" => "eth",
        "port-channel" | "portchannel" => "po",
        other => other,
    };
    format!("{short}{rest}")
}

/// Does `text` match `pattern`, where `*` stands for any run of characters and `?` for one character (no other special characters)?
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    // Iterative matching with one remembered star (no recursion, no blow-up on long inputs).
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Does a port name match any of the patterns (separated by commas or spaces)? A pattern is tried against the numbers of the port (`1/1/3`
/// for Gi1/1/3, so `1/1/*` means "module 1 of slot 1", the uplink module) and against the whole short name (`gi1/1/*`). No pattern matches everything.
pub fn port_matches(port: &str, patterns: &str) -> bool {
    let pats: Vec<String> = patterns.split([',', ' ', ';']).map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).collect();
    if pats.is_empty() {
        return true;
    }
    let full = short_port(port);
    let numbers: String = full.trim_start_matches(|c: char| !c.is_ascii_digit()).to_string();
    pats.iter().any(|p| wildcard_match(p, &numbers) || wildcard_match(p, &full))
}

/// Leave out the links a person does not want in a topology drawing: those on **access ports** (printers, phones, PCs) and those on ports that
/// do not match the **only these ports** patterns (for example `1/1/*`, the uplink module of a switch). Only ends on devices whose configuration
/// was given can be judged (a port is an access port only if that device's config says so); a link whose far end has no config is judged by
/// the end that does. Devices that only appeared through the links removed are taken out too. Returns how many links were removed.
pub fn apply_port_filter(topo: &mut Topology, skip_access: bool, only: &str) -> usize {
    if !skip_access && only.trim().is_empty() {
        return 0;
    }
    let cfg_port = |device: &str, port: &str| -> Option<(bool, bool)> {
        // (has a config, the port is an access port)
        let d = topo.devices.iter().find(|d| d.name.eq_ignore_ascii_case(device))?;
        let cfg = d.cfg.as_ref()?;
        let want = short_port(port);
        let access = cfg.ifaces.iter().find(|i| short_port(&i.name) == want).is_some_and(|i| i.effective_mode() == Some(crate::vlanview::Mode::Access));
        Some((true, access))
    };
    let before = topo.links.len();
    let links = std::mem::take(&mut topo.links);
    topo.links = links
        .into_iter()
        .filter(|l| {
            let ends = [(&l.a, &l.a_port), (&l.b, &l.b_port)];
            let known: Vec<&(&String, &String)> = ends.iter().filter(|(d, _)| cfg_port(d, "").is_some()).collect();
            if skip_access && known.iter().any(|(d, p)| cfg_port(d, p).is_some_and(|(_, access)| access)) {
                return false;
            }
            if !only.trim().is_empty() {
                // Judged by the ends with a config; if neither has one, by every end that names a port.
                let judged: Vec<&String> = if known.is_empty() { ends.iter().map(|(_, p)| *p).filter(|p| !p.is_empty()).collect() } else { known.iter().map(|(_, p)| *p).collect() };
                if !judged.iter().all(|p| !p.is_empty() && port_matches(p, only)) {
                    return false;
                }
            }
            true
        })
        .collect();
    let removed = before - topo.links.len();
    if removed > 0 {
        // Devices that were only there through a removed link (a printer named in an interface description) go too.
        let linked: std::collections::HashSet<String> = topo.links.iter().flat_map(|l| [l.a.to_lowercase(), l.b.to_lowercase()]).collect();
        let root = topo.root.clone().map(|r| r.to_lowercase());
        topo.devices.retain(|d| d.cfg.is_some() || linked.contains(&d.name.to_lowercase()) || root.as_deref() == Some(d.name.to_lowercase().as_str()));
        topo.notes.push(format!("{removed} link{} left out because of the port filter (access ports and/or ports outside the ones you named).", if removed == 1 { " was" } else { "s were" }));
    }
    removed
}

/// What to put on the drawing: a basic view for a quick look, or a detailed one for documentation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Include {
    /// IP addresses and subnets (on devices and links).
    pub ips: bool,
    /// Port names at the ends of links.
    pub ports: bool,
    /// Draw the root's stack members as separate boxes inside a stack frame (off: one device).
    pub stack: bool,
    /// What people typed as interface descriptions (on devices and links).
    pub descriptions: bool,
    /// VLAN numbers and names, allowed / native / access VLANs.
    pub vlans: bool,
}
impl Default for Include {
    fn default() -> Self {
        Include { ips: true, ports: true, stack: false, descriptions: true, vlans: true }
    }
}

/// A link's data with what the person left out removed from it (what is not kept is not saved or exported, not just
/// hidden). Whether a link is a trunk or an access link stays: it decides how the link is drawn.
pub fn filter_link_data(data: &[DataField], inc: Include) -> Vec<DataField> {
    data.iter()
        .filter(|d| match d.label.as_str() {
            "Description" | "Far description" => inc.descriptions,
            "Allowed VLANs" | "Native VLAN" | "Access VLAN" | "Mismatch" => inc.vlans,
            "Subnet" => inc.ips,
            _ => true,
        })
        .cloned()
        .collect()
}

/// Like `build_page`, but devices with an entry in `picks` use that vendor stencil item's artwork.
#[cfg(test)]
pub fn build_page_with(doc: &mut Document, current: usize, topo: &Topology, routing: Routing, picks: &[Option<crate::vsdx_read::StencilItem>]) -> usize {
    build_page_opts(doc, current, topo, routing, picks, Include::default())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum StackStyle {
    None,
    /// One device with an extra outline and a small "2x" note (generic icons).
    Outline(usize),
    /// Stencil pictures stacked one above the other, grouped as one object.
    Pictures(usize),
}

mod build;
mod fan;
mod window;
pub use build::*;
pub use window::*;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod port_filter_tests {
    use super::*;

    const CONFIG: &str = "hostname sw1
interface GigabitEthernet1/0/5
 description printer-3
 switchport mode access
 switchport access vlan 10
interface GigabitEthernet1/0/6
 description phone lab
 switchport access vlan 10
interface TenGigabitEthernet1/1/1
 description to sw2 Te1/1/1
 switchport mode trunk
interface TenGigabitEthernet1/1/2
 description to sw3 Te1/1/1
 switchport mode trunk
interface GigabitEthernet1/0/48
 description to sw4 Gi1/0/48
 switchport mode trunk
end
hostname sw2
interface TenGigabitEthernet1/1/1
 description to sw1 Te1/1/1
 switchport mode trunk
end
";

    fn found() -> Topology {
        let mut t = parse_config(CONFIG, "");
        // The neighbors the switch also reports: a printer on an access port and a phone.
        for (a, ap, b, bp) in [("sw1", "Gi1/0/5", "printer-3", "eth0"), ("sw1", "Gi1/0/6", "phone-lab", "eth0")] {
            t.device(b);
            t.links.push(Link { a: a.into(), a_port: ap.into(), b: b.into(), b_port: bp.into(), ..Default::default() });
        }
        t
    }

    #[test]
    fn wildcards_and_port_patterns() {
        for (p, t, yes) in [("1/1/*", "1/1/3", true), ("1/1/*", "1/0/3", false), ("*", "anything", true), ("te*", "te1/1/1", true), ("?/1/*", "2/1/9", true), ("1/*/1", "1/1/1", true), ("a*b*c", "aXXbYYc", true), ("a*b*c", "aXXbYY", false), ("", "x", false), ("**", "", true)] {
            assert_eq!(wildcard_match(p, t), yes, "{p} vs {t}");
        }
        assert!(port_matches("Gi1/1/3", "1/1/*") && port_matches("GigabitEthernet1/1/3", "1/1/*") && port_matches("TenGigabitEthernet1/1/1", "te1/1/*"));
        assert!(!port_matches("Gi1/0/3", "1/1/*") && port_matches("Gi1/0/3", "") && port_matches("Gi2/1/3", "1/1/*, 2/1/*"));
        // A very long pattern and text don't blow up.
        assert!(!wildcard_match(&"a*".repeat(2000), &"a".repeat(1999)));
    }

    #[test]
    fn leaving_out_access_ports_drops_the_printers_and_phones_but_keeps_the_uplinks() {
        let mut t = found();
        assert!(t.devices.iter().any(|d| d.name == "printer-3"));
        let removed = apply_port_filter(&mut t, true, "");
        assert!(removed >= 1, "{:?}", t.links);
        assert!(!t.links.iter().any(|l| l.a_port == "Gi1/0/5" || l.b == "printer-3"));
        assert!(!t.devices.iter().any(|d| d.name == "printer-3"), "a device only reached through a removed link goes too");
        assert!(t.links.iter().any(|l| l.b.eq_ignore_ascii_case("sw2") || l.a.eq_ignore_ascii_case("sw2")), "the uplinks stay: {:?}", t.links);
        assert!(t.devices.iter().any(|d| d.name == "sw1"), "devices with a config always stay");
    }

    #[test]
    fn only_the_uplink_module_ports_keeps_just_the_switch_to_switch_links() {
        let mut t = found();
        apply_port_filter(&mut t, false, "1/1/*");
        let ports: Vec<String> = t.links.iter().flat_map(|l| [l.a_port.clone(), l.b_port.clone()]).collect();
        assert!(ports.iter().all(|p| p.is_empty() || p.contains("1/1/")), "{ports:?}");
        assert!(!t.devices.iter().any(|d| d.name == "printer-3" || d.name == "phone-lab"));
        assert!(!t.links.iter().any(|l| l.a_port.contains("1/0/48")), "the copper uplink on 1/0/48 is outside the module");
        // No filter: nothing changes.
        let mut all = found();
        let n = all.links.len();
        assert_eq!(apply_port_filter(&mut all, false, "  "), 0);
        assert_eq!(all.links.len(), n);
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn a_window_size_the_person_chose_is_kept_and_double_clicking_the_grip_goes_back() {
        let mut h = crate::tests::ui::Harness::new();
        h.screen_h = 1400.0;
        h.app.net.topo.open = true;
        h.app.net.topo.text = "-----\nDevice ID: sw2\nIP address: 10.0.0.2\nPlatform: cisco WS-C3850-24P,  Capabilities: Switch\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi1/0/2\n".to_string();
        for _ in 0..3 {
            h.frame();
        }
        let natural = h.app.net.topo.last_size;
        assert!(natural.y > 300.0, "by default it is as tall as its contents: {natural:?}");
        h.app.net.topo.size = Some(vec2(520.0, 300.0));
        for _ in 0..3 {
            h.frame();
        }
        let chosen = h.app.net.topo.last_size;
        assert!((chosen.y - 300.0).abs() < 40.0 && chosen.y < natural.y, "the chosen height is used: {chosen:?} vs {natural:?}");
        // Long text does not change it.
        h.app.net.topo.text += &"another line\n".repeat(300);
        for _ in 0..3 {
            h.frame();
        }
        assert!((h.app.net.topo.last_size.y - chosen.y).abs() < 2.0);
        // Going back to None fits the contents again.
        h.app.net.topo.size = None;
        h.app.net.topo.size_epoch += 1;
        for _ in 0..8 {
            h.frame();
        }
        assert!(h.app.net.topo.last_size.y > chosen.y + 50.0, "{:?} vs {chosen:?}", h.app.net.topo.last_size);
    }
}

