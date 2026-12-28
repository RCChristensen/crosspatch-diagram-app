// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The checks that list findings: Uplink Load, the Spanning Tree view, Trunk Check and the Failure Test.

use super::*;

/// What a link with no speed written is taken to be, in Mbit/s (as for the spanning tree cost).
pub(super) const DEFAULT_LINK_MBPS: f64 = 1000.0;

/// How far each device's links toward `root` fall short of the links below it: for every device, the speed of its drawn links to devices
/// nearer the root (up) against those to devices further away (down), and those where down : up is more than `limit`. Links between devices
/// at the same distance are neither. Only drawn links count, so a switch's unused or undrawn ports are not part of the ratio.
/// The speed of a link is the **Speed written on the link** (what it really runs at: a 25G port with a 10G optic is a 10G link), never what a port
/// could do. A link with no Speed is taken as 1 Gbit/s and counted; the result is (findings, devices judged, links judged with no speed written).
#[cfg(test)]
pub fn oversubscription(net: &Net, root: usize, limit: f64, here: usize) -> (Vec<Finding>, usize, usize) {
    oversubscription_with(net, root, limit, here, &HashMap::new())
}

/// The access ports a switch has, and what each runs at in Mbit/s: from its "Access ports" data (`48x1G`), else from its model (C9300-48P is 48
/// ports at 1G, WS-C3850-24P is 24). None when neither says.
pub fn access_ports(s: &Shape) -> Option<(u32, f64)> {
    let field = |label: &str| s.data.iter().find(|d| d.label.eq_ignore_ascii_case(label)).map(|d| d.value.trim().to_string()).filter(|v| !v.is_empty());
    if let Some(v) = field("Access ports") {
        let low = v.to_lowercase().replace(' ', "");
        let (count, speed) = low.split_once('x').unwrap_or((low.as_str(), "1g"));
        let n: u32 = count.parse().ok().filter(|n| (1..=1024).contains(n))?;
        return Some((n, parse_mbps(speed).unwrap_or(1000.0)));
    }
    // A model name ends in its port count: C9300-48P, WS-C3850-24P, C2960X-24, EX4300-48T.
    let model = field("Model")?.to_uppercase();
    let token = model.rsplit('-').next()?;
    let digits: String = token.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: u32 = digits.parse().ok().filter(|n| matches!(n, 8 | 12 | 16 | 24 | 48))?;
    Some((n, 1000.0))
}

/// Like `oversubscription`, with the access ports each device has that no drawn line uses added to what is below it (`ports`: device -> (ports, Mbit/s each)).
pub fn oversubscription_with(net: &Net, root: usize, limit: f64, here: usize, ports: &HashMap<usize, (u32, f64)>) -> (Vec<Finding>, usize, usize) {
    let n = net.devices.len();
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (i, e) in net.edges.iter().enumerate() {
        adj[e.a].push((e.b, i));
        adj[e.b].push((e.a, i));
    }
    let mut depth = vec![usize::MAX; n];
    depth[root] = 0;
    let mut queue = VecDeque::from([root]);
    while let Some(x) = queue.pop_front() {
        for &(y, _) in &adj[x] {
            if depth[y] == usize::MAX {
                depth[y] = depth[x] + 1;
                queue.push_back(y);
            }
        }
    }
    let speed = |line: usize| net.edges[line].speed.unwrap_or(DEFAULT_LINK_MBPS);
    let mut out = Vec::new();
    let mut judged = 0;
    let mut unknown_links: HashSet<usize> = HashSet::new();
    for d in 0..n {
        if d == root || depth[d] == usize::MAX {
            continue;
        }
        let (mut up, mut down, mut up_n, mut down_n, mut unknown) = (0.0f64, 0.0f64, 0usize, 0usize, 0usize);
        for &(y, line) in &adj[d] {
            if y == d || depth[y] == depth[d] {
                continue;
            }
            if net.edges[line].speed.is_none() {
                unknown += 1;
            }
            if depth[y] < depth[d] {
                up += speed(line);
                up_n += 1;
            } else {
                down += speed(line);
                down_n += 1;
            }
        }
        // Access ports that are not drawn: the switch's ports less the ones a drawn line uses, each at its speed.
        let spare = ports.get(&d).map(|(count, mbps)| (count.saturating_sub(down_n as u32), *mbps)).filter(|(p, _)| *p > 0);
        if let Some((p, mbps)) = spare {
            down += p as f64 * mbps;
        }
        let down_n = down_n + spare.map(|(p, _)| p as usize).unwrap_or(0);
        if up_n == 0 || down_n == 0 || up <= 0.0 {
            continue;
        }
        judged += 1;
        for &(y, line) in &adj[d] {
            if y != d && depth[y] != depth[d] && net.edges[line].speed.is_none() {
                unknown_links.insert(line);
            }
        }
        let ratio = down / up;
        if ratio > limit && out.len() < MAX_ITEMS {
            out.push(Finding {
                kind: Kind::Oversubscribed,
                spot: net.spot(d, here),
                conn: None,
                text: format!("{}: {down_n} link{} below ({}) share {up_n} uplink{} ({}): {}:1", net.name(d), if down_n == 1 { "" } else { "s" }, mbps_text(down), if up_n == 1 { "" } else { "s" }, mbps_text(up), (ratio * 10.0).round() / 10.0) + &if unknown > 0 { format!(" (no speed written on {unknown} of its links: taken as 1 Gbit/s)") } else { String::new() },
            });
        }
    }
    out.sort_by(|a, b| a.text.cmp(&b.text));
    (out, judged, unknown_links.len())
}

