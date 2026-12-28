// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! IP address checks: duplicates across the drawing, malformed addresses, addresses outside the
//! subnet of the container (zone, VLAN box...) they sit in, and network/broadcast addresses used
//! on a device. Addresses come from shape data fields such as "IP", "Management IP" or "Address";
//! a container's subnet comes from a data field such as "Subnet" or from a CIDR in its label.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub page: usize,
    pub shape: u64,
    pub error: bool,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cidr {
    pub addr: Ipv4Addr,
    /// Prefix length given with the address, if any.
    pub len: Option<u8>,
}

impl Cidr {
    fn mask(len: u8) -> u32 {
        crate::limits::prefix_mask(len)
    }
    pub fn network(&self, len: u8) -> Ipv4Addr {
        Ipv4Addr::from(u32::from(self.addr) & Self::mask(len))
    }
    pub fn contains(&self, len: u8, ip: Ipv4Addr) -> bool {
        u32::from(ip) & Self::mask(len) == u32::from(self.addr) & Self::mask(len)
    }
}

/// Does this data-field label hold a device address?
fn is_address_label(label: &str) -> bool {
    let l = label.to_lowercase();
    let tokens: Vec<&str> = l.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).collect();
    if tokens.iter().any(|t| matches!(*t, "mac" | "gateway" | "gw" | "dns" | "mask" | "netmask" | "subnet" | "network" | "vlan" | "port" | "description" | "zip")) {
        return false;
    }
    tokens.iter().any(|t| matches!(*t, "ip" | "ipv4" | "address" | "addr" | "mgmt" | "management" | "loopback" | "lo0"))
}

fn is_subnet_label(label: &str) -> bool {
    let l = label.to_lowercase();
    ["subnet", "cidr", "prefix", "network"].iter().any(|k| l.contains(k))
}

/// Pieces of a value that look like IPv4 addresses (with optional /length): parsed ones and bad ones.
fn scan(value: &str) -> (Vec<Cidr>, Vec<String>) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for tok in value.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '[' | ']')) {
        let tok = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '/');
        if tok.is_empty() || !tok.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '/') || tok.matches('.').count() != 3 {
            continue;
        }
        let (a, len) = match tok.split_once('/') {
            Some((a, l)) => (a, l.parse::<u8>().ok().filter(|l| *l <= 32).map(Some).unwrap_or(None)),
            None => (tok, None),
        };
        match (a.parse::<Ipv4Addr>(), tok.contains('/'), len) {
            (Ok(addr), false, _) => good.push(Cidr { addr, len: None }),
            (Ok(addr), true, Some(l)) => good.push(Cidr { addr, len: Some(l) }),
            _ => bad.push(tok.to_string()),
        }
    }
    (good, bad)
}

/// Every address written on a device (its IP, Management IP, Address... fields).
pub fn device_cidrs(s: &Shape) -> Vec<Cidr> {
    s.data.iter().filter(|d| is_address_label(&d.label)).flat_map(|d| scan(&d.value).0).collect()
}

/// The subnets a device says it is in, from its own Subnet field.
pub fn subnet_fields(s: &Shape) -> Vec<Cidr> {
    s.data.iter().filter(|d| is_subnet_label(&d.label)).flat_map(|d| scan(&d.value).0).filter(|c| c.len.is_some()).collect()
}

/// The subnet a container stands for.
pub(crate) fn container_subnet(s: &Shape) -> Option<Cidr> {
    let from_data = s.data.iter().filter(|d| is_subnet_label(&d.label)).flat_map(|d| scan(&d.value).0).find(|c| c.len.is_some());
    from_data.or_else(|| scan(&s.text).0.into_iter().find(|c| c.len.is_some()))
}

