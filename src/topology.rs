//! Draw a network from neighbour data: pasted `show cdp neighbors` / `show lldp neighbors`
//! output (table or `detail` form, one device or many), or a CSV of device/port pairs.
//! Devices are placed in tiers (firewalls/routers on top, then what hangs off them) and every
//! link is drawn with its port names at both ends.

use crate::app::*;
use crate::features2::parse_csv;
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
    /// Neighbour output never describes it, so its model has to be supplied.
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
        if low.contains("device id") && (low.contains("local intf") || low.contains("local intrfce") || low.contains("local interface") || low.contains("local port")) {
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
    if topo.links.is_empty() {
        parse_pairs(text, &mut topo);
    }
    detect_stacks(&mut topo);
    topo
}

/// Everything that can be learned from pasted running-configs (kept apart from the neighbours builder,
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

/// Ports (lower case) that are the end of a link at this device.
fn linked_ports(topo: &Topology, name: &str) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for l in &topo.links {
        if l.a.eq_ignore_ascii_case(name) {
            out.insert(l.a_port.to_lowercase());
        }
        if l.b.eq_ignore_ascii_case(name) {
            out.insert(l.b_port.to_lowercase());
        }
    }
    out
}

fn guess_kind(d: &Device) -> ShapeKind {
    let p = d.platform.to_lowercase();
    let n = d.name.to_lowercase();
    let caps: Vec<String> = d.caps.split([' ', ',']).filter(|c| !c.is_empty()).map(|c| c.to_string()).collect();
    if d.caps.eq_ignore_ascii_case("firewall") {
        return ShapeKind::Firewall;
    }
    let has = |w: &str, code: &str| caps.iter().any(|c| c.eq_ignore_ascii_case(w) || c == code);
    if ["asa", "ftd", "fpr", "firepower", "fortigate", "fg-", "fgt", "pa-", "palo", "srx", "firewall"].iter().any(|k| p.contains(k)) || n.starts_with("fw") || n.contains("firewall") {
        return ShapeKind::Firewall;
    }
    if ["isr", "asr", "csr", "c8", "router", "mx", "nc55"].iter().any(|k| p.contains(k)) && !p.contains("c9") {
        return ShapeKind::Router;
    }
    if has("Phone", "P") || has("Host", "H") || has("WLAN", "W") || p.contains("air-") || p.contains("phone") {
        return if p.contains("server") || p.contains("vmware") || p.contains("linux") { ShapeKind::Server } else { ShapeKind::Monitor };
    }
    if has("Switch", "S") || has("Bridge", "B") {
        return ShapeKind::Switch;
    }
    if has("Router", "R") {
        return ShapeKind::Router;
    }
    if n.starts_with("rtr") || n.starts_with("router") || n.starts_with("gw") || n.starts_with("wan") {
        return ShapeKind::Router;
    }
    ShapeKind::Switch
}

/// Tier of every device (0 = top) and the order within each tier.
/// `ties` are groups of devices (stack members) that share a tier and stay next to each other.
pub fn layout_tiers(topo: &Topology, kinds: &[ShapeKind], ties: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = topo.devices.len();
    let index: HashMap<String, usize> = topo.devices.iter().enumerate().map(|(i, d)| (d.name.to_lowercase(), i)).collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for l in &topo.links {
        if let (Some(&a), Some(&b)) = (index.get(&l.a.to_lowercase()), index.get(&l.b.to_lowercase())) {
            adj[a].push(b);
            adj[b].push(a);
        }
    }
    let mut level: Vec<Option<usize>> = vec![None; n];
    let mut queue: VecDeque<usize> = VecDeque::new();
    // Start from firewalls and routers; without any, from the best-connected device.
    let mut tops: Vec<usize> = (0..n).filter(|i| matches!(kinds[*i], ShapeKind::Firewall | ShapeKind::Router)).collect();
    if tops.is_empty() && n > 0 {
        tops.push((0..n).max_by_key(|i| adj[*i].len()).unwrap());
    }
    for g in ties {
        if g.iter().any(|m| tops.contains(m)) {
            for m in g {
                if !tops.contains(m) {
                    tops.push(*m);
                }
            }
        }
    }
    for t in &tops {
        level[*t] = Some(0);
        queue.push_back(*t);
    }
    loop {
        while let Some(u) = queue.pop_front() {
            for &v in &adj[u] {
                if level[v].is_none() {
                    level[v] = Some(level[u].unwrap() + 1);
                    queue.push_back(v);
                }
            }
        }
        // Separate islands start from their own best-connected device.
        match (0..n).filter(|i| level[*i].is_none()).max_by_key(|i| adj[*i].len()) {
            Some(i) => {
                level[i] = Some(0);
                queue.push_back(i);
            }
            None => break,
        }
    }
    for g in ties {
        if let Some(top) = g.iter().filter_map(|i| level[*i]).min() {
            for i in g {
                level[*i] = Some(top);
            }
        }
    }
    let depth = level.iter().flatten().copied().max().unwrap_or(0);
    let mut tiers: Vec<Vec<usize>> = vec![Vec::new(); depth + 1];
    let mut names: Vec<usize> = (0..n).collect();
    names.sort_by_key(|i| topo.devices[*i].name.to_lowercase());
    for i in names {
        tiers[level[i].unwrap_or(0)].push(i);
    }
    // One sweep top to bottom: order each tier by the average position of its neighbours above.
    let mut pos: Vec<f32> = vec![0.0; n];
    for (k, row) in tiers.iter_mut().enumerate() {
        if k > 0 {
            let score = |i: usize| -> f32 {
                let up: Vec<f32> = adj[i].iter().filter(|j| level[**j] == Some(k - 1)).map(|j| pos[*j]).collect();
                if up.is_empty() { f32::MAX } else { up.iter().sum::<f32>() / up.len() as f32 }
            };
            row.sort_by(|a, b| score(*a).total_cmp(&score(*b)));
        }
        // Members of a stack stay together, where the first of them landed.
        for g in ties {
            if let Some(first) = row.iter().position(|i| g.contains(i)) {
                let members: Vec<usize> = row.iter().copied().filter(|i| g.contains(i)).collect();
                row.retain(|i| !g.contains(i));
                let at = first.min(row.len());
                for (k, m) in members.into_iter().enumerate() {
                    row.insert(at + k, m);
                }
            }
        }
        for (x, i) in row.iter().enumerate() {
            pos[*i] = x as f32;
        }
    }
    tiers
}

/// Pictures are shrunk to fit this box; a page is about this wide before a tier wraps to a new row.
const MAX_ICON: eframe::egui::Vec2 = vec2(150.0, 100.0);
const PAGE_WIDTH_TARGET: f32 = 1500.0;
/// Distance between the lines of two links between the same pair of devices.
const LINK_GAP: f32 = 36.0;

/// A stencil name split into the model and its view: "C9300-24P Front" -> ("c9300-24p", Front).
/// Names without a view word are `Plain`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum View {
    Plain,
    Front,
    Other,
}

fn split_view(name: &str) -> (String, View) {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    for (word, view) in [("front view", View::Front), ("front", View::Front), ("rear view", View::Other), ("back view", View::Other), ("rear", View::Other), ("back", View::Other)] {
        for pat in [format!(" {word}"), format!(" ({word})"), format!("-{word}")] {
            if let Some(base) = n.strip_suffix(&pat) {
                return (base.trim().to_string(), view);
            }
        }
    }
    (n, View::Plain)
}