/// The spanning tree of every connected part of the network: its root bridge, then each line the tree blocks. The second number is how many
/// connected parts have a loop and a root that is only a guess (no STP priority written on any device in it).
pub fn stp_findings(net: &Net, doc: &Document, here: usize) -> (Vec<Finding>, usize) {
    let n = net.devices.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in &net.edges {
        adj[e.a].push(e.b);
        adj[e.b].push(e.a);
    }
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    let mut guessed_loops = 0;
    for start in 0..n {
        if seen[start] || adj[start].is_empty() {
            continue;
        }
        // The part of the network that holds this device.
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        while let Some(x) = queue.pop_front() {
            for &y in &adj[x] {
                if !seen[y] {
                    seen[y] = true;
                    queue.push_back(y);
                }
            }
        }
        let tree = spanning_tree(net, doc, start, &HashSet::new());
        if out.len() < MAX_ITEMS {
            out.push(Finding { kind: Kind::StpRoot, spot: net.spot(tree.root, here), conn: None, text: format!("{} is the root bridge{}", net.name(tree.root), if tree.explicit { "" } else { " (guessed: no STP priority is written on any device here)" }) });
        }
        if !tree.blocked.is_empty() && !tree.explicit {
            guessed_loops += 1;
        }
        for &l in &tree.blocked {
            if out.len() >= MAX_ITEMS {
                break;
            }
            let e = &net.edges[l];
            let port = |p: &str| if p.is_empty() { String::new() } else { format!(" {p}") };
            out.push(Finding { kind: Kind::StpBlocked, spot: net.spot(e.a, here), conn: Some((e.page, e.conn)), text: format!("{}{} \u{2013} {}{} is blocked by spanning tree (the root is {})", net.name(e.a), port(&e.pa), net.name(e.b), port(&e.pb), net.name(tree.root)) });
        }
    }
    (out, guessed_loops)
}

/// Lines with something wrong written on them, across the pages: the two ends disagree (the Mismatch From Config writes: mode, allowed or native
/// VLANs, speed), a trunk allowed to carry no VLAN, and a native VLAN that its own allowed list leaves out. Lines with no VLAN information are
/// not judged.
pub fn trunk_findings(doc: &Document, pages: &[usize]) -> (Vec<Finding>, usize) {
    let mut out = Vec::new();
    let mut judged = 0;
    for &pi in pages {
        let Some(p) = doc.pages.get(pi) else { continue };
        for c in &p.connectors {
            let (Some(a), Some(b)) = (c.from.glued_shape().and_then(|i| p.shape(i)), c.to.glued_shape().and_then(|i| p.shape(i))) else { continue };
            let l = crate::vlanview::link_vlans(c);
            if l.mode.is_some() {
                judged += 1;
            }
            let port = |label: &str| if label.trim().is_empty() { String::new() } else { format!(" {}", label.trim()) };
            let what = format!("{}{} \u{2013} {}{}", name_of(a), port(&c.start_label), name_of(b), port(&c.end_label));
            let mut problems: Vec<String> = Vec::new();
            if let Some(m) = c.data.iter().find(|d| d.label == "Mismatch" && !d.value.trim().is_empty()) {
                problems.push(format!("the two ends disagree ({})", m.value.trim()));
            }
            if l.mode == Some(crate::vlanview::Mode::Trunk) {
                if l.allowed.as_ref().is_some_and(|x| x.is_empty()) {
                    problems.push("this trunk is allowed to carry no VLAN".into());
                } else if let (Some(nat), Some(allowed)) = (l.native, l.allowed.as_ref())
                    && !allowed.contains(&nat)
                {
                    problems.push(format!("its native VLAN {nat} is not in its allowed list"));
                }
            }
            if !problems.is_empty() && out.len() < MAX_ITEMS {
                out.push(Finding { kind: Kind::LinkProblem, spot: Spot { page: pi, shape: a.id }, conn: Some((pi, c.id)), text: format!("{what}: {}", problems.join("; ")) });
            }
        }
    }
    (out, judged)
}

/// What loses its way to `root` when a device or a line fails: the devices left apart from the root.
pub fn failure_test(net: &Net, root: usize, device: Option<usize>, line: Option<usize>, here: usize) -> Vec<Finding> {
    let comps = components(net, device, line);
    let root_comp: HashSet<usize> = comps.iter().find(|c| c.contains(&root)).map(|c| c.iter().copied().collect()).unwrap_or_default();
    let mut out = Vec::new();
    for comp in comps.iter().filter(|c| !c.iter().any(|d| root_comp.contains(d))) {
        for &d in comp {
            if out.len() >= MAX_ITEMS {
                return out;
            }
            out.push(Finding { kind: Kind::LosesRoot, spot: net.spot(d, here), conn: None, text: format!("{} loses its way to {}", net.name(d), net.name(root)) });
        }
    }
    out
}

