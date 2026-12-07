//! Read pasted `show running-config` output (IOS, IOS-XE, NX-OS, ASA) for the topology builder:
//! interface names, descriptions, addresses and masks, VLANs, trunk / access mode and port-channel
//! membership, from one device or several pasted together. Links between devices are worked out
//! from interface descriptions that name the device at the other end, and from point-to-point
//! subnets two devices share; the VLAN and address data lands in the same fields that the
//! VLAN and IP views are generated from.

use crate::limits::{INTERFACE_NUMBER_MAX, INTERFACE_PREFIX_MIN, PORT_CHANNEL_MAX, PREFIX_MAX, VLAN_MAX, VLAN_MIN};
use crate::model::{DataField, LinkType};
use crate::topology::{Topology, canonical_port};
use crate::vlanview::{Mode, parse_vlans};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::net::Ipv4Addr;

/// A list of VLANs as a switch holds it: everything except some, or only some.
#[derive(Clone, Debug, PartialEq)]
pub enum VlanSet {
    All(BTreeSet<u16>),
    Only(BTreeSet<u16>),
}

/// "1-4,7,10-12" for a set of VLAN numbers.
pub fn ranges(set: &BTreeSet<u16>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut it = set.iter().copied().peekable();
    while let Some(start) = it.next() {
        let mut end = start;
        // (checked: the last number a u16 holds has no "next one")
        while let Some(next) = end.checked_add(1).filter(|n| it.peek() == Some(n)) {
            end = next;
            it.next();
        }
        out.push(if end > start { format!("{start}-{end}") } else { start.to_string() });
    }
    out.join(",")
}

impl VlanSet {
    /// Every VLAN number in the set.
    pub fn members(&self) -> BTreeSet<u16> {
        match self {
            VlanSet::All(ex) => (VLAN_MIN..=VLAN_MAX).filter(|v| !ex.contains(v)).collect(),
            VlanSet::Only(s) => s.clone(),
        }
    }

    /// The text kept in a link's "Allowed VLANs" field.
    pub fn text(&self) -> String {
        match self {
            VlanSet::All(ex) if ex.is_empty() => "all".into(),
            VlanSet::All(ex) => ranges(&(1..=4094u16).filter(|v| !ex.contains(v)).collect()),
            VlanSet::Only(s) if s.is_empty() => "none".into(),
            VlanSet::Only(s) => ranges(s),
        }
    }

    /// Apply the rest of a `switchport trunk allowed vlan ...` line.
    fn apply(cur: Option<VlanSet>, args: &str) -> VlanSet {
        let a = args.trim().to_lowercase();
        let (word, rest) = a.split_once(char::is_whitespace).map(|(w, r)| (w, r.trim())).unwrap_or((a.as_str(), ""));
        // "all" spelled as 1-4094 is every VLAN, not none.
        let list = |s: &str| parse_vlans(s).unwrap_or_else(|| (VLAN_MIN..=VLAN_MAX).collect());
        match word {
            "all" => VlanSet::All(BTreeSet::new()),
            "none" => VlanSet::Only(BTreeSet::new()),
            "except" => VlanSet::All(list(rest)),
            "add" => match cur {
                Some(VlanSet::All(ex)) => VlanSet::All(ex.difference(&list(rest)).copied().collect()),
                Some(VlanSet::Only(s)) => VlanSet::Only(s.union(&list(rest)).copied().collect()),
                None => VlanSet::Only(list(rest)),
            },
            "remove" => match cur {
                Some(VlanSet::All(ex)) => VlanSet::All(ex.union(&list(rest)).copied().collect()),
                Some(VlanSet::Only(s)) => VlanSet::Only(s.difference(&list(rest)).copied().collect()),
                None => VlanSet::Only(BTreeSet::new()),
            },
            _ => VlanSet::Only(list(&a)),
        }
    }
}

/// Most interfaces one device's config is read for. Real devices stay well under it: a stack of six 48-port switches is about 300 ports, every VLAN with
/// its own routed interface (SVI) is 4,094, and even a 576-port chassis switch with all of those and its port-channels, loopbacks and sub-interfaces fits
/// in 8,192.
pub const MAX_INTERFACES: usize = 8_192;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Iface {
    /// Short form: Gi1/0/1, Eth1/1, Po1, Vlan10, Loopback0.
    pub name: String,
    pub description: String,
    pub addrs: Vec<(Ipv4Addr, u8)>,
    pub mode: Option<Mode>,
    pub allowed: Option<VlanSet>,
    pub native: Option<u16>,
    pub access: Option<u16>,
    pub voice: Option<u16>,
    /// VLAN of a sub-interface (encapsulation dot1Q 100).
    pub tag: Option<u16>,
    pub channel: Option<u32>,
    pub shutdown: bool,
    pub routed: bool,
    pub nameif: String,
    /// A speed set by hand on the port (`speed 1000`), in Mbit/s. Without one the port negotiates, and a running-config cannot say what it settled on.
    pub speed: Option<u32>,
    /// `duplex full` or `duplex half` set by hand (`duplex auto` leaves it to the port, and a running-config cannot say what it settled on).
    pub duplex: Option<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceConfig {
    pub hostname: String,
    /// "Firewall", "Switch" or "Router", as far as the config shows.
    pub caps: String,
    pub ifaces: Vec<Iface>,
    pub vlans: BTreeMap<u16, String>,
    asa: bool,
}

fn prefix_of_mask(mask: Ipv4Addr) -> Option<u8> {
    let m = u32::from(mask);
    (m.leading_ones() == m.count_ones()).then_some(m.count_ones() as u8).filter(|l| (INTERFACE_PREFIX_MIN..=PREFIX_MAX).contains(l))
}

/// "10.0.0.1 255.255.255.0", "10.0.0.1/24", "10.0.0.1 255.255.255.0 secondary", ASA "... standby 10.0.0.2".
fn parse_address(args: &str) -> Option<(Ipv4Addr, u8)> {
    let mut it = args.split_whitespace();
    let first = it.next()?;
    if let Some((a, l)) = first.split_once('/') {
        let len: u8 = l.parse().ok().filter(|l| (INTERFACE_PREFIX_MIN..=PREFIX_MAX).contains(l))?;
        return Some((a.parse().ok()?, len));
    }
    let addr: Ipv4Addr = first.parse().ok()?;
    let mask: Ipv4Addr = it.next()?.parse().ok()?;
    Some((addr, prefix_of_mask(mask)?))
}

impl Iface {
    fn new(name: String) -> Self {
        Iface { name, ..Default::default() }
    }

    fn is_channel(&self) -> bool {
        self.name.starts_with("Po")
    }

    pub(crate) fn channel_number(&self) -> Option<u32> {
        self.name.strip_prefix("Po").and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=PORT_CHANNEL_MAX).contains(n))
    }

    fn apply(&mut self, text: &str) {
        let lower = text.to_lowercase();
        let rest = |n: usize| text.get(n..).unwrap_or("").trim();
        let num = |s: &str| s.split_whitespace().next().and_then(crate::limits::vlan_from_text);
        if lower.starts_with("description") {
            self.description = rest(11).to_string();
        } else if lower == "shutdown" {
            self.shutdown = true;
        } else if lower == "no shutdown" {
            self.shutdown = false;
        } else if lower.starts_with("no ip address") {
            self.addrs.clear();
        } else if lower.starts_with("ip address ") {
            if let Some(a) = parse_address(rest(11)) {
                self.addrs.push(a);
            }
        } else if lower == "no switchport" {
            self.routed = true;
        } else if lower.starts_with("switchport mode ") {
            self.mode = match rest(16).to_lowercase().split_whitespace().next() {
                Some("trunk") => Some(Mode::Trunk),
                Some("access") => Some(Mode::Access),
                _ => None,
            };
        } else if lower.starts_with("switchport access vlan ") {
            self.access = num(rest(23));
        } else if lower.starts_with("switchport voice vlan ") {
            self.voice = num(rest(22));
        } else if lower.starts_with("switchport trunk native vlan ") {
            self.native = num(rest(29));
        } else if lower.starts_with("switchport trunk allowed vlan ") {
            self.allowed = Some(VlanSet::apply(self.allowed.take(), rest(30)));
        } else if lower.starts_with("channel-group ") {
            self.channel = rest(14).split_whitespace().next().and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=PORT_CHANNEL_MAX).contains(n));
        } else if lower.starts_with("encapsulation dot1q ") {
            self.tag = num(rest(20));
        } else if lower.starts_with("vlan ") {
            // ASA sub-interface
            self.tag = num(rest(5));
        } else if lower.starts_with("nameif ") {
            self.nameif = rest(7).to_string();
        } else if lower.starts_with("speed ") {
            // Only a number is a speed ("speed auto 100 1000" and "speed nonegotiate" leave it to the port).
            self.speed = rest(6).split_whitespace().next().and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=1_600_000).contains(n));
        } else if lower == "no speed" {
            self.speed = None;
        } else if lower.starts_with("duplex ") {
            self.duplex = match rest(7).to_lowercase().as_str() {
                "full" => Some("full"),
                "half" => Some("half"),
                _ => None,
            };
        } else if lower == "no duplex" {
            self.duplex = None;
        }
    }

    /// Trunk or access, as far as it's configured.
    pub fn effective_mode(&self) -> Option<Mode> {
        self.mode.or(if self.allowed.is_some() || self.native.is_some() {
            Some(Mode::Trunk)
        } else if self.access.is_some() {
            Some(Mode::Access)
        } else {
            None
        })
    }
}

