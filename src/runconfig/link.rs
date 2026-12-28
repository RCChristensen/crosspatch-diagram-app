// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! What each end of a link says, and the data fields written onto devices and links.

use super::*;

/// Which interface of `cfg` the text names, with its trunk / access settings filled in from its port-channel.
pub(super) struct Effective {
    pub(super) mode: Option<Mode>,
    pub(super) allowed: Option<VlanSet>,
    pub(super) native: Option<u16>,
    pub(super) access: Option<u16>,
    pub(super) channel: Option<String>,
    pub(super) description: String,
    pub(super) addr: Option<(Ipv4Addr, u8)>,
    pub(super) speed: Option<u32>,
    pub(super) duplex: Option<&'static str>,
}

pub(super) fn effective(cfg: &DeviceConfig, i: &Iface) -> Effective {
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

pub(super) fn network(a: Ipv4Addr, l: u8) -> String {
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