pub fn check(doc: &Document) -> Vec<Issue> {
    let mut issues: Vec<Issue> = Vec::new();
    // address -> every (page, shape, name) using it
    let mut users: BTreeMap<Ipv4Addr, Vec<(usize, u64, String)>> = BTreeMap::new();
    // Boxes of one stack (they share a "Stack" field) are a single device.
    let mut stack_of: std::collections::HashMap<u64, String> = std::collections::HashMap::new();
    for (pi, page) in doc.pages.iter().enumerate() {
        // Generated views repeat the drawing's devices; the physical page is the one that is checked.
        if page.generated.is_some() {
            continue;
        }
        let containers: Vec<(&Shape, Cidr)> = page.shapes.iter().filter(|s| s.kind.is_container()).filter_map(|s| container_subnet(s).map(|c| (s, c))).collect();
        for s in page.shapes.iter().filter(|s| !s.kind.is_container()) {
            if let Some(d) = s.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()) {
                stack_of.insert(s.id, d.value.clone());
            }
            let mut mine: Vec<Cidr> = Vec::new();
            for d in s.data.iter().filter(|d| is_address_label(&d.label)) {
                let (good, bad) = scan(&d.value);
                for b in bad {
                    issues.push(Issue { page: pi, shape: s.id, error: true, message: format!("{}: \"{b}\" in {} isn't a valid IPv4 address", name_of(s), d.label) });
                }
                mine.extend(good);
            }
            if mine.is_empty() {
                continue;
            }
            // A device's own Subnet field must hold its address.
            let declared = subnet_fields(s);
            if !declared.is_empty() {
                // A /32 (a loopback) belongs to no subnet, so the Subnet field isn't held to it.
                for ip in mine.iter().filter(|ip| ip.len != Some(32)) {
                    if !declared.iter().any(|d| d.contains(d.len.unwrap_or(24), ip.addr)) {
                        let d = declared[0];
                        issues.push(Issue { page: pi, shape: s.id, error: true, message: format!("{}: {} is outside its Subnet {}/{}", name_of(s), ip.addr, d.network(d.len.unwrap_or(24)), d.len.unwrap_or(24)) });
                    }
                }
            }
            // Smallest container with a subnet that holds the shape's middle.
            let zone = containers.iter().filter(|(c, _)| c.bounds().contains(s.center)).min_by(|a, b| (a.0.size.x * a.0.size.y).total_cmp(&(b.0.size.x * b.0.size.y)));
            for ip in &mine {
                let list = users.entry(ip.addr).or_default();
                let same_stack = stack_of.get(&s.id).is_some_and(|st| list.iter().any(|u| stack_of.get(&u.1) == Some(st)));
                if !same_stack && !list.iter().any(|u| u.1 == s.id) {
                    list.push((pi, s.id, name_of(s)));
                }
                // A loopback (/32) can sit anywhere: it isn't checked against the subnet box it is drawn in.
                if ip.len == Some(32) {
                    continue;
                }
                if let Some((c, sub)) = zone {
                    let len = sub.len.unwrap_or(24);
                    if !sub.contains(len, ip.addr) {
                        issues.push(Issue { page: pi, shape: s.id, error: true, message: format!("{}: {} is outside {}/{len} of \"{}\"", name_of(s), ip.addr, sub.network(len), name_of(c)) });
                    } else if len <= 30 && ip.addr == sub.network(len) {
                        issues.push(Issue { page: pi, shape: s.id, error: false, message: format!("{}: {} is the network address of {}/{len}", name_of(s), ip.addr, sub.network(len)) });
                    } else if len <= 30 && u32::from(ip.addr) == u32::from(sub.network(len)) | !Cidr::mask(len) {
                        issues.push(Issue { page: pi, shape: s.id, error: false, message: format!("{}: {} is the broadcast address of {}/{len}", name_of(s), ip.addr, sub.network(len)) });
                    }
                } else if let Some(len) = ip.len.filter(|l| *l <= 30)
                    && ip.addr == ip.network(len) {
                        issues.push(Issue { page: pi, shape: s.id, error: false, message: format!("{}: {}/{len} is a network address, not a host address", name_of(s), ip.addr) });
                    }
            }
        }
    }
    for (ip, list) in users {
        if list.len() > 1 {
            let names: Vec<String> = list.iter().map(|(p, _, n)| if doc.pages.len() > 1 { format!("{n} (page {})", p + 1) } else { n.clone() }).collect();
            for (page, shape, _) in &list {
                issues.push(Issue { page: *page, shape: *shape, error: true, message: format!("{ip} is used by {} devices: {}", list.len(), names.join(", ")) });
            }
        }
    }
    issues.sort_by(|a, b| (a.page, !a.error, &a.message).cmp(&(b.page, !b.error, &b.message)));
    issues
}