/// The interfaces named by an `interface` line, including `interface range Gi1/0/1 - 4, Gi1/0/8`.
fn expand_interfaces(spec: &str) -> Vec<String> {
    let spec = spec.trim();
    let lower = spec.to_lowercase();
    if !lower.starts_with("range ") {
        return if spec.is_empty() { vec![] } else { vec![canonical_port(spec)] };
    }
    let mut out = Vec::new();
    let mut prefix_carry = String::new();
    for part in spec.get(6..).unwrap_or("").split(',') {
        let part = part.trim();
        let chars: Vec<char> = part.chars().collect();
        // A "-" between two numbers is a range; the one in "Port-channel1" is not.
        let dash = (1..chars.len().saturating_sub(1)).find(|&i| {
            chars[i] == '-' && chars[..i].iter().rev().find(|c| !c.is_whitespace()).is_some_and(|c| c.is_ascii_digit()) && chars[i + 1..].iter().find(|c| !c.is_whitespace()).is_some_and(|c| c.is_ascii_digit() || c.is_alphabetic())
        });
        let Some(d) = dash else {
            let name = if part.starts_with(|c: char| c.is_ascii_digit()) { format!("{prefix_carry}{part}") } else { part.to_string() };
            if !name.is_empty() {
                out.push(canonical_port(&name));
            }
            continue;
        };
        let left: String = chars[..d].iter().collect::<String>().trim().to_string();
        let right: String = chars[d + 1..].iter().collect::<String>().trim().to_string();
        let Some(split) = left.rfind(|c: char| !c.is_ascii_digit()).map(|i| i + 1) else { continue };
        let (stem, first) = left.split_at(split);
        let tail: String = right.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect();
        let (Ok(a), Ok(b)) = (first.parse::<u32>(), tail.parse::<u32>()) else { continue };
        if a > INTERFACE_NUMBER_MAX || b > INTERFACE_NUMBER_MAX {
            continue;
        }
        prefix_carry = stem.to_string();
        for n in a..=b.max(a) {
            if out.len() >= 256 {
                return out;
            }
            out.push(canonical_port(&format!("{stem}{n}")));
        }
    }
    out
}

/// Lines that belong to an interface even if the paste lost their indentation.
fn is_interface_command(lower: &str) -> bool {
    ["description", "ip address", "no ip address", "switchport", "no switchport", "channel-group", "shutdown", "no shutdown", "nameif", "security-level", "encapsulation", "speed", "duplex", "mtu", "spanning-tree", "negotiation", "storm-control", "power ", "service-policy", "ipv6", "ip ", "no ", "standby", "vrrp"].iter().any(|k| lower.starts_with(k))
}

enum Block {
    None,
    Iface(Vec<usize>),
    Vlan(Vec<u16>),
}

#[derive(Default)]
struct Reader {
    out: Vec<DeviceConfig>,
    cur: Option<DeviceConfig>,
    /// Name from a prompt (core1#show running-config) or the "This device is called" box.
    pending: String,
    asa_next: bool,
}

impl Reader {
    fn finish(&mut self) {
        self.asa_next = false;
        if let Some(mut c) = self.cur.take() {
            if c.ifaces.is_empty() && c.vlans.is_empty() {
                return;
            }
            let switchy = !c.vlans.is_empty() || c.ifaces.iter().any(|i| i.mode.is_some() || i.access.is_some() || i.allowed.is_some());
            c.caps = if c.asa {
                "Firewall"
            } else if switchy {
                "Switch"
            } else if c.ifaces.iter().any(|i| !i.addrs.is_empty()) {
                "Router"
            } else {
                ""
            }
            .into();
            if c.hostname.is_empty() {
                c.hostname = if self.pending.is_empty() { format!("Device {}", self.out.len() + 1) } else { self.pending.clone() };
            }
            // The same hostname pasted twice: the later paste replaces the earlier.
            self.out.retain(|o| !o.hostname.eq_ignore_ascii_case(&c.hostname));
            self.out.push(c);
        }
    }

    fn has_content(&self) -> bool {
        self.cur.as_ref().is_some_and(|c| !c.hostname.is_empty() || !c.ifaces.is_empty() || !c.vlans.is_empty())
    }

    fn device(&mut self) -> &mut DeviceConfig {
        let asa = self.asa_next;
        self.cur.get_or_insert_with(|| DeviceConfig { asa, ..Default::default() })
    }
}

impl DeviceConfig {
    fn iface(&mut self, name: &str) -> usize {
        match self.ifaces.iter().position(|i| i.name.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => {
                // A device holds at most this many interfaces: the lookup above is a scan, so a paste of a hundred thousand made-up ones could not be
                // allowed to run for minutes. Any beyond the limit are gathered on one extra entry instead of being added.
                if self.ifaces.len() > MAX_INTERFACES {
                    return self.ifaces.len() - 1;
                }
                self.ifaces.push(Iface::new(if self.ifaces.len() == MAX_INTERFACES { "(more interfaces than this program lists)".to_string() } else { name.to_string() }));
                self.ifaces.len() - 1
            }
        }
    }

