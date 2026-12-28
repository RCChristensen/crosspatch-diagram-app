// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Neighbor output in the layouts of vendors other than Cisco IOS: Arista, Juniper, Aruba (AOS-CX and ArubaOS-Switch), MikroTik. Cisco-style CDP and LLDP
//! (IOS, IOS-XE, NX-OS) is read in `mod.rs`. Here:
//!   - tables, where a header line names the columns (`Port  Neighbor Device ID  Neighbor Port ID  TTL` on Arista, `Local Interface  Parent Interface  Chassis Id
//!     Port info  System Name` on Juniper, `LOCAL-PORT CHASSIS-ID PORT-ID PORT-DESC TTL SYS-NAME` on Aruba CX, `LocalPort | ChassisId PortId PortDescr SysName` on
//!     ArubaOS-Switch, `INTERFACE ADDRESS MAC-ADDRESS IDENTITY ...` on MikroTik; MikroTik's table has no neighbor port, so those links have none);
//!   - detail output, one block per neighbor, `Key : value` lines (Arista `Interface Ethernet1 detected 1 LLDP neighbors`, Juniper `Local Interface : ge-0/0/0`,
//!     Aruba CX `Port : 1/1/1`).
//!
//! Only what is recognized is used: unknown lines are skipped. FortiSwitch's `get switch lldp neighbors-summary` table (`Portname Status Device-name TTL
//! Capability MED-type Port-ID`) is read from the layout in Fortinet's documentation; it has not been checked against a real FortiSwitch here. FortiGate's own
//! neighbor output is not read, only its config (From Config).

use super::*;

/// A header line made comparable: lower case, dashes and underscores as spaces, runs of spaces as one.
fn norm(line: &str) -> String {
    line.to_lowercase().replace(['-', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Copy, PartialEq)]
enum Table {
    Arista,
    Juniper,
    ArubaCx,
    ArubaOsSwitch,
    MikroTik,
    FortiSwitch,
}

fn table_header(line: &str) -> Option<Table> {
    let n = norm(line);
    if n.starts_with("port ") && n.contains("neighbor device id") && n.contains("neighbor port id") {
        Some(Table::Arista)
    } else if n.starts_with("local interface") && n.contains("chassis id") && n.contains("port info") {
        Some(Table::Juniper)
    } else if n.starts_with("local port") && n.contains("chassis id") && n.contains("port id") && n.contains("sys name") {
        Some(Table::ArubaCx)
    } else if n.contains("localport") && n.contains("chassisid") && n.contains("sysname") {
        Some(Table::ArubaOsSwitch)
    } else if n.contains("interface address mac address identity") {
        Some(Table::MikroTik)
    } else if n.starts_with("portname ") && n.contains("device name") && n.contains("port id") {
        Some(Table::FortiSwitch)
    } else {
        None
    }
}

fn is_rule(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && t.chars().all(|c| matches!(c, '-' | '=' | '+' | '|' | ' ' | '_'))
}

/// One table row: (local port, neighbor name, neighbor port, neighbor address).
fn table_row(kind: Table, line: &str) -> Option<(String, String, String, String)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    match kind {
        Table::Arista => {
            if toks.len() < 3 {
                return None;
            }
            Some((toks[0].into(), short_name(toks[1]), toks[2].into(), String::new()))
        }
        Table::Juniper => {
            // local, parent, chassis id, port info, system name (the last may be missing: the chassis id names the neighbor then)
            if toks.len() < 4 {
                return None;
            }
            let name = if toks.len() > 4 { short_name(&toks[4..].join(" ")) } else { toks[2].to_string() };
            Some((toks[0].into(), name, toks[3].into(), String::new()))
        }
        Table::ArubaCx => {
            // local, chassis id, port id, port description (may hold spaces), TTL (a number), system name
            if toks.len() < 3 {
                return None;
            }
            let ttl = (3..toks.len()).find(|i| toks[*i].chars().all(|c| c.is_ascii_digit()));
            let name = match ttl {
                Some(i) if i + 1 < toks.len() => short_name(&toks[i + 1..].join(" ")),
                _ => toks[1].to_string(),
            };
            Some((toks[0].into(), name, toks[2].into(), String::new()))
        }
        Table::ArubaOsSwitch => {
            let (left, right) = line.split_once('|')?;
            let local = left.trim().to_string();
            let t: Vec<&str> = right.split_whitespace().collect();
            // The chassis id is a MAC address: one word, or six pairs of hex digits.
            let skip = if t.len() >= 6 && t[..6].iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit())) { 6 } else { 1 };
            if local.is_empty() || t.len() <= skip {
                return None;
            }
            let name = if t.len() > skip + 2 { short_name(t[t.len() - 1]) } else { t[..skip].join(" ") };
            Some((local, name, t[skip].to_string(), String::new()))
        }
        Table::FortiSwitch => {
            // portname, status (Up or Down), device name (may hold spaces), TTL (a number), capability letters, MED type, port id. A port that is down has no neighbor.
            if toks.len() < 3 {
                return None;
            }
            // (An empty name makes the caller skip the row and carry on with the table.)
            if !toks[1].eq_ignore_ascii_case("up") {
                return Some((toks[0].into(), String::new(), String::new(), String::new()));
            }
            if toks.len() < 5 {
                return None;
            }
            let ttl = (2..toks.len()).find(|i| toks[*i].chars().all(|c| c.is_ascii_digit()))?;
            if ttl <= 2 {
                return None;
            }
            Some((toks[0].into(), short_name(&toks[2..ttl].join(" ")), toks[toks.len() - 1].into(), String::new()))
        }
        Table::MikroTik => {
            // [index] interface address mac identity [version] [board]
            let mut i = 0;
            if toks.first().is_some_and(|t| t.chars().all(|c| c.is_ascii_digit())) {
                i = 1;
            }
            // A flag letter or two can sit before the index on some versions ("D", "X").
            if toks.len() < i + 4 {
                return None;
            }
            Some((toks[i].into(), short_name(toks[i + 3]), String::new(), toks[i + 1].into()))
        }
    }
}