impl App {
    pub fn run_ip_check(&mut self) {
        let issues = check(&self.doc);
        let errors = issues.iter().filter(|i| i.error).count();
        self.status = if issues.is_empty() { "IP check: no problems found".into() } else { format!("IP check: {errors} problem(s), {} warning(s)", issues.len() - errors) };
        self.net.ip_issues = Some(issues);
    }

    /// Select a shape and bring it into view.
    pub fn go_to_shape(&mut self, page: usize, id: u64) {
        self.switch_page(page);
        self.selection = vec![Sel::Shape(id)];
        if let (Some(s), true) = (self.cur().shape(id).map(|s| s.center), self.canvas_rect.is_positive()) {
            self.need_fit = false;
            self.pan = self.canvas_rect.size() / 2.0 - s.to_vec2() * self.zoom;
        }
    }

    pub fn ip_window(&mut self, ctx: &egui::Context) {
        let Some(issues) = self.net.ip_issues.clone() else { return };
        let mut open = true;
        let mut jump: Option<(usize, u64)> = None;
        let mut recheck = false;
        crate::app::window("IP check").open(&mut open).default_width(480.0).default_height(320.0).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Looks at the IP, Management IP and Address fields of every shape. A container (zone, VLAN box) is checked against its Subnet field, or a prefix like 10.1.0.0/24 in its label.")).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Check again"))).clicked() {
                    recheck = true;
                }
                ui.label(if issues.is_empty() { crate::locale::t("No problems found.").into_owned() } else { format!("{} finding(s) \u{2014} click one to go to the shape", issues.len()) });
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for i in &issues {
                    let (mark, color) = if i.error { ("\u{25CF}", Color32::from_rgb(0xC6, 0x28, 0x28)) } else { ("\u{25CF}", Color32::from_rgb(0xE0, 0x8A, 0x00)) };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(mark).color(color));
                        let page = if self.doc.pages.len() > 1 { format!("[{}] ", self.doc.pages[i.page].name) } else { String::new() };
                        if ui.add(egui::Label::new(format!("{page}{}", i.message)).sense(egui::Sense::click()).wrap()).clicked() {
                            jump = Some((i.page, i.shape));
                        }
                    });
                }
            });
        });
        if let Some((p, id)) = jump {
            self.go_to_shape(p, id);
        }
        if recheck {
            self.run_ip_check();
        }
        if !open {
            self.net.ip_issues = None;
        }
    }
}

// ---------------------------------------------------------------- setting a device's subnet by hand

/// What was typed to set a subnet: a mask for the addresses the device already has, or subnets to put it in.
#[derive(Clone, Debug, PartialEq)]
pub enum SubnetInput {
    Mask(u8),
    Subnets(Vec<Cidr>),
}

/// "/24", "24" or "255.255.255.0" as a prefix length.
fn parse_mask(tok: &str) -> Option<u8> {
    let t = tok.trim().trim_start_matches('/');
    if !t.is_empty() && t.len() <= 2 && t.chars().all(|c| c.is_ascii_digit()) {
        return t.parse::<u8>().ok().filter(|l| (crate::limits::INTERFACE_PREFIX_MIN..=crate::limits::PREFIX_MAX).contains(l));
    }
    let m = u32::from(t.parse::<Ipv4Addr>().ok()?);
    (m.leading_ones() == m.count_ones()).then_some(m.count_ones() as u8).filter(|l| *l >= crate::limits::INTERFACE_PREFIX_MIN)
}

