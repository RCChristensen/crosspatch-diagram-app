// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! What a network device needs to reach the way out (the internet edge, else the core), worked out from the drawn lines, for the Servers tab's
//! Dependencies: a switch needs each device whose failure would cut it off, and nothing that has a second way round.

use super::*;

/// Most devices looked at (each is taken out in turn and the rest walked again, so the work grows with the square of this).
const MAX_DEVICES: usize = 400;

/// The way out and what each device needs to reach it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Upstream {
    /// The devices that count as the way out (by name): the one `guess_root` picks, and the others of its role and kind (two cores are one way out
    /// that survives the loss of either).
    pub exit: Vec<String>,
    /// (device, what it needs) by name: the nearest device on the way whose failure cuts the device off, so a chain is written as a chain
    /// (access needs distribution, distribution needs the edge) and not as one long list.
    pub needs: Vec<(String, String)>,
    /// Every device that has a network line drawn to it (so is network gear, whatever its picture).
    pub devices: Vec<String>,
}

/// The devices and what each needs, from the drawn lines. Empty for a drawing with nothing to reach or too many devices to walk.
pub fn upstream(net: &Net, doc: &Document) -> Upstream {
    guarded(|| work_out(net, doc)).unwrap_or_default()
}

fn kind_of(net: &Net, doc: &Document, d: usize) -> Option<ShapeKind> {
    let spot = net.devices[d].spots.first()?;
    doc.pages.get(spot.page)?.shape(spot.shape).map(|s| s.kind)
}

fn work_out(net: &Net, doc: &Document) -> Upstream {
    let n = net.devices.len();
    if !(2..=MAX_DEVICES).contains(&n) {
        return Upstream::default();
    }
    // Only lines that are written as network lines count (a port name, a link type, a speed or a VLAN on them, or switches, routers and firewalls at both
    // ends): a plain line between two boxes, or a Depends On line, is not a cable.
    let is_network_kind = |d: usize| matches!(kind_of(net, doc, d), Some(ShapeKind::Switch | ShapeKind::Router | ShapeKind::Firewall | ShapeKind::Cloud));
    let cables: Vec<(usize, usize)> = net.edges.iter().filter(|e| !e.pa.trim().is_empty() || !e.pb.trim().is_empty() || !e.extra.is_empty() || (is_network_kind(e.a) && is_network_kind(e.b))).map(|e| (e.a, e.b)).collect();
    if cables.is_empty() {
        return Upstream::default();
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in &cables {
        adj[a].push(b);
        adj[b].push(a);
    }
    let Some(root) = guess_root(net).filter(|r| !adj[*r].is_empty()) else { return Upstream::default() };
    let (root_role, root_kind) = (net.devices[root].role.trim().to_lowercase(), kind_of(net, doc, root));
    let exits: Vec<usize> = (0..n).filter(|&d| d == root || (!root_role.is_empty() && net.devices[d].role.trim().to_lowercase() == root_role && kind_of(net, doc, d) == root_kind)).collect();
    // The devices that can still reach a way out when `skip` is gone.
    let reaches = |skip: Option<usize>| -> HashSet<usize> {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut queue: VecDeque<usize> = exits.iter().copied().filter(|e| Some(*e) != skip).collect();
        seen.extend(queue.iter().copied());
        while let Some(x) = queue.pop_front() {
            for &y in &adj[x] {
                if Some(y) != skip && seen.insert(y) {
                    queue.push_back(y);
                }
            }
        }
        seen
    };
    // Only what can reach the way out at all is judged (an island that is joined to nothing needs nothing, and would otherwise "need" everything).
    let base = reaches(None);
    // cut[d]: the devices whose failure cuts d off.
    let mut cut: Vec<Vec<usize>> = vec![Vec::new(); n];
    for x in 0..n {
        if !base.contains(&x) {
            continue;
        }
        let alive = reaches(Some(x));
        for d in (0..n).filter(|&d| d != x && base.contains(&d) && !alive.contains(&d)) {
            cut[d].push(x);
        }
    }
    let mut needs = Vec::new();
    for d in 0..n {
        for &x in &cut[d] {
            // Not the nearest when another device that cuts d off itself needs x: d needs that one, and it needs x.
            if !cut[d].iter().any(|&y| y != x && cut[y].contains(&x)) {
                needs.push((net.devices[d].name.clone(), net.devices[x].name.clone()));
            }
        }
    }
    let devices = (0..n).filter(|&d| !adj[d].is_empty()).map(|d| net.devices[d].name.clone()).collect();
    Upstream { exit: exits.iter().map(|&d| net.devices[d].name.clone()).collect(), needs, devices }
}