/// Stencil model names close to what was typed, best first, when nothing matched exactly.
pub fn suggest_models(typed: &str, stencils: &[crate::stencils::CustomStencil]) -> Vec<String> {
    let key = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect() };
    let want = key(typed);
    // What the strict match compares: capitals and extra spaces don't count, nothing else is forgiven.
    let typed_exact = typed.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if want.len() < 2 {
        return Vec::new();
    }
    let lev = |a: &str, b: &str| -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut cur = vec![i];
            for j in 1..=b.len() {
                cur.push((prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1])));
            }
            prev = cur;
        }
        prev[b.len()]
    };
    let mut seen: Vec<String> = Vec::new();
    let mut scored: Vec<(f32, String)> = Vec::new();
    for item in stencils.iter().flat_map(|s| s.items.iter()) {
        let full = item.name.split_whitespace().collect::<Vec<_>>().join(" ");
        let base_len = split_view(&item.name).0.len();
        // The model name without "Front"/"Rear", keeping its own capital letters.
        let base = full.get(..base_len).unwrap_or(&full).to_string();
        let k = key(&base);
        if k.is_empty() || base.to_lowercase() == typed_exact || seen.contains(&base) {
            continue;
        }
        let d = lev(&want, &k);
        // Same letters and digits, different spacing or punctuation ("C9606 R"): the best suggestion there is.
        let score = if k == want {
            0.0
        } else if k.starts_with(&want) || want.starts_with(&k) {
            0.5 + (k.len() as f32 - want.len() as f32).abs() * 0.01
        } else if d <= (want.len() / 4).max(1) {
            d as f32
        } else {
            continue;
        };
        seen.push(base.clone());
        scored.push((score, base));
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.len().cmp(&b.1.len())));
    scored.into_iter().take(6).map(|s| s.1).collect()
}

/// Add the topology to the document as a new page (or the current page if it is empty).
/// For each device: the vendor stencil shape whose name is exactly the device's model
/// (ignoring capital letters and extra spaces). No guessing: anything else stays generic.
/// Stencils that come in views ("C9300-24P Front" / "C9300-24P Rear") use the front view.
pub fn stencil_matches(topo: &Topology, stencils: &[crate::stencils::CustomStencil]) -> Vec<Option<(usize, usize)>> {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    topo.devices
        .iter()
        .map(|d| {
            let model = norm(&d.platform);
            if model.is_empty() {
                return None;
            }
            // Best choice: no view word, then the front view, then whatever view exists.
            stencils
                .iter()
                .enumerate()
                .flat_map(|(si, st)| st.items.iter().enumerate().map(move |(ii, it)| (si, ii, split_view(&it.name))))
                .filter(|(_, _, (base, _))| *base == model)
                .min_by_key(|(_, _, (_, view))| *view)
                .map(|(si, ii, _)| (si, ii))
        })
        .collect()
}

#[cfg(test)]
pub fn build_page(doc: &mut Document, current: usize, topo: &Topology, routing: Routing) -> usize {
    build_page_with(doc, current, topo, routing, &[])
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

/// Give the root device an address (neighbour output never lists the device it came from).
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

/// The devices as they will be drawn: stack members that get their own box become devices of their own.
struct Expanded {
    topo: Topology,
    picks: Vec<Option<crate::vsdx_read::StencilItem>>,
    ties: Vec<Vec<usize>>,
    styles: Vec<StackStyle>,
    /// Which tie is the root's stack (drawn inside a frame), if it is shown as separate members.
    root_tie: Option<usize>,
}

fn expand(topo: &Topology, picks: &[Option<crate::vsdx_read::StencilItem>], include: Include) -> Expanded {
    let mut out = Topology { devices: Vec::new(), links: Vec::new(), root: None, notes: Vec::new() };
    let (mut e_picks, mut ties, mut styles, mut root_tie) = (Vec::new(), Vec::new(), Vec::new(), None);
    let mut names: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for (i, d) in topo.devices.iter().enumerate() {
        let pick = picks.get(i).cloned().flatten();
        let is_root = topo.root.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(&d.name));
        let stacked = d.members.len() >= 2;
        // The root is split when asked; any other stack is split only for stencils whose interfaces have four numbers.
        let separate = stacked && if is_root { include.stack } else { pick.is_some() && d.port_numbers >= 4 };
        if separate {
            let (mut group, mut list) = (Vec::new(), Vec::new());
            for m in &d.members {
                let mut dev = d.clone();
                dev.name = format!("{} ({m})", d.name);
                dev.stack_name = d.name.clone();
                dev.members = vec![*m];
                group.push(out.devices.len());
                list.push((*m, dev.name.clone()));
                out.devices.push(dev);
                e_picks.push(pick.clone());
                styles.push(StackStyle::None);
            }
            if is_root {
                root_tie = Some(ties.len());
            }
            ties.push(group);
            names.insert(d.name.to_lowercase(), list);
        } else {
            let n = d.members.len();
            let style = match (stacked && !is_root, pick.is_some() && d.port_numbers < 4) {
                (true, true) => StackStyle::Pictures(n),
                (true, false) => StackStyle::Outline(n),
                _ => StackStyle::None,
            };
            out.devices.push(d.clone());
            e_picks.push(pick);
            styles.push(style);
        }
    }
    let rename = |name: &str, port: &str| -> String {
        match names.get(&name.to_lowercase()) {
            Some(list) => {
                let m = port_numbers(port).first().copied();
                list.iter().find(|(x, _)| Some(*x) == m).or(list.first()).map(|x| x.1.clone()).unwrap_or_else(|| name.to_string())
            }
            None => name.to_string(),
        }
    };
    for l in &topo.links {
        out.links.push(Link { a: rename(&l.a, &l.a_port), b: rename(&l.b, &l.b_port), ..l.clone() });
    }
    Expanded { topo: out, picks: e_picks, ties, styles, root_tie }
}

/// One drawn device: its shapes, where each sits relative to the device's middle, and which one the links attach to.
struct Node {
    shapes: Vec<Shape>,
    rel: Vec<eframe::egui::Vec2>,
    primary: usize,
}

