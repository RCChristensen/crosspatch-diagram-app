// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Extra views generated from the physical diagram: a VLAN view (one container per VLAN with the
//! devices that carry it and the links between them) and an IP / subnet view (one container per
//! subnet with each device's address, routers drawn where subnets meet, IP problems in red).
//! Generated pages are replaced when generated again; hand-drawn pages are never touched.

use crate::app::*;
use crate::ipcheck::{self, Cidr};
use crate::limits::{MAX_VIEW_BOXES, VLAN_MAX, VLAN_MIN, vlan_from_text, vlan_id};
use crate::model::*;
use eframe::egui::{Color32, Pos2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::Ipv4Addr;

/// Marks a page as generated, and from which page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeneratedView {
    /// "vlan" or "ip".
    pub kind: String,
    /// Name of the physical page it was made from.
    pub source: String,
    /// A Gantt chart's scale, so that dragging a bar can be turned back into dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gantt: Option<GanttScale>,
}

/// How a generated Gantt chart maps days to places on the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GanttScale {
    /// The day number (days since 1970-01-01) at the page position `left`.
    pub origin: i64,
    /// Page units per day.
    pub ppd: f32,
    /// Page x of the origin day's left edge.
    pub left: f32,
    /// Days the chart spans.
    pub days: i64,
    /// Page y of the first row's center, and the height of a row.
    pub row0: f32,
    pub row_h: f32,
}

// ---------------------------------------------------------------- VLAN data

fn field<'a>(data: &'a [DataField], label: &str) -> Option<&'a str> {
    data.iter().find(|d| d.label.eq_ignore_ascii_case(label) && !d.value.trim().is_empty()).map(|d| d.value.trim())
}

/// "10,20,30-35" as a set; "all" (or 1-4094) means every VLAN there is, which is `None`.
pub fn parse_vlans(text: &str) -> Option<BTreeSet<u16>> {
    let t = text.trim().to_lowercase();
    if t == "all" || t == "any" || t == "1-4094" || t == "1-4095" {
        return None;
    }
    let mut out = BTreeSet::new();
    for part in t.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                    let (lo, hi) = (a.min(b).max(VLAN_MIN as u32), a.max(b).min(VLAN_MAX as u32));
                    out.extend((lo..=hi).filter_map(vlan_id));
                }
            }
            None => {
                if let Ok(v) = part.parse::<u32>() {
                    out.extend(vlan_id(v));
                }
            }
        }
    }
    // Every VLAN there is, however it was written.
    if out.len() == VLAN_MAX as usize {
        return None;
    }
    Some(out)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Trunk,
    Access,
}

#[derive(Clone, Debug)]
pub struct LinkVlans {
    pub mode: Option<Mode>,
    /// Allowed VLANs on a trunk (None: all of them).
    pub allowed: Option<BTreeSet<u16>>,
    pub native: Option<u16>,
    pub access: Option<u16>,
}

pub fn link_vlans(c: &Connector) -> LinkVlans {
    let native = field(&c.data, "Native VLAN").and_then(vlan_from_text);
    let access = field(&c.data, "Access VLAN").or_else(|| field(&c.data, "VLAN")).and_then(vlan_from_text);
    let allowed_text = field(&c.data, "Allowed VLANs").or_else(|| field(&c.data, "Allowed VLAN"));
    let mode_text = field(&c.data, "Mode").map(str::to_lowercase).unwrap_or_default();
    let mode = if mode_text.contains("trunk") {
        Some(Mode::Trunk)
    } else if mode_text.contains("access") {
        Some(Mode::Access)
    } else {
        match c.link_type {
            Some(LinkType::Trunk) => Some(Mode::Trunk),
            Some(LinkType::Access) => Some(Mode::Access),
            _ if allowed_text.is_some() || native.is_some() => Some(Mode::Trunk),
            _ if access.is_some() => Some(Mode::Access),
            _ => None,
        }
    };
    LinkVlans { mode, allowed: allowed_text.map(parse_vlans).unwrap_or(None), native, access }
}

/// VLANs written on a device itself ("VLANs": 10,20).
fn device_vlans(s: &Shape) -> BTreeSet<u16> {
    field(&s.data, "VLANs").and_then(parse_vlans).unwrap_or_default()
}

/// The VLANs a link carries, with "all" spelled out as the VLANs known elsewhere in the drawing.
fn carried(l: &LinkVlans, universe: &BTreeSet<u16>) -> BTreeSet<u16> {
    match l.mode {
        Some(Mode::Access) => l.access.into_iter().collect(),
        Some(Mode::Trunk) => {
            // A long allowed list (a whole range) only counts for VLANs that are known elsewhere in the drawing.
            let mut v: BTreeSet<u16> = match &l.allowed {
                None => universe.clone(),
                Some(a) if a.len() > 64 => a.intersection(universe).copied().collect(),
                Some(a) => a.clone(),
            };
            // The native VLAN travels on a trunk only if the trunk allows it.
            if let Some(n) = l.native.filter(|n| l.allowed.as_ref().is_none_or(|a| a.contains(n))) {
                v.insert(n);
            }
            v
        }
        None => BTreeSet::new(),
    }
}

fn universe(page: &Page) -> BTreeSet<u16> {
    let mut u = BTreeSet::new();
    for c in &page.connectors {
        let l = link_vlans(c);
        u.extend(l.allowed.iter().flatten().filter(|_| l.allowed.as_ref().is_some_and(|a| a.len() <= 64)));
        u.extend(l.native);
        u.extend(l.access);
    }
    for s in &page.shapes {
        u.extend(device_vlans(s));
    }
    u
}

// ---------------------------------------------------------------- shared helpers

const NOTE_H: f32 = 26.0;

pub(crate) fn is_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note) && !s.text.starts_with("\u{2190} Back to ") && !(s.page_link.is_some() && s.data.is_empty() && s.kind == ShapeKind::RoundedRect)
}

/// A copy of a device for a generated page: its picture, name and data, none of its links or place.
pub(crate) fn copy_device(src: &Shape, id: u64, center: Pos2) -> Shape {
    let mut s = src.clone();
    s.id = id;
    s.center = center;
    s.group = None;
    s.layer = None;
    s.page_link = None;
    s.link_url = None;
    s.lock = Lock::default();
    s.angle = 0.0;
    let fit = (96.0 / s.size.x.max(1.0)).min(64.0 / s.size.y.max(1.0)).min(1.0);
    s.size *= fit;
    s.size = s.size.max(vec2(32.0, 24.0));
    if s.text.trim().is_empty() {
        s.text = name_of(src);
    }
    s
}

pub(crate) fn container(id: u64, title: &str, rect: eframe::egui::Rect, data: Vec<DataField>) -> Shape {
    let mut c = Shape::new(id, ShapeKind::Container, rect.center());
    c.size = rect.size();
    c.text = title.to_string();
    c.data = data;
    c
}

pub(crate) fn banner(id: u64, text: &str) -> Shape {
    let mut n = Shape::new(id, ShapeKind::Text, pos2(500.0, 78.0));
    n.size = vec2(760.0, NOTE_H);
    n.text = text.to_string();
    n.style.font_size = 11.0;
    n.style.align = HAlign::Left;
    n.style.text_color = Color32::from_gray(90);
    n.center = pos2(40.0 + n.size.x / 2.0, 82.0);
    n
}

