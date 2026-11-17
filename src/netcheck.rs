//! Network checks that read the drawing as a network (Network tab):
//!
//! * **Find Weak Points** lists the devices whose failure, and the links whose failure, would cut part of the network off from the rest
//!   (single points of failure), the devices that cannot reach the rest at all, and a port name used by two links on one device.
//! * **Trace Path** (two devices selected) finds the shortest path between them hop by hop with the port names, link types and speeds,
//!   the slowest link on it, and whether a second path that shares no link with the first exists (is the connection redundant?).
//! * **Failure Test** (one device or line selected) shows everything that loses its way to a chosen root (the internet, the core) if it fails.
//!
//! The checks can look across **all pages**: a drawing is often split (the core and distribution on one page, a distribution switch and
//! the switches below it on the next). A device on two pages is the same device when it has the same hostname (the Hostname shape data,
//! else the first line of its label, ignoring case); so a switch below a distribution switch on page two reaches the core on page one.
//! A line drawn on two pages (same two devices and ports) counts once. The drawing is only read.

use crate::app::{App, Sel};
use crate::model::*;
use eframe::egui::{self, Align2, Color32, RichText, Stroke};
use std::collections::{HashMap, HashSet, VecDeque};

/// Most findings listed (the rest are counted).
pub const MAX_ITEMS: usize = 300;

/// A place in the drawing: a page (by number) and a shape on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub page: usize,
    pub shape: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A device whose failure cuts others off.
    DeviceCutsOff,
    /// A link whose failure cuts others off.
    LinkCutsOff,
    /// A device that is not connected to the main network.
    Isolated,
    /// One port name used by two or more links on one device.
    PortTwice,
    /// A device that loses its way to the root in a failure test.
    LosesRoot,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    /// The device (or one end of the link) to go to when the finding is clicked.
    pub spot: Spot,
    /// The line (page and connector), for a link.
    pub conn: Option<(usize, u64)>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hop {
    pub spot: Spot,
    pub conn: (usize, u64),
    pub text: String,
}

/// One way through the network from one device to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub hops: Vec<Hop>,
    /// The slowest link on it in Mbit/s, if any link has a speed.
    pub slowest_mbps: Option<f64>,
    /// The pages it runs over, in order, without repeats.
    pub pages: Vec<usize>,
    /// The devices along it, in order, each at its place on the page of the line that leaves it (the last on the page of the line that reaches it).
    pub stops: Vec<Spot>,
    /// The same devices as numbers of this network's devices (the same device drawn on two pages has one number).
    pub devs: Vec<usize>,
}

/// How the path between two devices is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Logic {
    /// The fewest links, ignoring how the switches would really forward.
    #[default]
    Shortest,
    /// What a flat layer-2 network does: only the links the spanning tree keeps forwarding are used.
    SpanningTree,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub hops: Vec<Hop>,
    /// The slowest link on the path in Mbit/s, if any link has a speed.
    pub slowest_mbps: Option<f64>,
    /// A second path with no link in common with the first exists.
    pub redundant: bool,
    /// The pages the path runs over, in order, without repeats.
    pub pages: Vec<usize>,
    pub stops: Vec<Spot>,
    pub devs: Vec<usize>,
    /// Other paths, each sharing no link with the one above it or with each other (the way round if a link on the main path fails).
    pub alternates: Vec<Route>,
    /// How the path was chosen (spanning tree: which switch is the root and what is blocked), if it needs saying.
    pub how: String,
    /// The lines (page, connector) the spanning tree blocks, to show on the drawing.
    pub blocked: Vec<(usize, u64)>,
}

impl Trace {
    pub fn main_route(&self) -> Route {
        Route { hops: self.hops.clone(), slowest_mbps: self.slowest_mbps, pages: self.pages.clone(), stops: self.stops.clone(), devs: self.devs.clone() }
    }
}

/// What the window is showing, so it can be run again when the scope changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Weak,
    Trace(Spot, Spot),
    /// A device (spot) or a line (page, connector) that fails, and the name of the root to keep reaching.
    Fail { device: Option<Spot>, conn: Option<(usize, u64)>, root: Option<String> },
}

/// What the Trace Path and Failure Test buttons are waiting for the person to click on the drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    TraceFirst,
    TraceSecond(Spot),
    FailDevice,
}

pub struct NetCheckState {
    pub open: bool,
    pub title: String,
    pub findings: Vec<Finding>,
    pub more: usize,
    pub trace: Option<Trace>,
    pub note: String,
    /// Look across every page of the drawing (otherwise only the page on screen).
    pub all_pages: bool,
    pub last: Option<Action>,
    /// The devices a root can be chosen from in a failure test (name), when one is showing.
    pub roots: Vec<String>,
    pub root: Option<String>,
}

impl Default for NetCheckState {
    fn default() -> Self {
        NetCheckState { open: false, title: String::new(), findings: Vec::new(), more: 0, trace: None, note: String::new(), all_pages: true, last: None, roots: Vec::new(), root: None }
    }
}

struct Device {
    name: String,
    /// Every place it is drawn.
    spots: Vec<Spot>,
    /// The Role shape data, if the device has one (hub, spine, leaf, core, distribution, access...).
    role: String,
}

struct Edge {
    page: usize,
    conn: u64,
    a: usize,
    b: usize,
    /// The port names at `a` and `b`, as written.
    pa: String,
    pb: String,
    speed: Option<f64>,
    /// Link type, speed and VLAN as written, for the trace.
    extra: Vec<String>,
    /// Written as a bundle: a port-channel / LACP / aggregated port name or channel data on the line.
    channel: bool,
}

/// Does this port name or link data say the line is (part of) a bundle of several links?
pub fn is_channel(port: &str) -> bool {
    let p = port_key(port);
    ["po", "port-channel", "portchannel", "bundle-ether", "ae", "bond", "lag", "channel"].iter().any(|pre| p.starts_with(pre) && p[pre.len()..].chars().next().is_none_or(|c| c.is_ascii_digit() || c == '-'))
}

/// One line of the network, for the resilience checks.
#[derive(Clone, Debug)]
pub struct LinkInfo {
    pub a: usize,
    pub b: usize,
    pub channel: bool,
}

/// The network of one page or of every page: devices (joined by identity) and the lines between them.
pub struct Net {
    devices: Vec<Device>,
    edges: Vec<Edge>,
    index: HashMap<String, usize>,
    /// Names drawn on more than one page (and so treated as one device).
    pub shared: Vec<String>,
}

fn is_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

/// What makes two shapes the same device: the Hostname data, else the first line of the label, in lower case. A shape with neither is its own device.
pub fn identity(page: usize, s: &Shape) -> String {
    let host = s.data.iter().find(|d| d.label.eq_ignore_ascii_case("hostname")).map(|d| d.value.trim().to_lowercase()).filter(|v| !v.is_empty());
    let first = s.text.lines().next().unwrap_or("").trim().to_lowercase();
    host.or(Some(first).filter(|f| !f.is_empty())).unwrap_or_else(|| format!("#{page}:{}", s.id))
}

