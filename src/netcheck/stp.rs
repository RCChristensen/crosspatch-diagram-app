// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The spanning tree: which switch is the root bridge, the lowest-cost link each other switch keeps toward it, and the lines that are left blocked.

use super::*;

// ---------------------------------------------------------------- spanning tree

/// The spanning tree of the connected part of the network that holds one device, as a flat layer-2 network would build it.
pub struct SpanTree {
    pub root: usize,
    /// The root was chosen by an "STP priority" data field, not guessed.
    pub explicit: bool,
    /// For each device, the line its root port uses (None for the root and for devices outside this part).
    pub parent_edge: Vec<Option<usize>>,
    /// Lines in this part that carry no traffic because the tree does not use them.
    pub blocked: Vec<usize>,
}

impl SpanTree {
    pub(super) fn note(&self, net: &Net) -> String {
        format!(
            "Spanning tree (flat VLAN): root bridge {}{}; {} link{} blocked. Traffic only uses the links the tree keeps. Give a device an \"STP priority\" data field to choose the root bridge.",
            net.name(self.root),
            if self.explicit { "" } else { " (guessed)" },
            self.blocked.len(),
            if self.blocked.len() == 1 { "" } else { "s" }
        )
    }
}

/// The STP priority written on a device ("STP priority", "Bridge priority" or "Spanning tree priority"), else None.
pub(super) fn stp_priority(net: &Net, doc: &Document, d: usize) -> Option<u32> {
    for spot in &net.devices[d].spots {
        let Some(s) = doc.pages.get(spot.page).and_then(|p| p.shape(spot.shape)) else { continue };
        for f in &s.data {
            let l = f.label.to_lowercase();
            if STP_LABELS.contains(&l.as_str())
                && let Some(v) = field_priority(f)
            {
                return Some(v);
            }
        }
    }
    None
}

pub(super) const STP_LABELS: [&str; 4] = ["stp priority", "bridge priority", "spanning tree priority", "stp"];

/// The STP priority field of a shape, if it has one.
pub(super) fn stp_field(s: &Shape) -> Option<usize> {
    s.data.iter().position(|f| STP_LABELS.contains(&f.label.to_lowercase().as_str()))
}

pub(super) fn field_priority(f: &DataField) -> Option<u32> {
    let digits: String = f.value.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().map(|v| v.min(65535))
}

/// The root bridge priority Set as spanning tree root writes (the lowest a switch is normally given), and where a rival is moved to.
pub(super) const ROOT_PRIORITY: u32 = 4096;
pub(super) const RIVAL_PRIORITY: u32 = 8192;

/// The IEEE 802.1t path cost of a link by its speed (Mbit/s); a link with no speed is taken as 1 Gbit/s.
pub fn stp_cost(speed: Option<f64>) -> u64 {
    match speed {
        Some(v) if v >= 1_000_000.0 => 20,
        Some(v) if v >= 100_000.0 => 200,
        Some(v) if v >= 10_000.0 => 2_000,
        Some(v) if v >= 1_000.0 => 20_000,
        Some(v) if v >= 100.0 => 200_000,
        Some(_) => 2_000_000,
        None => 20_000,
    }
}