pub fn parse_subnet_input(text: &str) -> Result<SubnetInput, String> {
    let toks: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|t| !t.is_empty()).collect();
    let hint = "Type a subnet like 10.1.0.0/24 (or 10.1.0.0 255.255.255.0), or just a mask like /24 or 255.255.255.0 to add it to the addresses the device already has.";
    if toks.is_empty() {
        return Err(hint.into());
    }
    if let [one] = toks[..]
        && (!one.contains('/') || one.starts_with('/'))
            && let Some(len) = parse_mask(one) {
                return Ok(SubnetInput::Mask(len));
            }
    let mut out: Vec<Cidr> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let tok = toks[i];
        let (good, bad) = scan(tok);
        match (good.first(), bad.is_empty()) {
            (Some(c), true) if c.len.is_some() => out.push(*c),
            // "10.1.0.0 255.255.255.0"
            (Some(c), true) => match toks.get(i + 1).and_then(|m| parse_mask(m)) {
                Some(len) => {
                    out.push(Cidr { addr: c.addr, len: Some(len) });
                    i += 1;
                }
                None => return Err(format!("\"{tok}\" needs a mask: write it as {tok}/24 or {tok} 255.255.255.0.")),
            },
            _ => return Err(format!("\"{tok}\" isn't a subnet. {hint}")),
        }
        i += 1;
    }
    if let Some(short) = out.iter().find(|c| c.len.is_some_and(|l| l < crate::limits::INTERFACE_PREFIX_MIN)) {
        return Err(format!("{}/{} is too short for a device's subnet; the shortest accepted is /{}.", short.addr, short.len.unwrap_or(0), crate::limits::INTERFACE_PREFIX_MIN));
    }
    Ok(SubnetInput::Subnets(out))
}

/// What setting a subnet did to one device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubnetResult {
    /// Addresses that had no mask and got one.
    pub masked: usize,
    /// Addresses that don't fit the subnet and were left alone.
    pub outside: usize,
}

/// Put `input` on a device: its Subnet field is set, and bare addresses (10.1.0.5) get their mask (10.1.0.5/24).
#[cfg(test)]
pub fn apply_subnet(s: &mut Shape, input: &SubnetInput) -> Result<SubnetResult, String> {
    apply_subnet_with(s, input, false)
}

/// As `apply_subnet`; with `replace` an address that already has a mask (10.1.0.5/16) gets the new one too.
pub fn apply_subnet_with(s: &mut Shape, input: &SubnetInput, replace: bool) -> Result<SubnetResult, String> {
    let mut result = SubnetResult::default();
    let mut subnets: Vec<Cidr> = Vec::new();
    match input {
        SubnetInput::Mask(len) => {
            if device_cidrs(s).is_empty() {
                return Err("has no IP address to put the mask on".into());
            }
            for d in s.data.iter_mut().filter(|d| is_address_label(&d.label)) {
                d.value = d.value.split_whitespace().map(|t| add_mask(t, |_| Some(*len), replace, &mut result)).collect::<Vec<_>>().join(" ");
            }
        }
        SubnetInput::Subnets(list) => {
            subnets = list.clone();
            let find = |a: Ipv4Addr| list.iter().find(|c| c.contains(c.len.unwrap_or(24), a)).and_then(|c| c.len);
            if device_cidrs(s).is_empty() {
                // A device with no address of its own takes the one that was typed, if it is a host address.
                if let [c] = list[..] {
                    let len = c.len.unwrap_or(24);
                    if c.addr != c.network(len) {
                        s.data.push(DataField { label: "IP address".into(), value: format!("{}/{len}", c.addr) });
                        result.masked += 1;
                    }
                }
            } else {
                for d in s.data.iter_mut().filter(|d| is_address_label(&d.label)) {
                    d.value = d.value.split_whitespace().map(|t| add_mask(t, find, replace, &mut result)).collect::<Vec<_>>().join(" ");
                }
            }
        }
    }
    // The Subnet field: what was typed, or the networks the device's addresses are in.
    let nets: Vec<String> = if subnets.is_empty() { device_cidrs(s) } else { subnets }
        .into_iter()
        .filter_map(|c| c.len.filter(|l| *l < 32).map(|l| format!("{}/{l}", c.network(l))))
        .fold(Vec::new(), |mut v, n| {
            if !v.contains(&n) {
                v.push(n);
            }
            v
        });
    let value = nets.join(", ");
    match s.data.iter_mut().find(|d| is_subnet_label(&d.label) && !is_address_label(&d.label)) {
        Some(d) => d.value = value,
        None if !value.is_empty() => s.data.push(DataField { label: "Subnet".into(), value }),
        None => {}
    }
    Ok(result)
}

