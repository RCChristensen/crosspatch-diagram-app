// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Drawing the network a paste describes: a device and a link for each one it found, laid out in tiers, with the vendor stencils that match.

use super::*;

/// Ports (lower case) that are the end of a link at this device.
pub(super) fn linked_ports(topo: &Topology, name: &str) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for l in &topo.links {
        if l.a.eq_ignore_ascii_case(name) {
            out.insert(l.a_port.to_lowercase());
        }
        if l.b.eq_ignore_ascii_case(name) {
            out.insert(l.b_port.to_lowercase());
        }
    }
    out
}

pub(super) fn guess_kind(d: &Device) -> ShapeKind {
    let p = d.platform.to_lowercase();
    let n = d.name.to_lowercase();
    let caps: Vec<String> = d.caps.split([' ', ',']).filter(|c| !c.is_empty()).map(|c| c.to_string()).collect();
    if d.caps.eq_ignore_ascii_case("firewall") {
        return ShapeKind::Firewall;
    }
    let has = |w: &str, code: &str| caps.iter().any(|c| c.eq_ignore_ascii_case(w) || c == code);
    if ["asa", "ftd", "fpr", "firepower", "fortigate", "fg-", "fgt", "pa-", "palo", "srx", "firewall"].iter().any(|k| p.contains(k)) || n.starts_with("fw") || n.contains("firewall") {
        return ShapeKind::Firewall;
    }
    if ["isr", "asr", "csr", "c8", "router", "mx", "nc55"].iter().any(|k| p.contains(k)) && !p.contains("c9") {
        return ShapeKind::Router;
    }
    if has("Phone", "P") || has("Host", "H") || has("WLAN", "W") || p.contains("air-") || p.contains("phone") {
        return if p.contains("server") || p.contains("vmware") || p.contains("linux") { ShapeKind::Server } else { ShapeKind::Monitor };
    }
    if has("Switch", "S") || has("Bridge", "B") {
        return ShapeKind::Switch;
    }
    if has("Router", "R") {
        return ShapeKind::Router;
    }
    if n.starts_with("rtr") || n.starts_with("router") || n.starts_with("gw") || n.starts_with("wan") {
        return ShapeKind::Router;
    }
    ShapeKind::Switch
}

/// Tier of every device (0 = top) and the order within each tier.
/// `ties` are groups of devices (stack members) that share a tier and stay next to each other.
pub fn layout_tiers(topo: &Topology, kinds: &[ShapeKind], ties: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = topo.devices.len();
    let index: HashMap<String, usize> = topo.devices.iter().enumerate().map(|(i, d)| (d.name.to_lowercase(), i)).collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for l in &topo.links {
        if let (Some(&a), Some(&b)) = (index.get(&l.a.to_lowercase()), index.get(&l.b.to_lowercase())) {
            adj[a].push(b);
            adj[b].push(a);
        }
    }
    let mut level: Vec<Option<usize>> = vec![None; n];
    let mut queue: VecDeque<usize> = VecDeque::new();
    // Start from firewalls and routers; without any, from the best-connected device.
    let mut tops: Vec<usize> = (0..n).filter(|i| matches!(kinds[*i], ShapeKind::Firewall | ShapeKind::Router)).collect();
    if tops.is_empty() && n > 0 {
        tops.push((0..n).max_by_key(|i| adj[*i].len()).unwrap());
    }
    for g in ties {
        if g.iter().any(|m| tops.contains(m)) {
            for m in g {
                if !tops.contains(m) {
                    tops.push(*m);
                }
            }
        }
    }
    for t in &tops {
        level[*t] = Some(0);
        queue.push_back(*t);
    }
    loop {
        while let Some(u) = queue.pop_front() {
            for &v in &adj[u] {
                if level[v].is_none() {
                    level[v] = Some(level[u].unwrap() + 1);
                    queue.push_back(v);
                }
            }
        }
        // Separate islands start from their own best-connected device.
        match (0..n).filter(|i| level[*i].is_none()).max_by_key(|i| adj[*i].len()) {
            Some(i) => {
                level[i] = Some(0);
                queue.push_back(i);
            }
            None => break,
        }
    }
    for g in ties {
        if let Some(top) = g.iter().filter_map(|i| level[*i]).min() {
            for i in g {
                level[*i] = Some(top);
            }
        }
    }
    let depth = level.iter().flatten().copied().max().unwrap_or(0);
    let mut tiers: Vec<Vec<usize>> = vec![Vec::new(); depth + 1];
    let mut names: Vec<usize> = (0..n).collect();
    names.sort_by_key(|i| topo.devices[*i].name.to_lowercase());
    for i in names {
        tiers[level[i].unwrap_or(0)].push(i);
    }
    // One sweep top to bottom: order each tier by the average position of its neighbors above.
    let mut pos: Vec<f32> = vec![0.0; n];
    for (k, row) in tiers.iter_mut().enumerate() {
        if k > 0 {
            let score = |i: usize| -> f32 {
                let up: Vec<f32> = adj[i].iter().filter(|j| level[**j] == Some(k - 1)).map(|j| pos[*j]).collect();
                if up.is_empty() { f32::MAX } else { up.iter().sum::<f32>() / up.len() as f32 }
            };
            row.sort_by(|a, b| score(*a).total_cmp(&score(*b)));
        }
        // Members of a stack stay together, where the first of them landed.
        for g in ties {
            if let Some(first) = row.iter().position(|i| g.contains(i)) {
                let members: Vec<usize> = row.iter().copied().filter(|i| g.contains(i)).collect();
                row.retain(|i| !g.contains(i));
                let at = first.min(row.len());
                for (k, m) in members.into_iter().enumerate() {
                    row.insert(at + k, m);
                }
            }
        }
        for (x, i) in row.iter().enumerate() {
            pos[*i] = x as f32;
        }
    }
    tiers
}