/// Place boxes of the given sizes in rows no wider than `max_w`, from (x0, y0). Returns their top-left corners.
fn shelf(sizes: &[eframe::egui::Vec2], x0: f32, y0: f32, max_w: f32) -> (Vec<Pos2>, eframe::egui::Vec2) {
    shelf_gap(sizes, x0, y0, max_w, 30.0)
}

/// `shelf` with a chosen space between rows (the IP view leaves room there for its lines).
fn shelf_gap(sizes: &[eframe::egui::Vec2], x0: f32, y0: f32, max_w: f32, row_gap: f32) -> (Vec<Pos2>, eframe::egui::Vec2) {
    let (mut x, mut y, mut row_h, mut widest) = (x0, y0, 0.0f32, 0.0f32);
    let mut out = Vec::new();
    for s in sizes {
        if x > x0 && x + s.x > x0 + max_w {
            x = x0;
            y += row_h + row_gap;
            row_h = 0.0;
        }
        out.push(pos2(x, y));
        x += s.x + 30.0;
        widest = widest.max(x - 30.0);
        row_h = row_h.max(s.y);
    }
    (out, vec2(widest + 40.0, y + row_h + 50.0))
}

/// Container sized for `n` devices in a grid; returns (columns, size).
pub(crate) fn grid_for(n: usize) -> (usize, eframe::egui::Vec2) {
    let cols = ((n.max(1) as f32).sqrt().ceil() as usize).clamp(1, 4);
    let rows = n.max(1).div_ceil(cols);
    (cols, vec2(cols as f32 * 150.0 + 30.0, rows as f32 * 118.0 + 62.0))
}

pub(crate) fn cell_center(rect: eframe::egui::Rect, i: usize, cols: usize) -> Pos2 {
    let (r, c) = (i / cols, i % cols);
    pos2(rect.min.x + 15.0 + c as f32 * 150.0 + 75.0, rect.min.y + 48.0 + r as f32 * 118.0 + 40.0)
}

pub(crate) fn finish_page(name: String, kind: &str, source: &str, shapes: Vec<Shape>, connectors: Vec<Connector>, size: eframe::egui::Vec2) -> Page {
    let mut p = Page::new(name);
    p.shapes = shapes;
    p.connectors = connectors;
    let size = vec2(size.x.max(11.0 * PX_PER_INCH), size.y.max(8.5 * PX_PER_INCH));
    p.custom_size = Some(size);
    p.landscape = size.x > size.y;
    p.generated = Some(GeneratedView { kind: kind.into(), source: source.into(), gantt: None });
    p
}

// ---------------------------------------------------------------- the VLAN view

pub fn vlan_view(doc: &mut Document, source: usize) -> Result<Page, String> {
    let src = doc.pages[source].clone();
    let uni = universe(&src);
    let names = crate::vlantable::names_on(&src);
    let mut members: BTreeMap<u16, BTreeSet<u64>> = BTreeMap::new();
    let mut links: BTreeMap<u16, Vec<(u64, u64, usize)>> = BTreeMap::new();
    for (ci, c) in src.connectors.iter().enumerate() {
        let (Some(a), Some(b)) = (c.from.glued_shape(), c.to.glued_shape()) else { continue };
        if a == b || !src.shape(a).is_some_and(is_device) || !src.shape(b).is_some_and(is_device) {
            continue;
        }
        for v in carried(&link_vlans(c), &uni) {
            members.entry(v).or_default().extend([a, b]);
            links.entry(v).or_default().push((a, b, ci));
        }
    }
    for s in src.shapes.iter().filter(|s| is_device(s)) {
        for v in device_vlans(s) {
            members.entry(v).or_default().insert(s.id);
        }
    }
    if members.is_empty() {
        return Err("No VLAN data found. On each link add Mode (trunk or access), Native VLAN, Allowed VLANs or Access VLAN (right-click a link, or Format > Link data); a device can list its VLANs in a \"VLANs\" field.".into());
    }
    // A page can only hold so many boxes; the lowest VLAN numbers are drawn and the banner says so.
    let total_vlans = members.len();
    if total_vlans > MAX_VIEW_BOXES {
        members = members.into_iter().take(MAX_VIEW_BOXES).collect();
    }
    let more = if total_vlans > MAX_VIEW_BOXES { format!(" Showing the first {MAX_VIEW_BOXES} of {total_vlans} VLANs.") } else { String::new() };
    let by_name = |ids: &BTreeSet<u64>| -> Vec<u64> {
        let mut v: Vec<u64> = ids.iter().copied().collect();
        v.sort_by_key(|id| src.shape(*id).map(name_of).unwrap_or_default().to_lowercase());
        v
    };
    let sizes: Vec<eframe::egui::Vec2> = members.values().map(|m| grid_for(m.len()).1).collect();
    let (corners, total) = shelf(&sizes, 40.0, 120.0, 1400.0);
    let (mut shapes, mut conns): (Vec<Shape>, Vec<Connector>) = (Vec::new(), Vec::new());
    let mut devices: Vec<Shape> = Vec::new();
    for ((v, ids), (corner, size)) in members.iter().zip(corners.iter().zip(sizes.iter())) {
        let rect = eframe::egui::Rect::from_min_size(*corner, *size);
        let (cols, _) = grid_for(ids.len());
        let native_here = links.get(v).map(|l| l.iter().filter(|(_, _, ci)| link_vlans(&src.connectors[*ci]).native == Some(*v)).count()).unwrap_or(0);
        let title = format!("VLAN {v}{}{}", names.get(v).map(|n| format!(" \u{2014} {n}")).unwrap_or_default(), if native_here > 0 { " (native on some links)" } else { "" });
        shapes.push(container(doc.alloc_id(), &title, rect, vec![DataField { label: "VLAN".into(), value: v.to_string() }]));
        let mut copy_of: HashMap<u64, u64> = HashMap::new();
        for (i, id) in by_name(ids).into_iter().enumerate() {
            let Some(s) = src.shape(id) else { continue };
            let copy = copy_device(s, doc.alloc_id(), cell_center(rect, i, cols));
            copy_of.insert(id, copy.id);
            devices.push(copy);
        }
        // One line per pair of devices, in the style of the links it stands for.
        let mut seen: BTreeMap<(u64, u64), (usize, usize)> = BTreeMap::new();
        for (a, b, ci) in links.get(v).into_iter().flatten() {
            let key = (*a.min(b), *a.max(b));
            seen.entry(key).and_modify(|e| e.1 += 1).or_insert((*ci, 1));
        }
        for ((a, b), (ci, n)) in seen {
            let (Some(&na), Some(&nb)) = (copy_of.get(&a), copy_of.get(&b)) else { continue };
            let sc = &src.connectors[ci];
            let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: na }, End::Shape { shape: nb }, Routing::Straight);
            c.link_type = sc.link_type.or(match link_vlans(sc).mode {
                Some(Mode::Trunk) => Some(LinkType::Trunk),
                Some(Mode::Access) => Some(LinkType::Access),
                None => None,
            });
            if let Some((col, w, pat)) = c.link_type.map(|t| t.look()) {
                (c.style.line, c.style.line_width, c.style.pattern) = (col, w, pat);
            }
            c.end_arrow = ArrowHead::None;
            // What the link says (mode, allowed and native VLANs, descriptions, mismatches) comes along.
            c.data = sc.data.clone();
            // Ports on the ends, in the order the devices are linked.
            let flip = sc.from.glued_shape() != Some(a);
            let (la, lb) = if flip { (sc.end_label.clone(), sc.start_label.clone()) } else { (sc.start_label.clone(), sc.end_label.clone()) };
            c.start_label = la;
            c.end_label = lb;
            if n > 1 {
                c.text = format!("{n} links");
            }
            conns.push(c);
        }
    }
    shapes.extend(devices);
    shapes.push(banner(doc.alloc_id(), &format!("Generated VLAN view of \"{}\" \u{2014} {} VLAN{}.{more} Generate it again to refresh; changes made on this page are replaced.", src.name, members.len(), if members.len() == 1 { "" } else { "s" })));
    Ok(finish_page(format!("VLAN view ({})", src.name), "vlan", &src.name, shapes, conns, total))
}

