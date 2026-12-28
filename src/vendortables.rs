// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The pasted tables of vendors other than Cisco and Arista (whose layouts the readers in `vlantable.rs`, `routetable.rs` and `ifstatus.rs` already read):
//!   - VLAN tables: Aruba CX `show vlan`, ArubaOS-Switch `show vlans`, Juniper `show vlans`;
//!   - routing tables: Aruba CX `show ip route`, Juniper `show route`, MikroTik `/ip route print` (FortiGate's `get router info routing-table all` is in the
//!     Cisco layout and is read already);
//!   - interface status: Aruba CX `show interface brief`, ArubaOS-Switch `show interfaces brief`, Juniper `show interfaces terse` (which the Cisco reader used
//!     to misread: it took the admin column for the link state).
//!
//! The layouts were written from memory of each vendor's output, not checked against real devices. Only what is recognized is read; the rest is skipped.

use crate::ifstatus::{DeviceStatus, Port, parse_speed};
use crate::routetable::{RouteLine, is_address, prefix_of};
use crate::topology::canonical_port;

/// A header line made comparable: lower case, dashes and underscores as spaces, runs of spaces as one.
fn norm(line: &str) -> String {
    line.to_lowercase().replace(['-', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_rule(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && t.chars().all(|c| matches!(c, '-' | '=' | '+' | '|' | ' '))
}

// ---------------------------------------------------------------- VLAN tables

/// VLANs (number, name) in the Aruba and Juniper layouts. Names a switch makes up itself (`DEFAULT_VLAN`, `default`) are not kept.
pub fn vlans(text: &str) -> Vec<(u16, String)> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        ArubaCx,
        ArubaOs,
        JuniperInstance,
        JuniperPlain,
    }
    let mut kind: Option<Kind> = None;
    let mut out: Vec<(u16, String)> = Vec::new();
    for line in text.lines() {
        if out.len() >= crate::vlantable::MAX_VLANS {
            break;
        }
        let n = norm(line);
        if n.starts_with("vlan name status reason") {
            kind = Some(Kind::ArubaCx);
            continue;
        }
        if n.starts_with("vlan id name") && line.contains('|') {
            kind = Some(Kind::ArubaOs);
            continue;
        }
        if n.starts_with("routing instance vlan name") && n.contains("tag") {
            kind = Some(Kind::JuniperInstance);
            continue;
        }
        if n.starts_with("name tag") {
            kind = Some(Kind::JuniperPlain);
            continue;
        }
        let Some(k) = kind else { continue };
        if line.trim().is_empty() || is_rule(line) {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let (id, name) = match k {
            Kind::ArubaCx => (words.first().and_then(|w| w.parse::<u16>().ok()), words.get(1).copied().unwrap_or("")),
            Kind::ArubaOs => {
                let left = line.split('|').next().unwrap_or("");
                let w: Vec<&str> = left.split_whitespace().collect();
                (w.first().and_then(|x| x.parse::<u16>().ok()), if w.len() > 1 { &left[left.find(w[1]).unwrap_or(0)..] } else { "" })
            }
            Kind::JuniperInstance => (words.get(2).and_then(|w| w.parse::<u16>().ok()), words.get(1).copied().unwrap_or("")),
            Kind::JuniperPlain => (words.get(1).and_then(|w| w.parse::<u16>().ok()), words.first().copied().unwrap_or("")),
        };
        let Some(id) = id.filter(|i| (1..=4094).contains(i)) else { continue };
        let name = name.trim();
        let built_in = name.is_empty() || name.eq_ignore_ascii_case("default") || name.to_uppercase().starts_with("DEFAULT_VLAN");
        if !out.iter().any(|(i, _)| *i == id) {
            out.push((id, if built_in { String::new() } else { name.to_string() }));
        }
    }
    out
}

// ---------------------------------------------------------------- routing tables

fn code_from_word(w: &str) -> char {
    match w.trim_matches(|c: char| !c.is_ascii_alphabetic()).to_lowercase().as_str() {
        "c" | "connected" | "direct" => 'C',
        "l" | "local" => 'L',
        "s" | "static" => 'S',
        "o" | "ospf" | "ospf3" => 'O',
        "b" | "bgp" => 'B',
        "r" | "rip" => 'R',
        "i" | "isis" | "is" => 'i',
        "d" | "eigrp" => 'D',
        _ => '?',
    }
}

/// Routes in the Aruba CX, Juniper and MikroTik layouts.
pub fn routes(text: &str) -> Vec<RouteLine> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        ArubaCx,
        Juniper,
        MikroTik,
    }
    let mut kind: Option<Kind> = None;
    let mut out: Vec<RouteLine> = Vec::new();
    // Juniper: the prefix and protocol of the last route line, waiting for its "> to X via Y" line.
    let mut pending: Option<(String, char)> = None;
    let mut last_prefix = String::new();
    let flush = |pending: &mut Option<(String, char)>, out: &mut Vec<RouteLine>| {
        if let Some((p, c)) = pending.take() {
            out.push(RouteLine { code: c, prefix: p, next_hop: None, exit: String::new() });
        }
    };
    for raw in text.lines() {
        if out.len() >= crate::routetable::MAX_ROUTES {
            break;
        }
        let n = norm(raw);
        if n.starts_with("prefix nexthop interface") {
            kind = Some(Kind::ArubaCx);
            continue;
        }
        if n.contains("dst address") && n.contains("gateway") {
            kind = Some(Kind::MikroTik);
            continue;
        }
        if n.starts_with("inet") && n.contains("destinations") || n.contains("active route") {
            kind = Some(Kind::Juniper);
            flush(&mut pending, &mut out);
            continue;
        }
        let line = raw.trim();
        if line.is_empty() || is_rule(line) {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        match kind {
            Some(Kind::ArubaCx) => {
                let Some(prefix) = prefix_of(words[0], None) else { continue };
                let hop = words.get(1).copied().filter(|h| is_address(h)).map(str::to_string);
                let exit = words.get(2).copied().filter(|e| *e != "-").unwrap_or("").to_string();
                // The origin: the first short word after the interface that names a protocol (C, S, L, O, B...).
                let code = words.iter().skip(3).map(|w| code_from_word(w)).find(|c| *c != '?').unwrap_or('?');
                out.push(RouteLine { code, prefix, next_hop: if matches!(code, 'C' | 'L') { None } else { hop }, exit });
            }
            Some(Kind::Juniper) => {
                // "0.0.0.0/0   *[Static/5] 1d 02:03:04", or just "*[OSPF/10] ..." for another route to the same prefix.
                let (prefix, rest) = match prefix_of(words[0], None) {
                    Some(p) => (Some(p), &words[1..]),
                    None => (None, &words[..]),
                };
                if let Some(proto) = rest.first().and_then(|w| w.trim_start_matches('*').trim_start_matches('+').trim_start_matches('-').strip_prefix('[')) {
                    flush(&mut pending, &mut out);
                    if let Some(p) = &prefix {
                        last_prefix = p.clone();
                    }
                    let word = proto.split(['/', ']']).next().unwrap_or("");
                    if !last_prefix.is_empty() {
                        pending = Some((last_prefix.clone(), code_from_word(word)));
                    }
                    continue;
                }
                // "> to 10.0.0.1 via ge-0/0/0.0" or "> via ge-0/0/1.0"
                let l = line.trim_start_matches('>').trim();
                if let Some((p, c)) = pending.take() {
                    let (hop, exit) = match l.strip_prefix("to ") {
                        Some(r) => {
                            let hop = r.split_whitespace().next().filter(|h| is_address(h)).map(str::to_string);
                            (hop, r.split_once("via ").map(|x| x.1.trim().to_string()).unwrap_or_default())
                        }
                        None => (None, l.strip_prefix("via ").unwrap_or("").trim().to_string()),
                    };
                    out.push(RouteLine { code: c, prefix: p, next_hop: if matches!(c, 'C' | 'L') { None } else { hop }, exit });
                }
            }
            Some(Kind::MikroTik) => {
                // "0 A S  0.0.0.0/0   10.0.0.1   1": an index, flag letters, the destination, [preferred source,] the gateway (an address, or the interface for a connected
                // route) and the distance.
                let Some(at) = words.iter().position(|w| prefix_of(w, None).is_some()) else { continue };
                let Some(prefix) = prefix_of(words[at], None) else { continue };
                let flags: String = words[..at].iter().filter(|w| !w.chars().all(|c| c.is_ascii_digit())).flat_map(|w| w.chars()).collect();
                let code = if flags.contains('C') { 'C' } else if flags.contains('S') { 'S' } else if flags.contains('o') {
                    'O'
                } else if flags.contains('b') {
                    'B'
                } else if flags.contains('r') {
                    'R'
                } else {
                    '?'
                };
                let after: Vec<&str> = words[at + 1..].iter().copied().filter(|w| !w.chars().all(|c| c.is_ascii_digit())).collect();
                // A connected route lists its own address (the preferred source) then the interface; a gateway route lists the gateway.
                let (hop, exit) = match after.as_slice() {
                    [] => (None, String::new()),
                    [one] if is_address(one) => (Some(one.to_string()), String::new()),
                    [one] => (None, one.to_string()),
                    [_, second, ..] if !is_address(second) => (None, second.to_string()),
                    [first, second, ..] => (Some(if code == 'C' { second } else { first }.to_string()), String::new()),
                };
                out.push(RouteLine { code, prefix, next_hop: if matches!(code, 'C' | 'L') { None } else { hop }, exit });
            }
            None => {}
        }
    }
    flush(&mut pending, &mut out);
    out
}

// ---------------------------------------------------------------- interface status

/// The host name in a prompt like `cx1# show ...` or `admin@sw1> show ...` (any show command).
fn prompt_host(line: &str) -> Option<String> {
    let (host, command) = line.split_once(['#', '>'])?;
    let first = command.split_whitespace().next()?.to_lowercase();
    let host = host.trim().rsplit('@').next().unwrap_or("").trim();
    (matches!(first.as_str(), "show" | "sh") && !host.is_empty() && !host.contains(char::is_whitespace)).then(|| host.to_string())
}

/// A speed from "1000FDx", "100HDx", "10GigFD" or "1000": megabits a second.
fn mode_speed(tok: &str) -> Option<u32> {
    let digits: String = tok.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: u32 = digits.parse().ok()?;
    let rest = tok[digits.len()..].to_lowercase();
    if rest.starts_with('g') { n.checked_mul(1000) } else { Some(n) }.filter(|s| *s > 0 && *s <= 1_600_000)
}

/// Ports in the Aruba and Juniper layouts, split per device at each prompt line. None when no such layout is in the text.
pub fn interface_status(text: &str) -> Option<Vec<DeviceStatus>> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        ArubaCx,
        ArubaOs,
        JuniperTerse,
    }
    let mut kind: Option<Kind> = None;
    let mut seen = false;
    let mut out: Vec<DeviceStatus> = vec![DeviceStatus::default()];
    let mut total = 0;
    for line in text.lines() {
        if total >= crate::ifstatus::MAX_PORTS {
            break;
        }
        if let Some(name) = prompt_host(line) {
            if out.last().is_some_and(|d| d.name.is_empty() && d.ports.is_empty()) {
                out.pop();
            }
            out.push(DeviceStatus { name, ports: Vec::new() });
            kind = None;
            continue;
        }
        let n = norm(line);
        if n.starts_with("port native") && n.contains("enabled") && n.contains("status") {
            kind = Some(Kind::ArubaCx);
            seen = true;
            continue;
        }
        if n.starts_with("port type") && n.contains("alert enabled status") {
            kind = Some(Kind::ArubaOs);
            seen = true;
            continue;
        }
        if n.starts_with("interface admin link") {
            kind = Some(Kind::JuniperTerse);
            seen = true;
            continue;
        }
        let Some(k) = kind else { continue };
        if line.trim().is_empty() || is_rule(line) {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let port = match k {
            Kind::ArubaCx => {
                // port, native VLAN, mode, type, enabled, status, [reason words,] speed, description
                if words.len() < 6 || !matches!(words[5].to_lowercase().as_str(), "up" | "down") {
                    continue;
                }
                let enabled = words[4].eq_ignore_ascii_case("yes");
                let status = if enabled { words[5].to_lowercase() } else { "disabled".to_string() };
                let speed = words[6..].iter().find(|w| w.chars().all(|c| c.is_ascii_digit()) || **w == "--").and_then(|w| parse_speed(w));
                Port { port: canonical_port(words[0]), status: status.clone(), speed: if status == "up" { speed } else { None } }
            }
            Kind::ArubaOs => {
                let Some((left, right)) = line.split_once('|') else { continue };
                let (l, r): (Vec<&str>, Vec<&str>) = (left.split_whitespace().collect(), right.split_whitespace().collect());
                if l.is_empty() || r.len() < 3 {
                    continue;
                }
                let enabled = r[1].eq_ignore_ascii_case("yes");
                let up = r[2].eq_ignore_ascii_case("up");
                let status = if !enabled { "disabled" } else if up { "up" } else { "down" };
                Port { port: canonical_port(l[0]), status: status.to_string(), speed: if up { r.get(3).and_then(|m| mode_speed(m)) } else { None } }
            }
            Kind::JuniperTerse => {
                // Physical interfaces only (a unit such as ge-0/0/0.0 is a logical one); the link state is the third column, not the admin one.
                if words.len() < 3 || words[0].contains('.') || !words[0].chars().any(|c| c.is_ascii_digit()) || !words[0].contains('-') {
                    continue;
                }
                let admin_up = words[1].eq_ignore_ascii_case("up");
                let link_up = words[2].eq_ignore_ascii_case("up");
                let status = if !admin_up { "disabled" } else if link_up { "up" } else { "down" };
                Port { port: canonical_port(words[0]), status: status.to_string(), speed: None }
            }
        };
        if let Some(d) = out.last_mut() {
            d.ports.push(port);
            total += 1;
        }
    }
    out.retain(|d| !d.ports.is_empty());
    (seen && !out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aruba_and_juniper_vlan_tables_are_read_and_the_made_up_default_names_are_not_kept() {
        let cx = "cx1# show vlan\n--------------------------------------------------------------------------------------\nVLAN  Name           Status   Reason          Reserved       Ports\n--------------------------------------------------------------------------------------\n1     DEFAULT_VLAN_1 up       ok              static         1/1/1\n10    Users          up       ok              static         1/1/2\n";
        assert_eq!(vlans(cx), vec![(1, String::new()), (10, "Users".to_string())]);
        let os = " Status and Counters - VLAN Information\n\n  VLAN ID Name                             | Status     Voice Jumbo\n  ------- -------------------------------- + ---------- ----- -----\n  1       DEFAULT_VLAN                     | Port-based No    No\n  10      Users and phones                 | Port-based No    No\n";
        assert_eq!(vlans(os), vec![(1, String::new()), (10, "Users and phones".to_string())]);
        let jn = "admin@sw1> show vlans\n\nRouting instance        VLAN name             Tag          Interfaces\ndefault-switch          Users                 10\n                                                           ge-0/0/1.0*\ndefault-switch          Voice                 20\n";
        assert_eq!(vlans(jn), vec![(10, "Users".to_string()), (20, "Voice".to_string())]);
        let els = "Name           Tag     Interfaces\ndefault        1\nUsers          10      ge-0/0/1.0\n";
        assert_eq!(vlans(els), vec![(1, String::new()), (10, "Users".to_string())]);
        // Cisco-style text is not touched, and junk is nothing.
        assert!(vlans("VLAN Name Status Ports\n1 default active Gi1/0/1\n").is_empty());
        assert!(vlans("").is_empty() && vlans("VLAN Name Status Reason\n99999 x up ok\nx y z\n").is_empty());
    }

    #[test]
    fn aruba_juniper_and_mikrotik_routing_tables_are_read() {
        let cx = "cx1# show ip route\nDisplaying ipv4 routes selected for forwarding\n\nOrigin Codes: C - connected, S - static, L - local\n\nVRF: default\n\nPrefix              Nexthop          Interface     VRF(egress)       Origin/                    Distance/    Age\n                                                                       Type                       Metric\n----------------------------------------------------------------------------------------------------------------\n10.1.0.0/24         -                vlan10        -                 C                          [0/0]        00h:05m:06s\n0.0.0.0/0           10.0.0.1         1/1/1         -                 S                          [1/0]        00h:05m:06s\n10.9.0.0/16         10.0.0.7         1/1/2         -                 O                          [110/2]      00h:05m:06s\n";
        let r = routes(cx);
        assert_eq!(r.iter().map(|x| (x.code, x.prefix.as_str(), x.next_hop.as_deref(), x.exit.as_str())).collect::<Vec<_>>(), vec![('C', "10.1.0.0/24", None, "vlan10"), ('S', "0.0.0.0/0", Some("10.0.0.1"), "1/1/1"), ('O', "10.9.0.0/16", Some("10.0.0.7"), "1/1/2")]);
        let jn = "admin@r1> show route\n\ninet.0: 4 destinations, 4 routes (4 active, 0 holddown, 0 hidden)\n+ = Active Route, - = Last Active, * = Both\n\n0.0.0.0/0          *[Static/5] 1d 02:03:04\n                    > to 10.0.0.1 via ge-0/0/0.0\n10.1.0.0/24        *[Direct/0] 1d 02:03:04\n                    > via ge-0/0/1.0\n10.1.0.1/32        *[Local/0] 1d 02:03:04\n                      Local via ge-0/0/1.0\n10.4.0.0/24        *[OSPF/10] 1d 02:03:04, metric 2\n                    > to 10.1.0.3 via ge-0/0/1.0\n                    [BGP/170] 1d 02:03:04, localpref 100\n                    > to 10.1.0.9 via ge-0/0/1.0\n";
        let r = routes(jn);
        let got: Vec<(char, &str, Option<&str>)> = r.iter().map(|x| (x.code, x.prefix.as_str(), x.next_hop.as_deref())).collect();
        assert!(got.contains(&('S', "0.0.0.0/0", Some("10.0.0.1"))), "{got:?}");
        assert!(got.contains(&('C', "10.1.0.0/24", None)) && got.contains(&('L', "10.1.0.1/32", None)), "{got:?}");
        assert!(got.contains(&('O', "10.4.0.0/24", Some("10.1.0.3"))) && got.contains(&('B', "10.4.0.0/24", Some("10.1.0.9"))), "{got:?}");
        let mt = "[admin@mt1] > /ip route print\nFlags: D - dynamic, X - disabled, A - active, c - connect, s - static, o - ospf\n#      DST-ADDRESS        PREF-SRC        GATEWAY            DISTANCE\n0 A S  0.0.0.0/0                          10.0.0.1                  1\n1 ADC  10.1.0.0/24        10.1.0.1        bridge1                   0\n2 ADo  10.7.0.0/24                        10.0.0.5                110\n";
        let r = routes(mt);
        assert_eq!(r.iter().map(|x| (x.code, x.prefix.as_str(), x.next_hop.as_deref(), x.exit.as_str())).collect::<Vec<_>>(), vec![('S', "0.0.0.0/0", Some("10.0.0.1"), ""), ('C', "10.1.0.0/24", None, "bridge1"), ('O', "10.7.0.0/24", Some("10.0.0.5"), "")]);
        assert!(routes("").is_empty() && routes("Prefix Nexthop Interface\nx y z\n0.0.0.0/0").len() <= 1);
    }

    #[test]
    fn aruba_and_juniper_interface_listings_give_each_ports_state_and_speed() {
        let cx = "cx1# show interface brief\n--------------------------------------------------------------------------------------------------\nPort      Native  Mode   Type         Enabled Status  Reason                 Speed   Description\n          VLAN                                                                (Mb/s)\n--------------------------------------------------------------------------------------------------\n1/1/1     1       access 1GbT         yes     up                             1000    uplink\n1/1/2     1       access --           no      down    Administratively down  --      spare\n1/1/3     1       trunk  10GbT        yes     down    No XCVR installed      --      x\n";
        let d = interface_status(cx).unwrap();
        assert_eq!(d[0].name, "cx1");
        let p: Vec<(String, String, Option<u32>)> = d[0].ports.iter().map(|p| (p.port.clone(), p.status.clone(), p.speed)).collect();
        assert_eq!(p, vec![("1/1/1".into(), "up".into(), Some(1000)), ("1/1/2".into(), "disabled".into(), None), ("1/1/3".into(), "down".into(), None)]);
        let os = "sw1# show interfaces brief\n\n Status and Counters - Port Status\n\n                       | Intrusion                          MDI   Flow Bcast\n  Port  Type      | Alert     Enabled Status Mode       Mode  Ctrl Limit\n  ----- --------- + --------- ------- ------ ---------- ----- ---- ------\n  1     100/1000T | No        Yes     Up     1000FDx    Auto  off  0\n  2     100/1000T | No        Yes     Down   1000FDx    Auto  off  0\n  3     100/1000T | No        No      Down   1000FDx    Auto  off  0\n";
        let d = interface_status(os).unwrap();
        let p: Vec<(String, String, Option<u32>)> = d[0].ports.iter().map(|p| (p.port.clone(), p.status.clone(), p.speed)).collect();
        assert_eq!(p, vec![("1".into(), "up".into(), Some(1000)), ("2".into(), "down".into(), None), ("3".into(), "disabled".into(), None)]);
        // Juniper: the link state, not the admin one; logical units are left out.
        let jn = "admin@sw1> show interfaces terse\nInterface               Admin Link Proto    Local                 Remote\nge-0/0/0                up    up\nge-0/0/0.0              up    up   eth-switch\nge-0/0/1                up    down\nge-0/0/2                down  down\nxe-0/1/0                up    up\nvlan                    up    up\n";
        let d = interface_status(jn).unwrap();
        let p: Vec<(String, String)> = d[0].ports.iter().map(|p| (p.port.clone(), p.status.clone())).collect();
        assert_eq!(p, vec![("ge-0/0/0".to_string(), "up".to_string()), ("ge-0/0/1".to_string(), "down".to_string()), ("ge-0/0/2".to_string(), "disabled".to_string()), ("xe-0/1/0".to_string(), "up".to_string())]);
        // Cisco-style text is left to the other reader, and junk is nothing.
        assert!(interface_status("Port Name Status Vlan Duplex Speed Type\nGi1/0/1 x connected trunk a-full a-1000 10/100/1000BaseTX\n").is_none());
        assert!(interface_status("").is_none() && interface_status("Port Native Enabled Status\nx").is_none());
        assert_eq!(mode_speed("10GigFD"), Some(10_000));
        assert_eq!(mode_speed("100HDx"), Some(100));
        assert_eq!(mode_speed("---"), None);
    }
}