pub fn build_page_opts(doc: &mut Document, current: usize, topo: &Topology, routing: Routing, picks: &[Option<crate::vsdx_read::StencilItem>], include: Include) -> usize {
    let root_name = topo.root.clone();
    let ex = expand(topo, picks, include);
    let (topo, picks) = (&ex.topo, &ex.picks);
    let kinds: Vec<ShapeKind> = topo.devices.iter().map(guess_kind).collect();
    let tiers = layout_tiers(topo, &kinds, &ex.ties);
    let margin = 90.0f32;
    let reuse = doc.pages.get(current).is_some_and(|p| p.shapes.is_empty() && p.connectors.is_empty());
    let page_index = if reuse {
        current
    } else {
        let mut name = "Network topology".to_string();
        let mut k = 2;
        while doc.pages.iter().any(|p| p.name == name) {
            name = format!("Network topology {k}");
            k += 1;
        }
        doc.pages.push(Page::new(name));
        doc.pages.len() - 1
    };
    let mut ids: BTreeMap<String, u64> = BTreeMap::new();
    let tie_of: HashMap<usize, usize> = ex.ties.iter().enumerate().flat_map(|(g, m)| m.iter().map(move |i| (*i, g))).collect();
    let mut tie_group: HashMap<usize, u64> = HashMap::new();
    // Every device first, with pictures shrunk to fit a box (keeping their proportions).
    let mut made: BTreeMap<usize, Node> = BTreeMap::new();
    for (i, d) in topo.devices.iter().enumerate() {
        let mut base = Shape::new(0, kinds[i], pos2(0.0, 0.0));
        if let Some(Some(item)) = picks.get(i) {
            for (key, data) in &item.images {
                doc.images.entry(key.clone()).or_insert_with(|| data.clone());
            }
            base = item.shape.clone();
            base.group = None;
        }
        let fill_in = |s: &mut Shape, with_label: bool| {
            if with_label {
                s.text = d.name.clone();
            } else {
                s.text.clear();
            }
            s.data.push(DataField { label: "Hostname".into(), value: d.name.clone() });
            if include.ips && !d.ip.is_empty() {
                s.data.push(DataField { label: "IP address".into(), value: d.ip.clone() });
            }
            if !d.platform.is_empty() {
                s.data.push(DataField { label: "Model".into(), value: d.platform.clone() });
            }
            // From a running-config: subnets, other addresses, VLANs and described ports.
            if let Some(cfg) = &d.cfg {
                s.data.extend(crate::runconfig::device_fields(cfg, include, &linked_ports(topo, &d.name), d.members.first().copied().filter(|_| !d.stack_name.is_empty())));
            }
            // Members of one stack share this, so a value entered on one box is entered on all of them.
            let stack = if !d.stack_name.is_empty() { d.stack_name.clone() } else if matches!(ex.styles[i], StackStyle::Pictures(_)) { d.name.clone() } else { String::new() };
            if !stack.is_empty() {
                s.data.push(DataField { label: "Stack".into(), value: stack });
            }
        };
        let node = match ex.styles[i] {
            StackStyle::Pictures(n) => {
                // Pictures stacked one above the other, all inside the usual picture box, grouped as one object.
                let each = ((MAX_ICON.y - 4.0 * (n - 1) as f32) / n as f32).max(12.0);
                let fit = (MAX_ICON.x / base.size.x.max(1.0)).min(each / base.size.y.max(1.0)).min(1.0);
                let size = base.size * fit;
                let total = n as f32 * size.y + 4.0 * (n - 1) as f32;
                let gid = doc.alloc_id();
                let (mut shapes, mut rel) = (Vec::new(), Vec::new());
                for k in 0..n {
                    let mut s = base.clone();
                    s.id = doc.alloc_id();
                    s.size = size;
                    s.group = Some(gid);
                    // The name goes under the bottom picture; every picture carries the device's data.
                    fill_in(&mut s, k == n - 1);
                    shapes.push(s);
                    rel.push(vec2(0.0, -total / 2.0 + size.y / 2.0 + k as f32 * (size.y + 4.0)));
                }
                Node { shapes, rel, primary: 0 }
            }
            style => {
                let mut s = base;
                s.id = doc.alloc_id();
                let fit = (MAX_ICON.x / s.size.x.max(1.0)).min(MAX_ICON.y / s.size.y.max(1.0)).min(1.0);
                s.size *= fit;
                fill_in(&mut s, true);
                if let Some(g) = tie_of.get(&i).filter(|g| Some(**g) != ex.root_tie) {
                    s.group = Some(*tie_group.entry(*g).or_insert_with(|| doc.alloc_id()));
                }
                match style {
                    StackStyle::Outline(n) => {
                        // Generic icon for a stack: an extra outline around it and a small "2x" in the corner.
                        let gid = doc.alloc_id();
                        s.group = Some(gid);
                        let mut frame = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(0.0, 0.0));
                        frame.size = s.size + vec2(16.0, 16.0);
                        frame.style.no_fill = true;
                        frame.style.line = Color32::from_gray(0x80);
                        frame.style.line_width = 1.5;
                        frame.text.clear();
                        frame.group = Some(gid);
                        let mut note = Shape::new(doc.alloc_id(), ShapeKind::Text, pos2(0.0, 0.0));
                        note.size = vec2(34.0, 16.0);
                        note.text = format!("{n}x");
                        note.style.font_size = 10.0;
                        note.style.bold = true;
                        note.style.text_color = Color32::from_gray(0x50);
                        note.group = Some(gid);
                        let rel = vec![vec2(0.0, 0.0), vec2(0.0, 0.0), vec2(s.size.x / 2.0 - 17.0, -s.size.y / 2.0 + 10.0)];
                        Node { shapes: vec![frame, s, note], rel, primary: 1 }
                    }
                    _ => Node { shapes: vec![s], rel: vec![vec2(0.0, 0.0)], primary: 0 },
                }
            }
        };
        ids.insert(d.name.to_lowercase(), node.shapes[node.primary].id);
        made.insert(i, node);
    }
    // Every device gets an equal slot: the largest picture plus room for its name and address.
    let extent = |n: &Node| -> eframe::egui::Vec2 {
        let (mut w, mut h) = (0.0f32, 0.0f32);
        for (s, r) in n.shapes.iter().zip(&n.rel) {
            w = w.max((r.x.abs() + s.size.x / 2.0) * 2.0);
            h = h.max((r.y.abs() + s.size.y / 2.0) * 2.0);
        }
        vec2(w, h)
    };
    let max_w = made.values().map(|n| extent(n).x).fold(0.0, f32::max);
    let max_h = made.values().map(|n| extent(n).y).fold(0.0, f32::max);
    let has_ip = include.ips && topo.devices.iter().any(|d| !d.ip.is_empty());
    let slot_w = max_w.max(110.0) + 50.0;
    let label_h = if has_ip { 52.0 } else { 36.0 };
    let slot_h = max_h + label_h;
    let pitch = slot_h + 64.0;
    // A tier too wide for the page continues on the next row down; stack members never get split across rows.
    let cols = (((PAGE_WIDTH_TARGET - 2.0 * margin) / slot_w).floor() as usize).max(1);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for tier in &tiers {
        let mut cur: Vec<usize> = Vec::new();
        let mut at = 0;
        while at < tier.len() {
            let mut unit = vec![tier[at]];
            if let Some(g) = tie_of.get(&tier[at]) {
                while at + unit.len() < tier.len() && tie_of.get(&tier[at + unit.len()]) == Some(g) {
                    unit.push(tier[at + unit.len()]);
                }
            }
            if !cur.is_empty() && cur.len() + unit.len() > cols {
                rows.push(std::mem::take(&mut cur));
            }
            at += unit.len();
            cur.extend(unit);
        }
        if !cur.is_empty() {
            rows.push(cur);
        }
    }
    let widest = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let width = widest as f32 * slot_w + 2.0 * margin;
    let mut shapes: Vec<Shape> = Vec::new();
    for (row_no, chunk) in rows.iter().enumerate() {
        let x0 = (width - chunk.len() as f32 * slot_w) / 2.0 + slot_w / 2.0;
        let y = margin + row_no as f32 * pitch + max_h / 2.0;
        for (j, &i) in chunk.iter().enumerate() {
            let node = made.remove(&i).unwrap();
            let centre = pos2(x0 + j as f32 * slot_w, y);
            for (mut s, r) in node.shapes.into_iter().zip(node.rel) {
                s.center = centre + r;
                shapes.push(s);
            }
        }
    }
    let row_no = rows.len();
    // Stack members drawn as separate boxes (the root's, and any switch stack shown as side-by-side
    // stencils) sit together inside a frame labelled as the stack.
    for (g, members) in ex.ties.iter().enumerate() {
        let member_ids: Vec<u64> = members.iter().filter_map(|i| ids.get(&topo.devices[*i].name.to_lowercase()).copied()).collect();
        let mut bounds = Rect::NOTHING;
        for s in shapes.iter().filter(|s| member_ids.contains(&s.id)) {
            let b = s.bounds();
            bounds = bounds.union(b);
            bounds = bounds.union(Rect::from_min_max(b.min, pos2(b.max.x, b.max.y + label_h * 0.8)));
        }
        if !bounds.is_positive() {
            continue;
        }
        let name = match (ex.root_tie == Some(g), root_name.as_deref()) {
            (true, Some(root)) => root.to_string(),
            _ => members.first().map(|i| topo.devices[*i].stack_name.clone()).unwrap_or_default(),
        };
        let frame = Rect::from_min_max(pos2(bounds.min.x - 16.0, bounds.min.y - 34.0), pos2(bounds.max.x + 16.0, bounds.max.y + 10.0));
        let mut c = Shape::new(doc.alloc_id(), ShapeKind::Container, frame.center());
        c.size = frame.size();
        c.text = format!("{name} stack");
        // The frame travels with the members it surrounds.
        c.group = tie_group.get(&g).copied();
        shapes.insert(0, c);
    }
    let mut conns: Vec<Connector> = Vec::new();
    // Links between the same two devices (dual uplinks, port channels) get their own attach points,
    // spread along the facing sides, so they run side by side instead of on top of each other.
    let pair_key = |l: &Link| {
        let (x, y) = (l.a.to_lowercase(), l.b.to_lowercase());
        if x <= y { (x, y) } else { (y, x) }
    };
    let mut pair_total: BTreeMap<(String, String), usize> = BTreeMap::new();
    for l in &topo.links {
        *pair_total.entry(pair_key(l)).or_default() += 1;
    }
    let mut pair_seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut pair_lead: BTreeMap<(String, String), u64> = BTreeMap::new();
    for l in &topo.links {
        let (Some(&a), Some(&b)) = (ids.get(&l.a.to_lowercase()), ids.get(&l.b.to_lowercase())) else { continue };
        let id = doc.alloc_id();
        let key = pair_key(l);
        let total = pair_total[&key];
        let j = *pair_seen.entry(key).and_modify(|n| *n += 1).or_insert(0);
        let mut gap = LINK_GAP;
        // Links between two devices share one line out of the busier device (usually the core) and
        // only split apart on the last stretch into the other one.
        let degree = |name: &str| topo.links.iter().filter(|x| x.a.eq_ignore_ascii_case(name) || x.b.eq_ignore_ascii_case(name)).count();
        let (shape_a, shape_b) = (shapes.iter().find(|s| s.id == a), shapes.iter().find(|s| s.id == b));
        let mut split_at_end = true;
        let (from, to) = match (shape_a, shape_b) {
            (Some(sa), Some(sb)) if total > 1 => {
                let (dx, dy) = (sb.center.x - sa.center.x, sb.center.y - sa.center.y);
                let vertical = dy.abs() > 20.0;
                let (da, db) = (degree(&l.a), degree(&l.b));
                // Which end splits: the one on the less busy device (a tie: the lower one).
                split_at_end = if da != db { db < da } else if vertical { dy > 0.0 } else { dx > 0.0 };
                // The lines are spread over the narrower of the two facing sides, so all of them end on a shape.
                let room = if vertical { sa.size.x.min(sb.size.x) } else { sa.size.y.min(sb.size.y) } * 0.7;
                gap = (room / (total - 1) as f32).clamp(6.0, LINK_GAP);
                let spread = (j as f32 - (total - 1) as f32 / 2.0) * gap;
                // The point on the shape's real outline closest to a spot on the facing side.
                let attach = |s: &Shape, id: u64, facing_down: bool, facing_right: bool, off: f32| -> End {
                    let want = if vertical {
                        pos2(s.center.x + off, s.center.y + if facing_down { s.size.y / 2.0 } else { -s.size.y / 2.0 })
                    } else {
                        pos2(s.center.x + if facing_right { s.size.x / 2.0 } else { -s.size.x / 2.0 }, s.center.y + off)
                    };
                    let (_, _, fx, fy) = s.nearest_edge(want);
                    End::Edge { shape: id, fx, fy }
                };
                (
                    attach(sa, a, dy > 0.0, dx > 0.0, if split_at_end { 0.0 } else { spread }),
                    attach(sb, b, dy < 0.0, dx < 0.0, if split_at_end { spread } else { 0.0 }),
                )
            }
            _ => (End::Shape { shape: a }, End::Shape { shape: b }),
        };
        let mut c = Connector::new(id, from, to, routing);
        // The first link is routed normally; the others take its route and split off at the end.
        if total > 1 {
            if j == 0 {
                pair_lead.insert(pair_key(l), id);
            } else if let Some(lead) = pair_lead.get(&pair_key(l)) {
                c.parallel = Some((*lead, j as f32 * gap));
                c.bundle_end = Some(split_at_end);
            }
        }
        c.data = filter_link_data(&l.data, include);
        if let Some(t) = l.link_type {
            c.link_type = Some(t);
            let (col, w, pat) = t.look();
            (c.style.line, c.style.line_width, c.style.pattern) = (col, w, pat);
        }
        if include.ports {
            c.start_label = l.a_port.clone();
            c.end_label = l.b_port.clone();
        }
        c.end_arrow = ArrowHead::None;
        conns.push(c);
    }
    let height = margin * 2.0 + row_no.saturating_sub(1) as f32 * pitch + slot_h;
    let size = vec2(width.max(11.0 * PX_PER_INCH), height.max(8.5 * PX_PER_INCH));
    let page = &mut doc.pages[page_index];
    page.shapes = shapes;
    page.connectors = conns;
    // Show each device's address under its name.
    if has_ip && !page.data_graphics.iter().any(|g| g == "IP address") {
        page.data_graphics.push("IP address".into());
    }
    page.custom_size = Some(size);
    page.landscape = size.x > size.y;
    page_index
}

