// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reachability: "can 10.1.1.10 reach 10.2.2.20, and through which devices?", answered from pasted running configs (Network tab > Plan and
//! Compare > Reachability; it reads the text in the From Config box).
//!
//! **What it needs.** The configuration of every *router or layer-3 switch* on the way: those are the devices that decide where an IP packet
//! goes. Layer-2 switches in between need no config for this question (they only pass the packet along), and this test does not check VLANs or
//! trunks (the drawing's other checks do). It reads each device's interface addresses (connected subnets), static routes and default route.
//!
//! **What it will not pretend.** It never says "unreachable" because information is missing. If the path reaches a next hop whose device has no
//! config in the paste, it says "stops here: that device's config is needed". A device that runs OSPF, EIGRP, BGP, RIP or IS-IS learns routes this
//! test does not read, so "no route" there is reported as unknown, not as a fact. A definite "no route" needs a config that was given, shows no
//! matching connected or static route, and uses no routing protocol. The return path (from the destination back) is checked the same way.

use crate::model::Document;
use crate::runconfig::{self};
use std::net::Ipv4Addr;

/// Most hops followed before the path is called a loop.
pub const MAX_HOPS: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub net: u32,
    pub len: u8,
    /// The next hop's address, or None for a route that names only an exit interface.
    pub next_hop: Option<Ipv4Addr>,
    pub exit: String,
}

#[derive(Clone, Debug, Default)]
pub struct Dev {
    pub name: String,
    /// (address, prefix length, interface) for every interface that is up and has an address.
    pub addrs: Vec<(Ipv4Addr, u8, String)>,
    pub routes: Vec<Route>,
    /// Runs a routing protocol whose routes this test cannot see.
    pub dynamic: bool,
}

fn mask(len: u8) -> u32 {
    crate::limits::prefix_mask(len)
}

fn contains(net: u32, len: u8, ip: Ipv4Addr) -> bool {
    u32::from(ip) & mask(len) == net & mask(len)
}

/// "255.255.255.0" or "24" or "/24" as a prefix length (0 to 32; a default route is 0.0.0.0 0.0.0.0).
fn prefix(tok: &str) -> Option<u8> {
    let t = tok.trim().trim_start_matches('/');
    if !t.is_empty() && t.len() <= 2 && t.chars().all(|c| c.is_ascii_digit()) {
        return t.parse::<u8>().ok().filter(|l| *l <= 32);
    }
    let m = u32::from(t.parse::<Ipv4Addr>().ok()?);
    (m.leading_ones() == m.count_ones()).then_some(m.count_ones() as u8)
}

/// A static route line (IOS `ip route 10.0.0.0 255.0.0.0 192.168.1.1`, NX-OS `ip route 10.0.0.0/8 192.168.1.1`, ASA `route outside 10.0.0.0 255.0.0.0 1.2.3.4`).
fn parse_route(line: &str) -> Option<Route> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let (rest, asa_if) = match toks.as_slice() {
        ["ip", "route", rest @ ..] => (rest, None),
        ["route", iface, rest @ ..] => (rest, Some(*iface)),
        _ => return None,
    };
    if rest.first() == Some(&"vrf") {
        return None;
    }
    let net_tok = rest.first()?;
    let (net, len, after) = if let Some((n, l)) = net_tok.split_once('/') {
        (n.parse::<Ipv4Addr>().ok()?, l.parse::<u8>().ok().filter(|l| *l <= 32)?, &rest[1..])
    } else {
        (net_tok.parse::<Ipv4Addr>().ok()?, prefix(rest.get(1)?)?, rest.get(2..)?)
    };
    let hop = after.first()?;
    let (next_hop, exit) = match hop.parse::<Ipv4Addr>() {
        Ok(ip) => (Some(ip), asa_if.unwrap_or("").to_string()),
        Err(_) => (None, hop.to_string()),
    };
    Some(Route { net: u32::from(net) & mask(len), len, next_hop, exit })
}

