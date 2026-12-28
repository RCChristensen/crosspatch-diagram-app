// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Trace Path: the main path between two devices and the other paths that share no line with it, by the fewest lines, the spanning tree,
//! the routing tables or one VLAN.

use super::*;

/// Most other paths offered next to the main one.
pub const MAX_ALTERNATES: usize = 3;

/// The colors of the other paths (orange, purple, teal), on the drawing and on the path page.
pub const ALT_COLORS: [Color32; 3] = [Color32::from_rgb(0xE6, 0x7E, 0x22), Color32::from_rgb(0x8E, 0x44, 0xAD), Color32::from_rgb(0x16, 0xA0, 0x85)];
pub const ALT_COLOR_NAMES: [&str; 3] = ["orange", "purple", "teal"];

pub(super) fn route_of(net: &Net, doc: &Document, from: usize, path: &[(usize, usize, usize)], multi: bool) -> Route {
    let mut hops = Vec::new();
    let mut slowest: Option<f64> = None;
    let mut pages: Vec<usize> = Vec::new();
    for (a, b, line) in path {
        let e = &net.edges[*line];
        let (pa, pb) = if e.a == *a { (e.pa.as_str(), e.pb.as_str()) } else { (e.pb.as_str(), e.pa.as_str()) };
        if let Some(s) = e.speed {
            slowest = Some(slowest.map_or(s, |x: f64| x.min(s)));
        }
        if !pages.contains(&e.page) {
            pages.push(e.page);
        }
        let ports = if pa.is_empty() && pb.is_empty() { String::new() } else { format!(" ({} \u{2192} {})", if pa.is_empty() { "?" } else { pa }, if pb.is_empty() { "?" } else { pb }) };
        let tail = if e.extra.is_empty() { String::new() } else { format!(" [{}]", e.extra.join(", ")) };
        let on = if multi { format!("[{}] ", doc.pages.get(e.page).map(|p| p.name.as_str()).unwrap_or("?")) } else { String::new() };
        hops.push(Hop { spot: net.spot(*a, e.page), conn: (e.page, e.conn), text: format!("{on}{} \u{2192} {}{ports}{tail}", net.name(*a), net.name(*b)) });
    }
    let mut stops: Vec<Spot> = path.iter().map(|(a, _, l)| net.spot(*a, net.edges[*l].page)).collect();
    let mut devs: Vec<usize> = path.iter().map(|(a, _, _)| *a).collect();
    match path.last() {
        Some((_, b, l)) => {
            stops.push(net.spot(*b, net.edges[*l].page));
            devs.push(*b);
        }
        None => {
            stops.push(net.spot(from, 0));
            devs.push(from);
        }
    }
    Route { hops, slowest_mbps: slowest, pages, stops, devs }
}

#[cfg(test)]
pub fn trace_path(net: &Net, doc: &Document, from: usize, to: usize, multi: bool) -> Option<Trace> {
    trace_path_with(net, doc, from, to, multi, Logic::Shortest)
}

/// The path between two devices by the chosen logic, with the other paths that share no link with it (up to `MAX_ALTERNATES`).
#[cfg(test)]
pub fn trace_path_with(net: &Net, doc: &Document, from: usize, to: usize, multi: bool, logic: Logic) -> Option<Trace> {
    trace_path_vlan(net, doc, from, to, multi, logic, None)
}

/// The IPv4 addresses written on a device (its "IP address" data, on any page it is drawn).
pub(super) fn device_ips(net: &Net, doc: &Document, d: usize) -> Vec<std::net::Ipv4Addr> {
    let mut out = Vec::new();
    for spot in &net.devices[d].spots {
        let Some(s) = doc.pages.get(spot.page).and_then(|p| p.shape(spot.shape)) else { continue };
        for f in s.data.iter().filter(|f| f.label.to_lowercase().contains("ip address")) {
            out.extend(crate::reachability::addresses_in(&f.value).into_iter().map(|(a, _)| a));
        }
    }
    out
}

/// A path as (from, to, line) per hop.
pub(super) type PathSteps = Vec<(usize, usize, usize)>;

