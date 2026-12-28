// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reading the text: device by device, line by line.

use super::*;

pub(super) enum Block {
    None,
    Iface(Vec<usize>),
    Vlan(Vec<u16>),
}

#[derive(Default)]
pub(super) struct Reader {
    pub(super) out: Vec<DeviceConfig>,
    pub(super) cur: Option<DeviceConfig>,
    /// Name from a prompt (core1#show running-config) or the "This device is called" box.
    pub(super) pending: String,
    pub(super) asa_next: bool,
}

impl Reader {
    pub(super) fn finish(&mut self) {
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

    pub(super) fn has_content(&self) -> bool {
        self.cur.as_ref().is_some_and(|c| !c.hostname.is_empty() || !c.ifaces.is_empty() || !c.vlans.is_empty())
    }

    pub(super) fn device(&mut self) -> &mut DeviceConfig {
        let asa = self.asa_next;
        self.cur.get_or_insert_with(|| DeviceConfig { asa, ..Default::default() })
    }
}

impl DeviceConfig {
    pub(super) fn iface(&mut self, name: &str) -> usize {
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
        if lower == "!crosspatch firewall" {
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