/// What a line of a Juniper, FortiGate or MikroTik config says about the device it is in.
enum Effect {
    /// The device's name (so the lines after it belong to it).
    Host(String),
    Route(Route),
    /// It runs a routing protocol whose routes cannot be seen here.
    Dynamic,
}

/// Where a vendor's config has got to: FortiGate's `config router static` block (its `edit`, `set dst` and `set gateway` lines make one route at `next`) and
/// MikroTik's current `/section` (its `add` lines belong to it).
#[derive(Default)]
struct VendorState {
    fg_static: bool,
    fg_dst: Option<(Ipv4Addr, u8)>,
    fg_gateway: Option<Ipv4Addr>,
    mt_section: String,
}

fn route_to(net: Ipv4Addr, len: u8, hop: Ipv4Addr) -> Route {
    Route { net: u32::from(net) & mask(len), len, next_hop: Some(hop), exit: String::new() }
}

fn cidr(tok: &str) -> Option<(Ipv4Addr, u8)> {
    let (n, l) = tok.split_once('/')?;
    Some((n.parse().ok()?, l.parse::<u8>().ok().filter(|l| *l <= 32)?))
}

/// `key=value` words of a MikroTik line.
fn mikrotik_value<'a>(toks: &[&'a str], key: &str) -> Option<&'a str> {
    toks.iter().find_map(|t| t.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

fn vendor_line(t: &str, lower: &str, st: &mut VendorState) -> Option<Effect> {
    let toks: Vec<&str> = t.split_whitespace().collect();
    let low: Vec<&str> = lower.split_whitespace().collect();
    let name_of = |s: &str| Effect::Host(s.trim_matches('"').split('.').next().unwrap_or("").to_string());
    // Juniper (set form): host name, static routes, protocols.
    if let ["set", "system", "host-name", name, ..] = toks.as_slice() {
        return Some(name_of(name));
    }
    if let ["set", "routing-options", "static", "route", net, "next-hop", hop, ..] = toks.as_slice() {
        let ((n, l), h) = (cidr(net)?, hop.parse::<Ipv4Addr>().ok()?);
        return Some(Effect::Route(route_to(n, l, h)));
    }
    if matches!(low.as_slice(), ["set", "protocols", "ospf" | "ospf3" | "bgp" | "rip" | "ripng" | "isis", ..]) {
        return Some(Effect::Dynamic);
    }
    // FortiGate: `set hostname`, the static route block, and the routing protocols.
    if let ["set", "hostname", name] = toks.as_slice() {
        return Some(name_of(name));
    }
    if low.as_slice() == ["config", "router", "static"] {
        st.fg_static = true;
        (st.fg_dst, st.fg_gateway) = (None, None);
        return None;
    }
    if matches!(low.as_slice(), ["config", "router", "ospf" | "ospf6" | "bgp" | "rip" | "ripng" | "isis"]) {
        return Some(Effect::Dynamic);
    }
    if st.fg_static {
        match low.as_slice() {
            ["edit", ..] => (st.fg_dst, st.fg_gateway) = (None, None),
            ["set", "dst", net, m] => {
                let (a, l) = (net.parse::<Ipv4Addr>().ok()?, prefix(m)?);
                st.fg_dst = Some((a, l));
            }
            ["set", "gateway", gw] => st.fg_gateway = gw.parse().ok(),
            ["next"] => {
                let gw = st.fg_gateway.take();
                let (n, l) = st.fg_dst.take().unwrap_or((Ipv4Addr::UNSPECIFIED, 0));
                return gw.map(|g| Effect::Route(route_to(n, l, g)));
            }
            ["end"] => st.fg_static = false,
            _ => {}
        }
        return None;
    }
    // MikroTik: `/section` lines, `add key=value ...` lines, and the one-line form `/ip route add ...`.
    if t.starts_with('/') {
        let words: Vec<&str> = toks.iter().copied().take_while(|w| !w.starts_with("add") && !w.starts_with("set") && !w.contains('=')).collect();
        st.mt_section = words.join(" ").to_lowercase();
        let rest: Vec<&str> = toks[words.len()..].to_vec();
        if st.mt_section.starts_with("/routing ospf") || st.mt_section.starts_with("/routing bgp") || st.mt_section.starts_with("/routing rip") || st.mt_section.starts_with("/routing isis") {
            return Some(Effect::Dynamic);
        }
        return mikrotik_action(&st.mt_section.clone(), &rest);
    }
    if low.first().is_some_and(|w| *w == "add" || *w == "set") {
        return mikrotik_action(&st.mt_section.clone(), &toks);
    }
    None
}

fn mikrotik_action(section: &str, toks: &[&str]) -> Option<Effect> {
    match (section, toks.first().copied()) {
        ("/ip route", Some("add")) => {
            let (n, l) = cidr(mikrotik_value(toks, "dst-address")?)?;
            let hop = mikrotik_value(toks, "gateway")?.parse::<Ipv4Addr>().ok()?;
            Some(Effect::Route(route_to(n, l, hop)))
        }
        ("/system identity", Some("set")) => mikrotik_value(toks, "name").map(|n| Effect::Host(n.trim_matches('"').to_string())),
        _ => None,
    }
}

/// The devices in a paste of running configs: interface addresses, static routes and whether a routing protocol is used.
pub fn read(text: &str) -> Vec<Dev> {
    let mut devs: Vec<Dev> = runconfig::parse(text, "")
        .into_iter()
        .map(|c| Dev {
            name: c.hostname.clone(),
            addrs: c.ifaces.iter().filter(|i| !i.shutdown).flat_map(|i| i.addrs.iter().map(move |(a, l)| (*a, *l, i.name.clone()))).collect(),
            routes: Vec::new(),
            dynamic: false,
        })
        .collect();
    // Routes and protocols belong to the device whose config they are in: follow `hostname` lines and `host#show run` prompts.
    let mut cur: Option<usize> = None;
    let mut vendor = VendorState::default();
    for raw in text.lines() {
        let t = raw.trim();
        let lower = t.to_lowercase();
        if let Some(h) = lower.strip_prefix("hostname ") {
            let h = h.trim().split('.').next().unwrap_or("");
            cur = devs.iter().position(|d| d.name.eq_ignore_ascii_case(h));
            continue;
        }
        // Juniper, FortiGate and MikroTik name their device, route and run protocols in their own words (indented or not).
        match vendor_line(t, &lower, &mut vendor) {
            Some(Effect::Host(h)) => {
                cur = devs.iter().position(|d| d.name.eq_ignore_ascii_case(&h));
                continue;
            }
            Some(Effect::Route(r)) => {
                if let Some(i) = cur {
                    devs[i].routes.push(r);
                }
                continue;
            }
            Some(Effect::Dynamic) => {
                if let Some(i) = cur {
                    devs[i].dynamic = true;
                }
                continue;
            }
            None => {}
        }
        if let Some(at) = t.find(['#', '>']) {
            let (host, cmd) = (&t[..at], t.get(at + 1..).unwrap_or("").trim().to_lowercase());
            if !host.is_empty() && !host.contains(char::is_whitespace) && cmd.starts_with("sh") && cmd.contains("run") {
                let h = host.split('.').next().unwrap_or(host);
                cur = devs.iter().position(|d| d.name.eq_ignore_ascii_case(h));
                continue;
            }
        }
        let Some(i) = cur else { continue };
        if raw.starts_with(' ') || raw.starts_with('\t') {
            continue;
        }
        if let Some(r) = parse_route(t) {
            devs[i].routes.push(r);
        } else if ["router ospf", "router eigrp", "router bgp", "router rip", "router isis", "router ospfv3"].iter().any(|p| lower.starts_with(p)) {
            devs[i].dynamic = true;
        }
    }
    devs
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The packet gets to the destination (its device, or the segment it is on).
    Reached,
    /// A device whose config was given, with no routing protocol, has no route for it: a definite "no".
    NoRoute,
    /// The configs given do not settle it (a next hop or a source subnet has no config, or a protocol learns routes).
    Unknown,
    Loop,
}

#[derive(Clone, Debug)]
pub struct Path {
    pub hops: Vec<String>,
    pub outcome: Outcome,
    pub why: String,
}

/// Follow a packet from `src` to `dst` hop by hop. The source is taken to sit on a subnet connected to the first router (its default gateway).
pub fn trace(devs: &[Dev], src: Ipv4Addr, dst: Ipv4Addr) -> Path {
    let mut hops: Vec<String> = Vec::new();
    // Where it starts: a device with an interface in the source's subnet (or the device that has that very address).
    let start = devs.iter().position(|d| d.addrs.iter().any(|(a, _, _)| *a == src)).or_else(|| devs.iter().position(|d| d.addrs.iter().any(|(a, l, _)| contains(u32::from(*a) & mask(*l), *l, src))));
    let Some(mut at) = start else {
        return Path { hops, outcome: Outcome::Unknown, why: format!("{src} is not in any subnet the pasted configs connect: add the config of its gateway (the router or layer-3 switch it sends to)") };
    };
    let mut visited: Vec<usize> = Vec::new();
    for _ in 0..MAX_HOPS {
        let d = &devs[at];
        if visited.contains(&at) {
            hops.push(format!("{} again", d.name));
            return Path { hops, outcome: Outcome::Loop, why: format!("the packet comes back to {}: a routing loop", d.name) };
        }
        visited.push(at);
        hops.push(d.name.clone());
        if let Some((_, _, iface)) = d.addrs.iter().find(|(a, _, _)| *a == dst) {
            return Path { hops, outcome: Outcome::Reached, why: format!("{dst} is {} on {}", iface, d.name) };
        }
        if let Some((a, l, iface)) = d.addrs.iter().find(|(a, l, _)| contains(u32::from(*a) & mask(*l), *l, dst)) {
            return Path { hops, outcome: Outcome::Reached, why: format!("{dst} is in {}/{l} connected to {iface} of {}", Ipv4Addr::from(u32::from(*a) & mask(*l)), d.name) };
        }
        // The longest matching static route.
        let best = d.routes.iter().filter(|r| contains(r.net, r.len, dst)).max_by_key(|r| r.len);
        let Some(route) = best else {
            let (outcome, why) = if d.dynamic {
                (Outcome::Unknown, format!("{} has no connected or static route to {dst}, but it runs a routing protocol (OSPF, EIGRP, BGP, RIP or IS-IS) whose routes this test does not read", d.name))
            } else {
                (Outcome::NoRoute, format!("{} has no connected or static route (and no default route) for {dst}", d.name))
            };
            return Path { hops, outcome, why };
        };
        match route.next_hop {
            Some(nh) => match devs.iter().position(|o| o.addrs.iter().any(|(a, _, _)| *a == nh)) {
                Some(next) => at = next,
                None => {
                    return Path { hops, outcome: Outcome::Unknown, why: format!("{} sends it to {nh}, which is not an interface of any device whose config was pasted: add that device's config", d.name) };
                }
            },
            None => {
                return Path { hops, outcome: Outcome::Unknown, why: format!("{} sends it out {} with no next hop named, so the next device is not known", d.name, route.exit) };
            }
        }
    }
    Path { hops, outcome: Outcome::Loop, why: format!("more than {MAX_HOPS} hops: a loop or a very long path") }
}

/// The IPv4 addresses written in a device's "IP address" data ("10.1.0.1/24, 10.2.0.1/24"), with their prefix lengths (24 when none is given).
pub fn addresses_in(text: &str) -> Vec<(Ipv4Addr, u8)> {
    text.split([',', ';', ' ', '\n']).filter_map(|t| {
        let t = t.trim();
        let (a, l) = t.split_once('/').map(|(a, l)| (a, l.parse::<u8>().ok().filter(|l| *l <= 32))).unwrap_or((t, Some(24)));
        Some((a.parse::<Ipv4Addr>().ok()?, l?))
    }).collect()
}

/// The devices in the drawing that carry a "Routing table" field (from right-click > Add routing table), as devices the trace can follow. The table is
/// what the device really uses, learned routes included, so these devices are not "dynamic": a route that is not in the table is a definite no.
pub fn devs_from_drawing(doc: &Document) -> Vec<Dev> {
    let mut out: Vec<Dev> = Vec::new();
    for p in doc.pages.iter().filter(|p| p.generated.is_none() && !p.is_background) {
        for s in &p.shapes {
            let Some(table) = s.data.iter().find(|d| d.label.eq_ignore_ascii_case(crate::routetable::FIELD)).map(|d| d.value.as_str()) else { continue };
            let name = crate::model::name_of(s);
            if out.iter().any(|d| d.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            let lines = crate::routetable::parse(table);
            let mut dev = Dev { name, addrs: Vec::new(), routes: Vec::new(), dynamic: false };
            // The addresses written on the device, then those the table shows (L = local address, C = connected network).
            for d in s.data.iter().filter(|d| d.label.to_lowercase().contains("ip address")) {
                dev.addrs.extend(addresses_in(&d.value).into_iter().map(|(a, l)| (a, l, String::new())));
            }
            for l in &lines {
                let Some((net, len)) = l.prefix.split_once('/').and_then(|(a, n)| Some((a.parse::<Ipv4Addr>().ok()?, n.parse::<u8>().ok()?))) else { continue };
                match l.code {
                    'L' => {
                        if !dev.addrs.iter().any(|(a, _, _)| *a == net) {
                            dev.addrs.push((net, 32, l.exit.clone()));
                        }
                    }
                    'C' => {
                        // An address written on the device that sits in this network learns its interface name from the table.
                        let mut found = false;
                        for (_, _, iface) in dev.addrs.iter_mut().filter(|(a, ln, _)| *ln == len && u32::from(*a) & mask(len) == u32::from(net)) {
                            if iface.is_empty() {
                                *iface = l.exit.clone();
                            }
                            found = true;
                        }
                        if !found {
                            dev.addrs.push((net, len, l.exit.clone()));
                        }
                    }
                    _ => dev.routes.push(Route { net: u32::from(net) & mask(len), len, next_hop: l.next_hop.as_deref().and_then(|n| n.parse().ok()), exit: l.exit.clone() }),
                }
            }
            out.push(dev);
        }
    }
    out
}

/// Put the drawing's devices that have a routing table in with the ones read from pasted configs; where both name the same device, the table wins.
pub fn merge_drawing(devs: &mut Vec<Dev>, doc: &Document) {
    for d in devs_from_drawing(doc) {
        match devs.iter_mut().find(|e| e.name.eq_ignore_ascii_case(&d.name)) {
            Some(e) => {
                e.routes = d.routes;
                e.dynamic = false;
                for a in d.addrs {
                    if !e.addrs.iter().any(|x| x.0 == a.0) {
                        e.addrs.push(a);
                    }
                }
            }
            None => devs.push(d),
        }
    }
}

fn verdict(p: &Path) -> &'static str {
    match p.outcome {
        Outcome::Reached => "reaches it",
        Outcome::NoRoute => "NO ROUTE",
        Outcome::Unknown => "cannot be told from these configs",
        Outcome::Loop => "LOOPS",
    }
}

/// The answer for a pair of addresses, as lines to show: the way there, the way back and an overall verdict.
pub fn check(devs: &[Dev], from: Ipv4Addr, to: Ipv4Addr) -> Vec<String> {
    let there = trace(devs, from, to);
    let back = trace(devs, to, from);
    let mut out = vec![format!("{from} \u{2192} {to}: {}", verdict(&there))];
    out.push(format!("   path: {}", if there.hops.is_empty() { "(starts outside the configs given)".into() } else { there.hops.join(" \u{2192} ") }));
    out.push(format!("   {}", there.why));
    out.push(format!("{to} \u{2192} {from} (the way back): {}", verdict(&back)));
    out.push(format!("   path: {}", if back.hops.is_empty() { "(starts outside the configs given)".into() } else { back.hops.join(" \u{2192} ") }));
    out.push(format!("   {}", back.why));
    let overall = match (&there.outcome, &back.outcome) {
        (Outcome::Reached, Outcome::Reached) => "Verdict: reachable in both directions, according to the configs given.".to_string(),
        (Outcome::NoRoute, _) | (_, Outcome::NoRoute) | (Outcome::Loop, _) | (_, Outcome::Loop) => "Verdict: NOT reachable: a router the configs describe has no way to forward it (see above).".to_string(),
        _ => "Verdict: cannot be decided from these configs. Add the config of the device where the path stops.".to_string(),
    };
    out.push(overall);
    out
}

/// A one-line summary of what was read, so the person can see what is missing.
pub fn summary(devs: &[Dev]) -> Vec<String> {
    if devs.is_empty() {
        return vec!["No device with addresses was found in the pasted text: paste show running-config output in From Config.".into()];
    }
    devs.iter().map(|d| format!("{}: {} addresses, {} static routes{}", d.name, d.addrs.len(), d.routes.len(), if d.dynamic { ", runs a routing protocol (its learned routes are not read)" } else { "" })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const R1: &str = "hostname R1
interface GigabitEthernet0/0
 ip address 10.1.1.1 255.255.255.0
interface GigabitEthernet0/1
 ip address 10.0.0.1 255.255.255.252
ip route 10.2.2.0 255.255.255.0 10.0.0.2
end
";
    const R2: &str = "hostname R2
interface GigabitEthernet0/0
 ip address 10.2.2.1 255.255.255.0
interface GigabitEthernet0/1
 ip address 10.0.0.2 255.255.255.252
ip route 0.0.0.0 0.0.0.0 10.0.0.1
end
";

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn two_routers_with_static_routes_reach_each_other_both_ways() {
        let devs = read(&format!("{R1}{R2}"));
        assert_eq!(devs.len(), 2);
        let p = trace(&devs, ip("10.1.1.10"), ip("10.2.2.20"));
        assert_eq!((p.outcome, p.hops), (Outcome::Reached, vec!["R1".to_string(), "R2".to_string()]));
        let back = trace(&devs, ip("10.2.2.20"), ip("10.1.1.10"));
        assert_eq!((back.outcome, back.hops), (Outcome::Reached, vec!["R2".to_string(), "R1".to_string()]));
        let lines = check(&devs, ip("10.1.1.10"), ip("10.2.2.20"));
        assert!(lines.last().unwrap().contains("reachable in both directions"), "{lines:?}");
        // A router's own address, and an address on a subnet connected to the first router.
        assert_eq!(trace(&devs, ip("10.1.1.10"), ip("10.0.0.2")).outcome, Outcome::Reached);
        assert_eq!(trace(&devs, ip("10.1.1.10"), ip("10.1.1.99")).hops, vec!["R1".to_string()]);
    }

    #[test]
    fn a_missing_config_is_unknown_never_unreachable() {
        // Only R1 pasted: its route points at 10.0.0.2, a device we have no config for.
        let devs = read(R1);
        let p = trace(&devs, ip("10.1.1.10"), ip("10.2.2.20"));
        assert_eq!(p.outcome, Outcome::Unknown);
        assert!(p.why.contains("10.0.0.2") && p.why.contains("add that device's config"), "{}", p.why);
        let lines = check(&devs, ip("10.1.1.10"), ip("10.2.2.20"));
        assert!(lines.last().unwrap().contains("cannot be decided"), "{lines:?}");
        // The source's own gateway missing is unknown too.
        let q = trace(&devs, ip("192.168.50.5"), ip("10.2.2.20"));
        assert_eq!(q.outcome, Outcome::Unknown);
        assert!(q.why.contains("gateway"));
        // Nothing pasted at all.
        assert_eq!(trace(&[], ip("10.1.1.1"), ip("10.2.2.2")).outcome, Outcome::Unknown);
        assert!(summary(&[])[0].contains("No device"));
    }

    #[test]
    fn no_route_is_a_definite_no_only_when_the_config_is_there_and_uses_no_routing_protocol() {
        let no_route = "hostname R1\ninterface Gi0/0\n ip address 10.1.1.1 255.255.255.0\nend\n";
        let p = trace(&read(no_route), ip("10.1.1.10"), ip("10.9.9.9"));
        assert_eq!(p.outcome, Outcome::NoRoute);
        assert!(check(&read(no_route), ip("10.1.1.10"), ip("10.9.9.9")).last().unwrap().contains("NOT reachable"));
        // The same device running OSPF: its learned routes are not read, so the answer is unknown.
        let ospf = "hostname R1\ninterface Gi0/0\n ip address 10.1.1.1 255.255.255.0\nrouter ospf 1\n network 10.0.0.0 0.255.255.255 area 0\nend\n";
        let q = trace(&read(ospf), ip("10.1.1.10"), ip("10.9.9.9"));
        assert_eq!(q.outcome, Outcome::Unknown);
        assert!(q.why.contains("routing protocol"));
        assert!(summary(&read(ospf))[0].contains("routing protocol"));
        // A shut-down interface does not connect anything.
        let down = "hostname R1\ninterface Gi0/0\n ip address 10.1.1.1 255.255.255.0\n shutdown\nend\n";
        assert_eq!(trace(&read(down), ip("10.1.1.10"), ip("10.1.1.20")).outcome, Outcome::Unknown);
    }

    #[test]
    fn loops_longest_prefix_and_the_other_route_syntaxes() {
        let looping = "hostname A\ninterface Gi0/0\n ip address 10.0.0.1 255.255.255.0\nip route 0.0.0.0 0.0.0.0 10.0.0.2\nend\nhostname B\ninterface Gi0/0\n ip address 10.0.0.2 255.255.255.0\nip route 0.0.0.0 0.0.0.0 10.0.0.1\nend\n";
        let p = trace(&read(looping), ip("10.0.0.50"), ip("172.16.0.1"));
        assert_eq!(p.outcome, Outcome::Loop);
        assert!(p.why.contains("loop"));
        // The most specific route wins: /24 to R3 beats the default to R2.
        let lp = "hostname R1\ninterface Gi0/0\n ip address 10.0.0.1 255.255.255.0\nip route 0.0.0.0 0.0.0.0 10.0.0.2\nip route 172.16.5.0 255.255.255.0 10.0.0.3\nend\nhostname R3\ninterface Gi0/0\n ip address 10.0.0.3 255.255.255.0\ninterface Gi0/1\n ip address 172.16.5.1 255.255.255.0\nend\n";
        let q = trace(&read(lp), ip("10.0.0.50"), ip("172.16.5.9"));
        assert_eq!((q.outcome, q.hops), (Outcome::Reached, vec!["R1".to_string(), "R3".to_string()]));
        // Route syntaxes: IOS with an interface only, NX-OS with a prefix length, ASA with an interface name, a VRF route (ignored), junk.
        assert_eq!(parse_route("ip route 10.0.0.0 255.0.0.0 Null0").map(|r| (r.len, r.next_hop)), Some((8, None)));
        assert_eq!(parse_route("ip route 192.168.0.0/16 10.1.1.1").map(|r| (r.len, r.next_hop)), Some((16, Some(ip("10.1.1.1")))));
        assert_eq!(parse_route("route outside 0.0.0.0 0.0.0.0 203.0.113.1 1").map(|r| (r.len, r.next_hop)), Some((0, Some(ip("203.0.113.1")))));
        assert!(parse_route("ip route vrf BLUE 10.0.0.0 255.0.0.0 10.1.1.1").is_none());
        for junk in ["ip route", "ip route 10.0.0.0", "ip route 10.0.0.0 255.0.255.0 10.1.1.1", "ip route 10.0.0.0/33 1.1.1.1", "route outside", ""] {
            assert!(parse_route(junk).is_none(), "{junk:?}");
        }
        // A route that only names an exit interface stops the trace as unknown.
        let via_if = "hostname R1\ninterface Gi0/0\n ip address 10.0.0.1 255.255.255.0\nip route 172.16.0.0 255.255.0.0 GigabitEthernet0/1\nend\n";
        let r = trace(&read(via_if), ip("10.0.0.5"), ip("172.16.1.1"));
        assert_eq!(r.outcome, Outcome::Unknown);
        assert!(r.why.contains("no next hop"));
    }
}