/// Elect the root bridge (lowest priority, then name; with no priorities written, the device most likely to be the core) among the devices joined to `start`, then give every other
/// device the root port with the lowest total cost to the root (ties: the lower bridge on the other end, then the earlier line). Lines no root port uses are blocked.
pub fn spanning_tree(net: &Net, doc: &Document, start: usize, skip: &HashSet<usize>) -> SpanTree {
    let n = net.devices.len();
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (i, e) in net.edges.iter().enumerate().filter(|(i, _)| !skip.contains(i)) {
        adj[e.a].push((e.b, i));
        adj[e.b].push((e.a, i));
    }
    let mut in_part = vec![false; n];
    in_part[start] = true;
    let mut queue = VecDeque::from([start]);
    while let Some(x) = queue.pop_front() {
        for &(y, _) in &adj[x] {
            if !in_part[y] {
                in_part[y] = true;
                queue.push_back(y);
            }
        }
    }
    let prio: Vec<Option<u32>> = (0..n).map(|d| if in_part[d] { stp_priority(net, doc, d) } else { None }).collect();
    let bridge_id = |d: usize| (prio[d].unwrap_or(32768), net.devices[d].name.to_lowercase());
    let explicit_root = (0..n).filter(|d| prio[*d].is_some()).min_by_key(|d| bridge_id(*d));
    let guessed = guess_root(net).filter(|d| in_part[*d]).or_else(|| (0..n).filter(|d| in_part[*d]).max_by_key(|d| (adj[*d].len(), std::cmp::Reverse(*d))));
    let root = explicit_root.or(guessed).unwrap_or(start);
    // Dijkstra on path cost with the tie-breaks above.
    type Best = (u64, (u32, String), usize);
    let mut best: Vec<Option<Best>> = vec![None; n];
    let mut done = vec![false; n];
    let mut cost = vec![u64::MAX; n];
    cost[root] = 0;
    let mut heap = std::collections::BinaryHeap::new();
    heap.push(std::cmp::Reverse((0u64, root)));
    while let Some(std::cmp::Reverse((c, x))) = heap.pop() {
        if done[x] || c > cost[x] {
            continue;
        }
        done[x] = true;
        for &(y, line) in &adj[x] {
            if done[y] {
                continue;
            }
            let total = c.saturating_add(stp_cost(net.edges[line].speed));
            let cand: Best = (total, bridge_id(x), line);
            if best[y].as_ref().is_none_or(|b| cand < *b) {
                best[y] = Some(cand);
                if total < cost[y] {
                    cost[y] = total;
                    heap.push(std::cmp::Reverse((total, y)));
                }
            }
        }
    }
    let parent_edge: Vec<Option<usize>> = (0..n).map(|d| if d == root { None } else { best[d].as_ref().map(|b| b.2) }).collect();
    let used: HashSet<usize> = parent_edge.iter().flatten().copied().collect();
    let blocked = (0..net.edges.len()).filter(|l| in_part[net.edges[*l].a] && !used.contains(l) && !skip.contains(l)).collect();
    SpanTree { root, explicit: explicit_root.is_some(), parent_edge, blocked }
}

/// The path between two devices along the tree: up from each to where the two meet.
pub(super) fn tree_path(net: &Net, parent_edge: &[Option<usize>], from: usize, to: usize) -> Option<Vec<(usize, usize, usize)>> {
    let climb = |mut at: usize| -> Vec<(usize, usize, usize)> {
        let mut up = Vec::new();
        while let Some(line) = parent_edge[at] {
            let e = &net.edges[line];
            let p = if e.a == at { e.b } else { e.a };
            up.push((at, p, line));
            at = p;
            if up.len() > net.devices.len() {
                break;
            }
        }
        up
    };
    let (up_from, up_to) = (climb(from), climb(to));
    let ancestors_of = |up: &[(usize, usize, usize)], d: usize| -> Vec<usize> { std::iter::once(d).chain(up.iter().map(|(_, p, _)| *p)).collect() };
    let (anc_from, anc_to) = (ancestors_of(&up_from, from), ancestors_of(&up_to, to));
    let meet = anc_from.iter().position(|d| anc_to.contains(d))?;
    let meet_dev = anc_from[meet];
    let meet_to = anc_to.iter().position(|d| *d == meet_dev)?;
    let mut path: Vec<(usize, usize, usize)> = up_from[..meet].to_vec();
    path.extend(up_to[..meet_to].iter().rev().map(|(a, b, l)| (*b, *a, *l)));
    Some(path)
}

/// A good guess for the device the rest should still reach: one named like the internet, the WAN or the core, else the busiest device.
pub fn guess_root(net: &Net) -> Option<usize> {
    let mut degree = vec![0usize; net.devices.len()];
    for e in &net.edges {
        degree[e.a] += 1;
        degree[e.b] += 1;
    }
    for words in [&["internet", "cloud"][..], &["wan", "isp", "edge"][..], &["core"][..]] {
        if let Some(i) = (0..net.devices.len()).find(|i| words.iter().any(|w| net.devices[*i].name.to_lowercase().contains(w))) {
            return Some(i);
        }
    }
    (0..net.devices.len()).max_by_key(|i| (degree[*i], std::cmp::Reverse(*i)))
}