// ---------------------------------------------------------------- the IP / subnet view

type SubnetKey = (u32, u8);

/// Space between neighboring router lines in the IP view.
const LANE: f32 = 5.0;

/// One color per router in the IP view, for its outline and its lines (red is kept for IP problems).
const ROUTER_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x2B, 0x7C, 0xE0),
    Color32::from_rgb(0xE6, 0x7E, 0x22),
    Color32::from_rgb(0x27, 0xAE, 0x60),
    Color32::from_rgb(0x8E, 0x44, 0xAD),
    Color32::from_rgb(0x16, 0xA0, 0x85),
    Color32::from_rgb(0xA0, 0x52, 0x2D),
    Color32::from_rgb(0xD6, 0x33, 0x84),
    Color32::from_rgb(0x7D, 0x8B, 0x00),
];

fn key_text(k: SubnetKey) -> String {
    format!("{}/{}", Ipv4Addr::from(k.0), k.1)
}

pub fn ip_view(doc: &mut Document, source: usize) -> Result<Page, String> {
    let src = doc.pages[source].clone();
    // The existing IP check, for this page: its findings are marked on the devices.
    let mut problems: HashMap<u64, Vec<String>> = HashMap::new();
    for i in ipcheck::check(doc).into_iter().filter(|i| i.page == source) {
        problems.entry(i.shape).or_default().push(i.message);
    }
    let mut subnets: BTreeMap<SubnetKey, Vec<(u64, Cidr)>> = BTreeMap::new();
    let mut unplaced: Vec<u64> = Vec::new();
    let mut routers: Vec<(u64, Vec<(SubnetKey, Cidr)>)> = Vec::new();
    for s in src.shapes.iter().filter(|s| is_device(s)) {
        let all_addrs = ipcheck::device_cidrs(s);
        if all_addrs.is_empty() {
            continue;
        }
        // Loopbacks (/32) belong to no subnet: they don't get a box of their own, and a switch with one loopback and
        // one VLAN address is still a plain device in that VLAN's subnet, not a router.
        let addrs: Vec<Cidr> = all_addrs.into_iter().filter(|a| a.len != Some(32)).collect();
        if addrs.is_empty() {
            unplaced.push(s.id);
            continue;
        }
        let declared = ipcheck::subnet_fields(s);
        let mut mine: Vec<(Option<SubnetKey>, Cidr)> = Vec::new();
        for a in addrs {
            let key = match a.len {
                Some(l) => Some((u32::from(a.network(l)), l)),
                None => declared.iter().find(|d| d.contains(d.len.unwrap_or(24), a.addr)).map(|d| (u32::from(d.network(d.len.unwrap_or(24))), d.len.unwrap_or(24))),
            };
            mine.push((key, a));
        }
        let keys: BTreeSet<SubnetKey> = mine.iter().filter_map(|(k, _)| *k).collect();
        if keys.len() >= 2 {
            routers.push((s.id, mine.iter().filter_map(|(k, a)| k.map(|k| (k, *a))).collect()));
        } else if let Some((Some(k), a)) = mine.iter().find(|(k, _)| k.is_some()) {
            subnets.entry(*k).or_default().push((s.id, *a));
        } else {
            unplaced.push(s.id);
        }
    }
    // Every subnet a router touches gets a container, even with nobody else in it.
    for (_, ifs) in &routers {
        for (k, _) in ifs {
            subnets.entry(*k).or_default();
        }
    }
    if subnets.is_empty() && unplaced.is_empty() {
        return Err("No IP addresses found. Give devices an IP address, ideally with its mask (10.1.0.5/24), or a Subnet field.".into());
    }
    #[allow(clippy::type_complexity)] // a one-off tuple, only read next to where it is made; a named type would add noise
    let mut groups: Vec<(String, Option<SubnetKey>, Vec<(u64, Option<Cidr>)>)> = subnets.iter().map(|(k, m)| (key_text(*k), Some(*k), m.iter().map(|(id, a)| (*id, Some(*a))).collect())).collect();
    if !unplaced.is_empty() {
        groups.push(("Subnet not set".into(), None, unplaced.iter().map(|id| (*id, None)).collect()));
    }
    let total_subnets = groups.len();
    groups.truncate(MAX_VIEW_BOXES);
    let more = if total_subnets > MAX_VIEW_BOXES { format!(" Showing the first {MAX_VIEW_BOXES} of {total_subnets} subnets.") } else { String::new() };
    let sort_name = |ids: &mut Vec<(u64, Option<Cidr>)>| ids.sort_by_key(|(id, _)| src.shape(*id).map(name_of).unwrap_or_default().to_lowercase());
    for g in &mut groups {
        sort_name(&mut g.2);
    }
    // Routers across the top, containers below. Every router line gets lanes of its own (a spot on the router, a level in the channel under the
    // routers, a lane down the left side and a level between box rows), so no two lines ever run on top of each other: room is left for them.
    let sizes: Vec<eframe::egui::Vec2> = groups.iter().map(|g| grid_for(g.2.len()).1.max(vec2(260.0, 100.0))).collect();
    let group_of_key: HashMap<SubnetKey, usize> = groups.iter().enumerate().filter_map(|(i, g)| g.1.map(|k| (k, i))).collect();
    let row_of_group: Vec<usize> = {
        // Which row of boxes each lands in (it depends only on the widths).
        let (dry, _) = shelf(&sizes, 0.0, 0.0, 1400.0);
        let mut r = 0;
        (0..dry.len())
            .map(|i| {
                if i > 0 && dry[i].y > dry[i - 1].y {
                    r += 1;
                }
                r
            })
            .collect()
    };
    let mut links_to_row: Vec<usize> = vec![0; groups.len().max(1)];
    for (_, ifs) in &routers {
        for (k, _) in ifs {
            if let Some(gi) = group_of_key.get(k) {
                links_to_row[row_of_group[*gi]] += 1;
            }
        }
    }
    let link_count: usize = links_to_row.iter().sum();
    let lower_links: usize = links_to_row.iter().skip(1).sum();
    let busiest_row = links_to_row.iter().skip(1).copied().max().unwrap_or(0);
    let chan_top = 240.0f32;
    let (x0, y0, row_gap) = if routers.is_empty() { (40.0, 120.0, 30.0) } else { (40.0 + LANE * lower_links as f32, chan_top + LANE * link_count as f32 + 30.0, 40.0 + LANE * busiest_row as f32) };
    let (corners, total) = shelf_gap(&sizes, x0, y0, 1400.0, row_gap);
    let row_top: Vec<f32> = (0..groups.len()).fold(Vec::new(), |mut v, i| {
        if v.len() <= row_of_group[i] {
            v.push(corners[i].y);
        }
        v
    });
    let (mut shapes, mut conns, mut devices): (Vec<Shape>, Vec<Connector>, Vec<Shape>) = (Vec::new(), Vec::new(), Vec::new());
    let flag = |s: &mut Shape, id: u64| {
        if let Some(msgs) = problems.get(&id) {
            s.style.line = Color32::from_rgb(0xC6, 0x28, 0x28);
            s.style.line_width = 3.0;
            s.style.no_line = false;
            s.data.push(DataField { label: "IP check".into(), value: msgs.join(" | ") });
        }
    };
    let mut container_of: HashMap<SubnetKey, (u64, eframe::egui::Rect)> = HashMap::new();
    let mut flagged = 0usize;
    for (g, (corner, size)) in groups.iter().zip(corners.iter().zip(sizes.iter())) {
        let rect = eframe::egui::Rect::from_min_size(*corner, *size);
        let cid = doc.alloc_id();
        let title = if g.2.is_empty() { format!("{} (routers only)", g.0) } else { format!("{} \u{2014} {} device{}", g.0, g.2.len(), if g.2.len() == 1 { "" } else { "s" }) };
        shapes.push(container(cid, &title, rect, vec![DataField { label: "Subnet".into(), value: g.0.clone() }]));
        if let Some(k) = g.1 {
            container_of.insert(k, (cid, rect));
        }
        let (cols, _) = grid_for(g.2.len());
        for (i, (id, a)) in g.2.iter().enumerate() {
            let Some(s) = src.shape(*id) else { continue };
            let mut copy = copy_device(s, doc.alloc_id(), cell_center(rect, i, cols));
            // The address in this subnet, shown under the name.
            if let Some(a) = a {
                let text = format!("{}{}", a.addr, a.len.map(|l| format!("/{l}")).unwrap_or_default());
                match copy.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case("IP address")) {
                    Some(d) => d.value = text,
                    None => copy.data.push(DataField { label: "IP address".into(), value: text }),
                }
            }
            if problems.contains_key(id) {
                flagged += 1;
            }
            flag(&mut copy, *id);
            devices.push(copy);
        }
    }
    // Routers sit in a row across the top, left to right in the order of the subnets they serve, so their lines cross as little as possible.
    // Each router has its own color (on its outline and on all its lines); a line ends on the top edge of a subnet's box, not at its middle,
    // with the router's address in that subnet written there, and the lines that meet one box are spread along its top edge.
    let center_x = |ifs: &[(SubnetKey, Cidr)]| -> f32 {
        let xs: Vec<f32> = ifs.iter().filter_map(|(k, _)| container_of.get(k)).map(|(_, r)| r.center().x).collect();
        if xs.is_empty() { 0.0 } else { xs.iter().sum::<f32>() / xs.len() as f32 }
    };
    let mut order: Vec<usize> = (0..routers.len()).collect();
    order.sort_by(|a, b| center_x(&routers[*a].1).total_cmp(&center_x(&routers[*b].1)));
    // For each subnet box, the routers that reach it (by their place in the row), to share its top edge out evenly.
    let mut arrivals: HashMap<SubnetKey, Vec<usize>> = HashMap::new();
    for (slot, &ri) in order.iter().enumerate() {
        for (k, _) in &routers[ri].1 {
            let list = arrivals.entry(*k).or_default();
            if !list.contains(&slot) {
                list.push(slot);
            }
        }
    }
    let (mut level, mut lane, mut gap_used) = (0usize, 0usize, vec![0usize; row_top.len().max(1)]);
    for (slot, &ri) in order.iter().enumerate() {
        let (id, ifs) = &routers[ri];
        let Some(s) = src.shape(*id) else { continue };
        let color = ROUTER_COLORS[slot % ROUTER_COLORS.len()];
        let mut copy = copy_device(s, doc.alloc_id(), pos2(110.0 + slot as f32 * 190.0, 190.0));
        if problems.contains_key(id) {
            flagged += 1;
        }
        copy.style.line = color;
        copy.style.line_width = 3.0;
        copy.style.no_line = false;
        flag(&mut copy, *id);
        let rid = copy.id;
        // This router's lines, left to right by where they are going. They leave the router side by side in that order; the line going
        // furthest takes the level nearest the router, so none of its neighbors has to cross it.
        let mut mine: Vec<(u64, eframe::egui::Rect, usize, &Cidr, &SubnetKey)> = ifs
            .iter()
            .filter_map(|(k, a)| {
                let gi = *group_of_key.get(k)?;
                let (cid, rect) = *container_of.get(k)?;
                Some((cid, rect, row_of_group[gi], a, k))
            })
            .collect();
        mine.sort_by(|a, b| a.1.center().x.total_cmp(&b.1.center().x));
        let n = mine.len();
        let mut by_reach: Vec<usize> = (0..n).collect();
        by_reach.sort_by(|a, b| (mine[*b].1.center().x - copy.center.x).abs().total_cmp(&(mine[*a].1.center().x - copy.center.x).abs()));
        let levels: Vec<usize> = (0..n).map(|i| by_reach.iter().position(|x| *x == i).unwrap_or(0)).collect();
        for (i, (cid, rect, row, a, k)) in mine.iter().enumerate() {
            let list = &arrivals[*k];
            let rank = list.iter().position(|x| *x == slot).unwrap_or(0);
            let fx = -0.5 + (rank as f32 + 1.0) / (list.len() as f32 + 1.0);
            let fx_router = -0.4 + 0.8 * (i as f32 + 0.5) / n as f32;
            let out_x = copy.edge_point(fx_router, 0.5).x;
            let in_x = rect.center().x + fx * rect.width();
            let y_channel = chan_top + LANE * (level + levels[i]) as f32;
            let mut bends = vec![pos2(out_x, y_channel)];
            if *row == 0 {
                bends.push(pos2(in_x, y_channel));
            } else {
                // Down the left side in a lane of its own, then across in a level of its own just above the row it is going to.
                let lane_x = 12.0 + LANE * lane as f32;
                lane += 1;
                let y_gap = row_top[*row] - row_gap + 12.0 + LANE * gap_used[*row] as f32;
                gap_used[*row] += 1;
                bends.extend([pos2(lane_x, y_channel), pos2(lane_x, y_gap), pos2(in_x, y_gap)]);
            }
            let mut c = Connector::new(doc.alloc_id(), End::Edge { shape: rid, fx: fx_router, fy: 0.5 }, End::Edge { shape: *cid, fx, fy: -0.5 }, Routing::RightAngle);
            c.waypoints = bends;
            c.end_label = format!("{}{}", a.addr, a.len.map(|l| format!("/{l}")).unwrap_or_default());
            c.end_arrow = ArrowHead::None;
            c.link_type = None;
            c.style.line = color;
            c.style.line_width = 2.0;
            conns.push(c);
        }
        level += n;
        devices.push(copy);
    }
    shapes.extend(devices);
    let unmasked = if unplaced.is_empty() { "" } else { " Devices under \"Subnet not set\" have no mask: right-click them > Set subnet (CIDR or mask)." };
    let summary = if flagged == 0 { "No IP problems found".to_string() } else { format!("{flagged} device{} with IP problems, outlined in red (see their \"IP check\" field)", if flagged == 1 { "" } else { "s" }) };
    shapes.push(banner(doc.alloc_id(), &format!("Generated IP / subnet view of \"{}\" \u{2014} {} subnet{}, {} router{}. {summary}.{unmasked}{more} Generate it again to refresh; changes made on this page are replaced.", src.name, subnets.len(), if subnets.len() == 1 { "" } else { "s" }, routers.len(), if routers.len() == 1 { "" } else { "s" })));
    let mut page = finish_page(format!("IP view ({})", src.name), "ip", &src.name, shapes, conns, total);
    page.data_graphics = vec!["IP address".into()];
    Ok(page)
}