fn port_key(p: &str) -> String {
    p.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

impl Net {
    /// The devices and lines of the drawing: of page `only` alone, or of every ordinary page (not a generated view, not a background page).
    pub fn build(doc: &Document, only: Option<usize>) -> Net {
        let mut net = Net { devices: Vec::new(), edges: Vec::new(), index: HashMap::new(), shared: Vec::new() };
        let pages: Vec<usize> = match only {
            Some(p) => vec![p],
            None => (0..doc.pages.len()).filter(|i| doc.pages[*i].generated.is_none() && !doc.pages[*i].is_background).collect(),
        };
        // (device a, device b, port at a, port at b) -> the page that first drew it
        let mut drawn: HashMap<(usize, usize, String, String), usize> = HashMap::new();
        let mut pages_of: HashMap<usize, HashSet<usize>> = HashMap::new();
        for &pi in &pages {
            let Some(page) = doc.pages.get(pi) else { continue };
            for c in &page.connectors {
                let (Some(sa), Some(sb)) = (c.from.glued_shape(), c.to.glued_shape()) else { continue };
                let (Some(a), Some(b)) = (page.shape(sa), page.shape(sb)) else { continue };
                if sa == sb || !is_device(a) || !is_device(b) || page.layer_hidden(a.layer) || page.layer_hidden(b.layer) {
                    continue;
                }
                let (ia, ib) = (net.device_for(pi, a), net.device_for(pi, b));
                if ia == ib {
                    continue;
                }
                pages_of.entry(ia).or_default().insert(pi);
                pages_of.entry(ib).or_default().insert(pi);
                // The same line drawn again on another page is the same line.
                let key = if ia < ib { (ia, ib, port_key(&c.start_label), port_key(&c.end_label)) } else { (ib, ia, port_key(&c.end_label), port_key(&c.start_label)) };
                match drawn.get(&key) {
                    Some(first) if *first != pi => continue,
                    None => {
                        drawn.insert(key, pi);
                    }
                    _ => {}
                }
                let speed = c.data.iter().find(|d| d.label.eq_ignore_ascii_case("speed")).and_then(|d| parse_mbps(&d.value));
                let extra: Vec<String> = [c.link_type.map(|t| t.label().to_string()), c.data.iter().find(|d| d.label.eq_ignore_ascii_case("speed")).map(|d| d.value.clone()), c.data.iter().find(|d| d.label.eq_ignore_ascii_case("vlan")).map(|d| format!("VLAN {}", d.value))].into_iter().flatten().filter(|s| !s.trim().is_empty()).collect();
                let channel = is_channel(&c.start_label) || is_channel(&c.end_label) || c.data.iter().any(|d| d.label.to_lowercase().contains("channel") && !d.value.trim().is_empty());
                net.edges.push(Edge { page: pi, conn: c.id, a: ia, b: ib, pa: c.start_label.trim().to_string(), pb: c.end_label.trim().to_string(), speed, extra, channel });
            }
        }
        let mut shared: Vec<String> = pages_of.iter().filter(|(_, p)| p.len() > 1).map(|(d, _)| net.devices[*d].name.clone()).collect();
        shared.sort();
        net.shared = shared;
        net
    }

    /// The device a shape on a page stands for (made on first sight).
    fn device_for(&mut self, page: usize, s: &Shape) -> usize {
        let key = identity(page, s);
        let at = match self.index.get(&key) {
            Some(i) => *i,
            None => {
                self.devices.push(Device { name: name_of(s), spots: Vec::new(), role: String::new() });
                self.index.insert(key, self.devices.len() - 1);
                self.devices.len() - 1
            }
        };
        if self.devices[at].role.is_empty()
            && let Some(r) = s.data.iter().find(|d| d.label.eq_ignore_ascii_case("role")).map(|d| d.value.trim().to_lowercase()).filter(|v| !v.is_empty())
        {
            self.devices[at].role = r;
        }
        let spot = Spot { page, shape: s.id };
        if !self.devices[at].spots.contains(&spot) {
            self.devices[at].spots.push(spot);
        }
        at
    }

    /// The device a shape on a page stands for, if it has any line.
    pub fn find(&self, page: usize, s: &Shape) -> Option<usize> {
        self.index.get(&identity(page, s)).copied()
    }

    fn name(&self, d: usize) -> &str {
        &self.devices[d].name
    }

    /// Where to go for a device: its place on `prefer` if it has one, else its first.
    fn spot(&self, d: usize, prefer: usize) -> Spot {
        self.devices[d].spots.iter().find(|s| s.page == prefer).or(self.devices[d].spots.first()).copied().unwrap_or(Spot { page: prefer, shape: 0 })
    }

    /// The device with this name (any case), if there is one.
    #[cfg(test)]
    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.devices.iter().position(|d| d.name.eq_ignore_ascii_case(name))
    }

    pub fn device_count(&self) -> usize {
        self.devices.len()
    }

    pub fn device_role(&self, d: usize) -> &str {
        &self.devices[d].role
    }

    /// Every line, for the resilience checks.
    pub fn links(&self) -> Vec<LinkInfo> {
        self.edges.iter().map(|e| LinkInfo { a: e.a, b: e.b, channel: e.channel }).collect()
    }

    /// Where to go for a device: its place on `prefer` if it has one, else its first.
    pub fn spot_on(&self, d: usize, prefer: usize) -> Spot {
        self.spot(d, prefer)
    }

    pub fn device_name(&self, d: usize) -> &str {
        &self.devices[d].name
    }

    /// The first place a device is drawn.
    pub fn spot_of(&self, d: usize) -> Spot {
        self.devices[d].spots.first().copied().unwrap_or(Spot { page: 0, shape: 0 })
    }

    /// Where a line is drawn: the first end's device, on the line's page.
    pub fn edge_spot(&self, edge: usize) -> Spot {
        let e = &self.edges[edge];
        self.spot(e.a, e.page)
    }

    /// For one device: each line to it as (its name, its port, the other device, the other device's port).
    pub fn ports_of(&self, d: usize) -> Vec<(String, String, String, String)> {
        self.edges
            .iter()
            .filter_map(|e| {
                if e.a == d {
                    Some((self.name(d).to_string(), e.pa.clone(), self.name(e.b).to_string(), e.pb.clone()))
                } else if e.b == d {
                    Some((self.name(d).to_string(), e.pb.clone(), self.name(e.a).to_string(), e.pa.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Every line as (device a, port at a, device b, port at b, line number).
    pub fn link_list(&self) -> Vec<(String, String, String, String, usize)> {
        self.edges.iter().enumerate().map(|(i, e)| (self.name(e.a).to_string(), e.pa.clone(), self.name(e.b).to_string(), e.pb.clone(), i)).collect()
    }

    pub fn line_count(&self) -> usize {
        self.edges.len()
    }
}

/// Components when the given device and/or line (by index) is taken out: each a list of device numbers.
fn components(net: &Net, skip_node: Option<usize>, skip_edge: Option<usize>) -> Vec<Vec<usize>> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); net.devices.len()];
    for (i, e) in net.edges.iter().enumerate() {
        if Some(i) == skip_edge || Some(e.a) == skip_node || Some(e.b) == skip_node {
            continue;
        }
        adj[e.a].push(e.b);
        adj[e.b].push(e.a);
    }
    let mut seen = vec![false; net.devices.len()];
    let mut out = Vec::new();
    for n in 0..net.devices.len() {
        if seen[n] || Some(n) == skip_node {
            continue;
        }
        seen[n] = true;
        let mut comp = vec![n];
        let mut queue = VecDeque::from([n]);
        while let Some(x) = queue.pop_front() {
            for &y in &adj[x] {
                if !seen[y] {
                    seen[y] = true;
                    comp.push(y);
                    queue.push_back(y);
                }
            }
        }
        out.push(comp);
    }
    out
}

/// Devices whose failure splits their part of the network (articulation points) and lines whose failure does (bridges), found in one pass
/// (Tarjan's method, without recursion so a very long chain cannot overflow the stack).
fn weak_points(net: &Net) -> (HashSet<usize>, HashSet<usize>) {
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); net.devices.len()]; // device -> (other device, line)
    for (i, e) in net.edges.iter().enumerate() {
        adj[e.a].push((e.b, i));
        adj[e.b].push((e.a, i));
    }
    let n = net.devices.len();
    let (mut disc, mut low) = (vec![0u32; n], vec![0u32; n]);
    let (mut cut_nodes, mut bridges) = (HashSet::new(), HashSet::new());
    let mut time = 0u32;
    for root in 0..n {
        if disc[root] != 0 {
            continue;
        }
        // Each stack entry: the device, the line it was reached by, and how far through its lines we are.
        let mut stack: Vec<(usize, Option<usize>, usize)> = vec![(root, None, 0)];
        let mut root_children = 0;
        time += 1;
        disc[root] = time;
        low[root] = time;
        while let Some(&(u, via, i)) = stack.last() {
            if i < adj[u].len() {
                if let Some(top) = stack.last_mut() {
                    top.2 += 1;
                }
                let (v, line) = adj[u][i];
                if Some(line) == via {
                    continue;
                }
                if disc[v] != 0 {
                    low[u] = low[u].min(disc[v]);
                } else {
                    time += 1;
                    disc[v] = time;
                    low[v] = time;
                    if u == root {
                        root_children += 1;
                    }
                    stack.push((v, Some(line), 0));
                }
            } else {
                stack.pop();
                if let Some(&(p, _, _)) = stack.last() {
                    low[p] = low[p].min(low[u]);
                    if low[u] > disc[p]
                        && let Some(line) = via
                    {
                        bridges.insert(line);
                    }
                    if p != root && low[u] >= disc[p] {
                        cut_nodes.insert(p);
                    }
                }
            }
        }
        if root_children > 1 {
            cut_nodes.insert(root);
        }
    }
    (cut_nodes, bridges)
}

fn plural_are(n: usize) -> String {
    if n == 1 { "1 device is".to_string() } else { format!("{n} devices are") }
}

/// How many devices are cut off from the biggest remaining group when the device and/or line is taken out.
fn cut_off(net: &Net, skip_node: Option<usize>, skip_edge: Option<usize>) -> usize {
    let rest = components(net, skip_node, skip_edge);
    let biggest = rest.iter().map(Vec::len).max().unwrap_or(0);
    rest.iter().map(Vec::len).sum::<usize>() - biggest
}

/// Every weak point of the network, and how many more than the listed ones there were. `here` is the page on screen (the place to go to
/// is the one on that page when a device is drawn on several).
pub fn weak_findings(net: &Net, here: usize) -> (Vec<Finding>, usize) {
    let mut out: Vec<Finding> = Vec::new();
    let mut total = 0usize;
    // (Past the cap a finding is only counted: working out what it would cut off costs a pass over the whole network each.)
    let full = |out: &Vec<Finding>| out.len() >= MAX_ITEMS;
    let mut push = |out: &mut Vec<Finding>, f: Finding| {
        total += 1;
        if out.len() < MAX_ITEMS {
            out.push(f);
        }
    };
    let comps = components(net, None, None);
    let main_idx = comps.iter().enumerate().max_by_key(|(i, c)| (c.len(), std::cmp::Reverse(*i))).map(|(i, _)| i);
    for (i, comp) in comps.iter().enumerate() {
        if Some(i) != main_idx {
            let first = comp[0];
            push(&mut out, Finding { kind: Kind::Isolated, spot: net.spot(first, here), conn: None, text: format!("{} and {} not connected to the main network", net.name(first), if comp.len() == 1 { "it is".to_string() } else { format!("{} more are", comp.len() - 1) }) });
        }
    }
    let (cut_nodes, bridges) = weak_points(net);
    for n in 0..net.devices.len() {
        if !cut_nodes.contains(&n) {
            continue;
        }
        if full(&out) {
            push(&mut out, Finding { kind: Kind::DeviceCutsOff, spot: net.spot(n, here), conn: None, text: String::new() });
            continue;
        }
        let cut = cut_off(net, Some(n), None);
        push(&mut out, Finding { kind: Kind::DeviceCutsOff, spot: net.spot(n, here), conn: None, text: format!("If {} fails, {} cut off from the network", net.name(n), plural_are(cut)) });
    }
    for (i, e) in net.edges.iter().enumerate() {
        if !bridges.contains(&i) {
            continue;
        }
        let spot = net.spot(e.a, e.page);
        if full(&out) {
            push(&mut out, Finding { kind: Kind::LinkCutsOff, spot, conn: Some((e.page, e.conn)), text: String::new() });
            continue;
        }
        let cut = cut_off(net, None, Some(i));
        push(&mut out, Finding { kind: Kind::LinkCutsOff, spot, conn: Some((e.page, e.conn)), text: format!("If the only link between {} and {} fails, {} cut off from the network", net.name(e.a), net.name(e.b), plural_are(cut)) });
    }
    // One port name on two lines of one device.
    let mut ports: HashMap<(usize, String), Vec<usize>> = HashMap::new();
    for (i, e) in net.edges.iter().enumerate() {
        for (dev, label) in [(e.a, &e.pa), (e.b, &e.pb)] {
            let key = port_key(label);
            if !key.is_empty() {
                ports.entry((dev, key)).or_default().push(i);
            }
        }
    }
    let mut twice: Vec<(&(usize, String), &Vec<usize>)> = ports.iter().filter(|(_, v)| v.len() > 1).collect();
    twice.sort_by_key(|((dev, key), _)| (*dev, key.clone()));
    for ((dev, key), lines) in twice {
        let first = &net.edges[lines[0]];
        let shown = if first.a == *dev { first.pa.clone() } else { first.pb.clone() };
        let shown = if shown.is_empty() { key.clone() } else { shown };
        push(&mut out, Finding { kind: Kind::PortTwice, spot: net.spot(*dev, first.page), conn: Some((first.page, first.conn)), text: format!("{} uses port {} on {} links", net.name(*dev), shown, lines.len()) });
    }
    let more = total - out.len();
    (out, more)
}

/// A speed written as "10G", "1000", "100M", "1 Gbps" or "10 Gb/s" in Mbit/s (a bare number is Mbit/s).
pub fn parse_mbps(text: &str) -> Option<f64> {
    let t = text.trim().to_lowercase();
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let n: f64 = t[..end].parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0)?;
    let unit = t[end..].trim();
    let mult = match unit.chars().next() {
        None | Some('m') => 1.0,
        Some('g') => 1000.0,
        Some('k') => 0.001,
        Some('t') => 1_000_000.0,
        _ => return None,
    };
    Some(n * mult)
}

