// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Joining configs to the topology: devices, then the links their interfaces imply.

use super::*;

/// A port name written in a description ("Gi1/0/1", "Te1/1/1", "Eth1/1", "Po1"), in its short form.
pub(super) fn port_token(tok: &str) -> Option<String> {
    let tok = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let at = tok.find(|c: char| c.is_ascii_digit())?;
    let (kind, rest) = tok.split_at(at);
    if rest.chars().any(|c| !(c.is_ascii_digit() || matches!(c, '/' | '.' | ':'))) {
        return None;
    }
    crate::topology::port_kind_short(kind).is_some().then(|| canonical_port(tok))
}

/// The device a description names, and the port it mentions after the name.
pub(super) fn find_peer(desc: &str, own: &str, names: &[String]) -> Option<(String, Option<String>)> {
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

pub(super) fn has_link_at(topo: &Topology, dev: &str, port: &str) -> bool {
    has_link_in(&topo.links, dev, port)
}

pub(super) fn has_link_in(links: &[crate::topology::Link], dev: &str, port: &str) -> bool {
    links.iter().any(|l| (l.a.eq_ignore_ascii_case(dev) && l.a_port.eq_ignore_ascii_case(port)) || (l.b.eq_ignore_ascii_case(dev) && l.b_port.eq_ignore_ascii_case(port)))
}

pub(super) fn linked_between(topo: &Topology, a: &str, b: &str) -> bool {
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