/// Tables (see the top of the file).
pub(super) fn parse_vendor_tables(text: &str, local_hint: &str, topo: &mut Topology) {
    let mut local = local_hint.trim().to_string();
    let mut table: Option<Table> = None;
    for line in text.lines() {
        if let Some(h) = prompt_host(line) {
            local = vendor_host(&h);
            table = None;
            continue;
        }
        if let Some(t) = table_header(line) {
            table = Some(t);
            continue;
        }
        let Some(kind) = table else { continue };
        if line.trim().is_empty() {
            // ArubaOS-Switch and MikroTik tables may have blank lines inside; a rule line is skipped, the end is a line that does not read as a row.
            continue;
        }
        if is_rule(line) {
            continue;
        }
        let Some((lport, dev, rport, ip)) = table_row(kind, line) else {
            // Something that is not a row (a total, a prompt, the next command's output): the table is over.
            table = None;
            continue;
        };
        if dev.is_empty() || lport.is_empty() || !lport.chars().any(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        if local.is_empty() {
            local = "local-device".into();
        }
        let d = topo.device(&dev);
        if d.ip.is_empty() && !ip.is_empty() {
            d.ip = ip;
        }
        topo.root.get_or_insert_with(|| local.clone());
        topo.add_link(&local.clone(), &lport, &dev, &rport);
    }
}

/// A host name from a prompt: Juniper's `user@host>` is the host.
fn vendor_host(h: &str) -> String {
    h.rsplit('@').next().unwrap_or(h).to_string()
}

/// `Key : value` (spaces before the colon allowed): the key lower-cased and trimmed, and the value, with quotes taken off.
fn key_value(line: &str) -> Option<(String, String)> {
    let (k, v) = line.trim().trim_start_matches('-').trim().split_once(':')?;
    let k = k.trim().to_lowercase().replace('-', " ");
    if k.is_empty() || k.len() > 40 {
        return None;
    }
    Some((k, v.trim().trim_matches('"').trim().to_string()))
}

#[derive(Default)]
struct Block {
    local: String,
    name: String,
    port: String,
    ip: String,
}

fn flush(block: &mut Block, local_device: &str, topo: &mut Topology) {
    let b = std::mem::take(block);
    if b.local.is_empty() || b.name.is_empty() || b.port.is_empty() {
        return;
    }
    let name = short_name(&b.name);
    let d = topo.device(&name);
    if d.ip.is_empty() {
        d.ip = b.ip.split_whitespace().next().unwrap_or("").to_string();
    }
    let local_device = if local_device.is_empty() { "local-device".to_string() } else { local_device.to_string() };
    topo.root.get_or_insert_with(|| local_device.clone());
    topo.add_link(&local_device, &b.local, &name, &b.port);
}

/// Detail output (see the top of the file).
pub(super) fn parse_vendor_details(text: &str, local_hint: &str, topo: &mut Topology) {
    let mut local_device = local_hint.trim().to_string();
    for line in text.lines() {
        if let Some(h) = prompt_host(line) {
            local_device = vendor_host(&h);
        }
    }
    let mut block = Block::default();
    for line in text.lines() {
        let t = line.trim();
        // Arista: "Interface Ethernet1 detected 1 LLDP neighbors:" starts a block.
        if t.starts_with("Interface ") && t.contains(" detected ") && t.to_lowercase().contains("lldp") {
            flush(&mut block, &local_device, topo);
            block.local = t.split_whitespace().nth(1).unwrap_or("").to_string();
            continue;
        }
        let Some((k, v)) = key_value(line) else { continue };
        match k.as_str() {
            // Juniper starts a block with its own interface; Aruba CX with "Port".
            "local interface" | "port" => {
                if !block.local.is_empty() && !block.port.is_empty() {
                    flush(&mut block, &local_device, topo);
                }
                block.local = v;
            }
            // The neighbor's port (Arista and Juniper "Port ID", Aruba CX "Neighbor Port-ID").
            "port id" | "neighbor port id" => block.port = v,
            // The neighbor's name.
            "system name" | "neighbor chassis name" => block.name = v,
            // Its address.
            "management address" | "neighbor management address" if block.ip.is_empty() => block.ip = v,
            _ => {}
        }
    }
    flush(&mut block, &local_device, topo);
}
