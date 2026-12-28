// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! An interface and a device's config as read, and the interface line settings.

use super::*;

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
    pub(super) asa: bool,
}

pub(super) fn prefix_of_mask(mask: Ipv4Addr) -> Option<u8> {
    let m = u32::from(mask);
    (m.leading_ones() == m.count_ones()).then_some(m.count_ones() as u8).filter(|l| (INTERFACE_PREFIX_MIN..=PREFIX_MAX).contains(l))
}

/// "10.0.0.1 255.255.255.0", "10.0.0.1/24", "10.0.0.1 255.255.255.0 secondary", ASA "... standby 10.0.0.2".
pub(super) fn parse_address(args: &str) -> Option<(Ipv4Addr, u8)> {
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
    pub(super) fn new(name: String) -> Self {
        Iface { name, ..Default::default() }
    }

    pub(super) fn is_channel(&self) -> bool {
        self.name.starts_with("Po")
    }

    pub(crate) fn channel_number(&self) -> Option<u32> {
        self.name.strip_prefix("Po").and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=PORT_CHANNEL_MAX).contains(n))
    }

    pub(super) fn apply(&mut self, text: &str) {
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
pub(super) fn expand_interfaces(spec: &str) -> Vec<String> {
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
pub(super) fn is_interface_command(lower: &str) -> bool {
    ["description", "ip address", "no ip address", "switchport", "no switchport", "channel-group", "shutdown", "no shutdown", "nameif", "security-level", "encapsulation", "speed", "duplex", "mtu", "spanning-tree", "negotiation", "storm-control", "power ", "service-policy", "ipv6", "ip ", "no ", "standby", "vrrp"].iter().any(|k| lower.starts_with(k))
}