#[derive(Default)]
pub struct TopoState {
    pub open: bool,
    pub text: String,
    pub local: String,
    pub note: String,
    /// Draw matching devices with their vendor stencil instead of the generic icon.
    pub use_stencils: bool,
    /// Model of the root device, typed in (neighbour output never says what the device itself is).
    pub root_model: String,
    /// Address of the root device, typed in.
    pub root_ip: String,
    pub include: Include,
    /// Was the window showing last time round? (A close is noticed when this was true and `open` isn't.)
    pub was_open: bool,
    /// Opened from a device's right-click menu: what is pasted is added around that device on the current page.
    pub attach_to: Option<u64>,
    /// The second paste: a running-config in the neighbors window, or neighbor output in the config window.
    pub extra_text: String,
    /// The size the person dragged the window to (None: it is as big as its contents, up to the screen). Double-click the corner grip to go back.
    pub size: Option<egui::Vec2>,
    /// How big the window was last frame.
    pub last_size: egui::Vec2,
    /// Bumped each time the grip is double-clicked: a new window identity makes the window forget its dragged size and fit its contents.
    pub size_epoch: u32,
    /// Leave out the links on access ports (printers, phones, PCs): only for devices whose config was given.
    pub skip_access: bool,
    /// Keep only the links on ports matching these patterns (for example `1/1/*`, a switch's uplink module); empty keeps all.
    pub only_ports: String,
    /// What the pasted text was read as, kept until the text or a setting that matters changes: reading a big paste
    /// on every screen refresh made typing in the window sluggish.
    pub read_cache: Option<ReadCache>,
}

/// A pasted text, read once: the key says what it was read from.
#[derive(Clone)]
pub struct ReadCache {
    pub key: u64,
    pub found: std::rc::Rc<Topology>,
    pub matched: std::rc::Rc<Vec<Option<(usize, usize)>>>,
}


/// The ids of the two paste boxes in a builder window, so what the text boxes remember (their undo history keeps earlier
/// versions of the text) can be cleared when the window closes.
fn paste_box_ids(config: bool) -> [egui::Id; 2] {
    [egui::Id::unique(("topo-paste", config)), egui::Id::unique(("topo-paste-extra", config))]
}

/// What to say when text was pasted but nothing could be read from it.
pub fn nothing_found_message(config: bool) -> &'static str {
    if config {
        "No device configuration found in this text. Paste the output of show running-config (IOS, IOS-XE, NX-OS or ASA)."
    } else {
        "No neighbors found in this text. Paste the output of show cdp neighbors or show lldp neighbors (or a CSV of Device, Port, Neighbor, Neighbor port)."
    }
}

impl TopoState {
    /// Empty what belongs to one paste. The choices (addresses, ports, stack, stencils) are kept for next time.
    pub fn reset_paste(&mut self) {
        // The pasted texts are overwritten before they are let go, not just dropped.
        crate::privacy::wipe(&mut self.text);
        crate::privacy::wipe(&mut self.extra_text);
        crate::privacy::wipe(&mut self.local);
        self.note = String::new();
        self.root_model = String::new();
        self.root_ip = String::new();
        self.attach_to = None;
        self.read_cache = None;
    }

    /// A number that changes whenever what the window shows would change: the pasted texts, the typed names and
    /// the stencils available.
    pub fn read_key(&self, config: bool, stencils: usize) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (config, &self.text, &self.extra_text, &self.local, &self.root_model, &self.root_ip, stencils, self.skip_access, &self.only_ports).hash(&mut h);
        h.finish()
    }
}

fn shape_host(s: &Shape) -> String {
    s.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string()).unwrap_or_else(|| s.text.lines().next().unwrap_or("").trim().to_string())
}