// ---------------------------------------------------------------- the command

impl App {
    /// Make (or remake) the VLAN or IP view of the current physical page.
    pub fn generate_view(&mut self, kind: &str) {
        // From a generated page, regenerate from the page it came from.
        let source = match self.cur().generated.as_ref().and_then(|g| self.page_index(&g.source)) {
            Some(i) => i,
            None => self.page,
        };
        let source_name = self.doc.pages[source].name.clone();
        let mut scratch = self.doc.clone();
        let made = if kind == "vlan" { vlan_view(&mut scratch, source) } else { ip_view(&mut scratch, source) };
        let page = match made {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        let existing = self.doc.pages.iter().position(|p| p.generated.as_ref().is_some_and(|g| g.kind == kind && g.source == source_name));
        let idx = match existing {
            Some(i) => {
                // Same page, same name (links to it keep working); only its contents are replaced. What was set on the
                // page itself (theme, header and footer, title block, scale, legend) stays.
                let old = self.doc.pages[i].clone();
                let mut fresh = Page {
                    name: old.name.clone(),
                    background: old.background,
                    theme: old.theme.clone(),
                    header_footer: old.header_footer.clone(),
                    title_block: old.title_block.clone(),
                    scale: old.scale,
                    show_legend: old.show_legend,
                    no_line_jumps: old.no_line_jumps,
                    background_page: old.background_page.clone(),
                    is_background: old.is_background,
                    ..page
                };
                // The new drawing takes the page's theme, as the old one had.
                if let Some((variant, t)) = old.theme.as_ref().and_then(|c| crate::pagetheme::find(&c.name).map(|f| (c.variant as usize, f.1))) {
                    for s in &mut fresh.shapes {
                        crate::pagetheme::restyle_shape(t, variant, s);
                    }
                    for c in &mut fresh.connectors {
                        if c.link_type.is_none() {
                            c.style.line = t.connector;
                        }
                    }
                }
                self.doc.pages[i] = fresh;
                i
            }
            None => {
                let mut name = page.name.clone();
                let mut k = 2;
                while self.doc.pages.iter().any(|p| p.name == name) {
                    name = format!("{} {k}", page.name);
                    k += 1;
                }
                self.doc.pages.push(Page { name, ..page });
                self.doc.pages.len() - 1
            }
        };
        self.ensure_back_link(idx, source);
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("{} generated from \"{source_name}\"; use its Back button to return", if kind == "vlan" { "VLAN view" } else { "IP / subnet view" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(app: &mut App, kind: ShapeKind, name: &str, x: f32, y: f32, data: &[(&str, &str)]) -> u64 {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, kind, pos2(x, y));
        s.text = name.into();
        s.data = data.iter().map(|(l, v)| DataField { label: l.to_string(), value: v.to_string() }).collect();
        app.cur_mut().shapes.push(s);
        id
    }

    fn link(app: &mut App, a: u64, b: u64, ports: (&str, &str), data: &[(&str, &str)]) {
        let id = app.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        c.start_label = ports.0.into();
        c.end_label = ports.1.into();
        c.data = data.iter().map(|(l, v)| DataField { label: l.to_string(), value: v.to_string() }).collect();
        app.cur_mut().connectors.push(c);
    }

    fn app() -> App {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app
    }

    #[test]
    fn vlan_lists_parse_and_odd_input_is_harmless() {
        assert_eq!(parse_vlans("10,20,30-32"), Some([10, 20, 30, 31, 32].into_iter().collect()));
        assert_eq!(parse_vlans("all"), None);
        assert_eq!(parse_vlans("1-4094"), None);
        assert_eq!(parse_vlans("banana, 99999, 5-"), Some(BTreeSet::new()));
        assert_eq!(parse_vlans("40-30").map(|s| s.len()), Some(11));
        assert_eq!(parse_vlans("0-65535"), None, "that covers every real VLAN, so it means all");
    }

    #[test]
    fn vlan_view_is_generated_replaced_and_leaves_other_pages_alone() {
        let mut app = app();
        let core = dev(&mut app, ShapeKind::Switch, "core", 300.0, 100.0, &[]);
        let a1 = dev(&mut app, ShapeKind::Switch, "acc1", 100.0, 300.0, &[]);
        let a2 = dev(&mut app, ShapeKind::Switch, "acc2", 500.0, 300.0, &[]);
        let pc = dev(&mut app, ShapeKind::Rectangle, "pc", 100.0, 500.0, &[]);
        link(&mut app, core, a1, ("Te1/0/1", "Te1/0/48"), &[("Mode", "trunk"), ("Allowed VLANs", "10,20")]);
        link(&mut app, core, a2, ("Te1/0/2", "Te1/0/48"), &[("Mode", "trunk"), ("Allowed VLANs", "20,30,99"), ("Native VLAN", "99")]);
        link(&mut app, a1, pc, ("Gi1/0/5", "eth0"), &[("Mode", "access"), ("Access VLAN", "10")]);
        let physical = app.cur().name.clone();
        // A hand-drawn second page that must survive untouched.
        app.doc.pages.push(Page::new("Hand drawn".into()));
        let hand_before = app.doc.pages[1].shapes.len();

        app.generate_view("vlan");
        assert_eq!(app.doc.pages.len(), 3);
        let g = app.cur().clone();
        assert_eq!(g.generated, Some(GeneratedView { kind: "vlan".into(), source: physical.clone(), gantt: None }));
        let titles: Vec<&str> = g.shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.as_str()).collect();
        for v in ["VLAN 10", "VLAN 20", "VLAN 30", "VLAN 99"] {
            assert!(titles.iter().any(|t| t.starts_with(v)), "{v} in {titles:?}");
        }
        // VLAN 20 holds core, acc1, acc2 with trunk lines between; VLAN 10 holds acc1, core and the PC.
        let in_vlan = |v: &str| g.shapes.iter().filter(|s| !s.kind.is_container() && g.shapes.iter().any(|c| c.kind.is_container() && c.text.starts_with(v) && c.bounds().contains(s.center))).count();
        assert_eq!(in_vlan("VLAN 20"), 3);
        assert_eq!(in_vlan("VLAN 10"), 3);
        assert!(g.connectors.iter().any(|c| c.link_type == Some(LinkType::Trunk) && c.start_label.starts_with("Te")));
        assert!(g.shapes.iter().any(|s| s.text.contains("Generated VLAN view")), "labeled as generated");
        assert!(g.shapes.iter().any(|s| s.page_link.as_deref() == Some(physical.as_str())), "link back to the physical page");

        // Changing the drawing and generating again replaces the page in place.
        app.switch_page(0);
        link(&mut app, a1, a2, ("Gi1/0/1", "Gi1/0/1"), &[("Mode", "trunk"), ("Allowed VLANs", "40")]);
        app.generate_view("vlan");
        assert_eq!(app.doc.pages.len(), 3, "regenerating does not add a page");
        assert!(app.cur().shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 40")));
        assert_eq!(app.doc.pages[1].shapes.len(), hand_before, "hand-drawn page untouched");
        assert!(app.doc.pages[1].generated.is_none());
        // Generating from the generated page remakes it from its source, not from itself.
        app.generate_view("vlan");
        assert_eq!(app.doc.pages.len(), 3);

        // Saves, passes the file check and reopens still marked as generated.
        let path = std::env::temp_dir().join("ds_vlanview.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let gp = back.pages.iter().find(|p| p.generated.is_some()).expect("generated page reopened");
        assert_eq!(gp.generated.as_ref().map(|g| g.kind.as_str()), Some("vlan"));
        assert!(gp.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 30")));
        // A drawing with no VLAN data says so instead of making an empty page.
        let mut empty = self::app();
        empty.generate_view("vlan");
        assert_eq!(empty.doc.pages.len(), 1);
        assert!(empty.status.contains("No VLAN data"));
    }

    #[test]
    fn a_switch_is_only_in_the_vlans_it_uses_and_a_native_vlan_the_trunk_does_not_allow_is_not_carried() {
        // From a config: declared-only and trunk-only VLANs are not "used" by the switch.
        let text = "hostname sw1
vlan 10
vlan 20
vlan 30
vlan 40
interface GigabitEthernet1/0/1
 switchport mode access
 switchport access vlan 10
interface GigabitEthernet1/0/24
 switchport mode trunk
 switchport trunk allowed vlan 10,20,30
 switchport trunk native vlan 99
interface Vlan20
 ip address 10.1.20.1 255.255.255.0
";
        let cfg = crate::runconfig::parse(text, "");
        assert_eq!(cfg[0].vlans_in_use().into_iter().collect::<Vec<_>>(), vec![10, 20]);
        let fields = crate::runconfig::device_fields(&cfg[0], crate::topology::Include::default(), &Default::default(), None);
        let get = |l: &str| fields.iter().find(|f| f.label == l).map(|f| f.value.clone());
        assert_eq!(get("VLANs").as_deref(), Some("10,20"));
        assert_eq!(get("VLANs defined").as_deref(), Some("30,40"));
        // In the view: a trunk that doesn't allow its native VLAN doesn't carry it, so there is no VLAN 99 box.
        let mut app = app();
        let a = dev(&mut app, ShapeKind::Switch, "sw1", 100.0, 100.0, &[("VLANs", "10")]);
        let b = dev(&mut app, ShapeKind::Switch, "sw2", 300.0, 100.0, &[("VLANs", "20")]);
        let c = dev(&mut app, ShapeKind::Switch, "sw3", 500.0, 100.0, &[("VLANs defined", "30,40")]);
        link(&mut app, a, b, ("Gi1", "Gi1"), &[("Mode", "trunk"), ("Allowed VLANs", "10,20"), ("Native VLAN", "99")]);
        let _ = c;
        app.generate_view("vlan");
        let boxes: Vec<String> = app.cur().shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.clone()).collect();
        assert!(boxes.iter().any(|t| t.starts_with("VLAN 10")) && boxes.iter().any(|t| t.starts_with("VLAN 20")), "{boxes:?}");
        assert!(!boxes.iter().any(|t| t.starts_with("VLAN 99")), "{boxes:?}");
        assert!(!boxes.iter().any(|t| t.starts_with("VLAN 30") || t.starts_with("VLAN 40")), "VLANs only defined on a switch don't get a box: {boxes:?}");
        assert!(!app.cur().shapes.iter().any(|s| s.text == "sw3"), "a switch with no used VLAN isn't dragged into every box");
        // An allowed list that includes the native VLAN carries it.
        app.page = 0;
        app.cur_mut().connectors[0].data.iter_mut().find(|d| d.label == "Allowed VLANs").unwrap().value = "10,20,99".into();
        app.generate_view("vlan");
        assert!(app.cur().shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 99")));
    }

    #[test]
    fn renaming_deleting_and_duplicating_pages_keeps_generated_views_and_page_names_sound() {
        let mut app = app();
        let a = dev(&mut app, ShapeKind::Switch, "sw1", 100.0, 100.0, &[("VLANs", "10")]);
        let b = dev(&mut app, ShapeKind::Switch, "sw2", 300.0, 100.0, &[("VLANs", "10")]);
        link(&mut app, a, b, ("Gi1", "Gi1"), &[("Mode", "access"), ("Access VLAN", "10")]);
        let physical = app.cur().name.clone();
        app.generate_view("vlan");
        assert_eq!(app.doc.pages.len(), 2);
        // Rename the physical page: the view follows, and regenerating still finds the data.
        app.rename_page(0, "Campus");
        assert_eq!(app.doc.pages[1].generated.as_ref().map(|g| g.source.as_str()), Some("Campus"));
        assert_eq!(app.doc.pages[1].shapes.iter().find(|s| s.text.starts_with("\u{2190} Back to")).map(|s| s.text.as_str()), Some("\u{2190} Back to Campus"));
        app.page = 1;
        app.generate_view("vlan");
        assert_eq!(app.doc.pages.len(), 2, "regenerated in place: {}", app.status);
        assert!(app.status.contains("generated from \"Campus\""), "{}", app.status);
        // Page names are unique: a taken name gets a number.
        assert_eq!(app.unique_page_name("Campus", None), "Campus (2)");
        assert_eq!(app.unique_page_name("Campus", Some(0)), "Campus");
        assert_eq!(app.unique_page_name("   ", None), "Page");
        let view_name = app.doc.pages[1].name.clone();
        let got = app.rename_page(0, &view_name);
        assert_eq!(got, format!("{view_name} (2)"));
        app.rename_page(0, "Campus");
        // Duplicating a generated view makes an ordinary page, so generating again doesn't overwrite the copy.
        app.duplicate_page(1);
        assert_eq!(app.doc.pages.len(), 3);
        assert!(app.doc.pages[2].generated.is_none() && app.doc.pages[1].generated.is_some());
        assert_ne!(app.doc.pages[2].name, app.doc.pages[1].name);
        let copy_name = app.doc.pages[2].name.clone();
        app.page = 0;
        app.generate_view("vlan");
        assert_eq!(app.doc.pages.len(), 3, "the view was replaced in place, not duplicated");
        assert!(app.doc.pages.iter().any(|p| p.name == copy_name && p.generated.is_none()));
        // Deleting the physical page: its view stays as an ordinary page, with no dead Back button.
        app.delete_page(0);
        assert!(app.doc.pages.iter().all(|p| p.generated.is_none()), "{:?}", app.doc.pages.iter().map(|p| (&p.name, p.generated.is_some())).collect::<Vec<_>>());
        assert!(app.doc.pages.iter().all(|p| !p.shapes.iter().any(|s| s.text.starts_with("\u{2190} Back to"))));
        assert!(app.status.contains("ordinary page"), "{}", app.status);
        let _ = physical;
    }

    #[test]
    fn regenerating_a_view_keeps_its_theme_header_and_title_block_and_the_vlan_links_keep_their_data() {
        let mut app = app();
        let a = dev(&mut app, ShapeKind::Switch, "sw1", 100.0, 100.0, &[("VLANs", "10")]);
        let b = dev(&mut app, ShapeKind::Switch, "sw2", 300.0, 100.0, &[("VLANs", "10")]);
        link(&mut app, a, b, ("Gi1", "Gi1"), &[("Mode", "trunk"), ("Allowed VLANs", "10,20"), ("Native VLAN", "10"), ("Description", "uplink to sw2")]);
        app.generate_view("vlan");
        // The lines in the view carry the link's own data.
        let line = app.cur().connectors[0].clone();
        let has = |label: &str, value: &str| line.data.iter().any(|d| d.label == label && d.value == value);
        assert!(has("Allowed VLANs", "10,20") && has("Native VLAN", "10") && has("Description", "uplink to sw2"), "{:?}", line.data);
        // Settings made on the view page...
        let forest = crate::pagetheme::THEMES.iter().position(|t| t.name == "Forest").unwrap();
        app.apply_page_theme(forest, 1, false);
        app.cur_mut().header_footer.header[1] = "VLANs of {pagename}".into();
        app.cur_mut().title_block = Some(TitleBlock { title: "Campus VLANs".into(), ..Default::default() });
        app.cur_mut().show_legend = true;
        let bg = app.cur().background;
        // ...are still there after generating it again, and the redrawn devices wear the theme.
        app.generate_view("vlan");
        let p = app.cur();
        assert_eq!(p.theme.as_ref().map(|t| t.name.as_str()), Some("Forest"));
        assert_eq!(p.header_footer.header[1], "VLANs of {pagename}");
        assert_eq!(p.title_block.as_ref().map(|t| t.title.as_str()), Some("Campus VLANs"));
        assert!(p.show_legend && p.background == bg);
        let t = &crate::pagetheme::THEMES[forest];
        assert!(p.shapes.iter().filter(|s| !s.kind.is_container() && s.kind != ShapeKind::Text && s.page_link.is_none()).all(|s| s.style.fill == t.accents[1]), "the new drawing is themed too");
    }

    #[test]
    fn a_loopback_is_not_a_subnet_problem_a_box_of_its_own_or_a_router() {
        let mut app = app();
        let sw = dev(&mut app, ShapeKind::Switch, "sw1", 300.0, 100.0, &[("IP address", "10.1.10.1/24"), ("Loopback", "10.255.0.1/32"), ("Subnet", "10.1.10.0/24")]);
        let _h = dev(&mut app, ShapeKind::Rectangle, "h1", 100.0, 300.0, &[("IP address", "10.1.10.10/24")]);
        let lo_only = dev(&mut app, ShapeKind::Router, "r9", 500.0, 300.0, &[("Loopback", "10.255.0.9/32")]);
        // The IP check doesn't call the loopback "outside its Subnet".
        let issues = ipcheck::check(&app.doc);
        assert!(issues.iter().all(|i| i.shape != sw), "{issues:#?}");
        // A real address outside the Subnet is still reported.
        app.cur_mut().shape_mut(sw).unwrap().data.push(DataField { label: "Management IP".into(), value: "10.77.0.1/24".into() });
        assert!(ipcheck::check(&app.doc).iter().any(|i| i.shape == sw && i.message.contains("outside its Subnet")));
        app.cur_mut().shape_mut(sw).unwrap().data.pop();
        // The IP view: one box for the VLAN's subnet, none for the loopbacks, and the switch is an ordinary member.
        app.generate_view("ip");
        let g = app.cur().clone();
        let boxes: Vec<&str> = g.shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.as_str()).collect();
        assert!(boxes.iter().any(|t| t.starts_with("10.1.10.0/24")), "{boxes:?}");
        assert!(!boxes.iter().any(|t| t.contains("/32")), "{boxes:?}");
        assert!(g.connectors.is_empty(), "the switch isn't drawn as a router joining two subnets");
        // A device with only a loopback is still shown, under "Subnet not set".
        assert!(boxes.iter().any(|t| t.starts_with("Subnet not set")), "{boxes:?}");
        let _ = lo_only;
    }

    #[test]
    fn in_the_ip_view_each_router_has_its_own_color_and_lines_meeting_one_box_are_spread_out() {
        let mut a = app();
        let r1 = dev(&mut a, ShapeKind::Router, "r1", 100.0, 100.0, &[("IP address", "10.1.0.1/24, 10.2.0.1/24, 10.3.0.1/24")]);
        let r2 = dev(&mut a, ShapeKind::Router, "r2", 300.0, 100.0, &[("IP address", "10.1.0.2/24, 10.2.0.2/24")]);
        for (i, ip) in ["10.1.0.10/24", "10.2.0.10/24", "10.3.0.10/24"].iter().enumerate() {
            dev(&mut a, ShapeKind::Switch, &format!("sw{i}"), 100.0 + 100.0 * i as f32, 300.0, &[("IP address", ip)]);
        }
        let _ = (r1, r2);
        let page = ip_view(&mut a.doc, 0).unwrap();
        assert_eq!(page.connectors.len(), 5);
        let colors: std::collections::BTreeSet<[u8; 4]> = page.connectors.iter().map(|c| c.style.line.to_array()).collect();
        assert_eq!(colors.len(), 2, "one color per router");
        // Two lines reach the first subnet's box: they meet it at different places along its top edge.
        let mut ends: std::collections::BTreeMap<u64, Vec<f32>> = std::collections::BTreeMap::new();
        for c in &page.connectors {
            if let End::Edge { shape, fx, .. } = c.to {
                ends.entry(shape).or_default().push(fx);
            }
        }
        assert!(ends.values().any(|v| v.len() == 2 && (v[0] - v[1]).abs() > 0.1));
        assert!(ends.values().flatten().all(|fx| fx.abs() < 0.5));
    }

    #[test]
    fn router_lines_in_a_big_ip_view_never_run_on_top_of_each_other_or_through_devices() {
        let mut a = app();
        // Eight subnets (two rows of boxes) and four routers, each reaching five or six subnets.
        for i in 0..8 {
            for j in 0..3 {
                dev(&mut a, ShapeKind::Switch, &format!("sw{i}-{j}"), 100.0 * j as f32, 400.0 + 100.0 * i as f32, &[("IP address", &format!("10.{i}.0.{}/24", 10 + j))]);
            }
        }
        for r in 0..4 {
            let addrs: Vec<String> = (0..8).filter(|i| (i + r) % 4 != 0 || r == 0).map(|i| format!("10.{i}.0.{}/24", 200 + r)).collect();
            dev(&mut a, ShapeKind::Router, &format!("r{r}"), 100.0 + 150.0 * r as f32, 100.0, &[("IP address", &addrs.join(", "))]);
        }
        let page = ip_view(&mut a.doc, 0).unwrap();
        assert!(page.connectors.len() >= 20);
        let mut tops: Vec<i32> = page.shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.bounds().min.y as i32).collect();
        tops.sort();
        tops.dedup();
        assert!(tops.len() >= 2, "the boxes need two rows for this to test the lanes between rows: {tops:?}");
        assert!(page.connectors.iter().all(|c| c.waypoints.len() >= 2));
        let paths: Vec<Vec<Pos2>> = page.connectors.iter().map(|c| page.connector_path(c)).collect();
        let segs: Vec<(usize, Pos2, Pos2)> = paths.iter().enumerate().flat_map(|(i, p)| p.windows(2).map(move |w| (i, w[0], w[1]))).collect();
        // Two lines that run along the same horizontal or vertical for any length would hide each other.
        for (x, (i, a1, a2)) in segs.iter().enumerate() {
            for (j, b1, b2) in segs.iter().skip(x + 1) {
                if i == j {
                    continue;
                }
                let (horizontal_a, horizontal_b) = ((a1.y - a2.y).abs() < 0.5, (b1.y - b2.y).abs() < 0.5);
                if horizontal_a && horizontal_b && (a1.y - b1.y).abs() < 2.5 {
                    let overlap = a1.x.max(a2.x).min(b1.x.max(b2.x)) - a1.x.min(a2.x).max(b1.x.min(b2.x));
                    assert!(overlap < 1.0, "lines {i} and {j} share a horizontal stretch ({overlap}) at y {}", a1.y);
                }
                let (vertical_a, vertical_b) = ((a1.x - a2.x).abs() < 0.5, (b1.x - b2.x).abs() < 0.5);
                if vertical_a && vertical_b && (a1.x - b1.x).abs() < 2.5 {
                    let overlap = a1.y.max(a2.y).min(b1.y.max(b2.y)) - a1.y.min(a2.y).max(b1.y.min(b2.y));
                    assert!(overlap < 1.0, "lines {i} and {j} share a vertical stretch ({overlap}) at x {}", a1.x);
                }
            }
        }
        // And none of them cuts across a device.
        for s in page.shapes.iter().filter(|s| is_device(s)) {
            let r = s.bounds().shrink(3.0);
            for (i, p1, p2) in &segs {
                let hits = if (p1.y - p2.y).abs() < 0.5 { p1.y > r.min.y && p1.y < r.max.y && p1.x.max(p2.x) > r.min.x && p1.x.min(p2.x) < r.max.x } else { p1.x > r.min.x && p1.x < r.max.x && p1.y.max(p2.y) > r.min.y && p1.y.min(p2.y) < r.max.y };
                assert!(!hits, "line {i} cuts through {}", s.text);
            }
        }
    }

    #[test]
    fn ip_view_groups_by_subnet_draws_routers_and_shows_ip_problems() {
        let mut app = app();
        let r = dev(&mut app, ShapeKind::Router, "r1", 300.0, 100.0, &[("IP address", "10.1.0.1/24 10.2.0.1/24")]);
        let h1 = dev(&mut app, ShapeKind::Rectangle, "h1", 100.0, 300.0, &[("IP address", "10.1.0.10/24")]);
        let h2 = dev(&mut app, ShapeKind::Rectangle, "h2", 200.0, 300.0, &[("IP address", "10.1.0.11/24")]);
        let h3 = dev(&mut app, ShapeKind::Rectangle, "h3", 400.0, 300.0, &[("IP address", "10.2.0.10"), ("Subnet", "10.2.0.0/24")]);
        let bad = dev(&mut app, ShapeKind::Rectangle, "bad", 500.0, 300.0, &[("IP address", "10.9.9.9"), ("Subnet", "10.2.0.0/24")]);
        let dup = dev(&mut app, ShapeKind::Rectangle, "dup", 600.0, 300.0, &[("IP address", "10.1.0.10/24")]);
        let _ = (h1, h2, h3, dup);
        let physical = app.cur().name.clone();
        app.generate_view("ip");
        assert_eq!(app.doc.pages.len(), 2);
        let g = app.cur().clone();
        assert_eq!(g.generated.as_ref().map(|g| g.kind.as_str()), Some("ip"));
        let containers: Vec<&str> = g.shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.as_str()).collect();
        assert!(containers.iter().any(|t| t.starts_with("10.1.0.0/24")) && containers.iter().any(|t| t.starts_with("10.2.0.0/24")), "{containers:?}");
        // The router touches both subnets: one line to each, and it is not inside either box.
        assert_eq!(g.connectors.len(), 2);
        assert!(g.connectors.iter().all(|c| c.end_label.starts_with("10.")), "the router's address is written where its line meets the subnet");
        assert!(g.connectors.iter().all(|c| matches!(c.to, End::Edge { fy, .. } if fy == -0.5)), "lines end on the top edge of the subnet box");
        // Problems from the IP check are marked: the duplicate pair and the device outside its Subnet.
        let red = |name: &str| g.shapes.iter().filter(|s| s.text == name).any(|s| s.data.iter().any(|d| d.label == "IP check"));
        assert!(red("bad") && red("dup") && red("h1"), "dup and bad are flagged");
        assert!(!red("h2") && !red("r1"));
        assert!(g.shapes.iter().any(|s| s.page_link.as_deref() == Some(physical.as_str())));
        assert!(g.shapes.iter().any(|s| s.text.contains("Generated IP / subnet view") && s.text.contains("IP problems")));
        // The IP check itself ignores generated pages, so copies are not reported as duplicates.
        let issues = ipcheck::check(&app.doc);
        assert!(issues.iter().all(|i| i.page == 0), "{issues:#?}");
        assert!(issues.iter().any(|i| i.shape == bad && i.message.contains("outside its Subnet")));
        let _ = r;
        // Regenerating replaces it; the file saves and checks clean.
        app.generate_view("ip");
        assert_eq!(app.doc.pages.len(), 2);
        let path = std::env::temp_dir().join("ds_ipview.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        assert!(crate::vsdx_read::read(&path).unwrap().doc.pages.iter().any(|p| p.generated.as_ref().is_some_and(|g| g.kind == "ip")));
    }
}