/// Pictures are shrunk to fit this box; a page is about this wide before a tier wraps to a new row.
pub(super) const MAX_ICON: eframe::egui::Vec2 = vec2(150.0, 100.0);
pub(super) const PAGE_WIDTH_TARGET: f32 = 1500.0;
/// Distance between the lines of two links between the same pair of devices.
pub(super) const LINK_GAP: f32 = 36.0;

/// A stencil name split into the model and its view: "C9300-24P Front" -> ("c9300-24p", Front).
/// Names without a view word are `Plain`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum View {
    Plain,
    Front,
    Other,
}

pub(super) fn split_view(name: &str) -> (String, View) {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    for (word, view) in [("front view", View::Front), ("front", View::Front), ("rear view", View::Other), ("back view", View::Other), ("rear", View::Other), ("back", View::Other)] {
        for pat in [format!(" {word}"), format!(" ({word})"), format!("-{word}")] {
            if let Some(base) = n.strip_suffix(&pat) {
                return (base.trim().to_string(), view);
            }
        }
    }
    (n, View::Plain)
}

/// Stencil model names close to what was typed, best first, when nothing matched exactly: the same letters and digits spaced differently, a name
/// that starts with what was typed, a name that contains it (typing "95" or "9500" finds C9500-24Y4C; the list is cut to the ten best, and narrows as more is typed), or one a letter or two off.
pub fn suggest_models(typed: &str, stencils: &[crate::stencils::CustomStencil]) -> Vec<String> {
    let key = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect() };
    let want = key(typed);
    // What the strict match compares: capitals and extra spaces don't count, nothing else is forgiven.
    let typed_exact = typed.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if want.is_empty() {
        return Vec::new();
    }
    let lev = |a: &str, b: &str| -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut cur = vec![i];
            for j in 1..=b.len() {
                cur.push((prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1])));
            }
            prev = cur;
        }
        prev[b.len()]
    };
    let mut seen: Vec<String> = Vec::new();
    let mut scored: Vec<(f32, String)> = Vec::new();
    for item in stencils.iter().flat_map(|s| s.items.iter()) {
        let full = item.name.split_whitespace().collect::<Vec<_>>().join(" ");
        let base_len = split_view(&item.name).0.len();
        // The model name without "Front"/"Rear", keeping its own capital letters.
        let base = full.get(..base_len).unwrap_or(&full).to_string();
        let k = key(&base);
        if k.is_empty() || base.to_lowercase() == typed_exact || seen.contains(&base) {
            continue;
        }
        let d = lev(&want, &k);
        // Same letters and digits, different spacing or punctuation ("C9606 R"): the best suggestion there is.
        let score = if k == want {
            0.0
        } else if k.starts_with(&want) || want.starts_with(&k) {
            0.5 + (k.len() as f32 - want.len() as f32).abs() * 0.01
        } else if k.contains(&want) {
            // Part of the model name ("9500" for C9500-24Y4C, "24p" for C9300-24P): the nearer the start and the shorter the name, the better.
            0.8 + k.find(&want).unwrap_or(0) as f32 * 0.01 + (k.len() - want.len()) as f32 * 0.001
        } else if d <= (want.len() / 4).max(1) {
            d as f32
        } else {
            continue;
        };
        seen.push(base.clone());
        scored.push((score, base));
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.len().cmp(&b.1.len())));
    scored.into_iter().take(10).map(|s| s.1).collect()
}