/// Add what a neighbours paste found to a page, around the device `root_id`: new devices go in a row below it
/// (devices already on the page, found by hostname, are reused) and every link is drawn, with its port names.
/// Returns (devices added, links added).
pub fn add_neighbors_to_page(doc: &mut Document, page_idx: usize, root_id: u64, topo: &Topology, include: Include) -> (usize, usize) {
    let Some(root) = doc.pages.get(page_idx).and_then(|p| p.shape(root_id)).cloned() else { return (0, 0) };
    let mut ids: HashMap<String, u64> = HashMap::new();
    for s in &doc.pages[page_idx].shapes {
        let h = shape_host(s).to_lowercase();
        if !h.is_empty() && !s.kind.is_container() && s.kind != ShapeKind::Text {
            ids.entry(h).or_insert(s.id);
        }
    }
    // The paste's own device (the one the show commands ran on) is the device that was right-clicked.
    if let Some(r) = &topo.root {
        ids.insert(r.to_lowercase(), root_id);
    }
    let fresh: Vec<&Device> = topo.devices.iter().filter(|d| !ids.contains_key(&d.name.to_lowercase())).collect();
    let base = root.bounds();
    let per_row = 6usize;
    let (gap_x, gap_y) = (150.0f32, 130.0f32);
    let mut added = 0;
    for (n, d) in fresh.iter().enumerate() {
        let (row, col) = (n / per_row, n % per_row);
        let in_row = (fresh.len() - row * per_row).min(per_row);
        let x = root.center.x + (col as f32 - (in_row as f32 - 1.0) / 2.0) * gap_x;
        let y = base.max.y + 110.0 + row as f32 * gap_y;
        let id = doc.alloc_id();
        let mut s = Shape::new(id, guess_kind(d), pos2(x, y));
        s.text = d.name.clone();
        s.data.push(DataField { label: "Hostname".into(), value: d.name.clone() });
        if include.ips && !d.ip.is_empty() {
            s.data.push(DataField { label: "IP address".into(), value: d.ip.clone() });
        }
        if !d.platform.is_empty() {
            s.data.push(DataField { label: "Model".into(), value: d.platform.clone() });
        }
        doc.pages[page_idx].shapes.push(s);
        ids.insert(d.name.to_lowercase(), id);
        added += 1;
    }
    let mut links = 0;
    for l in &topo.links {
        let (Some(&a), Some(&b)) = (ids.get(&l.a.to_lowercase()), ids.get(&l.b.to_lowercase())) else { continue };
        if a == b {
            continue;
        }
        let (pa, pb) = if include.ports { (l.a_port.clone(), l.b_port.clone()) } else { (String::new(), String::new()) };
        let same = |c: &Connector| {
            let (f, t) = (c.from.glued_shape(), c.to.glued_shape());
            (f == Some(a) && t == Some(b) && c.start_label == pa && c.end_label == pb) || (f == Some(b) && t == Some(a) && c.start_label == pb && c.end_label == pa)
        };
        if doc.pages[page_idx].connectors.iter().any(same) {
            continue;
        }
        let id = doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        c.start_label = pa;
        c.end_label = pb;
        c.data = filter_link_data(&l.data, include);
        if let Some(t) = l.link_type {
            c.link_type = Some(t);
            let (col, w, pat) = t.look();
            (c.style.line, c.style.line_width, c.style.pattern) = (col, w, pat);
        }
        doc.pages[page_idx].connectors.push(c);
        links += 1;
    }
    (added, links)
}

/// Most bytes of one text file the paste box takes.
const MAX_PASTE_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Write one device's configuration (hostname, addresses, subnets, VLANs, described ports) into a shape's data.
fn put_device_config(shape: &mut Shape, dev: &Device, include: Include) -> bool {
    let Some(cfg) = &dev.cfg else { return false };
    let mut put = |label: &str, value: String| {
        if value.trim().is_empty() {
            return;
        }
        match shape.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(label)) {
            Some(d) => d.value = value,
            None => shape.data.push(DataField { label: label.into(), value }),
        }
    };
    put("Hostname", dev.name.clone());
    if include.ips {
        put("IP address", dev.ip.clone());
    }
    for f in crate::runconfig::device_fields(cfg, include, &std::collections::HashSet::new(), None) {
        put(&f.label, f.value);
    }
    if shape.text.trim().is_empty() {
        shape.text = dev.name.clone();
    }
    true
}

/// Put what a pasted running-config says (subnets, VLANs, extra addresses, described ports, the main address) on one device.
/// The configuration whose hostname matches the device is used, or the first one if none does.
pub fn add_config_to_shape(shape: &mut Shape, topo: &Topology, include: Include) -> bool {
    let want = shape_host(shape).to_lowercase();
    let Some(dev) = topo.devices.iter().find(|d| d.cfg.is_some() && d.name.to_lowercase() == want).or_else(|| topo.devices.iter().find(|d| d.cfg.is_some())) else { return false };
    put_device_config(shape, dev, include)
}

/// How a bulk import of pasted configs onto the drawn devices went.
#[derive(Default)]
pub struct ConfigImport {
    /// Configs pasted.
    pub configs: usize,
    /// Drawn devices (shapes, on any page) that were given a config.
    pub devices: usize,
    /// Names of configs that match no drawn device.
    pub unmatched: Vec<String>,
}

fn is_drawn_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

/// Which pasted configs belong to devices already in the drawing (any page), matched by hostname. Changes nothing.
pub fn existing_matches(doc: &Document, topo: &Topology) -> ConfigImport {
    let drawn: std::collections::HashSet<String> = doc.pages.iter().flat_map(|p| p.shapes.iter().filter(|s| is_drawn_device(s)).map(|s| shape_host(s).to_lowercase())).collect();
    let mut out = ConfigImport::default();
    for d in topo.devices.iter().filter(|d| d.cfg.is_some()) {
        out.configs += 1;
        if !drawn.contains(&d.name.to_lowercase()) {
            out.unmatched.push(d.name.clone());
        }
    }
    out
}

/// From Config > Add to drawn devices: each pasted config goes into the data of the device with the same hostname, wherever it is drawn
/// (a device on several pages gets it on each). Nothing is added to the drawing and no page is made.
pub fn apply_configs_to_existing(doc: &mut Document, topo: &Topology, include: Include) -> ConfigImport {
    let mut out = existing_matches(doc, topo);
    let by_name: std::collections::HashMap<String, &Device> = topo.devices.iter().filter(|d| d.cfg.is_some()).map(|d| (d.name.to_lowercase(), d)).collect();
    for p in &mut doc.pages {
        for s in p.shapes.iter_mut().filter(|s| is_drawn_device(s)) {
            if let Some(dev) = by_name.get(&shape_host(s).to_lowercase()) {
                // Keep the name the person drew it with: only its data is filled in.
                let drawn_name = shape_host(s);
                if put_device_config(s, dev, include) {
                    if let Some(h) = s.data.iter_mut().find(|d| d.label == "Hostname") {
                        h.value = drawn_name;
                    }
                    out.devices += 1;
                }
            }
        }
    }
    out
}

impl App {
    /// Right-click > Add neighbors: the neighbours window opens for this device.
    pub fn open_neighbors_for(&mut self, id: u64) {
        let Some(name) = self.cur().shape(id).map(shape_host) else { return };
        self.net.topo.reset_paste();
        self.net.topo.attach_to = Some(id);
        self.net.topo.local = name;
        self.net.topo.open = true;
    }

    /// Right-click > Add running config: the config window opens for this device.
    pub fn open_config_for(&mut self, id: u64) {
        let Some(name) = self.cur().shape(id).map(shape_host) else { return };
        self.net.cfg.reset_paste();
        self.net.cfg.attach_to = Some(id);
        self.net.cfg.local = name;
        self.net.cfg.open = true;
    }

    /// The neighbours builder and the running-config builder: one dialog, two separate sets of settings.
    pub fn topology_window(&mut self, ctx: &egui::Context) {
        self.topology_dialog(ctx, false);
        std::mem::swap(&mut self.net.topo, &mut self.net.cfg);
        self.topology_dialog(ctx, true);
        std::mem::swap(&mut self.net.topo, &mut self.net.cfg);
    }