    pub fn find(&self, port: &str) -> Option<&Iface> {
        let want = canonical_port(port);
        self.ifaces.iter().find(|i| i.name.eq_ignore_ascii_case(&want))
    }

    /// The address a device is best known by: a loopback, else a management port, else a VLAN
    /// interface (the lowest), else any routed interface.
    pub fn primary(&self) -> Option<(&Iface, Ipv4Addr, u8)> {
        let rank = |i: &Iface| {
            let n = i.name.to_lowercase();
            if n.starts_with("loopback") || n.starts_with("lo") {
                0
            } else if n.starts_with("mgmt") || n.starts_with("management") {
                1
            } else if n.starts_with("vlan") {
                2
            } else {
                3
            }
        };
        self.ifaces.iter().filter(|i| !i.addrs.is_empty()).min_by_key(|i| (rank(i), i.name.trim_start_matches(|c: char| c.is_alphabetic()).parse::<u32>().unwrap_or(0))).map(|i| (i, i.addrs[0].0, i.addrs[0].1))
    }

    /// The VLANs this device really uses on its own ports: access and voice VLANs, routed sub-interfaces and the VLAN
    /// interfaces that are up. A VLAN that is only declared ("vlan 30"), or only allowed on a trunk, is not in use
    /// here (a trunk's VLANs come from the link itself), so the switch isn't listed in every VLAN it merely knows.
    pub fn vlans_in_use(&self) -> BTreeSet<u16> {
        let mut v = BTreeSet::new();
        for i in self.ifaces.iter().filter(|i| !i.shutdown) {
            v.extend(i.access.iter().chain(i.voice.iter()).chain(i.tag.iter()));
            if let Some(n) = i.name.strip_prefix("Vlan").and_then(crate::limits::vlan_from_text) {
                v.insert(n);
            }
        }
        v
    }

    /// The networks of the device's addresses (host addresses on loopbacks left out).
    pub fn subnets(&self) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        for (a, l) in self.ifaces.iter().flat_map(|i| i.addrs.iter()) {
            if *l >= 32 {
                continue;
            }
            let mask = crate::limits::prefix_mask(*l);
            let t = format!("{}/{l}", Ipv4Addr::from(u32::from(*a) & mask));
            if !seen.contains(&t) {
                seen.push(t);
            }
        }
        seen
    }
}

/// Read every device configuration in the text. Never fails: lines it doesn't understand are skipped.
pub fn parse(text: &str, hint: &str) -> Vec<DeviceConfig> {
    // Another vendor's language (Aruba, Juniper, MikroTik, FortiGate, FortiSwitch, Arista speed lines) is turned into this one first.
    let translated = crate::vendorconfig::translate(text);
    let text = translated.as_deref().unwrap_or(text);
    let mut r = Reader { pending: hint.trim().to_string(), ..Default::default() };
    let mut block = Block::None;
    for raw in text.lines() {
        let line = raw.trim_end();
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        let lower = t.to_lowercase();
        // Prompt lines: core1#show running-config starts a device; any other show command ends it.
        if let Some(at) = t.find(['#', '>']) {
            let (host, cmd) = (&t[..at], t.get(at + 1..).unwrap_or("").trim().to_lowercase());
            if !host.is_empty() && !host.contains(char::is_whitespace) && (cmd.starts_with("sh") || cmd.starts_with("do sh")) {
                r.finish();
                block = Block::None;
                if cmd.contains("run") || cmd.contains("start") {
                    r.pending = host.split('.').next().unwrap_or(host).to_string();
                    r.asa_next = false;
                }
                continue;
            }
        }
        if lower.starts_with("building configuration") || lower.starts_with("current configuration") || lower.starts_with("!command:") || lower.starts_with("!running configuration") || lower.starts_with(": saved") || lower.starts_with("asa version") {
            if r.has_content() {
                r.finish();
            }
            if lower.starts_with("asa version") {
                r.asa_next = true;
            }
            block = Block::None;
            continue;
        }
        if lower == "end" && !indented {
            r.finish();
            block = Block::None;
            r.pending.clear();
            continue;
        }
        // A device that another vendor's config said is a firewall (FortiGate).
        if lower == "!diagramcraft firewall" {
            r.asa_next = true;
            block = Block::None;
            continue;
        }
        if t.starts_with('!') || t.starts_with(':') {
            block = Block::None;
            continue;
        }
        if let Some(spec) = lower.strip_prefix("interface ").and_then(|_| t.get(10..)) {
            let names = expand_interfaces(spec);
            let dev = r.device();
            let idx: Vec<usize> = names.iter().map(|n| dev.iface(n)).collect();
            block = Block::Iface(idx);
            continue;
        }
        if let Block::Iface(idx) = &block
            && (indented || is_interface_command(&lower)) {
                let idx = idx.clone();
                if let Some(dev) = r.cur.as_mut() {
                    for i in idx {
                        if let Some(f) = dev.ifaces.get_mut(i) {
                            f.apply(t);
                        }
                    }
                }
                continue;
            }
        if let Block::Vlan(ids) = &block {
            if lower.starts_with("name ") {
                let name = t.get(5..).unwrap_or("").trim().to_string();
                let ids = ids.clone();
                if let Some(dev) = r.cur.as_mut() {
                    for id in ids {
                        dev.vlans.insert(id, name.clone());
                    }
                }
                continue;
            }
            if indented {
                continue;
            }
        }
        block = Block::None;
        if lower.starts_with("hostname ") {
            let name = t.get(9..).unwrap_or("").trim().split('.').next().unwrap_or("").to_string();
            if name.is_empty() {
                continue;
            }
            if r.cur.as_ref().is_some_and(|c| !c.hostname.is_empty()) {
                r.finish();
            }
            r.device().hostname = name;
        } else if lower.starts_with("vlan ") && !indented {
            let rest = t.get(5..).unwrap_or("").trim();
            if rest.starts_with(|c: char| c.is_ascii_digit()) {
                let ids: Vec<u16> = parse_vlans(rest).unwrap_or_default().into_iter().filter(|v| (1..=4094).contains(v)).collect();
                if !ids.is_empty() {
                    let dev = r.device();
                    for id in &ids {
                        dev.vlans.entry(*id).or_default();
                    }
                    block = Block::Vlan(ids);
                }
            }
        }
    }
    r.finish();
    r.out
}

/// Which interface of `cfg` the text names, with its trunk / access settings filled in from its port-channel.
struct Effective {
    mode: Option<Mode>,
    allowed: Option<VlanSet>,
    native: Option<u16>,
    access: Option<u16>,
    channel: Option<String>,
    description: String,
    addr: Option<(Ipv4Addr, u8)>,
    speed: Option<u32>,
    duplex: Option<&'static str>,
}

fn effective(cfg: &DeviceConfig, i: &Iface) -> Effective {
    let po = i.channel.and_then(|n| cfg.ifaces.iter().find(|p| p.channel_number() == Some(n)));
    Effective {
        mode: i.effective_mode().or(po.and_then(|p| p.effective_mode())),
        allowed: i.allowed.clone().or(po.and_then(|p| p.allowed.clone())),
        native: i.native.or(po.and_then(|p| p.native)),
        access: i.access.or(po.and_then(|p| p.access)),
        channel: if i.is_channel() { Some(i.name.clone()) } else { i.channel.map(|n| format!("Po{n}")) },
        description: i.description.clone(),
        addr: i.addrs.first().copied(),
        speed: i.speed.or(po.and_then(|p| p.speed)),
        duplex: i.duplex.or(po.and_then(|p| p.duplex)),
    }
}