/// The shortest path (fewest links) from one device to another avoiding the lines in `avoid`: (from, to, line) per hop.
fn shortest(net: &Net, from: usize, to: usize, avoid: &HashSet<usize>) -> Option<Vec<(usize, usize, usize)>> {
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); net.devices.len()];
    for (i, e) in net.edges.iter().enumerate() {
        if avoid.contains(&i) {
            continue;
        }
        adj[e.a].push((e.b, i));
        adj[e.b].push((e.a, i));
    }
    let mut prev: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut seen = vec![false; net.devices.len()];
    seen[from] = true;
    let mut queue = VecDeque::from([from]);
    while let Some(x) = queue.pop_front() {
        if x == to {
            break;
        }
        for &(y, line) in &adj[x] {
            if !seen[y] {
                seen[y] = true;
                prev.insert(y, (x, line));
                queue.push_back(y);
            }
        }
    }
    if from != to && !prev.contains_key(&to) {
        return None;
    }
    let mut path = Vec::new();
    let mut at = to;
    while at != from {
        let (p, line) = prev[&at];
        path.push((p, at, line));
        at = p;
    }
    path.reverse();
    Some(path)
}

/// The path between two devices, or None if there is none. `multi` puts the page name in front of each hop.
/// Most other paths offered next to the main one.
pub const MAX_ALTERNATES: usize = 3;

/// The colours of the other paths (orange, purple, teal), on the drawing and on the path page.
pub const ALT_COLOURS: [Color32; 3] = [Color32::from_rgb(0xE6, 0x7E, 0x22), Color32::from_rgb(0x8E, 0x44, 0xAD), Color32::from_rgb(0x16, 0xA0, 0x85)];
pub const ALT_COLOUR_NAMES: [&str; 3] = ["orange", "purple", "teal"];