    fn topology_dialog(&mut self, ctx: &egui::Context, config: bool) {
        if !self.net.topo.open {
            // Closed (X, the ribbon button or after drawing): the pasted text goes with the window.
            if self.net.topo.was_open {
                self.net.topo.was_open = false;
                self.net.topo.reset_paste();
                for id in paste_box_ids(config) {
                    crate::privacy::forget_text_state(ctx, id);
                }
            }
            return;
        }
        self.net.topo.was_open = true;
        let mut open = true;
        let mut build = false;
        let mut add_existing = false;
        let mut load = false;
        // The second paste (if any) is the other kind of output; the neighbor data is always the one that wins.
        let extra = if self.net.topo.extra_text.trim().is_empty() { None } else { Some(self.net.topo.extra_text.clone()) };
        // Read the paste only when it (or a setting that matters) changed, not on every screen refresh.
        let key = self.net.topo.read_key(config, self.custom_stencils.len());
        let cached = self.net.topo.read_cache.as_ref().filter(|c| c.key == key).cloned();
        let (found, matched) = match cached {
            Some(c) => (c.found, c.matched),
            None => {
                let mut f = match (config, &extra) {
                    (false, None) => parse(&self.net.topo.text, &self.net.topo.local),
                    (false, Some(cfg)) => parse_both(&self.net.topo.text, cfg, &self.net.topo.local),
                    (true, None) => parse_config(&self.net.topo.text, &self.net.topo.local),
                    (true, Some(nbrs)) => parse_both(nbrs, &self.net.topo.text, &self.net.topo.local),
                };
                apply_port_filter(&mut f, self.net.topo.skip_access, &self.net.topo.only_ports);
                apply_root_model(&mut f, &self.net.topo.root_model);
                apply_root_ip(&mut f, &self.net.topo.root_ip);
                let m = stencil_matches(&f, &self.custom_stencils);
                let (found, matched) = (std::rc::Rc::new(f), std::rc::Rc::new(m));
                self.net.topo.read_cache = Some(ReadCache { key, found: found.clone(), matched: matched.clone() });
                (found, matched)
            }
        };
        let root_name = found.root.clone();
        let n_matched = matched.iter().flatten().count();
        // From Config: how many of the pasted configs belong to devices that are already drawn.
        let existing = if config && self.net.topo.attach_to.is_none() { Some(existing_matches(&self.doc, &found)) } else { None };
        // The window opens big enough for every setting (it scrolls, and can be resized, on a screen too short for that);
        // the pasted-text boxes keep a fixed size and scroll only when their text is longer.
        // It opens in the middle of the window (and can be moved).
        let screen = ctx.content_rect();
        let room = (screen.height() - 24.0).max(240.0);
        let attached_name = self.net.topo.attach_to.and_then(|id| self.cur().shape(id)).map(shape_host);
        let title = match (&attached_name, config) {
            (Some(n), true) => format!("Add the running config of {n}"),
            (Some(n), false) => format!("Add the neighbors of {n}"),
            (None, true) => "Draw topology from running configs".to_string(),
            (None, false) => "Draw topology from neighbors".to_string(),
        };
        // By default the window is just big enough to show everything (or as tall as the screen allows). Drag the grip in its bottom-right
        // corner to make it bigger or smaller (a single scroll bar appears if it is smaller than its contents); double-click the grip to
        // fit the contents again.
        let user_size = self.net.topo.size;
        let mut window = crate::app::window(title).id(egui::Id::unique(("topo-window", config, self.net.topo.size_epoch))).open(&mut open).collapsible(false);
        window = match user_size {
            Some(sz) => window.resizable(false).fixed_size(sz),
            None => window.auto_sized().max_width(560.0).max_height(room),
        };
        let shown_window = window.pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center() + if config { vec2(40.0, 40.0) } else { vec2(0.0, 0.0) }).show(ctx, |ui| {
          // The grip is drawn last, in the window's bottom-right corner (see below); the content leaves room for it.
          let scroll_h = if user_size.is_some() { (ui.available_height() - 16.0).max(80.0) } else { room - 32.0 };
          egui::ScrollArea::vertical().max_height(scroll_h).auto_shrink([false, user_size.is_none()]).show(ui, |ui| {
            ui.label(RichText::new(if config { "Paste show running-config from one or several devices (or load several files at once)." } else { "Paste show cdp / lldp neighbors from one or several devices, or a CSV of device and port pairs." }).size(11.0).color(Color32::from_gray(100)))
                .on_hover_text(if config { "IOS, IOS-XE, NX-OS and ASA. Best for edge devices and for VLAN and address data. Links are only as good as the interface descriptions (\"to core-sw1 Te1/0/1\") and shared point-to-point subnets they come from; for switch-to-switch links use From Neighbors, whose data is live." } else { "Output of show cdp neighbors, show lldp neighbors (or their detail versions), or a table of Device, Port, Neighbor, Neighbor port as CSV. Use the detail form to get model names." });
            ui.add_space(4.0);
            // Nothing to paste yet? Fill the box with the made-up example network (28 devices) to try the Network tab with.
            if self.net.topo.text.trim().is_empty() && self.net.topo.attach_to.is_none() {
                if ui.button("Try the example network").on_hover_text("Fills the box with made-up text for the example network (File > From Template > Example network is the matching drawing)").clicked() {
                    self.net.topo.text = if config { crate::examples::example_configs() } else { crate::examples::example_neighbors() };
                    // The other kind of output goes in the second box, so one click gives a complete picture.
                    self.net.topo.extra_text = if config { crate::examples::example_neighbors() } else { crate::examples::example_configs() };
                }
                ui.add_space(2.0);
            }
            // The text box scrolls itself only when its text is longer than the box: an empty or short one lets the wheel scroll the window instead.
            let main_overflows = self.net.topo.text.lines().count() > 12;
            egui::ScrollArea::vertical().id_salt("topo-text").min_scrolled_height(190.0).max_height(190.0).auto_shrink([false, false]).scroll([false, main_overflows]).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.net.topo.text).id(paste_box_ids(config)[0]).desired_rows(10).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(if config { "core-sw1#show running-config\nhostname core-sw1\ninterface GigabitEthernet1/0/1\n description to ap-lobby\n switchport access vlan 10\n..." } else { "core-sw1#show cdp neighbors\nDevice ID  Local Intrfce  Holdtme  Capability  Platform  Port ID\n..." }));
            });
            ui.horizontal(|ui| {
                if ui.button("Load files\u{2026}").on_hover_text("Choose one or several text files; each is added to the box").clicked() {
                    load = true;
                }
                if !self.net.topo.text.is_empty() && ui.button("Clear").clicked() {
                    crate::privacy::wipe(&mut self.net.topo.text);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let configured = found.devices.iter().filter(|d| d.cfg.is_some()).count();
                let summary = if found.devices.is_empty() {
                    // Only once something has been pasted, and only to say it wasn't found.
                    if self.net.topo.text.trim().is_empty() { "Nothing recognised yet.".to_string() } else { nothing_found_message(config).to_string() }
                } else if configured > 0 {
                    format!("Found {} devices and {} links; read the running-config of {configured}.", found.devices.len(), found.links.len())
                } else {
                    format!("Found {} devices and {} links.", found.devices.len(), found.links.len())
                };
                let problem = found.devices.is_empty() && !self.net.topo.text.trim().is_empty();
                ui.label(if problem { RichText::new(summary).color(Color32::from_rgb(0xC6, 0x28, 0x28)) } else { RichText::new(summary) });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!found.devices.is_empty(), egui::Button::new(RichText::new(if attached_name.is_some() { "Add to the diagram" } else { "Draw the network" }).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                        build = true;
                    }
                    // Configs only: put them on the devices that are already drawn instead of making a new page.
                    if config && attached_name.is_none() {
                        let hover = match &existing {
                            Some(m) if m.configs > 0 => format!("Puts each pasted config's addresses, subnets, VLANs and described ports into the data of the matching device already in the drawing (matched by hostname); nothing is drawn. {} of {} configs match.", m.configs - m.unmatched.len(), m.configs),
                            _ => "Puts each pasted config's data on the matching device already in the drawing (matched by hostname); nothing is drawn.".to_string(),
                        };
                        if ui.add_enabled(existing.as_ref().is_some_and(|m| m.configs > m.unmatched.len()), egui::Button::new("Add to drawn devices")).on_hover_text(hover).clicked() {
                            add_existing = true;
                        }
                    }
                });
            });
            if let Some(m) = existing.as_ref().filter(|m| m.configs > 0) {
                ui.label(RichText::new(format!("{} of {} configs match a device already in the drawing{}.", m.configs - m.unmatched.len(), m.configs, if m.unmatched.is_empty() { String::new() } else { format!(" (no device called {}{})", m.unmatched.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if m.unmatched.len() > 3 { ", ..." } else { "" }) })).size(11.0).color(Color32::from_gray(100)));
            }
            // What the reader noticed (a description that disagrees with a neighbor, the two ends of a trunk that disagree).
            for n in found.notes.iter().take(2) {
                ui.label(RichText::new(format!("\u{26A0} {n}")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            }
            if found.notes.len() > 2 {
                egui::CollapsingHeader::new(format!("{} more notes", found.notes.len() - 2)).id_salt(("topo-notes", config)).show(ui, |ui| {
                    for n in found.notes.iter().skip(2).take(60) {
                        ui.label(RichText::new(format!("\u{26A0} {n}")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
                    }
                });
            }
            if found.links.is_empty() && found.devices.iter().any(|d| d.cfg.is_some()) {
                ui.label(RichText::new("No links could be worked out. Name the device at the far end in each interface description (for example \"to core-sw1 Te1/0/1\"), or paste show cdp neighbors too; the devices will be drawn without links.").size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            }
            {
                let inc = self.net.topo.include;
                let mut kept: Vec<&str> = vec!["names", "links"];
                for (on, what) in [(inc.ips, "IPs"), (inc.ports, "ports"), (inc.descriptions, "descriptions"), (inc.vlans, "VLANs")] {
                    if on {
                        kept.push(what);
                    }
                }
                ui.label(RichText::new(format!("Keeps: {}. Passwords and keys are never read.", kept.join(", "))).size(11.0).color(Color32::from_gray(110)));
            }
            if attached_name.is_none() {
                let (title, hint, sample) = if config {
                    ("Also add neighbors", "Optional: paste show cdp neighbors / show lldp neighbors too. The links come from the neighbors; where an interface description says something different, the neighbor wins.", "core-sw1#show cdp neighbors\nDevice ID  Local Intrfce  Holdtme  Capability  Platform  Port ID\n...")
                } else {
                    ("Also add the root device's running config", "Optional: paste the show running-config of the device these neighbors came from (or of any of them). Its VLANs, addresses and described ports are added; the neighbors decide the links, and where an interface description says something different, the neighbor wins.", "core-sw1#show running-config\nhostname core-sw1\ninterface GigabitEthernet1/0/1\n description to ap-lobby\n...")
                };
                egui::CollapsingHeader::new(title).id_salt(("topo-extra", config)).default_open(!self.net.topo.extra_text.trim().is_empty()).show(ui, |ui| {
                    ui.label(RichText::new(hint).size(11.0).color(Color32::from_gray(100)));
                    let extra_overflows = self.net.topo.extra_text.lines().count() > 5;
                    egui::ScrollArea::vertical().id_salt("topo-extra-text").min_scrolled_height(90.0).max_height(90.0).auto_shrink([false, false]).scroll([false, extra_overflows]).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut self.net.topo.extra_text).id(paste_box_ids(config)[1]).desired_rows(5).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(sample));
                    });
                });
            }
            egui::CollapsingHeader::new("Options: what to draw and include, stencils").id_salt(("topo-options", config)).default_open(false).show(ui, |ui| {
            if attached_name.is_none() {
                ui.horizontal(|ui| {
                    ui.label("This device is called");
                    ui.add(egui::TextEdit::singleline(&mut self.net.topo.local).desired_width(140.0).hint_text("if there's no prompt"));
                });
            }
            if !found.devices.is_empty() {
                ui.add_space(2.0);
                let with_model = found.devices.iter().filter(|d| !d.platform.is_empty()).count();
                if n_matched > 0 || with_model > 0 {
                    ui.label(format!("{n_matched} of {} entries match a vendor stencil. Would you like to use the vendor stencil?", found.devices.len()));
                    ui.radio_value(&mut self.net.topo.use_stencils, false, "No \u{2014} use generic icons (default)");
                    ui.radio_value(&mut self.net.topo.use_stencils, true, "Yes \u{2014} use the vendor stencil where the model name matches exactly");
                    // The device the output came from is never listed as its own neighbour, so say what it is.
                    if self.net.topo.use_stencils {
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            let who = root_name.as_deref().unwrap_or("the root device");
                            ui.label(format!("Model of {who}:"));
                            ui.add(egui::TextEdit::singleline(&mut self.net.topo.root_model).desired_width(170.0).hint_text("e.g. C9606R"));
                        });
                        // A typed model with no stencil of that name: say so and offer names that would match.
                        let typed = self.net.topo.root_model.trim().to_string();
                        let root_matched = root_name.as_ref().and_then(|r| found.devices.iter().position(|d| &d.name == r)).is_some_and(|i| matched[i].is_some());
                        if !typed.is_empty() && !root_matched {
                            let mut pick: Option<String> = None;
                            egui::Frame::new().fill(Color32::from_rgb(0xFF, 0xF4, 0xD6)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0xE0, 0xB0, 0x40))).inner_margin(egui::Margin::same(6)).corner_radius(3.0).show(ui, |ui| {
                                ui.label(RichText::new(format!("\"{typed}\" didn't match a stencil.")).strong().size(11.5));
                                let hints = suggest_models(&typed, &self.custom_stencils);
                                if hints.is_empty() {
                                    ui.label(RichText::new("No stencil has a similar name, so the root keeps the generic icon.").size(11.0));
                                } else {
                                    ui.label(RichText::new("Did you mean:").size(11.0));
                                    ui.horizontal_wrapped(|ui| {
                                        for h in hints {
                                            if ui.small_button(&h).clicked() {
                                                pick = Some(h);
                                            }
                                        }
                                    });
                                }
                            });
                            if let Some(p) = pick {
                                self.net.topo.root_model = p;
                            }
                        }
                        if root_name.is_none() {
                            ui.label(RichText::new("The root device isn't known from this text; add a prompt line like core1#show cdp neighbors, or fill in \"This device is called\" above.").size(11.0).color(Color32::from_gray(100)));
                        } else {
                            ui.label(RichText::new("Typed exactly as the stencil names it (front/back views are handled for you).").size(11.0).color(Color32::from_gray(100)));
                        }
                    }
                } else if !config {
                    ui.label(RichText::new("Model names only appear in the detail form (show cdp neighbors detail), so generic icons are used.").size(11.0).color(Color32::from_gray(100)));
                }
            }
            // Which ports to look at: a quick way to see the topology without every printer and phone.
            if config || !self.net.topo.extra_text.trim().is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new("Which ports to draw").strong().size(12.0));
                ui.checkbox(&mut self.net.topo.skip_access, "Leave out access ports (printers, phones, PCs)").on_hover_text("Links on ports a pasted config says are access ports are not drawn, nor are devices only reached through them");
                ui.horizontal(|ui| {
                    ui.label("Only ports like:");
                    ui.add(egui::TextEdit::singleline(&mut self.net.topo.only_ports).desired_width(150.0).hint_text("e.g. 1/1/*  or  Te*"));
                });
                ui.label(RichText::new("A pattern is matched against the port's numbers (1/1/* is the uplink module of a switch: Gi1/1/1, Te1/1/2...) or its whole name (Te*); * is any run of characters, ? is one; separate several with commas. Empty draws every port.").size(11.0).color(Color32::from_gray(100)));
            }
            // What to include depends on what the pasted text contains.
            let any_ip = found.devices.iter().any(|d| !d.ip.is_empty());
            let any_ports = found.links.iter().any(|l| !l.a_port.is_empty() || !l.b_port.is_empty());
            // The root is a switch stack when its own interfaces use two or more member numbers (Twe1/0/46, Twe2/0/46).
            let root_members = found.root.as_ref().and_then(|r| found.devices.iter().find(|d| &d.name == r)).map(|d| d.members.len()).filter(|n| *n >= 2);
            let any_desc = found.devices.iter().any(|d| d.cfg.as_ref().is_some_and(|c| c.ifaces.iter().any(|i| !i.description.is_empty()))) || found.links.iter().any(|l| l.data.iter().any(|d| d.label.contains("escription")));
            let any_vlan = found.devices.iter().any(|d| d.cfg.as_ref().is_some_and(|c| !c.vlans.is_empty() || !c.vlans_in_use().is_empty())) || found.links.iter().any(|l| l.data.iter().any(|d| d.label.contains("VLAN")));
            if any_ip || any_ports || any_desc || any_vlan || root_members.is_some() || root_name.is_some() {
                ui.add_space(2.0);
                ui.label(RichText::new("Include on the drawing").strong().size(12.0));
                if any_ip {
                    ui.checkbox(&mut self.net.topo.include.ips, "Include IP addresses and subnets");
                }
                if any_desc {
                    ui.checkbox(&mut self.net.topo.include.descriptions, "Include interface descriptions");
                }
                if any_vlan {
                    ui.checkbox(&mut self.net.topo.include.vlans, "Include VLAN numbers and names");
                }
                if let Some(r) = &root_name {
                    ui.horizontal(|ui| {
                        ui.label(format!("IP address of {r}:"));
                        ui.add(egui::TextEdit::singleline(&mut self.net.topo.root_ip).desired_width(130.0).hint_text("e.g. 10.1.0.1"));
                    });
                }
                if any_ports {
                    ui.checkbox(&mut self.net.topo.include.ports, "Include port information");
                }
                if any_ip || any_ports || any_desc || any_vlan {
                    ui.label(RichText::new("What you turn off is not stored in the drawing, its saved versions or its exports (not just hidden). Turn them off for a quick, clean view of the topology; leave them on for documentation.").size(11.0).color(Color32::from_gray(100)));
                }
                // Say exactly what will be kept before anything is drawn.
                let inc = self.net.topo.include;
                let kept = |on: bool, what: &str| if on { format!("\u{2713} {what}") } else { format!("\u{2717} {what} (left out)") };
                let mut lines = vec!["\u{2713} Device names (hostnames), the kind of device, its model where the paste gives one, and which devices are linked (needed to draw the network)".to_string()];
                if any_ip {
                    lines.push(kept(inc.ips, "IP addresses and subnets"));
                }
                if any_ports {
                    lines.push(kept(inc.ports, "Port names at the ends of links"));
                }
                if any_desc {
                    lines.push(kept(inc.descriptions, "Interface descriptions, as typed on the devices"));
                }
                if any_vlan {
                    lines.push(kept(inc.vlans, "VLAN numbers, VLAN names and allowed / native VLANs"));
                }
                lines.push("Trunk or access, shown by how a link is drawn, is kept either way. Nothing else from the paste (passwords, keys, SNMP communities) is read or kept.".to_string());
                lines.push("The pasted text itself is cleared when this window closes. The app can't clear copies the system or the clipboard may hold.".to_string());
                egui::Frame::new().fill(Color32::from_rgb(0xF1, 0xF5, 0xFB)).inner_margin(egui::Margin::same(6)).corner_radius(3.0).show(ui, |ui| {
                    ui.label(RichText::new("What the drawing and its exports will contain").strong().size(11.5));
                    for l in &lines {
                        ui.label(RichText::new(l).size(11.0));
                    }
                });
                // The stack question is its own group, after the addresses and ports.
                if root_members.is_some() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Switch stack").strong().size(12.0));
                    ui.checkbox(&mut self.net.topo.include.stack, "Treat the root as a switch stack");
                    ui.label(RichText::new("Off: the stack is one device. On: each member is its own box inside a stack frame.").size(11.0).color(Color32::from_gray(100)));
                }
            }
            });
            if !self.net.topo.note.is_empty() {
                ui.label(RichText::new(&self.net.topo.note).size(11.0).color(Color32::from_gray(90)));
            }
          });
          // The resize grip.
          let grip = egui::Rect::from_min_size(ui.max_rect().right_bottom() - vec2(16.0, 16.0), vec2(16.0, 16.0));
          let resp = ui.interact(grip, ui.scope_id().with("topo-grip"), egui::Sense::click_and_drag()).on_hover_text("Drag to make the window bigger or smaller. Double-click to fit its contents.").on_hover_cursor(egui::CursorIcon::ResizeNwSe);
          for k in [4.0, 8.0, 12.0] {
              ui.painter().line_segment([grip.right_bottom() - vec2(k, 2.0), grip.right_bottom() - vec2(2.0, k)], egui::Stroke::new(1.2, Color32::from_gray(150)));
          }
          if resp.double_clicked() {
              self.net.topo.size = None;
              self.net.topo.size_epoch += 1;
          } else if resp.dragged() {
              let from = self.net.topo.size.unwrap_or(self.net.topo.last_size);
              self.net.topo.size = Some((from + resp.drag_delta()).clamp(vec2(380.0, 200.0), vec2(screen.width() - 16.0, room)));
          }
        });
        if let Some(w) = shown_window {
            self.net.topo.last_size = w.response.rect.size();
        }
        if load
            && let Some(files) = rfd::FileDialog::new().add_filter("Text or CSV", &["txt", "log", "csv", "tsv", "out"]).pick_files() {
                // Several files at once are added one after the other.
                for p in files {
                    if std::fs::metadata(&p).is_ok_and(|m| m.len() > MAX_PASTE_FILE_BYTES) {
                        self.net.topo.note = format!("Skipped {}: it is larger than {} MB, which no pasted output is", p.file_name().unwrap_or_default().to_string_lossy(), MAX_PASTE_FILE_BYTES / (1024 * 1024));
                        continue;
                    }
                    match std::fs::read_to_string(&p) {
                        Ok(t) => {
                            if !self.net.topo.text.is_empty() && !self.net.topo.text.ends_with('\n') {
                                self.net.topo.text.push('\n');
                            }
                            self.net.topo.text.push_str(&t);
                        }
                        Err(e) => self.net.topo.note = format!("Couldn't read the file: {e}"),
                    }
                }
            }
        if add_existing {
            let include = self.net.topo.include;
            let m = existing_matches(&self.doc, &found);
            if m.configs > m.unmatched.len() {
                self.checkpoint();
                let r = apply_configs_to_existing(&mut self.doc, &found, include);
                self.status = format!("Added the configs to {} drawn device{} ({} config{} matched). No page was drawn.{}", r.devices, if r.devices == 1 { "" } else { "s" }, r.configs - r.unmatched.len(), if r.configs - r.unmatched.len() == 1 { "" } else { "s" }, if r.unmatched.is_empty() { String::new() } else { format!(" Not matched: {}{}.", r.unmatched.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if r.unmatched.len() > 5 { ", ..." } else { "" }) });
                open = false;
            }
        }
        if build && self.net.topo.attach_to.is_some() {
            // Opened from a device's right-click menu: add to the page, around that device.
            let root_id = self.net.topo.attach_to.unwrap_or(0);
            let include = self.net.topo.include;
            self.checkpoint();
            let page = self.page;
            if config {
                let done = self.cur_mut().shape_mut(root_id).map(|s| add_config_to_shape(s, &found, include)).unwrap_or(false);
                self.status = if done { "Added the configuration to the device: its subnets, VLANs, addresses and described ports are in its data.".to_string() } else { "That device is no longer on the page.".to_string() };
            } else {
                let (devices, links) = add_neighbors_to_page(&mut self.doc, page, root_id, &found, include);
                self.status = format!("Added {devices} device{} and {links} link{} around the device. The pasted text was cleared.", if devices == 1 { "" } else { "s" }, if links == 1 { "" } else { "s" });
            }
            self.selection = vec![Sel::Shape(root_id)];
            open = false;
        } else if build {
            self.checkpoint();
            let picks: Vec<Option<crate::vsdx_read::StencilItem>> = if self.net.topo.use_stencils {
                matched.iter().map(|m| m.and_then(|(si, ii)| self.custom_stencils.get(si).and_then(|st| st.items.get(ii)).cloned())).collect()
            } else {
                Vec::new()
            };
            let page = build_page_opts(&mut self.doc, self.page, &found, self.default_routing, &picks, self.net.topo.include);
            self.page = page;
            self.selection.clear();
            self.need_fit = true;
            self.status = format!("Drew {} devices and {} links. The pasted text was cleared; the details are stored on the devices (double-click an address to change it).", found.devices.len(), found.links.len());
            open = false;
        }
        self.net.topo.open = open;
        // Closing the window, by X or by drawing, empties it: a paste is not kept around.
        if !open {
            self.net.topo.was_open = false;
            self.net.topo.reset_paste();
            for id in paste_box_ids(config) {
                crate::privacy::forget_text_state(ctx, id);
            }
        }
    }
}

#[cfg(test)]
#[path = "topology_tests.rs"]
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
        // The neighbours the switch also reports: a printer on an access port and a phone.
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
        let mut h = crate::ui_tests::Harness::new();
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