/// Add the topology to the document as a new page (or the current page if it is empty).
/// For each device: the vendor stencil shape whose name is exactly the device's model
/// (ignoring capital letters and extra spaces). No guessing: anything else stays generic.
/// Stencils that come in views ("C9300-24P Front" / "C9300-24P Rear") use the front view.
pub fn stencil_matches(topo: &Topology, stencils: &[crate::stencils::CustomStencil]) -> Vec<Option<(usize, usize)>> {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    topo.devices
        .iter()
        .map(|d| {
            let model = norm(&d.platform);
            if model.is_empty() {
                return None;
            }
            // Best choice: no view word, then the front view, then whatever view exists.
            stencils
                .iter()
                .enumerate()
                .flat_map(|(si, st)| st.items.iter().enumerate().map(move |(ii, it)| (si, ii, split_view(&it.name))))
                .filter(|(_, _, (base, _))| *base == model)
                .min_by_key(|(_, _, (_, view))| *view)
                .map(|(si, ii, _)| (si, ii))
        })
        .collect()
}

#[cfg(test)]
pub fn build_page(doc: &mut Document, current: usize, topo: &Topology, routing: Routing) -> usize {
    build_page_with(doc, current, topo, routing, &[])
}


/// The devices as they will be drawn: stack members that get their own box become devices of their own.
pub(super) struct Expanded {
    pub(super) topo: Topology,
    picks: Vec<Option<crate::vsdx_read::StencilItem>>,
    pub(super) ties: Vec<Vec<usize>>,
    styles: Vec<StackStyle>,
    /// Which tie is the root's stack (drawn inside a frame), if it is shown as separate members.
    pub(super) root_tie: Option<usize>,
}

pub(super) fn expand(topo: &Topology, picks: &[Option<crate::vsdx_read::StencilItem>], include: Include) -> Expanded {
    let mut out = Topology { devices: Vec::new(), links: Vec::new(), root: None, notes: Vec::new() };
    let (mut e_picks, mut ties, mut styles, mut root_tie) = (Vec::new(), Vec::new(), Vec::new(), None);
    let mut names: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for (i, d) in topo.devices.iter().enumerate() {
        let pick = picks.get(i).cloned().flatten();
        let is_root = topo.root.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(&d.name));
        let stacked = d.members.len() >= 2;
        // The root is split when asked; any other stack is split only for stencils whose interfaces have four numbers.
        let separate = stacked && if is_root { include.stack } else { pick.is_some() && d.port_numbers >= 4 };
        if separate {
            let (mut group, mut list) = (Vec::new(), Vec::new());
            for m in &d.members {
                let mut dev = d.clone();
                dev.name = format!("{} ({m})", d.name);
                dev.stack_name = d.name.clone();
                dev.members = vec![*m];
                group.push(out.devices.len());
                list.push((*m, dev.name.clone()));
                out.devices.push(dev);
                e_picks.push(pick.clone());
                styles.push(StackStyle::None);
            }
            if is_root {
                root_tie = Some(ties.len());
            }
            ties.push(group);
            names.insert(d.name.to_lowercase(), list);
        } else {
            let n = d.members.len();
            let style = match (stacked && !is_root, pick.is_some() && d.port_numbers < 4) {
                (true, true) => StackStyle::Pictures(n),
                (true, false) => StackStyle::Outline(n),
                _ => StackStyle::None,
            };
            out.devices.push(d.clone());
            e_picks.push(pick);
            styles.push(style);
        }
    }
    let rename = |name: &str, port: &str| -> String {
        match names.get(&name.to_lowercase()) {
            Some(list) => {
                let m = port_numbers(port).first().copied();
                list.iter().find(|(x, _)| Some(*x) == m).or(list.first()).map(|x| x.1.clone()).unwrap_or_else(|| name.to_string())
            }
            None => name.to_string(),
        }
    };
    for l in &topo.links {
        out.links.push(Link { a: rename(&l.a, &l.a_port), b: rename(&l.b, &l.b_port), ..l.clone() });
    }
    Expanded { topo: out, picks: e_picks, ties, styles, root_tie }
}