/// 10000 -> "10G", 2500 -> "2.5G", 100 -> "100M".
pub fn speed_text(mbps: u32) -> String {
    if mbps >= 1000 && mbps.is_multiple_of(100) {
        if mbps.is_multiple_of(1000) { format!("{}G", mbps / 1000) } else { format!("{}G", mbps as f64 / 1000.0) }
    } else {
        format!("{mbps}M")
    }
}

fn network(a: Ipv4Addr, l: u8) -> String {
    let mask = crate::limits::prefix_mask(l);
    format!("{}/{l}", Ipv4Addr::from(u32::from(a) & mask))
}

/// Link data for the two ends of a link: the fields the VLAN view reads, and its link type.
pub fn link_fields(a: Option<(&DeviceConfig, &Iface)>, b: Option<(&DeviceConfig, &Iface)>) -> (Vec<DataField>, Option<LinkType>) {
    let (ea, eb) = (a.map(|(c, i)| effective(c, i)), b.map(|(c, i)| effective(c, i)));
    let mut data: Vec<DataField> = Vec::new();
    let mut put = |label: &str, value: String| {
        if !value.is_empty() {
            data.push(DataField { label: label.into(), value });
        }
    };
    let both = || ea.iter().chain(eb.iter());
    let mode = if both().any(|e| e.mode == Some(Mode::Trunk)) { Some(Mode::Trunk) } else { both().find_map(|e| e.mode) };
    // What the two ends disagree about: said once, with each device's own value.
    let (name_a, name_b) = (a.map(|(c, _)| c.hostname.clone()).unwrap_or_default(), b.map(|(c, _)| c.hostname.clone()).unwrap_or_default());
    let mut mismatch: Vec<String> = Vec::new();
    if let (Some(x), Some(y)) = (ea.as_ref().and_then(|e| e.mode), eb.as_ref().and_then(|e| e.mode))
        && x != y {
            let word = |m: Mode| if m == Mode::Trunk { "trunk" } else { "access" };
            mismatch.push(format!("mode: {name_a} {}, {name_b} {}", word(x), word(y)));
        }
    // Only a speed written on a port is known from a running-config; a port left to negotiate shows nothing here.
    let (sa, sb) = (ea.as_ref().and_then(|e| e.speed), eb.as_ref().and_then(|e| e.speed));
    if let (Some(x), Some(y)) = (sa, sb)
        && x != y {
            mismatch.push(format!("speed: {name_a} {}, {name_b} {}", speed_text(x), speed_text(y)));
        }
    put("Speed", sa.into_iter().chain(sb).min().map(speed_text).unwrap_or_default());
    // Duplex the same way. Full at one end and half at the other is the classic cause of a slow link with errors.
    let (da, db) = (ea.as_ref().and_then(|e| e.duplex), eb.as_ref().and_then(|e| e.duplex));
    if let (Some(x), Some(y)) = (da, db)
        && x != y {
            mismatch.push(format!("duplex: {name_a} {x}, {name_b} {y}"));
        }
    put("Duplex", da.or(db).map(str::to_string).unwrap_or_default());
    match mode {
        Some(Mode::Trunk) => {
            put("Mode", "trunk".into());
            // Both ends' allowed lists: the link carries only what both allow.
            let (la, lb) = (ea.as_ref().and_then(|e| e.allowed.clone()), eb.as_ref().and_then(|e| e.allowed.clone()));
            let allowed = match (&la, &lb) {
                (Some(x), Some(y)) => {
                    let (mx, my) = (x.members(), y.members());
                    if mx != my {
                        mismatch.push(format!("allowed VLANs: {name_a} {}, {name_b} {}", x.text(), y.text()));
                    }
                    let both_all = mx.len() == (VLAN_MAX - VLAN_MIN + 1) as usize && my.len() == mx.len();
                    if both_all { "all".to_string() } else if mx.intersection(&my).next().is_none() { "none".to_string() } else { ranges(&mx.intersection(&my).copied().collect()) }
                }
                (Some(x), None) | (None, Some(x)) => x.text(),
                (None, None) => "all".into(),
            };
            put("Allowed VLANs", allowed);
            if let (Some(x), Some(y)) = (ea.as_ref().and_then(|e| e.native), eb.as_ref().and_then(|e| e.native))
                && x != y {
                    mismatch.push(format!("native VLAN: {name_a} {x}, {name_b} {y}"));
                }
            put("Native VLAN", both().find_map(|e| e.native).map(|v| v.to_string()).unwrap_or_default());
        }
        Some(Mode::Access) => {
            put("Mode", "access".into());
            put("Access VLAN", both().find_map(|e| e.access).map(|v| v.to_string()).unwrap_or_default());
        }
        None => {}
    }
    put("Mismatch", mismatch.join("; "));
    let chans: Vec<String> = both().filter_map(|e| e.channel.clone()).collect();
    put("Port-channel", chans.join(" / "));
    put("Description", ea.as_ref().map(|e| e.description.clone()).unwrap_or_default());
    put("Far description", eb.as_ref().map(|e| e.description.clone()).filter(|d| Some(d) != ea.as_ref().map(|e| &e.description)).unwrap_or_default());
    if let (Some(x), Some(y)) = (ea.as_ref().and_then(|e| e.addr), eb.as_ref().and_then(|e| e.addr))
        && network(x.0, x.1) == network(y.0, y.1) {
            put("Subnet", network(x.0, x.1));
        }
    let kind = match mode {
        Some(Mode::Trunk) => Some(LinkType::Trunk),
        Some(Mode::Access) => Some(LinkType::Access),
        None => None,
    };
    (data, kind)
}

/// The data fields a device gets from its configuration. `linked` holds the ports that are the end of a drawn link
/// (they are described on the link itself); `member` limits the ports shown to one member of a stack.
pub fn device_fields(cfg: &DeviceConfig, inc: crate::topology::Include, linked: &HashSet<String>, member: Option<u32>) -> Vec<DataField> {
    let show_ips = inc.ips;
    let mut out: Vec<DataField> = Vec::new();
    let primary = cfg.primary().map(|(i, a, l)| (i.name.clone(), a, l));
    if show_ips {
        let subnets = cfg.subnets();
        if !subnets.is_empty() {
            out.push(DataField { label: "Subnet".into(), value: subnets.join(", ") });
        }
        for i in &cfg.ifaces {
            for (n, (a, l)) in i.addrs.iter().enumerate() {
                if n == 0 && primary.as_ref().is_some_and(|p| p.0 == i.name && p.1 == *a) {
                    continue;
                }
                out.push(DataField { label: format!("IP {}", i.name), value: format!("{a}/{l}") });
            }
        }
    }
    let ids = cfg.vlans_in_use();
    if inc.vlans && !ids.is_empty() {
        out.push(DataField { label: "VLANs".into(), value: ranges(&ids) });
    }
    let defined: BTreeSet<u16> = cfg.vlans.keys().copied().filter(|v| !ids.contains(v)).collect();
    if inc.vlans && !defined.is_empty() {
        out.push(DataField { label: "VLANs defined".into(), value: ranges(&defined) });
    }
    let named: Vec<String> = cfg.vlans.iter().filter(|(_, n)| !n.is_empty()).map(|(id, n)| format!("{id}={n}")).collect();
    if inc.vlans && !named.is_empty() {
        out.push(DataField { label: "VLAN names".into(), value: named.join("; ") });
    }
    // Described ports that no drawn link uses.
    let mut shown = 0;
    for i in &cfg.ifaces {
        if !inc.descriptions || shown >= 40 || i.description.is_empty() || linked.contains(&i.name.to_lowercase()) || i.name.starts_with("Vlan") || i.name.starts_with("Loopback") {
            continue;
        }
        if let (Some(m), Some(first)) = (member, crate::topology::port_numbers(&i.name).first())
            && crate::topology::port_numbers(&i.name).len() >= 3 && *first != m {
                continue;
            }
        let mut bits = vec![i.description.clone()];
        let e = effective(cfg, i);
        match e.mode {
            Some(Mode::Access) if inc.vlans => bits.push(e.access.map(|v| format!("access VLAN {v}")).unwrap_or_else(|| "access".into())),
            Some(Mode::Access) => bits.push("access".into()),
            Some(Mode::Trunk) => bits.push("trunk".into()),
            None => {}
        }
        out.push(DataField { label: format!("Port {}", i.name), value: bits.join(" | ") });
        shown += 1;
    }
    out
}