fn route_of(net: &Net, doc: &Document, from: usize, path: &[(usize, usize, usize)], multi: bool) -> Route {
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
pub fn trace_path_with(net: &Net, doc: &Document, from: usize, to: usize, multi: bool, logic: Logic) -> Option<Trace> {
    let (path, how, blocked) = match logic {
        Logic::Shortest => (shortest(net, from, to, &HashSet::new())?, String::new(), Vec::new()),
        Logic::SpanningTree => {
            shortest(net, from, to, &HashSet::new())?;
            let tree = spanning_tree(net, doc, from);
            let path = tree_path(net, &tree.parent_edge, from, to)?;
            let blocked = tree.blocked.iter().map(|l| (net.edges[*l].page, net.edges[*l].conn)).collect();
            (path, tree.note(net), blocked)
        }
    };
    let main = route_of(net, doc, from, &path, multi);
    let mut avoid: HashSet<usize> = path.iter().map(|(_, _, l)| *l).collect();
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
    fn note(&self, net: &Net) -> String {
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
fn stp_priority(net: &Net, doc: &Document, d: usize) -> Option<u32> {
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

const STP_LABELS: [&str; 4] = ["stp priority", "bridge priority", "spanning tree priority", "stp"];

/// The STP priority field of a shape, if it has one.
fn stp_field(s: &Shape) -> Option<usize> {
    s.data.iter().position(|f| STP_LABELS.contains(&f.label.to_lowercase().as_str()))
}

fn field_priority(f: &DataField) -> Option<u32> {
    let digits: String = f.value.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().map(|v| v.min(65535))
}

/// The root bridge priority Set as spanning tree root writes (the lowest a switch is normally given), and where a rival is moved to.
const ROOT_PRIORITY: u32 = 4096;
const RIVAL_PRIORITY: u32 = 8192;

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
pub fn spanning_tree(net: &Net, doc: &Document, start: usize) -> SpanTree {
    let n = net.devices.len();
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (i, e) in net.edges.iter().enumerate() {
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
    let blocked = (0..net.edges.len()).filter(|l| in_part[net.edges[*l].a] && !used.contains(l)).collect();
    SpanTree { root, explicit: explicit_root.is_some(), parent_edge, blocked }
}

/// The path between two devices along the tree: up from each to where the two meet.
fn tree_path(net: &Net, parent_edge: &[Option<usize>], from: usize, to: usize) -> Option<Vec<(usize, usize, usize)>> {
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

fn mbps_text(v: f64) -> String {
    if v >= 1000.0 { format!("{} Gbit/s", (v / 1000.0 * 100.0).round() / 100.0) } else { format!("{} Mbit/s", (v * 100.0).round() / 100.0) }
}

/// Run one analysis so that, if it ever fails on some odd drawing, the person gets a message and keeps their work instead of the program closing.
fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// The numbered hops of a path as buttons; clicking one sets `pick` to the device it leaves.
fn hop_list(ui: &mut egui::Ui, hops: &[Hop], pick: &mut Option<Spot>) {
    for (i, h) in hops.iter().enumerate() {
        if ui.add(egui::Button::new(RichText::new(format!("{}.  {}", i + 1, h.text))).frame(false)).clicked() {
            *pick = Some(h.spot);
        }
    }
}

const CHECK_FAILED: &str = "The network check could not finish on this drawing (your drawing is untouched)";

impl App {
    /// The network to examine: every page when the window says so (and there are several), else the page on screen.
    fn net_for_check(&self) -> Net {
        Net::build(&self.doc, if self.netcheck.all_pages && self.doc.pages.len() > 1 { None } else { Some(self.page) })
    }

    fn multi_page(&self) -> bool {
        self.netcheck.all_pages && self.doc.pages.len() > 1
    }

    fn scope_note(&self, net: &Net) -> String {
        let scope = if self.multi_page() { format!("all {} pages", self.doc.pages.len()) } else { "this page".to_string() };
        let mut s = format!("Looking across {scope}: {} devices, {} links.", net.device_count(), net.line_count());
        if self.multi_page() && !net.shared.is_empty() {
            let list: Vec<&str> = net.shared.iter().take(8).map(String::as_str).collect();
            s += &format!(" Drawn on more than one page and treated as the same device: {}{}.", list.join(", "), if net.shared.len() > 8 { ", ..." } else { "" });
        }
        s
    }

    /// Right-click > Set as spanning tree root: this device gets STP priority 4096 wherever it is drawn (a device on several pages is one
    /// device), and any other device with a priority that low is moved to 8192 so this one wins.
    pub fn set_stp_root(&mut self, id: u64) {
        let Some(me) = self.cur().shape(id).map(|s| identity(self.page, s)) else { return };
        self.checkpoint();
        let name = self.cur().shape(id).map(name_of).unwrap_or_default();
        for (pi, p) in self.doc.pages.iter_mut().enumerate() {
            for s in p.shapes.iter_mut().filter(|s| is_device(s)) {
                let mine = identity(pi, s) == me;
                match stp_field(s) {
                    Some(i) if mine => s.data[i].value = ROOT_PRIORITY.to_string(),
                    None if mine => s.data.push(DataField { label: "STP priority".into(), value: ROOT_PRIORITY.to_string() }),
                    Some(i) if field_priority(&s.data[i]).is_some_and(|v| v <= ROOT_PRIORITY) => s.data[i].value = RIVAL_PRIORITY.to_string(),
                    _ => {}
                }
            }
        }
        self.status = format!("{name} is now the spanning tree root (STP priority {ROOT_PRIORITY}); Trace Path with spanning-tree logic uses it");
    }

    pub fn has_stp_priority(&self, id: u64) -> bool {
        self.cur().shape(id).is_some_and(|s| stp_field(s).is_some())
    }

    /// Right-click > Clear spanning tree priority: the field goes from this device wherever it is drawn.
    pub fn clear_stp_priority(&mut self, id: u64) {
        let Some(me) = self.cur().shape(id).map(|s| identity(self.page, s)) else { return };
        self.checkpoint();
        for (pi, p) in self.doc.pages.iter_mut().enumerate() {
            for s in p.shapes.iter_mut().filter(|s| is_device(s) && identity(pi, s) == me) {
                s.data.retain(|f| !STP_LABELS.contains(&f.label.to_lowercase().as_str()));
            }
        }
        self.status = "Spanning tree priority cleared: the root is guessed again".into();
    }

    /// Network tab > Find Weak Points.
    pub fn find_weak_points(&mut self) {
        let net = self.net_for_check();
        let page = self.page;
        let Some((findings, more)) = guarded(|| weak_findings(&net, page)) else {
            self.status = CHECK_FAILED.into();
            return;
        };
        let note = self.scope_note(&net);
        self.status = if findings.is_empty() { "Network checks: no weak points found".into() } else { format!("Network checks: {} finding{}", findings.len() + more, if findings.len() + more == 1 { "" } else { "s" }) };
        let (all, open) = (self.netcheck.all_pages, true);
        self.netcheck = NetCheckState { open, title: "Weak Points".into(), findings, more, trace: None, note, all_pages: all, last: Some(Action::Weak), roots: Vec::new(), root: None };
    }

    /// Network tab > Trace Path: with two devices selected (their places on the page on screen).
    pub fn trace_selected_path(&mut self) {
        let ids = self.selected_shapes();
        match ids.len() {
            // Nothing or one device chosen yet: ask for the clicks instead of doing nothing.
            0 => {
                self.net_pick = Some(Pick::TraceFirst);
                self.selection.clear();
                return;
            }
            1 => {
                self.net_pick = Some(Pick::TraceSecond(Spot { page: self.page, shape: ids[0] }));
                self.selection.clear();
                return;
            }
            2 => {}
            _ => {
                self.status = "Select just two devices to trace the path between them (or select none and click them one after the other)".into();
                return;
            }
        }
        self.net_pick = None;
        let (a, b) = (Spot { page: self.page, shape: ids[0] }, Spot { page: self.page, shape: ids[1] });
        self.run_trace(a, b);
    }

    /// Trace between two devices (their places), as the window and the Trace Path button do.
    #[cfg(test)]
    pub fn run_trace_between(&mut self, a: Spot, b: Spot) {
        self.run_trace(a, b);
    }

    fn run_trace(&mut self, a: Spot, b: Spot) {
        let net = self.net_for_check();
        let all = self.netcheck.all_pages;
        let resolve = |s: Spot| self.doc.pages.get(s.page).and_then(|p| p.shape(s.shape)).map(|sh| (net.find(s.page, sh), name_of(sh)));
        let (Some((da, na)), Some((db, nb))) = (resolve(a), resolve(b)) else { return };
        let title = format!("Path from {na} to {nb}");
        let note = self.scope_note(&net);
        let multi = self.multi_page();
        let logic = self.net_logic;
        let result = match (da, db) {
            (Some(x), Some(y)) => match guarded(|| trace_path_with(&net, &self.doc, x, y, multi, logic)) {
                Some(r) => r,
                None => {
                    self.status = CHECK_FAILED.into();
                    return;
                }
            },
            _ => None,
        };
        match result {
            Some(t) => {
                self.status = format!("{} hop{}{}", t.hops.len(), if t.hops.len() == 1 { "" } else { "s" }, if t.redundant { ", with a second path available" } else { ", no second path" });
                let note = if t.pages.len() > 1 { format!("{note} This path runs over {} pages.", t.pages.len()) } else { note };
                self.netcheck = NetCheckState { open: true, title, findings: Vec::new(), more: 0, trace: Some(t), note, all_pages: all, last: Some(Action::Trace(a, b)), roots: Vec::new(), root: None };
            }
            None => {
                self.status = "No path: those two devices are not connected".into();
                let hint = if !all && self.doc.pages.len() > 1 { " Try \"Look across all pages\": they may be joined through another page." } else { "" };
                self.netcheck = NetCheckState { open: true, title, findings: Vec::new(), more: 0, trace: None, note: format!("{note} There is no path of lines between these two devices.{hint}"), all_pages: all, last: Some(Action::Trace(a, b)), roots: Vec::new(), root: None };
            }
        }
    }

    /// Network tab > Failure Test: with one device or one line selected, what loses its way to the chosen root if it fails.
    pub fn failure_test_selected(&mut self) {
        let device = self.selected_shapes().first().map(|s| Spot { page: self.page, shape: *s });
        let conn = self.selected_conns().first().map(|c| (self.page, *c));
        if device.is_none() && conn.is_none() {
            self.net_pick = Some(Pick::FailDevice);
            return;
        }
        self.net_pick = None;
        self.run_failure(device.filter(|_| conn.is_none()), conn, None);
    }

    fn run_failure(&mut self, device: Option<Spot>, conn: Option<(usize, u64)>, root_name: Option<String>) {
        let net = self.net_for_check();
        let all = self.netcheck.all_pages;
        let failed_dev = device.and_then(|s| self.doc.pages.get(s.page).and_then(|p| p.shape(s.shape)).and_then(|sh| net.find(s.page, sh).map(|d| (d, name_of(sh)))));
        let failed_line = conn.and_then(|(p, id)| net.edges.iter().position(|e| e.page == p && e.conn == id));
        if failed_dev.is_none() && failed_line.is_none() {
            self.status = "That device or line has no connections to test".into();
            return;
        }
        let root = root_name.as_ref().and_then(|n| net.devices.iter().position(|d| &d.name == n)).or_else(|| guess_root(&net));
        let Some(root) = root else { return };
        let roots: Vec<String> = net.devices.iter().map(|d| d.name.clone()).collect();
        let what = failed_dev.as_ref().map(|(_, n)| n.clone()).unwrap_or_else(|| failed_line.map(|i| format!("the link {} \u{2013} {}", net.name(net.edges[i].a), net.name(net.edges[i].b))).unwrap_or_default());
        let page = self.page;
        let Some(findings) = (if failed_dev.as_ref().is_some_and(|(d, _)| *d == root) { Some(Vec::new()) } else { guarded(|| failure_test(&net, root, failed_dev.as_ref().map(|(d, _)| *d), failed_line, page)) }) else {
            self.status = CHECK_FAILED.into();
            return;
        };
        let note = format!("{} If {what} fails, these devices lose their way to {}.", self.scope_note(&net), net.name(root));
        self.status = if findings.is_empty() { format!("Failure test: nothing loses {}", net.name(root)) } else { format!("Failure test: {} device{} lose{} the way to {}", findings.len(), if findings.len() == 1 { "" } else { "s" }, if findings.len() == 1 { "s" } else { "" }, net.name(root)) };
        let root_name = net.name(root).to_string();
        self.netcheck = NetCheckState { open: true, title: format!("If {what} fails"), findings, more: 0, trace: None, note, all_pages: all, last: Some(Action::Fail { device, conn, root: Some(root_name.clone()) }), roots, root: Some(root_name) };
    }

    /// While a Trace Path or Failure Test waits for clicks: show what to click in a banner over the drawing, take the device the person
    /// clicks, and finish the job once it has what it needs. Esc or Cancel stops waiting.
    pub fn net_pick_step(&mut self, ctx: &egui::Context) {
        let Some(pick) = self.net_pick else { return };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.net_pick = None;
            self.status = "Cancelled".into();
            return;
        }
        let first = match pick {
            Pick::TraceSecond(a) => Some(a),
            _ => None,
        };
        // A click that selects one device on the page on screen.
        let ids = self.selected_shapes();
        if let [id] = ids[..] {
            let here = Spot { page: self.page, shape: id };
            let is_device = {
                let net = self.net_for_check();
                self.cur().shape(id).is_some_and(|s| net.find(self.page, s).is_some())
            };
            if !is_device {
                self.status = "That is not a device with a line to it: click one that is".into();
            } else if first != Some(here) {
                match pick {
                    Pick::TraceFirst => {
                        self.net_pick = Some(Pick::TraceSecond(here));
                        self.selection.clear();
                    }
                    Pick::TraceSecond(a) => {
                        self.net_pick = None;
                        self.run_trace(a, here);
                    }
                    Pick::FailDevice => {
                        self.net_pick = None;
                        self.run_failure(Some(here), None, None);
                    }
                }
            }
        }
        if self.net_pick.is_none() {
            return;
        }
        let text = match self.net_pick {
            Some(Pick::TraceFirst) => "Trace Path: click the first device".to_string(),
            Some(Pick::TraceSecond(a)) => {
                let name = self.doc.pages.get(a.page).and_then(|p| p.shape(a.shape)).map(name_of).unwrap_or_default();
                format!("Trace Path: now click the second device (the path starts at {name})")
            }
            _ => "Failure Test: click the device that fails".to_string(),
        };
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("net-pick-banner")).order(egui::Order::Foreground).anchor(Align2::CENTER_TOP, egui::vec2(0.0, 150.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(Color32::from_rgb(0xE8, 0xF1, 0xFB)).stroke(Stroke::new(1.5, Color32::from_rgb(0x1F, 0x6F, 0xD1))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(text).strong().color(Color32::from_rgb(0x12, 0x3F, 0x7A)));
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        });
        if cancel {
            self.net_pick = None;
            self.status = "Cancelled".into();
        }
        ctx.request_repaint();
    }

    fn rerun_netcheck(&mut self) {
        match self.netcheck.last.clone() {
            Some(Action::Weak) => self.find_weak_points(),
            Some(Action::Trace(a, b)) => self.run_trace(a, b),
            Some(Action::Fail { device, conn, root }) => self.run_failure(device, conn, root),
            None => {}
        }
    }

    /// Red outlines on the weak devices and an amber line colour on weak links, or the traced path in green, while the window is open.
    /// (Only what is on the page on screen.)
    pub fn draw_netcheck_marks(&self, painter: &egui::Painter, view: &crate::render::View) {
        if !self.netcheck.open {
            return;
        }
        let page = self.cur();
        let here = self.page;
        for f in &self.netcheck.findings {
            let (colour, width) = match f.kind {
                Kind::DeviceCutsOff | Kind::Isolated | Kind::LosesRoot => (Color32::from_rgb(0xD9, 0x3B, 0x3B), 2.5),
                Kind::PortTwice => (Color32::from_rgb(0xE0, 0x9A, 0x1B), 2.5),
                Kind::LinkCutsOff => (Color32::from_rgb(0xE0, 0x9A, 0x1B), 4.0),
            };
            if f.kind == Kind::LinkCutsOff {
                if let Some(c) = f.conn.filter(|(p, _)| *p == here).and_then(|(_, id)| page.connector(id)) {
                    let pts: Vec<_> = page.connector_path(c).into_iter().map(|p| view.to_screen(p)).collect();
                    painter.add(egui::epaint::PathShape::line(pts, Stroke::new(width, colour)));
                }
            } else if f.spot.page == here
                && let Some(s) = page.shape(f.spot.shape)
            {
                painter.rect_stroke(view.rect_to_screen(s.bounds()).expand(4.0), 4.0, Stroke::new(width, colour), egui::StrokeKind::Outside);
            }
        }
        if let Some(t) = &self.netcheck.trace {
            // Links the spanning tree blocks: grey.
            for (_, id) in t.blocked.iter().filter(|(p, _)| *p == here) {
                if let Some(c) = page.connector(*id) {
                    let pts: Vec<_> = page.connector_path(c).into_iter().map(|p| view.to_screen(p)).collect();
                    painter.add(egui::epaint::PathShape::line(pts, Stroke::new(3.0, Color32::from_gray(150))));
                }
            }
            // The other paths, each in its own colour, under the main one.
            if self.net_show_alts {
                for (k, alt) in t.alternates.iter().enumerate() {
                    let col = ALT_COLOURS[k % ALT_COLOURS.len()];
                    for h in alt.hops.iter().filter(|h| h.conn.0 == here) {
                        let Some(c) = page.connector(h.conn.1) else { continue };
                        let pts: Vec<_> = page.connector_path(c).into_iter().map(|p| view.to_screen(p)).collect();
                        painter.add(egui::epaint::PathShape::line(pts, Stroke::new(3.5, col)));
                    }
                }
            }
            let green = Color32::from_rgb(0x2E, 0x9E, 0x5B);
            for h in t.hops.iter().filter(|h| h.conn.0 == here) {
                let Some(c) = page.connector(h.conn.1) else { continue };
                let pts: Vec<_> = page.connector_path(c).into_iter().map(|p| view.to_screen(p)).collect();
                painter.add(egui::epaint::PathShape::line(pts, Stroke::new(4.5, green)));
                for id in [c.from.glued_shape(), c.to.glued_shape()].into_iter().flatten() {
                    if let Some(s) = page.shape(id) {
                        painter.rect_stroke(view.rect_to_screen(s.bounds()).expand(3.0), 4.0, Stroke::new(2.5, green), egui::StrokeKind::Outside);
                    }
                }
            }
        }
    }

    pub fn netcheck_window(&mut self, ctx: &egui::Context) {
        if !self.netcheck.open {
            return;
        }
        let mut open = true;
        let mut pick: Option<Spot> = None;
        let mut rerun = false;
        let mut make_page = false;
        let title = format!("Network Checks \u{2014} {}", self.netcheck.title);
        let multi_possible = self.doc.pages.len() > 1;
        egui::Window::new(title).open(&mut open).resizable(true).default_width(540.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            if multi_possible && ui.checkbox(&mut self.netcheck.all_pages, "Look across all pages (a device on two pages is the same device)").changed() {
                rerun = true;
            }
            if !self.netcheck.note.is_empty() {
                ui.label(RichText::new(&self.netcheck.note).size(11.0).color(Color32::from_gray(100)));
            }
            if matches!(self.netcheck.last, Some(Action::Trace(..))) {
                let before = self.net_logic;
                ui.horizontal(|ui| {
                    ui.label("Path logic:");
                    egui::ComboBox::from_id_salt("netlogic")
                        .selected_text(if self.net_logic == Logic::Shortest { "Shortest (fewest links)" } else { "Spanning tree (flat VLAN)" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.net_logic, Logic::Shortest, "Shortest (fewest links)").on_hover_text("The path with the fewest links, whatever the switches would really do");
                            ui.selectable_value(&mut self.net_logic, Logic::SpanningTree, "Spanning tree (flat VLAN)").on_hover_text("What a flat layer-2 network really does: the switches elect a root bridge and block every link the tree doesn't need, so traffic only follows the tree");
                        });
                });
                if self.net_logic != before {
                    rerun = true;
                }
            }
            if !self.netcheck.roots.is_empty() {
                let before = self.netcheck.root.clone();
                ui.horizontal(|ui| {
                    ui.label("Keep reaching:");
                    egui::ComboBox::from_id_salt("netroot").selected_text(self.netcheck.root.clone().unwrap_or_default()).show_ui(ui, |ui| {
                        for r in self.netcheck.roots.clone() {
                            ui.selectable_value(&mut self.netcheck.root, Some(r.clone()), r);
                        }
                    });
                });
                if self.netcheck.root != before {
                    if let Some(Action::Fail { device, conn, .. }) = self.netcheck.last.clone() {
                        self.netcheck.last = Some(Action::Fail { device, conn, root: self.netcheck.root.clone() });
                    }
                    rerun = true;
                }
            }
            if let Some(t) = &self.netcheck.trace {
                let alts = self.net_show_alts && !t.alternates.is_empty();
                if !t.how.is_empty() {
                    ui.label(RichText::new(&t.how).size(11.0).color(Color32::from_gray(100)));
                }
                // A long path (or several) scrolls inside the window instead of making it taller than the screen.
                egui::ScrollArea::vertical().id_salt("trace-hops").max_height(300.0).auto_shrink([true, true]).show(ui, |ui| {
                    if alts {
                        ui.label(RichText::new(format!("Main path ({} hop{})", t.hops.len(), if t.hops.len() == 1 { "" } else { "s" })).strong().color(Color32::from_rgb(0x2E, 0x9E, 0x5B)));
                    }
                    hop_list(ui, &t.hops, &mut pick);
                    if alts {
                        for (k, alt) in t.alternates.iter().enumerate() {
                            ui.add_space(4.0);
                            let name = if self.net_logic == Logic::SpanningTree { "Backup path" } else { "Other path" };
                            ui.label(RichText::new(format!("{name} {} ({} hop{}, {} lines on the drawing)", k + 1, alt.hops.len(), if alt.hops.len() == 1 { "" } else { "s" }, ALT_COLOUR_NAMES[k % ALT_COLOUR_NAMES.len()])).strong().color(ALT_COLOURS[k % ALT_COLOURS.len()]));
                            hop_list(ui, &alt.hops, &mut pick);
                        }
                    }

                });
                ui.add_space(4.0);
                if let Some(s) = t.slowest_mbps {
                    ui.label(format!("Slowest link on the main path: {}", mbps_text(s)));
                }
                if !t.alternates.is_empty() {
                    ui.checkbox(&mut self.net_show_alts, format!("Also show the other paths ({} found, none sharing a link with the one above it)", t.alternates.len()));
                }
                if ui.button("Draw this path on a new page").on_hover_text("Makes a new page with just the devices on this path (and the other paths, if shown), joined in order, with these hop-by-hop details underneath").clicked() {
                    make_page = true;
                }
                if t.redundant {
                    ui.label(RichText::new("\u{2713} A second path exists that shares no link with this one.").color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
                } else {
                    ui.label(RichText::new("No second path: losing any link on this one cuts the two devices apart.").color(Color32::from_rgb(0xC6, 0x28, 0x28)));
                }
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Weak)) {
                ui.label(RichText::new("\u{2713} No weak points found.").color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Fail { .. })) {
                ui.label(RichText::new("\u{2713} Everything still reaches the root.").color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            }
            egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                for f in &self.netcheck.findings {
                    let colour = match f.kind {
                        Kind::DeviceCutsOff | Kind::Isolated | Kind::LosesRoot => Color32::from_rgb(0xC6, 0x28, 0x28),
                        Kind::LinkCutsOff | Kind::PortTwice => Color32::from_rgb(0xB2, 0x6A, 0x00),
                    };
                    if ui.add(egui::Button::new(RichText::new(&f.text).color(colour)).frame(false)).clicked() {
                        pick = Some(f.spot);
                    }
                }
                if self.netcheck.more > 0 {
                    ui.label(format!("... and {} more", self.netcheck.more));
                }
            });
        });
        if let Some(s) = pick
            && s.page < self.doc.pages.len()
            && self.doc.pages[s.page].shape(s.shape).is_some()
        {
            self.switch_page(s.page);
            self.selection = vec![Sel::Shape(s.shape)];
        }
        self.netcheck.open = open;
        if make_page {
            self.generate_path_page();
        }
        if rerun {
            self.rerun_netcheck();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    /// A page of devices by name, and lines as (a, port at a, b, port at b, speed).
    fn page(devices: &[&str], links: &[(&str, &str, &str, &str, &str)]) -> Page {
        let mut p = Page::new("n".to_string());
        for (i, d) in devices.iter().enumerate() {
            let mut s = Shape::new(i as u64 + 1, ShapeKind::Switch, pos2(100.0 * i as f32, 100.0));
            s.text = (*d).into();
            p.shapes.push(s);
        }
        let id = |p: &Page, n: &str| p.shapes.iter().find(|s| s.text == n).unwrap().id;
        let mut conns = Vec::new();
        for (k, (a, pa, b, pb, speed)) in links.iter().enumerate() {
            let mut c = Connector::new(100 + k as u64, End::Shape { shape: id(&p, a) }, End::Shape { shape: id(&p, b) }, Routing::Straight);
            c.start_label = (*pa).into();
            c.end_label = (*pb).into();
            if !speed.is_empty() {
                c.data.push(DataField { label: "Speed".into(), value: (*speed).into() });
            }
            conns.push(c);
        }
        p.connectors = conns;
        p
    }

    fn doc_of(pages: Vec<Page>) -> Document {
        let mut d = Document::blank();
        d.pages = pages;
        d
    }

    fn one(p: Page) -> (Document, Net) {
        let d = doc_of(vec![p]);
        let n = Net::build(&d, None);
        (d, n)
    }

    fn texts(f: &[Finding]) -> Vec<&str> {
        f.iter().map(|x| x.text.as_str()).collect()
    }

    #[test]
    fn single_points_of_failure_are_found_and_redundant_designs_are_clean() {
        let (_, good) = one(page(&["core1", "core2", "acc1", "acc2"], &[("core1", "", "core2", "", ""), ("core1", "", "acc1", "", ""), ("core2", "", "acc1", "", ""), ("core1", "", "acc2", "", ""), ("core2", "", "acc2", "", "")]));
        let (f, more) = weak_findings(&good, 0);
        assert!(f.is_empty() && more == 0, "{:?}", texts(&f));
        let (_, bad) = one(page(&["core1", "core2", "acc1", "acc2", "lonely"], &[("core1", "", "core2", "", ""), ("core1", "", "acc1", "", ""), ("core2", "", "acc1", "", ""), ("core1", "", "acc2", "", ""), ("core2", "", "acc2", "", ""), ("core1", "", "lonely", "", "")]));
        let (f, _) = weak_findings(&bad, 0);
        let t = texts(&f);
        assert!(t.iter().any(|x| x.contains("If core1 fails, 1 device is cut off")), "{t:?}");
        assert!(t.iter().any(|x| x.contains("only link between core1 and lonely")), "{t:?}");
        assert!(!t.iter().any(|x| x.contains("If core2 fails") || x.contains("If acc1 fails")), "{t:?}");
        // A chain of 2,000: the middle devices and the links are all weak; the list is capped and the rest counted; no stack overflow.
        let names: Vec<String> = (0..2000).map(|i| format!("n{i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let links: Vec<(&str, &str, &str, &str, &str)> = (0..1999).map(|i| (refs[i], "", refs[i + 1], "", "")).collect();
        let chain = doc_of(vec![page(&refs, &links)]);
        let (found, more) = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || weak_findings(&Net::build(&chain, None), 0)).unwrap().join().expect("a long chain overflowed the stack");
        assert_eq!(found.len() + more, 1998 + 1999);
        assert_eq!(found.len(), MAX_ITEMS);
    }

    #[test]
    fn a_ring_has_no_weak_points_and_a_parallel_pair_of_links_is_not_a_bridge() {
        let (_, ring) = one(page(&["a", "b", "c", "d"], &[("a", "", "b", "", ""), ("b", "", "c", "", ""), ("c", "", "d", "", ""), ("d", "", "a", "", "")]));
        assert!(weak_findings(&ring, 0).0.is_empty());
        let (_, dual) = one(page(&["a", "b"], &[("a", "", "b", "", ""), ("a", "", "b", "", "")]));
        assert!(weak_findings(&dual, 0).0.is_empty(), "two links between the same pair: losing one is survivable");
        let (_, single) = one(page(&["a", "b"], &[("a", "", "b", "", "")]));
        assert!(texts(&weak_findings(&single, 0).0).iter().any(|t| t.contains("only link between a and b")));
    }

    #[test]
    fn an_island_and_a_port_used_twice_are_reported() {
        let (_, n) = one(page(&["a", "b", "c", "d", "e"], &[("a", "Gi1/0/1", "b", "Gi1/0/1", ""), ("a", " gi1/0/1 ", "c", "Gi1/0/2", ""), ("d", "Te1", "e", "Te1", "")]));
        let (f, _) = weak_findings(&n, 0);
        let t = texts(&f);
        assert!(t.iter().any(|x| x.contains("a uses port") && x.contains("2 links")), "{t:?}");
        assert!(t.iter().any(|x| x.contains("not connected to the main network")), "{t:?}");
    }

    #[test]
    fn a_path_lists_its_hops_ports_speeds_and_whether_it_has_a_backup() {
        let (d, n) = one(page(&["pc", "acc", "core", "dc"], &[("pc", "eth0", "acc", "Gi1/0/5", "1G"), ("acc", "Te1/1/1", "core", "Te1/0/1", "10G"), ("acc", "Te1/1/2", "core", "Te1/0/2", "10G"), ("core", "Te1/0/9", "dc", "eth1", "100M")]));
        let dev = |name: &str| n.index[name];
        let t = trace_path(&n, &d, dev("pc"), dev("dc"), false).unwrap();
        assert_eq!(t.hops.len(), 3);
        assert!(t.hops[0].text.contains("pc") && t.hops[0].text.contains("eth0 \u{2192} Gi1/0/5") && t.hops[0].text.contains("1G"), "{}", t.hops[0].text);
        assert_eq!(t.slowest_mbps, Some(100.0));
        assert!(!t.redundant);
        assert!(trace_path(&n, &d, dev("acc"), dev("core"), false).unwrap().redundant, "two parallel uplinks");
        assert_eq!(trace_path(&n, &d, dev("core"), dev("core"), false).map(|t| t.hops.len()), Some(0));
        let (_, empty) = one(page(&["x", "y"], &[]));
        assert_eq!(empty.device_count(), 0, "devices with no lines are not part of the network");
    }

    #[test]
    fn a_path_runs_across_pages_through_a_device_drawn_on_both() {
        // Page 1: the core and two distribution switches. Page 2: one distribution switch and the access switches below it.
        let p1 = page(&["core", "dist1", "dist2"], &[("core", "Te1/0/1", "dist1", "Te1/0/1", "10G"), ("core", "Te1/0/2", "dist2", "Te1/0/1", "10G")]);
        let p2 = page(&["Dist1", "acc1", "acc2"], &[("Dist1", "Gi1/0/1", "acc1", "Gi1/0/48", "1G"), ("Dist1", "Gi1/0/2", "acc2", "Gi1/0/48", "1G")]);
        let doc = doc_of(vec![p1, p2]);
        let all = Net::build(&doc, None);
        assert_eq!(all.shared, vec!["dist1".to_string()]);
        assert_eq!(all.device_count(), 5, "dist1 is one device though drawn twice (case ignored)");
        let (acc1, core) = (all.index["acc1"], all.index["core"]);
        let t = trace_path(&all, &doc, acc1, core, true).expect("acc1 reaches the core through the other page");
        assert_eq!(t.hops.len(), 2);
        assert_eq!(t.pages, vec![1, 0], "the path runs from page 2 onto page 1");
        assert!(t.hops[0].text.starts_with("[n] ") && t.hops[0].text.contains("acc1"), "{}", t.hops[0].text);
        assert_eq!(t.slowest_mbps, Some(1000.0));
        assert!(!t.redundant);
        // Looking at page 2 alone, the core is not even there.
        let here = Net::build(&doc, Some(1));
        assert!(!here.index.contains_key("core"));
        // Weak points across both pages: dist1 is the single way to the access switches, and the link from the core to it is a bridge.
        let (f, _) = weak_findings(&all, 0);
        let t2 = texts(&f);
        assert!(t2.iter().any(|x| x.contains("If dist1 fails, 2 devices are cut off")), "{t2:?}");
        // Going to a finding goes to the page where the device is drawn.
        let finding = f.iter().find(|x| x.text.contains("If dist1 fails")).unwrap();
        assert!(doc.pages[finding.spot.page].shape(finding.spot.shape).is_some());
    }

    #[test]
    fn a_line_drawn_on_two_pages_counts_once_but_parallel_lines_on_one_page_do_not_merge() {
        let p1 = page(&["core", "dist1"], &[("core", "Te1", "dist1", "Te1", ""), ("core", "Te2", "dist1", "Te2", "")]);
        let p2 = page(&["core", "dist1", "acc"], &[("core", "te1", "dist1", " TE1 ", ""), ("dist1", "Gi1", "acc", "Gi48", "")]);
        let net = Net::build(&doc_of(vec![p1, p2]), None);
        assert_eq!(net.line_count(), 3, "two uplinks and the access link: the repeated core to dist1 line is the same line");
        // A port name used twice is not invented by the repeated line.
        assert!(weak_findings(&net, 0).0.iter().all(|f| f.kind != Kind::PortTwice));
        // Hostname data beats the label: two shapes labelled differently are one device.
        let mut q1 = page(&["router-A", "x"], &[("router-A", "", "x", "", "")]);
        q1.shapes[0].data.push(DataField { label: "Hostname".into(), value: "R1".into() });
        let mut q2 = page(&["the router", "y"], &[("the router", "", "y", "", "")]);
        q2.shapes[0].data.push(DataField { label: "Hostname".into(), value: "r1".into() });
        let net = Net::build(&doc_of(vec![q1, q2]), None);
        assert_eq!(net.device_count(), 3);
    }

    #[test]
    fn generated_and_background_pages_are_left_out_of_the_whole_drawing_view() {
        let p1 = page(&["a", "b"], &[("a", "", "b", "", "")]);
        let mut generated = page(&["a", "z"], &[("a", "", "z", "", "")]);
        generated.generated = Some(crate::vlanview::GeneratedView { kind: "vlan".into(), source: "x".into() });
        let mut bg = page(&["a", "w"], &[("a", "", "w", "", "")]);
        bg.is_background = true;
        let net = Net::build(&doc_of(vec![p1, generated, bg]), None);
        assert_eq!(net.device_count(), 2);
    }

    #[test]
    fn a_failure_test_lists_who_loses_the_way_to_the_root_and_the_root_is_guessed() {
        let (_, n) = one(page(&["internet", "core", "dist1", "dist2", "acc1", "acc2"], &[("internet", "", "core", "", ""), ("core", "", "dist1", "", ""), ("core", "", "dist2", "", ""), ("dist1", "", "acc1", "", ""), ("dist1", "", "acc2", "", ""), ("dist2", "", "acc2", "", "")]));
        let root = guess_root(&n).unwrap();
        assert_eq!(n.name(root), "internet");
        let f = failure_test(&n, root, Some(n.index["dist1"]), None, 0);
        assert_eq!(texts(&f), vec!["acc1 loses its way to internet"], "acc2 still has dist2");
        let f = failure_test(&n, root, Some(n.index["core"]), None, 0);
        assert_eq!(f.len(), 4, "the failed device itself is not listed; the four below it are");
        // A line instead of a device.
        let i = n.edges.iter().position(|e| n.name(e.a) == "internet").unwrap();
        assert_eq!(failure_test(&n, root, None, Some(i), 0).len(), 5);
        // No lines named like a root: the busiest device is the guess.
        let (_, m) = one(page(&["a", "b", "c"], &[("a", "", "b", "", ""), ("b", "", "c", "", "")]));
        assert_eq!(m.name(guess_root(&m).unwrap()), "b");
    }

    #[test]
    fn speeds_in_the_ways_people_write_them() {
        for (t, v) in [("1G", 1000.0), ("10g", 10_000.0), ("100M", 100.0), ("1000", 1000.0), ("1 Gbps", 1000.0), ("10 Gb/s", 10_000.0), ("2.5G", 2500.0), ("400G", 400_000.0), ("1T", 1_000_000.0)] {
            assert_eq!(parse_mbps(t), Some(v), "{t}");
        }
        for bad in ["", "fast", "-5", "0", "G", "NaN", "inf", "10 parsecs"] {
            assert_eq!(parse_mbps(bad), None, "{bad}");
        }
    }

    #[test]
    fn spanning_tree_blocks_one_link_of_a_ring_and_the_path_goes_the_long_way_round() {
        use super::*;
        assert!(stp_cost(Some(10_000.0)) < stp_cost(Some(1_000.0)) && stp_cost(Some(1_000.0)) < stp_cost(Some(100.0)));
        assert_eq!(stp_cost(None), stp_cost(Some(1_000.0)));
        let doc = doc_of(vec![page(&["core", "s1", "s2", "s3"], &[("core", "", "s1", "", ""), ("s1", "", "s2", "", ""), ("s2", "", "s3", "", ""), ("s3", "", "core", "", "")])]);
        let net = Net::build(&doc, Some(0));
        let (s2, s3) = (net.find_by_name("s2").unwrap(), net.find_by_name("s3").unwrap());
        let shortest = trace_path_with(&net, &doc, s2, s3, false, Logic::Shortest).unwrap();
        assert_eq!(shortest.hops.len(), 1);
        let tree = trace_path_with(&net, &doc, s2, s3, false, Logic::SpanningTree).unwrap();
        assert_eq!(tree.hops.len(), 3, "s2 to s1 to core to s3: {:?}", tree.hops);
        assert_eq!(tree.blocked.len(), 1, "one link of a ring is blocked");
        assert!(tree.how.contains("root bridge core (guessed)"), "{}", tree.how);
        assert!(!tree.alternates.is_empty(), "the blocked link is the way round if the tree fails");
        // A device with a lower STP priority takes over as root.
        let mut doc2 = doc.clone();
        doc2.pages[0].shapes.iter_mut().find(|s| s.text == "s3").unwrap().data.push(DataField { label: "STP priority".into(), value: "4096".into() });
        let net2 = Net::build(&doc2, Some(0));
        let t2 = trace_path_with(&net2, &doc2, net2.find_by_name("s1").unwrap(), net2.find_by_name("s2").unwrap(), false, Logic::SpanningTree).unwrap();
        assert!(t2.how.contains("root bridge s3") && !t2.how.contains("guessed"), "{}", t2.how);
        // Devices that are not joined have no path either way.
        let apart = doc_of(vec![page(&["a", "b", "c", "d"], &[("a", "", "b", "", ""), ("c", "", "d", "", "")])]);
        let n3 = Net::build(&apart, Some(0));
        assert!(trace_path_with(&n3, &apart, n3.find_by_name("a").unwrap(), n3.find_by_name("c").unwrap(), false, Logic::SpanningTree).is_none());
    }

    #[test]
    fn the_window_actions_work_across_pages_and_switch_pages_on_a_click() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        let p1 = page(&["core", "dist1"], &[("core", "", "dist1", "", "")]);
        let p2 = page(&["dist1", "acc1"], &[("dist1", "", "acc1", "", "")]);
        app.doc = doc_of(vec![p1, p2]);
        app.page = 1;
        app.find_weak_points();
        assert!(app.netcheck.open && app.netcheck.findings.iter().any(|f| f.text.contains("If dist1 fails")), "{:?}", app.netcheck.findings);
        // acc1 (on page 2) to core (page 1: not on this page, so trace from the selected shapes of the page on screen needs both): select acc1 and dist1.
        app.selection = vec![Sel::Shape(1)];
        app.trace_selected_path();
        assert!(matches!(app.net_pick, Some(Pick::TraceSecond(_))), "one device selected: it waits for the second click");
        app.net_pick = None;
        let acc1 = app.doc.pages[1].shapes.iter().find(|s| s.text == "acc1").unwrap().id;
        let dist1 = app.doc.pages[1].shapes.iter().find(|s| s.text == "dist1").unwrap().id;
        app.selection = vec![Sel::Shape(acc1), Sel::Shape(dist1)];
        app.trace_selected_path();
        assert_eq!(app.netcheck.trace.as_ref().map(|t| t.hops.len()), Some(1));
        // Failure test of dist1 with the root left to be guessed (core).
        app.selection = vec![Sel::Shape(dist1)];
        app.failure_test_selected();
        assert!(app.netcheck.findings.iter().any(|f| f.text.contains("acc1 loses its way to core")), "{:?}", app.netcheck.findings);
        // Switching to this page only drops the other page's devices, and re-running keeps the same question.
        app.netcheck.all_pages = false;
        app.rerun_netcheck();
        assert!(matches!(app.netcheck.last, Some(Action::Fail { .. })));
        assert!(app.status.contains("Failure test") || app.status.contains("no connections"), "{}", app.status);
    }
}