/// One drawn device: its shapes, where each sits relative to the device's middle, and which one the links attach to.
pub(super) struct Node {
    shapes: Vec<Shape>,
    rel: Vec<eframe::egui::Vec2>,
    primary: usize,
}

pub fn build_page_opts(doc: &mut Document, current: usize, topo: &Topology, routing: Routing, picks: &[Option<crate::vsdx_read::StencilItem>], include: Include) -> usize {
    let root_name = topo.root.clone();
    let ex = expand(topo, picks, include);
    let (topo, picks) = (&ex.topo, &ex.picks);
    let kinds: Vec<ShapeKind> = topo.devices.iter().map(guess_kind).collect();
    let tiers = layout_tiers(topo, &kinds, &ex.ties);
    let margin = 90.0f32;
    // A paste taken from one device, with the right-angle look, gets the fan layout (see fan.rs).
    let star = if routing == Routing::RightAngle { fan::star(&ex, root_name.as_deref()) } else { None };
    let reuse = doc.pages.get(current).is_some_and(|p| p.shapes.is_empty() && p.connectors.is_empty());
    let page_index = if reuse {
        current
    } else {
        let mut name = "Network topology".to_string();
        let mut k = 2;
        while doc.pages.iter().any(|p| p.name == name) {
            name = format!("Network topology {k}");
            k += 1;
        }
        doc.pages.push(Page::new(name));
        doc.pages.len() - 1
    };
    let mut ids: BTreeMap<String, u64> = BTreeMap::new();
    // The picture of each switch of a stack drawn as stacked pictures, by device and switch number (lines to that switch end on its picture).
    let mut pictures: BTreeMap<String, Vec<(u32, u64)>> = BTreeMap::new();
    let tie_of: HashMap<usize, usize> = ex.ties.iter().enumerate().flat_map(|(g, m)| m.iter().map(move |i| (*i, g))).collect();
    let mut tie_group: HashMap<usize, u64> = HashMap::new();
    // Every device first, with pictures shrunk to fit a box (keeping their proportions).
    let mut made: BTreeMap<usize, Node> = BTreeMap::new();
    for (i, d) in topo.devices.iter().enumerate() {
        let mut base = Shape::new(0, kinds[i], pos2(0.0, 0.0));
        if let Some(Some(item)) = picks.get(i) {
            for (key, data) in &item.images {
                doc.images.entry(key.clone()).or_insert_with(|| data.clone());
            }
            base = item.shape.clone();
            base.group = None;
        }
        let fill_in = |s: &mut Shape, with_label: bool| {
            if with_label {
                s.text = d.name.clone();
            } else {
                s.text.clear();
            }
            s.data.push(DataField { label: "Hostname".into(), value: d.name.clone() });
            if include.ips && !d.ip.is_empty() {
                s.data.push(DataField { label: "IP address".into(), value: d.ip.clone() });
            }
            if !d.platform.is_empty() {
                s.data.push(DataField { label: "Model".into(), value: d.platform.clone() });
            }
            // From a running-config: subnets, other addresses, VLANs and described ports.
            if let Some(cfg) = &d.cfg {
                s.data.extend(crate::runconfig::device_fields(cfg, include, &linked_ports(topo, &d.name), d.members.first().copied().filter(|_| !d.stack_name.is_empty())));
            }
            // Members of one stack share this, so a value entered on one box is entered on all of them.
            let stack = if !d.stack_name.is_empty() { d.stack_name.clone() } else if matches!(ex.styles[i], StackStyle::Pictures(_)) { d.name.clone() } else { String::new() };
            if !stack.is_empty() {
                s.data.push(DataField { label: "Stack".into(), value: stack });
            }
        };
        let node = match ex.styles[i] {
            StackStyle::Pictures(n) => {
                // Pictures stacked one above the other, all inside the usual picture box, grouped as one object.
                let each = ((MAX_ICON.y - 4.0 * (n - 1) as f32) / n as f32).max(12.0);
                let fit = (MAX_ICON.x / base.size.x.max(1.0)).min(each / base.size.y.max(1.0)).min(1.0);
                let size = base.size * fit;
                let total = n as f32 * size.y + 4.0 * (n - 1) as f32;
                let gid = doc.alloc_id();
                let (mut shapes, mut rel) = (Vec::new(), Vec::new());
                for k in 0..n {
                    let mut s = base.clone();
                    s.id = doc.alloc_id();
                    s.size = size;
                    s.group = Some(gid);
                    // The name goes under the bottom picture; every picture carries the device's data.
                    fill_in(&mut s, k == n - 1);
                    shapes.push(s);
                    rel.push(vec2(0.0, -total / 2.0 + size.y / 2.0 + k as f32 * (size.y + 4.0)));
                }
                Node { shapes, rel, primary: 0 }
            }
            style => {
                let mut s = base;
                s.id = doc.alloc_id();
                let fit = (MAX_ICON.x / s.size.x.max(1.0)).min(MAX_ICON.y / s.size.y.max(1.0)).min(1.0);
                s.size *= fit;
                fill_in(&mut s, true);
                if let Some(g) = tie_of.get(&i).filter(|g| Some(**g) != ex.root_tie) {
                    s.group = Some(*tie_group.entry(*g).or_insert_with(|| doc.alloc_id()));
                }
                match style {
                    StackStyle::Outline(n) => {
                        // Generic icon for a stack: an extra outline around it and a small "2x" in the corner.
                        let gid = doc.alloc_id();
                        s.group = Some(gid);
                        let mut frame = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(0.0, 0.0));
                        frame.size = s.size + vec2(16.0, 16.0);
                        frame.style.no_fill = true;
                        frame.style.line = Color32::from_gray(0x80);
                        frame.style.line_width = 1.5;
                        frame.text.clear();
                        frame.group = Some(gid);
                        let mut note = Shape::new(doc.alloc_id(), ShapeKind::Text, pos2(0.0, 0.0));
                        note.size = vec2(34.0, 16.0);
                        note.text = format!("{n}x");
                        note.style.font_size = 10.0;
                        note.style.bold = true;
                        note.style.text_color = Color32::from_gray(0x50);
                        note.group = Some(gid);
                        let rel = vec![vec2(0.0, 0.0), vec2(0.0, 0.0), vec2(s.size.x / 2.0 - 17.0, -s.size.y / 2.0 + 10.0)];
                        Node { shapes: vec![frame, s, note], rel, primary: 1 }
                    }
                    _ => Node { shapes: vec![s], rel: vec![vec2(0.0, 0.0)], primary: 0 },
                }
            }
        };
        ids.insert(d.name.to_lowercase(), node.shapes[node.primary].id);
        if let StackStyle::Pictures(_) = ex.styles[i] {
            let mut numbers = d.members.clone();
            numbers.sort_unstable();
            pictures.insert(d.name.to_lowercase(), numbers.into_iter().zip(node.shapes.iter().map(|s| s.id)).collect());
        }
        made.insert(i, node);
    }
    // In the fan layout the root is drawn big enough for all its lines to leave it side by side.
    if let Some(st) = &star {
        // Members of a stack are drawn the same size, so the one with the most lines decides.
        let f = st.root.iter().filter_map(|i| made.get(i).map(|n| fan::root_growth(topo, *i, n.shapes[n.primary].size.x))).fold(1.0f32, f32::max);
        if f > 1.001 {
            for node in made.iter_mut().filter(|(i, _)| st.root.contains(i)).map(|(_, n)| n) {
                for (s, r) in node.shapes.iter_mut().zip(node.rel.iter_mut()) {
                    s.size *= f;
                    *r *= f;
                }
            }
        }
    }
    // Every device gets an equal slot: the largest picture plus room for its name and address.
    let extent = |n: &Node| -> eframe::egui::Vec2 {
        let (mut w, mut h) = (0.0f32, 0.0f32);
        for (s, r) in n.shapes.iter().zip(&n.rel) {
            w = w.max((r.x.abs() + s.size.x / 2.0) * 2.0);
            h = h.max((r.y.abs() + s.size.y / 2.0) * 2.0);
        }
        vec2(w, h)
    };
    let max_w = made.values().map(|n| extent(n).x).fold(0.0, f32::max);
    let max_h = made.values().map(|n| extent(n).y).fold(0.0, f32::max);
    let has_ip = include.ips && topo.devices.iter().any(|d| !d.ip.is_empty());
    let slot_w = max_w.max(110.0) + 50.0;
    let label_h = if has_ip { 52.0 } else { 36.0 };
    let slot_h = max_h + label_h;
    let pitch = slot_h + 64.0;
    // A tier too wide for the page continues on the next row down; stack members never get split across rows.
    let cols = (((PAGE_WIDTH_TARGET - 2.0 * margin) / slot_w).floor() as usize).max(1);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for tier in &tiers {
        let mut cur: Vec<usize> = Vec::new();
        let mut at = 0;
        while at < tier.len() {
            let mut unit = vec![tier[at]];
            if let Some(g) = tie_of.get(&tier[at]) {
                while at + unit.len() < tier.len() && tie_of.get(&tier[at + unit.len()]) == Some(g) {
                    unit.push(tier[at + unit.len()]);
                }
            }
            if !cur.is_empty() && cur.len() + unit.len() > cols {
                rows.push(std::mem::take(&mut cur));
            }
            at += unit.len();
            cur.extend(unit);
        }
        if !cur.is_empty() {
            rows.push(cur);
        }
    }
    let widest = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let mut width = widest as f32 * slot_w + 2.0 * margin;
    let mut shapes: Vec<Shape> = Vec::new();
    let fan_plan = star.as_ref().map(|st| {
        let name_w = st.spokes.iter().map(|i| topo.devices[*i].name.chars().count() as f32 * 6.6 + 10.0).fold(0.0f32, f32::max).min(220.0);
        fan::plan(topo, st, &fan::Sizes { slot_w, max_w, max_h, label_h, margin, name_w })
    });
    if let Some(plan) = &fan_plan {
        width = plan.size.x;
        for (i, center) in &plan.centers {
            if let Some(node) = made.remove(i) {
                for (mut s, r) in node.shapes.into_iter().zip(node.rel) {
                    s.center = *center + r;
                    shapes.push(s);
                }
            }
        }
        rows.clear();
    }
    for (row_no, chunk) in rows.iter().enumerate() {
        let x0 = (width - chunk.len() as f32 * slot_w) / 2.0 + slot_w / 2.0;
        let y = margin + row_no as f32 * pitch + max_h / 2.0;
        for (j, &i) in chunk.iter().enumerate() {
            let node = made.remove(&i).unwrap();
            let center = pos2(x0 + j as f32 * slot_w, y);
            for (mut s, r) in node.shapes.into_iter().zip(node.rel) {
                s.center = center + r;
                shapes.push(s);
            }
        }
    }
    let row_no = rows.len();
    // Stack members drawn as separate boxes (the root's, and any switch stack shown as side-by-side
    // stencils) sit together inside a frame labeled as the stack.
    for (g, members) in ex.ties.iter().enumerate() {
        let member_ids: Vec<u64> = members.iter().filter_map(|i| ids.get(&topo.devices[*i].name.to_lowercase()).copied()).collect();
        let mut bounds = Rect::NOTHING;
        for s in shapes.iter().filter(|s| member_ids.contains(&s.id)) {
            let b = s.bounds();
            bounds = bounds.union(b);
            bounds = bounds.union(Rect::from_min_max(b.min, pos2(b.max.x, b.max.y + label_h * 0.8)));
        }
        if !bounds.is_positive() {
            continue;
        }
        let name = match (ex.root_tie == Some(g), root_name.as_deref()) {
            (true, Some(root)) => root.to_string(),
            _ => members.first().map(|i| topo.devices[*i].stack_name.clone()).unwrap_or_default(),
        };
        let frame = Rect::from_min_max(pos2(bounds.min.x - 16.0, bounds.min.y - 34.0), pos2(bounds.max.x + 16.0, bounds.max.y + 10.0));
        let mut c = Shape::new(doc.alloc_id(), ShapeKind::Container, frame.center());
        c.size = frame.size();
        c.text = format!("{name} stack");
        // The frame travels with the members it surrounds.
        c.group = tie_group.get(&g).copied();
        shapes.insert(0, c);
    }
    let mut conns: Vec<Connector> = Vec::new();
    // The shape a line ends on: the device's one shape, or for a stack drawn as pictures the picture of the switch the port is on (2/1/8 is on switch 2).
    let end_shape = |name: &str, port: &str| -> Option<u64> {
        let key = name.to_lowercase();
        let number = port_numbers(port).first().copied();
        pictures.get(&key).and_then(|list| list.iter().find(|(n, _)| Some(*n) == number)).map(|(_, id)| *id).or_else(|| ids.get(&key).copied())
    };
    let fan_routes = match (&star, &fan_plan) {
        (Some(st), Some(plan)) => {
            let shape_of = |i: usize, port: &str| end_shape(&topo.devices[i].name, port).and_then(|id| shapes.iter().find(|s| s.id == id)).cloned();
            Some(fan::routes(topo, st, plan, &shape_of))
        }
        _ => None,
    };
    // Links between the same two devices (dual uplinks, port channels) get their own attach points,
    // spread along the facing sides, so they run side by side instead of on top of each other.
    let pair_key = |l: &Link| {
        let (x, y) = (end_shape(&l.a, &l.a_port).unwrap_or(0), end_shape(&l.b, &l.b_port).unwrap_or(0));
        if x <= y { (x, y) } else { (y, x) }
    };
    let mut pair_total: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    for l in &topo.links {
        *pair_total.entry(pair_key(l)).or_default() += 1;
    }
    let mut pair_seen: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    let mut pair_lead: BTreeMap<(u64, u64), u64> = BTreeMap::new();
    for (link_no, l) in topo.links.iter().enumerate() {
        let (Some(a), Some(b)) = (end_shape(&l.a, &l.a_port), end_shape(&l.b, &l.b_port)) else { continue };
        let id = doc.alloc_id();
        let key = pair_key(l);
        let total = pair_total[&key];
        let j = *pair_seen.entry(key).and_modify(|n| *n += 1).or_insert(0);
        let mut gap = LINK_GAP;
        // Links between two devices share one line out of the busier device (usually the core) and
        // only split apart on the last stretch into the other one.
        let degree = |name: &str| topo.links.iter().filter(|x| x.a.eq_ignore_ascii_case(name) || x.b.eq_ignore_ascii_case(name)).count();
        let (shape_a, shape_b) = (shapes.iter().find(|s| s.id == a), shapes.iter().find(|s| s.id == b));
        let mut split_at_end = true;
        let (from, to) = match (shape_a, shape_b) {
            (Some(sa), Some(sb)) if total > 1 => {
                let (dx, dy) = (sb.center.x - sa.center.x, sb.center.y - sa.center.y);
                let vertical = dy.abs() > 20.0;
                let (da, db) = (degree(&l.a), degree(&l.b));
                // Which end splits: the one on the less busy device (a tie: the lower one).
                split_at_end = if da != db { db < da } else if vertical { dy > 0.0 } else { dx > 0.0 };
                // The lines are spread over the narrower of the two facing sides, so all of them end on a shape.
                let room = if vertical { sa.size.x.min(sb.size.x) } else { sa.size.y.min(sb.size.y) } * 0.7;
                gap = (room / (total - 1) as f32).clamp(6.0, LINK_GAP);
                let spread = (j as f32 - (total - 1) as f32 / 2.0) * gap;
                // The point on the shape's real outline closest to a spot on the facing side.
                let attach = |s: &Shape, id: u64, facing_down: bool, facing_right: bool, off: f32| -> End {
                    let want = if vertical {
                        pos2(s.center.x + off, s.center.y + if facing_down { s.size.y / 2.0 } else { -s.size.y / 2.0 })
                    } else {
                        pos2(s.center.x + if facing_right { s.size.x / 2.0 } else { -s.size.x / 2.0 }, s.center.y + off)
                    };
                    let (_, _, fx, fy) = s.nearest_edge(want);
                    End::Edge { shape: id, fx, fy }
                };
                (
                    attach(sa, a, dy > 0.0, dx > 0.0, if split_at_end { 0.0 } else { spread }),
                    attach(sb, b, dy < 0.0, dx < 0.0, if split_at_end { spread } else { 0.0 }),
                )
            }
            _ => (End::Shape { shape: a }, End::Shape { shape: b }),
        };
        let mut c = Connector::new(id, from, to, routing);
        let fan_route = fan_routes.as_ref().and_then(|r| r.get(link_no)).and_then(|r| r.as_ref());
        if let Some(r) = fan_route {
            // A fan line has its own lane and its own place beside its device, so nothing is bundled.
            c.from = r.from;
            c.to = r.to;
            c.waypoints = r.bends.clone();
        } else if total > 1 {
            // The first link is routed normally; the others take its route and split off at the end.
            if j == 0 {
                pair_lead.insert(pair_key(l), id);
            } else if let Some(lead) = pair_lead.get(&pair_key(l)) {
                c.parallel = Some((*lead, j as f32 * gap));
                c.bundle_end = Some(split_at_end);
            }
        }
        c.data = filter_link_data(&l.data, include);
        if let Some(t) = l.link_type {
            c.link_type = Some(t);
            let (col, w, pat) = t.look();
            (c.style.line, c.style.line_width, c.style.pattern) = (col, w, pat);
        }
        if include.ports {
            c.start_label = l.a_port.clone();
            c.end_label = l.b_port.clone();
        }
        c.end_arrow = ArrowHead::None;
        conns.push(c);
    }
    let height = match &fan_plan {
        Some(plan) => plan.size.y,
        None => margin * 2.0 + row_no.saturating_sub(1) as f32 * pitch + slot_h,
    };
    let size = vec2(width.max(11.0 * PX_PER_INCH), height.max(8.5 * PX_PER_INCH));
    let page = &mut doc.pages[page_index];
    page.shapes = shapes;
    page.connectors = conns;
    // Show each device's address under its name.
    if has_ip && !page.data_graphics.iter().any(|g| g == "IP address") {
        page.data_graphics.push("IP address".into());
    }
    page.custom_size = Some(size);
    page.landscape = size.x > size.y;
    page_index
}