// ---------------------------------------------------------------- joining configs to the topology

/// A port name written in a description ("Gi1/0/1", "Te1/1/1", "Eth1/1", "Po1"), in its short form.
fn port_token(tok: &str) -> Option<String> {
    let tok = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let at = tok.find(|c: char| c.is_ascii_digit())?;
    let (kind, rest) = tok.split_at(at);
    if rest.chars().any(|c| !(c.is_ascii_digit() || matches!(c, '/' | '.' | ':'))) {
        return None;
    }
    crate::topology::port_kind_short(kind).is_some().then(|| canonical_port(tok))
}

/// The device a description names, and the port it mentions after the name.
fn find_peer(desc: &str, own: &str, names: &[String]) -> Option<(String, Option<String>)> {
    let tokens: Vec<&str> = desc.split(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))).filter(|t| !t.is_empty()).collect();
    for (n, tok) in tokens.iter().enumerate() {
        let t = tok.trim_matches('.');
        let short = t.split('.').next().unwrap_or(t);
        let hit = names.iter().filter(|x| !x.eq_ignore_ascii_case(own)).find(|x| x.eq_ignore_ascii_case(t) || x.eq_ignore_ascii_case(short));
        if let Some(name) = hit {
            let port = tokens[n + 1..].iter().find_map(|x| port_token(x));
            return Some((name.clone(), port));
        }
    }
    None
}

fn has_link_at(topo: &Topology, dev: &str, port: &str) -> bool {
    has_link_in(&topo.links, dev, port)
}

fn has_link_in(links: &[crate::topology::Link], dev: &str, port: &str) -> bool {
    links.iter().any(|l| (l.a.eq_ignore_ascii_case(dev) && l.a_port.eq_ignore_ascii_case(port)) || (l.b.eq_ignore_ascii_case(dev) && l.b_port.eq_ignore_ascii_case(port)))
}

fn linked_between(topo: &Topology, a: &str, b: &str) -> bool {
    topo.links.iter().any(|l| (l.a.eq_ignore_ascii_case(a) && l.b.eq_ignore_ascii_case(b)) || (l.a.eq_ignore_ascii_case(b) && l.b.eq_ignore_ascii_case(a)))
}

/// Put the configs into the topology: devices (with what they hold), then the links their interfaces imply.
pub fn merge(topo: &mut Topology, cfgs: Vec<DeviceConfig>) {
    merge_over(topo, cfgs, 0);
}