/// `10.1.0.5` becomes `10.1.0.5/24` when `len_for` knows a mask for it; anything else is left as written.
fn add_mask(tok: &str, len_for: impl Fn(Ipv4Addr) -> Option<u8>, replace: bool, result: &mut SubnetResult) -> String {
    let core = tok.trim_end_matches([',', ';']);
    let tail = &tok[core.len()..];
    // With `replace`, an address already written with a mask is given the new one.
    let core = match core.split_once('/') {
        Some((addr, old)) if replace && addr.parse::<Ipv4Addr>().is_ok() && old.parse::<u8>().is_ok_and(|l| l <= 32) => addr,
        _ => core,
    };
    match core.parse::<Ipv4Addr>() {
        Ok(a) => match len_for(a) {
            Some(l) => {
                result.masked += 1;
                format!("{core}/{l}{tail}")
            }
            None => {
                result.outside += 1;
                tok.to_string()
            }
        },
        Err(_) => tok.to_string(),
    }
}

/// The window opened by right-click > Set subnet.
#[derive(Clone, Debug)]
pub struct SubnetEdit {
    pub ids: Vec<u64>,
    /// Also replace masks that addresses already have.
    pub replace: bool,
    pub text: String,
    pub focused: bool,
    pub error: String,
}

impl App {
    pub fn start_subnet_edit(&mut self) {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note))).collect();
        if ids.is_empty() {
            return;
        }
        // One device: show what it has now.
        let text = match ids[..] {
            [id] => self.cur().shape(id).map(|s| {
                subnet_fields(s).first().map(|c| format!("{}/{}", c.network(c.len.unwrap_or(24)), c.len.unwrap_or(24))).or_else(|| device_cidrs(s).iter().find_map(|c| c.len).map(|l| format!("/{l}"))).unwrap_or_default()
            }),
            _ => None,
        }
        .unwrap_or_default();
        self.subnet_edit = Some(SubnetEdit { ids, replace: false, text, focused: false, error: String::new() });
    }

    /// Set the typed subnet or mask on every device in the window. Returns false (and says why) if nothing could be set.
    pub fn apply_subnet_edit(&mut self) -> bool {
        let Some(mut e) = self.subnet_edit.clone() else { return false };
        let input = match parse_subnet_input(&e.text) {
            Ok(i) => i,
            Err(msg) => {
                e.error = msg;
                self.subnet_edit = Some(e);
                return false;
            }
        };
        // Try it on copies first so a failure changes nothing.
        let mut done: Vec<(u64, Shape)> = Vec::new();
        let (mut masked, mut outside, mut skipped) = (0, 0, Vec::new());
        for id in &e.ids {
            let Some(mut s) = self.cur().shape(*id).cloned() else { continue };
            match apply_subnet_with(&mut s, &input, e.replace) {
                Ok(r) => {
                    masked += r.masked;
                    outside += r.outside;
                    done.push((*id, s));
                }
                Err(_) => skipped.push(name_of(&s)),
            }
        }
        if done.is_empty() {
            e.error = if skipped.len() == 1 { format!("{} has no IP address to put the mask on. Type a full subnet such as 10.1.0.0/24 instead.", skipped[0]) } else { "None of these devices has an IP address to put the mask on. Type a full subnet such as 10.1.0.0/24 instead.".into() };
            self.subnet_edit = Some(e);
            return false;
        }
        self.checkpoint();
        let count = done.len();
        for (id, s) in done {
            if let Some(t) = self.cur_mut().shape_mut(id) {
                t.data = s.data;
            }
        }
        let mut msg = format!("Subnet set on {count} device{}", if count == 1 { "" } else { "s" });
        if masked > 0 {
            msg += &format!("; mask added to {masked} address{}", if masked == 1 { "" } else { "es" });
        }
        if outside > 0 {
            msg += &format!("; {outside} address{} outside the subnet left as it was (run Check IPs)", if outside == 1 { "" } else { "es" });
        }
        if !skipped.is_empty() {
            msg += &format!("; {} had no address ({})", skipped.len(), skipped.join(", "));
        }
        self.status = msg;
        self.subnet_edit = None;
        true
    }

    pub fn subnet_edit_ui(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.subnet_edit.clone() else { return };
        let mut open = true;
        let (mut apply, mut cancel) = (false, false);
        let many = e.ids.len() > 1;
        crate::app::window(if many { "Set subnet for the selected devices" } else { "Set subnet" }).open(&mut open).collapsible(false).resizable(false).default_width(400.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Type a subnet (10.1.0.0/24) or just a mask (/24 or 255.255.255.0). A mask is added to each device's address (10.1.0.5 becomes 10.1.0.5/24); the Subnet field is filled in either way, and the IP view groups devices by it.")).size(11.0).color(Color32::from_gray(100)));
            let r = ui.add(egui::TextEdit::singleline(&mut e.text).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("10.1.0.0/24   or   /24   or   255.255.255.0")));
            if !e.focused {
                r.request_focus();
                e.focused = true;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply = true;
            }
            ui.checkbox(&mut e.replace, &*crate::locale::t("Replace masks the addresses already have")).on_hover_text(&*crate::locale::t("Off: an address written 10.1.0.5/16 is left as it is. On: it becomes 10.1.0.5/24 when the mask is /24."));
            if many {
                ui.label(RichText::new(format!("Applies to {} devices.", e.ids.len())).size(11.0));
            }
            if !e.error.is_empty() {
                ui.label(RichText::new(&e.error).color(Color32::from_rgb(0xC6, 0x28, 0x28)).size(11.0));
            }
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Set subnet"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        self.subnet_edit = Some(e);
        if apply {
            // (apply_subnet_edit reads the window's text from self.subnet_edit)
            self.apply_subnet_edit();
        } else if cancel || !open {
            self.subnet_edit = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn device(doc: &mut Document, name: &str, x: f32, y: f32, ip: &str) -> u64 {
        let id = doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.text = name.into();
        s.data = vec![DataField { label: "Management IP".into(), value: ip.into() }];
        doc.pages[0].shapes.push(s);
        id
    }

    #[test]
    fn finds_duplicates_bad_addresses_and_addresses_outside_their_zone() {
        let mut doc = Document::blank();
        // Zone "Servers" 10.1.0.0/24 around the first three devices.
        let zid = doc.alloc_id();
        let mut zone = Shape::new(zid, ShapeKind::Container, pos2(300.0, 200.0));
        zone.size = eframe::egui::vec2(500.0, 300.0);
        zone.text = "Servers".into();
        zone.data = vec![DataField { label: "Subnet".into(), value: "10.1.0.0/24".into() }];
        doc.pages[0].shapes.push(zone);
        let a = device(&mut doc, "sw-a", 200.0, 200.0, "10.1.0.10");
        let b = device(&mut doc, "sw-b", 300.0, 200.0, "10.1.0.10");
        let c = device(&mut doc, "sw-c", 400.0, 200.0, "10.2.0.7/24");
        let d = device(&mut doc, "sw-d", 900.0, 600.0, "10.1.0.300");
        let e = device(&mut doc, "sw-e", 900.0, 700.0, "10.1.0.0/24");
        let ok = device(&mut doc, "sw-ok", 250.0, 300.0, "10.1.0.11");
        let issues = check(&doc);
        let has = |id: u64, text: &str| issues.iter().any(|i| i.shape == id && i.message.contains(text));
        assert!(has(a, "10.1.0.10 is used by 2 devices") && has(b, "sw-a, sw-b"), "{issues:#?}");
        assert!(has(c, "outside 10.1.0.0/24"), "{issues:#?}");
        assert!(has(d, "isn't a valid IPv4"), "{issues:#?}");
        assert!(has(e, "network address"), "{issues:#?}");
        assert!(!issues.iter().any(|i| i.shape == ok), "a good address raises nothing: {issues:#?}");
        // Labels like MAC and Gateway are not treated as device addresses.
        assert!(!is_address_label("Gateway IP") && !is_address_label("MAC address") && is_address_label("IP address") && is_address_label("Mgmt"));
    }

    #[test]
    fn subnet_can_come_from_the_container_label() {
        let mut doc = Document::blank();
        let zid = doc.alloc_id();
        let mut zone = Shape::new(zid, ShapeKind::Container, pos2(300.0, 200.0));
        zone.size = eframe::egui::vec2(400.0, 300.0);
        zone.text = "VLAN 20 \u{2014} 192.168.20.0/24".into();
        doc.pages[0].shapes.push(zone);
        let inside = device(&mut doc, "in", 300.0, 200.0, "192.168.20.5");
        let wrong = device(&mut doc, "out", 320.0, 220.0, "192.168.21.5");
        let issues = check(&doc);
        assert!(!issues.iter().any(|i| i.shape == inside));
        assert!(issues.iter().any(|i| i.shape == wrong && i.message.contains("outside 192.168.20.0/24")));
    }

    #[test]
    fn subnet_input_accepts_cidr_masks_and_pairs_and_rejects_nonsense() {
        assert_eq!(parse_subnet_input("/24"), Ok(SubnetInput::Mask(24)));
        assert_eq!(parse_subnet_input("24"), Ok(SubnetInput::Mask(24)));
        assert_eq!(parse_subnet_input("255.255.255.0"), Ok(SubnetInput::Mask(24)));
        assert_eq!(parse_subnet_input("255.255.252.0"), Ok(SubnetInput::Mask(22)));
        let c = |a: &str, l: u8| Cidr { addr: a.parse().unwrap(), len: Some(l) };
        assert_eq!(parse_subnet_input("10.1.0.0/24"), Ok(SubnetInput::Subnets(vec![c("10.1.0.0", 24)])));
        assert_eq!(parse_subnet_input("10.1.0.0 255.255.255.0, 10.2.0.0/16"), Ok(SubnetInput::Subnets(vec![c("10.1.0.0", 24), c("10.2.0.0", 16)])));
        for bad in ["", "banana", "10.1.0.0", "10.1.0.0/40", "255.0.255.0", "300.1.1.1/24", "/", "10.1.0.0/"] {
            assert!(parse_subnet_input(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn setting_a_subnet_adds_masks_and_the_subnet_field_and_keeps_odd_values() {
        let mut doc = Document::blank();
        let id = device(&mut doc, "sw", 100.0, 100.0, "10.1.0.5");
        let s = &mut doc.pages[0].shapes[0];
        let r = apply_subnet(s, &SubnetInput::Mask(24)).unwrap();
        assert_eq!(r.masked, 1);
        let get = |s: &Shape, l: &str| s.data.iter().find(|d| d.label == l).map(|d| d.value.clone());
        assert_eq!(get(s, "Management IP").as_deref(), Some("10.1.0.5/24"));
        assert_eq!(get(s, "Subnet").as_deref(), Some("10.1.0.0/24"));
        // A full subnet: a bare address inside it gets its mask, one outside is left and counted.
        let mut two = s.clone();
        two.data = vec![DataField { label: "IP address".into(), value: "10.1.0.9 192.168.5.5".into() }];
        let r = apply_subnet(&mut two, &SubnetInput::Subnets(vec![Cidr { addr: "10.1.0.0".parse().unwrap(), len: Some(24) }])).unwrap();
        assert_eq!((r.masked, r.outside), (1, 1));
        assert_eq!(get(&two, "IP address").as_deref(), Some("10.1.0.9/24 192.168.5.5"));
        assert_eq!(get(&two, "Subnet").as_deref(), Some("10.1.0.0/24"));
        // A mask with no address to put it on is refused; a typed host address fills in an empty device.
        let mut empty = Shape::new(99, ShapeKind::Switch, pos2(0.0, 0.0));
        assert!(apply_subnet(&mut empty, &SubnetInput::Mask(24)).is_err());
        assert!(empty.data.is_empty(), "nothing changed on failure");
        apply_subnet(&mut empty, &SubnetInput::Subnets(vec![Cidr { addr: "10.9.0.7".parse().unwrap(), len: Some(24) }])).unwrap();
        assert_eq!(get(&empty, "IP address").as_deref(), Some("10.9.0.7/24"));
        assert_eq!(get(&empty, "Subnet").as_deref(), Some("10.9.0.0/24"));
        let _ = id;
    }

    #[test]
    fn the_subnet_window_sets_several_devices_at_once_and_the_ip_view_uses_it() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let mk = |app: &mut App, name: &str, ip: &str, x: f32| {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 100.0));
            s.text = name.into();
            if !ip.is_empty() {
                s.data = vec![DataField { label: "IP address".into(), value: ip.into() }];
            }
            app.cur_mut().shapes.push(s);
            id
        };
        let (a, b, none) = (mk(&mut app, "sw-a", "10.1.0.5", 100.0), mk(&mut app, "sw-b", "10.1.0.6", 300.0), mk(&mut app, "sw-c", "", 500.0));
        // Before: CDP-style addresses have no mask, so the IP view can't group them.
        app.generate_view("ip");
        assert!(app.cur().shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("Subnet not set")));
        app.switch_page(0);
        app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        app.start_subnet_edit();
        app.subnet_edit.as_mut().unwrap().text = "255.255.255.0".into();
        assert!(app.apply_subnet_edit() && app.subnet_edit.is_none(), "{}", app.status);
        assert!(app.status.contains("2 devices") && app.status.contains("mask added to 2 addresses"), "{}", app.status);
        app.generate_view("ip");
        let titles: Vec<String> = app.cur().shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.clone()).collect();
        assert_eq!(titles.len(), 1, "{titles:?}");
        assert!(titles[0].starts_with("10.1.0.0/24") && titles[0].contains("2 devices"), "{titles:?}");
        // Bad input keeps the window open with a message and changes nothing; one undo reverts the batch.
        app.switch_page(0);
        app.selection = vec![Sel::Shape(none)];
        app.start_subnet_edit();
        app.subnet_edit.as_mut().unwrap().text = "/24".into();
        assert!(!app.apply_subnet_edit() && app.subnet_edit.as_ref().is_some_and(|e| e.error.contains("no IP address")));
        app.subnet_edit.as_mut().unwrap().text = "nonsense".into();
        assert!(!app.apply_subnet_edit() && app.subnet_edit.is_some());
        app.subnet_edit = None;
        app.selection = vec![Sel::Shape(a)];
        app.do_undo();
        assert!(app.cur().shape(a).is_some());
    }

    #[test]
    fn replace_changes_masks_that_are_already_written() {
        let mut dev = Shape::new(1, ShapeKind::Rectangle, eframe::egui::pos2(0.0, 0.0));
        dev.data.push(DataField { label: "IP address".into(), value: "10.1.0.5/16 10.1.0.6".into() });
        let mut kept = dev.clone();
        apply_subnet_with(&mut kept, &SubnetInput::Mask(24), false).unwrap();
        assert_eq!(kept.data[0].value, "10.1.0.5/16 10.1.0.6/24", "without replace only the bare address gets a mask");
        let r = apply_subnet_with(&mut dev, &SubnetInput::Mask(24), true).unwrap();
        assert_eq!(dev.data[0].value, "10.1.0.5/24 10.1.0.6/24");
        assert_eq!(r.masked, 2);
        // With a subnet typed, an address outside it keeps its mask even when replacing.
        let mut other = Shape::new(2, ShapeKind::Rectangle, eframe::egui::pos2(0.0, 0.0));
        other.data.push(DataField { label: "IP address".into(), value: "10.9.0.5/16".into() });
        let sn = SubnetInput::Subnets(vec![Cidr { addr: "10.1.0.0".parse().unwrap(), len: Some(24) }]);
        let r = apply_subnet_with(&mut other, &sn, true).unwrap();
        assert_eq!(other.data[0].value, "10.9.0.5/16");
        assert_eq!(r.outside, 1);
    }
}