pub(super) fn shape_host(s: &Shape) -> String {
    s.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string()).unwrap_or_else(|| s.text.lines().next().unwrap_or("").trim().to_string())
}

/// Add what a neighbors paste found to a page, around the device `root_id`: new devices go in a row below it
/// (devices already on the page, found by hostname, are reused) and every link is drawn, with its port names.
/// Returns (devices added, links added).
pub fn add_neighbors_to_page(doc: &mut Document, page_idx: usize, root_id: u64, topo: &Topology, include: Include) -> (usize, usize) {
    let Some(root) = doc.pages.get(page_idx).and_then(|p| p.shape(root_id)).cloned() else { return (0, 0) };
    let mut ids: HashMap<String, u64> = HashMap::new();
    for s in &doc.pages[page_idx].shapes {
        let h = shape_host(s).to_lowercase();
        if !h.is_empty() && !s.kind.is_container() && s.kind != ShapeKind::Text {
            ids.entry(h).or_insert(s.id);
        }
    }
    // The paste's own device (the one the show commands ran on) is the device that was right-clicked.
    if let Some(r) = &topo.root {
        ids.insert(r.to_lowercase(), root_id);
    }
    let fresh: Vec<&Device> = topo.devices.iter().filter(|d| !ids.contains_key(&d.name.to_lowercase())).collect();
    let base = root.bounds();
    let per_row = 6usize;
    let (gap_x, gap_y) = (150.0f32, 130.0f32);
    let mut added = 0;
    for (n, d) in fresh.iter().enumerate() {
        let (row, col) = (n / per_row, n % per_row);
        let in_row = (fresh.len() - row * per_row).min(per_row);
        let x = root.center.x + (col as f32 - (in_row as f32 - 1.0) / 2.0) * gap_x;
        let y = base.max.y + 110.0 + row as f32 * gap_y;
        let id = doc.alloc_id();
        let mut s = Shape::new(id, guess_kind(d), pos2(x, y));
        s.text = d.name.clone();
        s.data.push(DataField { label: "Hostname".into(), value: d.name.clone() });
        if include.ips && !d.ip.is_empty() {
            s.data.push(DataField { label: "IP address".into(), value: d.ip.clone() });
        }
        if !d.platform.is_empty() {
            s.data.push(DataField { label: "Model".into(), value: d.platform.clone() });
        }
        doc.pages[page_idx].shapes.push(s);
        ids.insert(d.name.to_lowercase(), id);
        added += 1;
    }
    let mut links = 0;
    for l in &topo.links {
        let (Some(&a), Some(&b)) = (ids.get(&l.a.to_lowercase()), ids.get(&l.b.to_lowercase())) else { continue };
        if a == b {
            continue;
        }
        let (pa, pb) = if include.ports { (l.a_port.clone(), l.b_port.clone()) } else { (String::new(), String::new()) };
        let same = |c: &Connector| {
            let (f, t) = (c.from.glued_shape(), c.to.glued_shape());
            (f == Some(a) && t == Some(b) && c.start_label == pa && c.end_label == pb) || (f == Some(b) && t == Some(a) && c.start_label == pb && c.end_label == pa)
        };
        if doc.pages[page_idx].connectors.iter().any(same) {
            continue;
        }
        let id = doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::RightAngle);
        c.end_arrow = ArrowHead::None;
        c.start_label = pa;
        c.end_label = pb;
        c.data = filter_link_data(&l.data, include);
        if let Some(t) = l.link_type {
            c.link_type = Some(t);
            let (col, w, pat) = t.look();
            (c.style.line, c.style.line_width, c.style.pattern) = (col, w, pat);
        }
        doc.pages[page_idx].connectors.push(c);
        links += 1;
    }
    (added, links)
}