/// The path a packet takes from one device to another by the routing tables on the drawing: the routers it passes (each one's table names the next
/// hop), joined by the shortest run of lines (through any switches between them). The error says why it cannot be followed, naming the device
/// whose Routing table is missing or has no route.
pub fn routed_path(net: &Net, doc: &Document, from: usize, to: usize, skip: &HashSet<usize>) -> Result<(PathSteps, String), String> {
    let (Some(src), Some(dst)) = (device_ips(net, doc, from).first().copied(), device_ips(net, doc, to).first().copied()) else {
        return Err(format!("{} and {} both need an IP address (an \"IP address\" data field) to follow a packet between them", net.name(from), net.name(to)));
    };
    let devs = crate::reachability::devs_from_drawing(doc);
    if devs.is_empty() {
        return Err("No device on the drawing has a Routing table yet: right-click a router or layer-3 switch > Device tools > Network devices > Add routing table".into());
    }
    let p = crate::reachability::trace(&devs, src, dst);
    if p.outcome != crate::reachability::Outcome::Reached {
        let verdict = match p.outcome {
            crate::reachability::Outcome::NoRoute => "has NO ROUTE",
            crate::reachability::Outcome::Loop => "LOOPS",
            _ => "cannot be followed",
        };
        return Err(format!("The packet from {src} to {dst} {verdict}: {} ({})", p.why, p.hops.join(" \u{2192} ")));
    }
    // The routers in order, with the two ends around them.
    let mut order: Vec<usize> = vec![from];
    for h in &p.hops {
        if let Some(d) = net.find_by_name(h)
            && order.last() != Some(&d)
        {
            order.push(d);
        }
    }
    if order.last() != Some(&to) {
        order.push(to);
    }
    let mut path: Vec<(usize, usize, usize)> = Vec::new();
    for w in order.windows(2) {
        match shortest(net, w[0], w[1], skip) {
            Some(seg) => path.extend(seg),
            None => return Err(format!("No lines join {} and {} on the drawing, though the routing tables send the packet from one to the other", net.name(w[0]), net.name(w[1]))),
        }
    }
    let routers: Vec<&str> = p.hops.iter().map(String::as_str).collect();
    Ok((path, format!("Routed: {src} to {dst} follows the routing tables of {}; the switches between them pass it along. {}", routers.join(" \u{2192} "), p.why)))
}

/// The lines (by number) that are written not to carry the VLAN.
pub(super) fn lines_blocking(net: &Net, vlan: Option<u16>) -> HashSet<usize> {
    vlan.map(|v| (0..net.edges.len()).filter(|i| net.edges[*i].blocks(v)).collect()).unwrap_or_default()
}

/// Like `trace_path_with`, for one VLAN: lines written not to carry it (a trunk that does not allow it, an access line in another VLAN) are not used,
/// and the spanning tree, if chosen, is the tree of the lines that do carry it. A line with no VLAN information is taken as carrying it.
pub fn trace_path_vlan(net: &Net, doc: &Document, from: usize, to: usize, multi: bool, logic: Logic, vlan: Option<u16>) -> Option<Trace> {
    let skip = lines_blocking(net, vlan);
    let (path, how, blocked) = match logic {
        Logic::Shortest => (shortest(net, from, to, &skip)?, String::new(), Vec::new()),
        Logic::Routed => {
            let (path, how) = routed_path(net, doc, from, to, &skip).ok()?;
            (path, how, Vec::new())
        }
        Logic::SpanningTree => {
            shortest(net, from, to, &skip)?;
            let tree = spanning_tree(net, doc, from, &skip);
            let path = tree_path(net, &tree.parent_edge, from, to)?;
            let blocked = tree.blocked.iter().map(|l| (net.edges[*l].page, net.edges[*l].conn)).collect();
            (path, tree.note(net), blocked)
        }
    };
    let how = match vlan {
        Some(v) => format!("{}Only VLAN {v}: lines written not to carry it are not used.", if how.is_empty() { String::new() } else { format!("{how} ") }),
        None => how,
    };
    let main = route_of(net, doc, from, &path, multi);
    let mut avoid: HashSet<usize> = path.iter().map(|(_, _, l)| *l).collect();
    avoid.extend(skip.iter().copied());
    let mut alternates = Vec::new();
    if from != to {
        while alternates.len() < MAX_ALTERNATES {
            let Some(p) = shortest(net, from, to, &avoid) else { break };
            avoid.extend(p.iter().map(|(_, _, l)| *l));
            alternates.push(route_of(net, doc, from, &p, multi));
        }
    }
    Some(Trace { hops: main.hops, slowest_mbps: main.slowest_mbps, redundant: !alternates.is_empty(), pages: main.pages, stops: main.stops, devs: main.devs, alternates, how, blocked })
}