/// Like `merge`, for a topology that already holds neighbor (CDP / LLDP) links: the first `locked` links are live
/// data, so when an interface description disagrees with one of them (it names a device at the other end of a port
/// a neighbor already accounts for, or a port the neighbor says goes elsewhere), the neighbor wins.
pub fn merge_over(topo: &mut Topology, cfgs: Vec<DeviceConfig>, locked: usize) {
    for c in &cfgs {
        let primary = c.primary().map(|(_, a, l)| format!("{a}/{l}"));
        let d = topo.device(&c.hostname);
        if d.caps.is_empty() {
            d.caps = c.caps.clone();
        }
        if let Some(p) = primary {
            d.ip = p;
        }
        d.cfg = Some(c.clone());
    }
    let names: Vec<String> = topo.devices.iter().map(|d| d.name.clone()).collect();
    // 1. Interface descriptions that name the device at the other end.
    for c in &cfgs {
        for i in c.ifaces.iter().filter(|i| !i.shutdown && !i.description.is_empty()) {
            let Some((peer, mut port)) = find_peer(&i.description, &c.hostname, &names) else { continue };
            // A port-channel whose members are described as going to the same device is drawn as those member links.
            if let Some(n) = i.channel_number()
                && c.ifaces.iter().any(|m| m.channel == Some(n) && find_peer(&m.description, &c.hostname, &names).is_some_and(|p| p.0 == peer)) {
                    continue;
                }
            if has_link_at(topo, &c.hostname, &i.name) {
                continue;
            }
            if locked > 0 {
                let theirs = &topo.links[..locked.min(topo.links.len())];
                let joined = theirs.iter().any(|l| (l.a.eq_ignore_ascii_case(&c.hostname) && l.b.eq_ignore_ascii_case(&peer)) || (l.b.eq_ignore_ascii_case(&c.hostname) && l.a.eq_ignore_ascii_case(&peer)));
                // A vague description (no port named) for a pair a neighbor already joins, or a port the neighbor
                // already uses, is left out.
                let vague_and_joined = port.is_none() && joined;
                let port_taken = port.as_deref().is_some_and(|p| has_link_in(theirs, &peer, p));
                if vague_and_joined || port_taken {
                    if port_taken {
                        topo.notes.push(format!("{} {} says it goes to {peer}, but the neighbor data says otherwise; the neighbor data was kept.", c.hostname, i.name));
                    }
                    continue;
                }
            }
            // Named far port already in use by another link: the first description wins and the clash is reported.
            if let Some(p) = port.as_deref().filter(|p| has_link_at(topo, &peer, p)) {
                topo.notes.push(format!("{} {} says it goes to {peer} {p}, but {peer} {p} is already linked elsewhere; that link was not drawn.", c.hostname, i.name));
                continue;
            }
            let far = cfgs.iter().find(|x| x.hostname.eq_ignore_ascii_case(&peer));
            if port.is_none() {
                // The other end's own description of this link names the port it is on.
                port = far.and_then(|f| f.ifaces.iter().find(|j| !j.shutdown && !has_link_at(topo, &peer, &j.name) && find_peer(&j.description, &peer, &names).is_some_and(|p| p.0.eq_ignore_ascii_case(&c.hostname) && p.1.as_deref().is_none_or(|x| x.eq_ignore_ascii_case(&i.name)))).map(|j| j.name.clone()));
            }
            topo.add_link(&c.hostname, &i.name, &peer, port.as_deref().unwrap_or(""));
        }
    }
    // 2. Point-to-point subnets (/29 to /31) that exactly two devices share, for devices no description joined.
    let mut by_net: BTreeMap<String, Vec<(&DeviceConfig, &Iface)>> = BTreeMap::new();
    for c in &cfgs {
        for i in c.ifaces.iter().filter(|i| !i.shutdown) {
            for (a, l) in &i.addrs {
                if (29..=31).contains(l) {
                    by_net.entry(network(*a, *l)).or_default().push((c, i));
                }
            }
        }
    }
    for members in by_net.values() {
        let hosts: BTreeSet<String> = members.iter().map(|(c, _)| c.hostname.to_lowercase()).collect();
        if members.len() == 2 && hosts.len() == 2 && !linked_between(topo, &members[0].0.hostname, &members[1].0.hostname) {
            topo.add_link(&members[0].0.hostname, &members[0].1.name, &members[1].0.hostname, &members[1].1.name);
        }
    }
    // 3. What each configured end says about its link.
    for k in 0..topo.links.len() {
        let l = topo.links[k].clone();
        let end = |dev: &str, port: &str| -> Option<(&DeviceConfig, &Iface)> {
            let c = cfgs.iter().find(|c| c.hostname.eq_ignore_ascii_case(dev))?;
            c.find(port).map(|i| (c, i))
        };
        let (data, kind) = link_fields(end(&l.a, &l.a_port), end(&l.b, &l.b_port));
        if let Some(m) = data.iter().find(|d| d.label == "Mismatch") {
            topo.notes.push(format!("The two ends of {} {} to {} {} disagree ({}).", l.a, l.a_port, l.b, l.b_port, m.value));
        }
        topo.links[k].data = data;
        topo.links[k].link_type = kind;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::model::{Document, Routing};

    const IOS: &str = "\
core-sw1#show running-config
Building configuration...

Current configuration : 3412 bytes
!
hostname core-sw1
!
vlan 10
 name Users
vlan 20
 name Voice
vlan 30,40
!
interface Loopback0
 ip address 10.255.0.1 255.255.255.255
!
interface Port-channel1
 description Uplink to dist-sw2
 switchport mode trunk
 switchport trunk allowed vlan 10,20
 switchport trunk native vlan 99
!
interface TenGigabitEthernet1/1/1
 description to dist-sw2 Te1/1/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20,30-35
 switchport trunk allowed vlan add 40
 channel-group 1 mode active
!
interface GigabitEthernet1/0/1
 description printer
 switchport access vlan 10
 switchport mode access
 spanning-tree portfast
!
interface range GigabitEthernet1/0/2 - 3
 switchport access vlan 20
 switchport mode access
!
interface Vlan10
 ip address 10.1.10.1 255.255.255.0
!
interface Vlan20
 ip address 10.1.20.1 255.255.255.0 secondary
 ip address 10.1.21.1 255.255.255.0
 shutdown
!
interface GigabitEthernet0/0
 no switchport
 description to edge-fw1 Gi0/1
 ip address 192.168.0.1 255.255.255.252
end
dist-sw2#show running-config
hostname dist-sw2
vlan 10
interface TenGigabitEthernet1/1/1
 description to core-sw1 Te1/1/1
 switchport mode trunk
 channel-group 1 mode active
interface Port-channel1
 description Uplink to core-sw1
 switchport trunk allowed vlan 10,20
 switchport trunk native vlan 99
interface GigabitEthernet1/0/24
 description to edge-sw3
 switchport trunk allowed vlan 10
end
";

    const ASA: &str = "\
: Saved
ASA Version 9.12(4)
!
hostname edge-fw1
!
interface GigabitEthernet0/1
 nameif inside
 security-level 100
 description to core-sw1 Gi0/0
 ip address 192.168.0.2 255.255.255.252
!
interface GigabitEthernet0/2.100
 vlan 100
 nameif dmz
 ip address 172.16.0.1 255.255.255.0 standby 172.16.0.2
!
interface Management0/0
 management-only
 ip address 10.9.9.9/24
";

    const NXOS: &str = "\
!Command: show running-config
version 9.3(5)
hostname nx-agg1
vlan 100,200
vlan 300
  name Servers
interface Ethernet1/1
  description to core-sw1
  switchport
  switchport mode trunk
  switchport trunk allowed vlan 100,200
  channel-group 10 mode active
interface port-channel10
  switchport mode trunk
  switchport trunk native vlan 100
interface Vlan100
  ip address 10.100.0.2/24
interface mgmt0
  ip address 172.31.0.5/24
";

    #[test]
    fn ios_config_gives_interfaces_vlans_modes_addresses_and_channels() {
        let cfgs = parse(IOS, "");
        assert_eq!(cfgs.iter().map(|c| c.hostname.as_str()).collect::<Vec<_>>(), ["core-sw1", "dist-sw2"]);
        let c = &cfgs[0];
        assert_eq!(c.caps, "Switch");
        assert_eq!(c.vlans.get(&10).map(String::as_str), Some("Users"));
        assert!(c.vlans.contains_key(&30) && c.vlans.contains_key(&40));
        let te = c.find("Te1/1/1").unwrap();
        assert_eq!(te.mode, Some(Mode::Trunk));
        assert_eq!(te.allowed.as_ref().map(|a| a.text()).as_deref(), Some("10,20,30-35,40"));
        assert_eq!(te.channel, Some(1));
        assert_eq!(c.find("Port-channel1").unwrap().native, Some(99));
        let gi = c.find("GigabitEthernet1/0/1").unwrap();
        assert_eq!((gi.access, gi.description.as_str()), (Some(10), "printer"));
        // interface range expands to each port
        assert_eq!(c.find("Gi1/0/3").unwrap().access, Some(20));
        assert_eq!(c.find("Vlan20").unwrap().addrs.len(), 2);
        assert!(c.find("Vlan20").unwrap().shutdown);
        assert_eq!(c.find("Vlan10").unwrap().addrs, vec![("10.1.10.1".parse().unwrap(), 24)]);
        assert!(c.find("Gi0/0").unwrap().routed);
        assert_eq!(c.primary().map(|p| p.1), Some("10.255.0.1".parse().unwrap()), "the loopback is the device's address");
    }

    #[test]
    fn asa_and_nxos_configs_are_read() {
        let a = &parse(ASA, "")[0];
        assert_eq!((a.hostname.as_str(), a.caps.as_str()), ("edge-fw1", "Firewall"));
        let inside = a.find("Gi0/1").unwrap();
        assert_eq!((inside.nameif.as_str(), inside.addrs.clone()), ("inside", vec![("192.168.0.2".parse().unwrap(), 30)]));
        let sub = a.find("Gi0/2.100").unwrap();
        assert_eq!((sub.tag, sub.addrs[0].1), (Some(100), 24));
        assert_eq!(a.find("Mgmt0/0").unwrap().addrs[0].1, 24);
        let n = &parse(NXOS, "")[0];
        assert_eq!(n.hostname, "nx-agg1");
        assert_eq!(n.vlans.get(&300).map(String::as_str), Some("Servers"));
        assert_eq!(n.find("Eth1/1").unwrap().channel, Some(10));
        assert_eq!(n.find("Po10").unwrap().native, Some(100));
        assert_eq!(n.find("Eth1/1").unwrap().allowed.as_ref().map(|a| a.text()).as_deref(), Some("100,200"));
        assert_eq!(n.primary().map(|p| p.0.name.clone()).as_deref(), Some("Mgmt0"));
        // All three pasted together are three devices.
        let all = parse(&format!("{IOS}\n{ASA}\n{NXOS}"), "");
        assert_eq!(all.len(), 4, "{:?}", all.iter().map(|c| &c.hostname).collect::<Vec<_>>());
    }

    #[test]
    fn two_ends_of_a_trunk_that_disagree_are_reported_and_only_the_overlap_is_carried() {
        let text = "hostname sw-a
interface GigabitEthernet1/0/1
 description to sw-b Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20,30
 switchport trunk native vlan 1
interface GigabitEthernet1/0/2
 description to sw-b Gi1/0/2
 switchport mode trunk
 switchport trunk allowed vlan 10
hostname sw-b
interface GigabitEthernet1/0/1
 description to sw-a Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 20,30,40
 switchport trunk native vlan 99
interface GigabitEthernet1/0/2
 description to sw-a Gi1/0/2
 switchport mode access
 switchport access vlan 10
";
        let t = crate::topology::parse_config(text, "");
        let field = |l: &crate::topology::Link, label: &str| l.data.iter().find(|d| d.label == label).map(|d| d.value.clone());
        let l1 = t.links.iter().find(|l| l.a_port == "Gi1/0/1" || l.b_port == "Gi1/0/1").expect("the first trunk");
        assert_eq!(field(l1, "Allowed VLANs").as_deref(), Some("20,30"), "only what both ends allow: {:?}", l1.data);
        let m = field(l1, "Mismatch").unwrap_or_default();
        assert!(m.contains("allowed VLANs") && m.contains("native VLAN: sw-a 1, sw-b 99"), "{m}");
        // One side trunk, the other access: the mismatch says so, and the link still shows as a trunk.
        let l2 = t.links.iter().find(|l| l.a_port == "Gi1/0/2" || l.b_port == "Gi1/0/2").expect("the second link");
        assert!(field(l2, "Mismatch").unwrap_or_default().contains("mode: sw-a trunk, sw-b access"), "{:?}", l2.data);
        assert_eq!(l2.link_type, Some(crate::model::LinkType::Trunk));
        assert!(t.notes.iter().filter(|n| n.contains("disagree")).count() == 2, "{:?}", t.notes);
        // Two ends that agree get no mismatch at all.
        let same = "hostname a
interface GigabitEthernet1/0/1
 description to b Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20
hostname b
interface GigabitEthernet1/0/1
 description to a Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20
";
        let t = crate::topology::parse_config(same, "");
        assert_eq!(t.links.len(), 1);
        assert!(field(&t.links[0], "Mismatch").is_none() && t.notes.is_empty(), "{:?} {:?}", t.links[0].data, t.notes);
        assert_eq!(field(&t.links[0], "Allowed VLANs").as_deref(), Some("10,20"));
    }

    #[test]
    fn two_descriptions_that_claim_the_same_port_draw_one_link_and_say_so() {
        let text = "hostname sw-a
interface GigabitEthernet1/0/1
 description to sw-b Gi1/0/5
hostname sw-b
interface GigabitEthernet1/0/7
 description to sw-a Gi1/0/1
";
        let t = crate::topology::parse_config(text, "");
        assert_eq!(t.links.len(), 1, "{:?}", t.links);
        assert!(t.links[0].a_port == "Gi1/0/1" || t.links[0].b_port == "Gi1/0/1");
        assert!(t.notes.iter().any(|n| n.contains("already linked elsewhere")), "{:?}", t.notes);
    }

    #[test]
    fn allowed_vlan_commands_add_remove_except() {
        let t = |l: &[&str]| {
            let mut i = Iface::new("Gi1/0/1".into());
            for x in l {
                i.apply(&format!("switchport trunk allowed vlan {x}"));
            }
            i.allowed.unwrap().text()
        };
        assert_eq!(t(&["10,20", "add 30", "remove 20"]), "10,30");
        assert_eq!(t(&["all"]), "all");
        assert_eq!(t(&["none"]), "none");
        assert_eq!(t(&["except 5-7"]), "1-4,8-4094");
        assert_eq!(t(&["add 5"]), "5");
    }

    #[test]
    fn descriptions_and_shared_subnets_become_links_with_vlan_data() {
        let mut topo = Topology::default();
        merge(&mut topo, parse(&format!("{IOS}\n{ASA}"), ""));
        // Port-channel members are drawn, not the channel; the far port is read from the far side.
        let l = topo.links.iter().find(|l| l.a == "core-sw1" && l.b == "dist-sw2").expect("core to dist link");
        assert_eq!((l.a_port.as_str(), l.b_port.as_str()), ("Te1/1/1", "Te1/1/1"));
        assert_eq!(topo.links.iter().filter(|l| (l.a == "core-sw1" && l.b == "dist-sw2") || (l.a == "dist-sw2" && l.b == "core-sw1")).count(), 1, "{:#?}", topo.links);
        let get = |f: &str| l.data.iter().find(|d| d.label == f).map(|d| d.value.clone());
        assert_eq!(l.link_type, Some(LinkType::Trunk));
        assert_eq!(get("Mode").as_deref(), Some("trunk"));
        // core-sw1 allows 10,20,30-35,40 but dist-sw2 only 10,20: the link carries the overlap and says they differ.
        assert_eq!(get("Allowed VLANs").as_deref(), Some("10,20"));
        assert!(get("Mismatch").is_some_and(|m| m.contains("allowed VLANs")), "{:?}", l.data);
        assert_eq!(get("Native VLAN").as_deref(), Some("99"));
        assert_eq!(get("Port-channel").as_deref(), Some("Po1 / Po1"));
        // The firewall link comes from the descriptions on both sides and shares a /30.
        let fw = topo.links.iter().find(|l| l.b == "edge-fw1" || l.a == "edge-fw1").expect("firewall link");
        assert_eq!(topo.links.iter().filter(|l| l.b == "edge-fw1" || l.a == "edge-fw1").count(), 1, "{:#?}", topo.links);
        assert!(fw.data.iter().any(|d| d.label == "Subnet" && d.value == "192.168.0.0/30"));
        // Devices carry their addresses, subnets and VLANs.
        let core = topo.devices.iter().find(|d| d.name == "core-sw1").unwrap();
        assert_eq!(core.ip, "10.255.0.1/32");
        let f = device_fields(core.cfg.as_ref().unwrap(), crate::topology::Include::default(), &HashSet::new(), None);
        let get = |l: &str| f.iter().find(|d| d.label == l).map(|d| d.value.clone());
        assert!(get("Subnet").unwrap().contains("10.1.10.0/24") && get("Subnet").unwrap().contains("192.168.0.0/30"));
        assert!(get("VLANs").unwrap().starts_with("10,20"));
        assert_eq!(get("VLAN names").as_deref(), Some("10=Users; 20=Voice"));
        assert!(get("Port Gi1/0/1").unwrap().contains("access VLAN 10"));
        assert!(get("IP Vlan10").is_some());
        let none = device_fields(core.cfg.as_ref().unwrap(), crate::topology::Include { ips: false, ..Default::default() }, &HashSet::new(), None);
        assert!(none.iter().all(|d| d.label != "Subnet" && !d.label.starts_with("IP ")), "IP data can be left off");
    }

    #[test]
    fn odd_input_never_crashes() {
        for text in ["", "interface", "interface ", "interface range", "interface range Gi1/0/1 - ", "interface range - - ,,", "hostname", "vlan ", "vlan 99999999999", "vlan ,,,", "ip address 1.2.3.4", " ip address 1.2.3.4 255.0.255.0", "interface Gi1\n ip address 1.2.3.4/99\n switchport trunk allowed vlan add\n switchport trunk allowed vlan except", "\u{feff}hostname \u{1F4A5}\ninterface \u{e9}\u{e9}\n description \u{4e2d}\u{6587}", "a#show run\n!\nend\nend\nend", "interface Gi0/1\n!\nhostname x\ninterface Gi0/1", "interface range Port-channel1 - 4000"] {
            let cfgs = parse(text, "");
            let mut topo = Topology::default();
            merge(&mut topo, cfgs);
            let _ = crate::topology::parse_config(text, "");
        }
        // The neighbours builder leaves configs alone: they are only read by the running-config builder.
        let n = crate::topology::parse(IOS, "");
        assert!(n.devices.iter().all(|d| d.cfg.is_none()) && n.links.is_empty());
        assert!(parse("just some words\nnothing here", "").is_empty());
        // Indentation lost in the paste still reads.
        let flat = parse("hostname sw9\ninterface Gi1/0/1\ndescription x\nswitchport mode access\nswitchport access vlan 7\n!\n", "");
        assert_eq!(flat[0].find("Gi1/0/1").unwrap().access, Some(7));
        // No hostname: the box or prompt name is used.
        assert_eq!(parse("interface Gi1\n ip address 1.1.1.1 255.255.255.0", "edge9")[0].hostname, "edge9");
    }

    #[test]
    fn configs_build_a_page_that_feeds_the_vlan_and_ip_views_and_saves() {
        let text = format!("{IOS}\n{ASA}\n{NXOS}");
        let topo = crate::topology::parse_config(&text, "");
        let names: Vec<&str> = topo.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(topo.devices.len(), 4, "{names:?}");
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let page = crate::topology::build_page_opts(&mut app.doc, 0, &topo, Routing::RightAngle, &[], crate::topology::Include::default());
        let p = &app.doc.pages[page];
        assert_eq!(p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname")).count(), 4);
        assert!(p.connectors.iter().any(|c| c.link_type == Some(LinkType::Trunk) && c.data.iter().any(|d| d.label == "Allowed VLANs" && d.value == "10,20")));
        let fw = p.shapes.iter().find(|s| s.text == "edge-fw1").unwrap();
        assert_eq!(fw.kind, crate::model::ShapeKind::Firewall);
        assert!(fw.data.iter().any(|d| d.label == "Subnet" && d.value.contains("172.16.0.0/24")));
        // The extra views read what the configs filled in.
        app.page = page;
        app.generate_view("vlan");
        let v = app.cur().clone();
        assert!(v.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 10")), "{:?}", v.shapes.iter().map(|s| &s.text).collect::<Vec<_>>());
        assert!(!v.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 99")), "native VLAN 99 is not in the trunk's allowed list, so it is not carried");
        app.switch_page(page);
        app.generate_view("ip");
        let ip = app.cur().clone();
        assert!(ip.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("192.168.0.0/30")));
        assert!(ip.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("10.1.10.0/24")));
        let path = std::env::temp_dir().join("ds_runconfig.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages.len(), 3);
        // Configs with no way to tell what connects to what still draw the devices.
        let lone = crate::topology::parse_config("hostname lone\ninterface Gi0/1\n ip address 10.0.0.1 255.255.255.0\n", "");
        assert_eq!((lone.devices.len(), lone.links.len()), (1, 0));
        let mut doc = Document::blank();
        let pg = crate::topology::build_page_opts(&mut doc, 0, &lone, Routing::RightAngle, &[], crate::topology::Include::default());
        assert_eq!(doc.pages[pg].shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname")).count(), 1);
    }

    #[test]
    fn only_a_speed_written_on_a_port_is_read_and_two_ends_that_disagree_are_noted() {
        let text = "hostname sw1\ninterface TenGigabitEthernet1/0/1\n description to sw2 Te1/0/1\n switchport mode trunk\n speed 10000\n!\ninterface GigabitEthernet1/0/2\n description to sw3 Gi1/0/2\n speed auto 100 1000\n!\ninterface GigabitEthernet1/0/3\n description to sw3 Gi1/0/3\n speed nonegotiate\n!\nhostname sw2\ninterface TenGigabitEthernet1/0/1\n description to sw1 Te1/0/1\n switchport mode trunk\n speed 1000\n!\nhostname sw3\ninterface GigabitEthernet1/0/2\n description to sw1 Gi1/0/2\n!\ninterface GigabitEthernet1/0/3\n description to sw1 Gi1/0/3\n!\n";
        let topo = crate::topology::parse_config(text, "");
        let link = |a: &str, port: &str| topo.links.iter().find(|l| (l.a == a && l.a_port == port) || (l.b == a && l.b_port == port)).unwrap_or_else(|| panic!("no link at {a} {port}: {:?}", topo.links.iter().map(|l| (&l.a, &l.a_port, &l.b, &l.b_port)).collect::<Vec<_>>()));
        let get = |l: &crate::topology::Link, label: &str| l.data.iter().find(|d| d.label == label).map(|d| d.value.clone());
        let l1 = link("sw1", "Te1/0/1");
        assert_eq!(get(l1, "Speed").as_deref(), Some("1G"), "the slower end sets the speed: {:?}", l1.data);
        assert!(get(l1, "Mismatch").is_some_and(|m| m.contains("speed: sw1 10G, sw2 1G") || m.contains("speed: sw2 1G, sw1 10G")), "{:?}", get(l1, "Mismatch"));
        assert_eq!(get(link("sw1", "Gi1/0/2"), "Speed"), None, "speed auto leaves it to the port: nothing is known");
        assert_eq!(get(link("sw1", "Gi1/0/3"), "Speed"), None, "nonegotiate is not a number");
        // Duplex: only a hand-set full or half is read, and two ends that differ are reported.
        let text2 = "hostname r1\ninterface Gi0/1\n description to r2 Gi0/1\n speed 100\n duplex full\n!\nhostname r2\ninterface Gi0/1\n description to r1 Gi0/1\n speed 100\n duplex half\n!\nhostname r3\ninterface Gi0/2\n description to r1 Gi0/2\n duplex auto\n!\ninterface Gi0/2\n!\n";
        let topo2 = crate::topology::parse_config(text2, "");
        let l = topo2.links.iter().find(|l| l.a_port == "Gi0/1" || l.b_port == "Gi0/1").expect("the r1 r2 link");
        let get2 = |label: &str| l.data.iter().find(|d| d.label == label).map(|d| d.value.clone());
        assert_eq!(get2("Speed").as_deref(), Some("100M"));
        assert!(get2("Mismatch").is_some_and(|m| m.contains("duplex: r1 full, r2 half") || m.contains("duplex: r2 half, r1 full")), "{:?}", get2("Mismatch"));
        assert_eq!((speed_text(10000), speed_text(2500), speed_text(100), speed_text(1000), speed_text(400000)), ("10G".to_string(), "2.5G".to_string(), "100M".to_string(), "1G".to_string(), "400G".to_string()));
    }
}
