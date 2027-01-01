// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Network checks that read the drawing as a network (Network tab):
//!
//! * **Find Weak Points** lists the devices whose failure, and the links whose failure, would cut part of the network off from the rest
//!   (single points of failure), the devices that cannot reach the rest at all, and a port name used by two links on one device.
//! * **Trace Path** (two devices selected) finds the shortest path between them hop by hop with the port names, link types and speeds,
//!   the slowest link on it, and whether a second path that shares no link with the first exists (is the connection redundant?).
//! * **Failure Test** (one device or line selected) shows everything that loses its way to a chosen root (the internet, the core) if it fails.
//! * **Trace Path** can also follow one VLAN (lines written not to carry it are not used), the spanning tree of a flat network, or the routing
//!   tables of the routers (`Logic`), shows up to three other paths that share no line with the main one, and can draw the path on a page of its own.
//! * **More Checks:** the **Spanning Tree** view (a root bridge for each connected part and the lines the tree blocks), **Trunk Check** (lines whose two
//!   ends disagree or that carry nothing) and **Uplink Load** (the speed of a device's links toward the core against the links below it).
//! * Right-click a device: **Select downstream**, **Select within N hops** and **Set as spanning tree root**.
//!
//! Everything here reads the drawing (and the data on it) in memory; it never simulates a device, and an analysis that fails shows a message
//! instead of ending the program (`guarded`).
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
    /// A device whose links toward the root carry far less than the links below it.
    Oversubscribed,
    /// A line with something wrong written on it (its two ends disagree, a trunk that carries nothing), or a line that blocks the VLAN asked about.
    LinkProblem,
    /// The root bridge of a spanning tree (Spanning Tree view).
    StpRoot,
    /// A line the spanning tree blocks (Spanning Tree view).
    StpBlocked,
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
    /// What the routers do: each router's Routing table says where the packet goes next, and the switches between routers pass it along.
    Routed,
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
    /// Trunk and link consistency over the drawing.
    Trunks,
    /// The spanning tree of every connected part of the drawing: the root bridge and the blocked lines.
    Stp,
    /// Uplink oversubscription, to the named root, flagging ratios above the limit (down : up).
    Oversub { root: Option<String> },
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
    /// Trunk or access, and which VLANs the line is written to carry.
    vlans: crate::vlanview::LinkVlans,
}

impl Edge {
    /// Is the line written so that it does NOT carry this VLAN (a trunk that does not allow it, an access line in another VLAN)? A line with
    /// no VLAN information is not judged: it might.
    fn blocks(&self, vlan: u16) -> bool {
        use crate::vlanview::Mode;
        match self.vlans.mode {
            Some(Mode::Trunk) => self.vlans.allowed.as_ref().is_some_and(|a| !a.contains(&vlan)),
            Some(Mode::Access) => self.vlans.access.is_some_and(|a| a != vlan),
            None => false,
        }
    }

    /// What the line is written to carry, for a message.
    fn carries_text(&self) -> String {
        use crate::vlanview::Mode;
        match self.vlans.mode {
            Some(Mode::Trunk) => self.vlans.allowed.as_ref().map(|a| if a.is_empty() { "no VLAN".to_string() } else { format!("only VLAN {}", a.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")) }).unwrap_or_else(|| "all VLANs".into()),
            Some(Mode::Access) => self.vlans.access.map(|a| format!("only VLAN {a} (access)")).unwrap_or_else(|| "one VLAN (access)".into()),
            None => "no VLAN information".into(),
        }
    }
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
    /// Every shape that stood for a device (for the name checks below).
    sightings: Vec<Sighting>,
    /// Things worth a second look about which shapes were taken to be the same device (same name twice on a page, names that differ by a dash, the same
    /// name with different IP addresses). Shown with the results; the checks still run.
    pub warnings: Vec<String>,
    /// Questions: a device drawn on two pages with an IP address on one and none on the other (asked to confirm they are the same device, then the address is copied).
    pub ip_offers: Vec<IpOffer>,
    /// Devices (by name) the person said are different on different pages (`Document::apart`).
    apart: std::collections::BTreeSet<String>,
}

/// "Is this the same device? If so, copy its IP address to the drawing of it that has none."
#[derive(Clone, Debug, PartialEq)]
pub struct IpOffer {
    /// The device's identity (so a "no" is remembered for it).
    pub key: String,
    pub name: String,
    pub ip: String,
    pub from_page: usize,
    /// The shapes with no IP address written.
    pub targets: Vec<Spot>,
}

struct Sighting {
    key: String,
    page: usize,
    shape: u64,
    name: String,
    ip: String,
}

/// The IP address written on a shape (the "IP address" shape data), without a prefix length and in lower case; empty when there is none.
fn ip_of(s: &Shape) -> String {
    s.data
        .iter()
        .find(|d| matches!(d.label.trim().to_lowercase().as_str(), "ip address" | "ip") && !d.value.trim().is_empty())
        .map(|d| d.value.trim().split(['/', ' ']).next().unwrap_or("").to_lowercase())
        .unwrap_or_default()
}

/// A name with everything but letters and digits taken out, to spot "Dist-1" against "dist1".
fn squashed(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

fn is_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

/// What makes two shapes the same device: the Hostname data, else the first line of the label, in lower case. A shape with neither is its own device.
pub fn identity_in(apart: &std::collections::BTreeSet<String>, page: usize, s: &Shape) -> String {
    let base = identity(page, s);
    if apart.contains(&base) { format!("{base}#page{page}") } else { base }
}

/// The same, before any "these are different devices" answer is applied.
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
        let mut net = Net { devices: Vec::new(), edges: Vec::new(), index: HashMap::new(), shared: Vec::new(), sightings: Vec::new(), warnings: Vec::new(), ip_offers: Vec::new(), apart: doc.apart.clone() };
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
                net.edges.push(Edge { page: pi, conn: c.id, a: ia, b: ib, pa: c.start_label.trim().to_string(), pb: c.end_label.trim().to_string(), speed, extra, channel, vlans: crate::vlanview::link_vlans(c) });
            }
        }
        let mut shared: Vec<String> = pages_of.iter().filter(|(_, p)| p.len() > 1).map(|(d, _)| net.devices[*d].name.clone()).collect();
        shared.sort();
        net.shared = shared;
        net.find_doubts(doc);
        net
    }

    /// The name checks: shapes taken to be one device that may not be, and different names that may be one device.
    fn find_doubts(&mut self, doc: &Document) {
        use crate::locale::tf;
        let page_name = |p: usize| doc.pages.get(p).map(|pg| pg.name.clone()).unwrap_or_default();
        // In the order first met (so the list reads the same each time); looked up by name so a big drawing is not slow.
        let mut at_key: HashMap<&str, usize> = HashMap::new();
        let mut by_key: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, s) in self.sightings.iter().enumerate() {
            match at_key.get(s.key.as_str()) {
                Some(&n) => by_key[n].1.push(i),
                None => {
                    at_key.insert(s.key.as_str(), by_key.len());
                    by_key.push((s.key.clone(), vec![i]));
                }
            }
        }
        let mut out: Vec<String> = Vec::new();
        let mut offers: Vec<IpOffer> = Vec::new();
        for (_, at) in &by_key {
            let name = self.sightings[at[0]].name.clone();
            // Two shapes on one page with the same name count as one device.
            let mut pages: Vec<usize> = at.iter().map(|i| self.sightings[*i].page).collect();
            pages.sort();
            if let Some(w) = pages.windows(2).find(|w| w[0] == w[1]) {
                out.push(tf("Two shapes on page \"{}\" are both named \"{}\", so they count as one device. If they are different devices, give each its own Hostname.", &[&page_name(w[0]), &name]));
            }
            // The same name with different IP addresses.
            let mut ips: Vec<String> = at.iter().map(|i| self.sightings[*i].ip.clone()).filter(|ip| !ip.is_empty()).collect();
            ips.sort();
            ips.dedup();
            if ips.len() > 1 {
                out.push(tf("\"{}\" is drawn more than once with different IP addresses ({}): check that they are the same device, or give them different Hostnames. Trace Path treats them as one.", &[&name, &ips.join(", ")]));
            }
            // One address written on one page and none on another: ask whether it is the same device, and offer to copy the address.
            if ips.len() == 1 {
                let from = at.iter().map(|i| &self.sightings[*i]).find(|s| !s.ip.is_empty());
                if let Some(from) = from {
                    let targets: Vec<Spot> = at.iter().map(|i| &self.sightings[*i])            .filter(|s| s.ip.is_empty() && s.page != from.page)
                        .map(|s| Spot { page: s.page, shape: s.shape }).collect();
                    if !targets.is_empty() {
                        offers.push(IpOffer { key: self.sightings[at[0]].key.clone(), name: name.clone(), ip: from.ip.clone(), from_page: from.page, targets });
                    }
                }
            }
        }
        // Different names that only differ by punctuation or case.
        let mut seen: HashMap<String, String> = HashMap::new();
        for (_, at) in &by_key {
            let name = self.sightings[at.first().copied().unwrap_or(0)].name.clone();
            let sq = squashed(&name);
            if sq.len() < 3 {
                continue;
            }
            match seen.get(&sq) {
                Some(other) if *other == name => {}
                Some(other) => out.push(tf("\"{}\" and \"{}\" look like the same device but are spelled differently, so they count as two. Use the same name (or Hostname) on both to join them.", &[other, &name])),
                None => {
                    seen.insert(sq, name);
                }
            }
        }
        let more = out.len().saturating_sub(6);
        out.truncate(6);
        if more > 0 {
            out.push(tf("...and {} more like these.", &[&more]));
        }
        offers.truncate(4);
        self.ip_offers = offers;
        self.warnings = out;
    }

    /// The device a shape on a page stands for (made on first sight).
    fn device_for(&mut self, page: usize, s: &Shape) -> usize {
        let key = identity_in(&self.apart, page, s);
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
            self.sightings.push(Sighting { key: identity_in(&self.apart, page, s), page, shape: s.id, name: name_of(s), ip: ip_of(s) });
        }
        at
    }

    /// The device a shape on a page stands for, if it has any line.
    pub fn find(&self, page: usize, s: &Shape) -> Option<usize> {
        self.index.get(&identity_in(&self.apart, page, s)).copied()
    }

    fn name(&self, d: usize) -> &str {
        &self.devices[d].name
    }

    /// Where to go for a device: its place on `prefer` if it has one, else its first.
    fn spot(&self, d: usize, prefer: usize) -> Spot {
        self.devices[d].spots.iter().find(|s| s.page == prefer).or(self.devices[d].spots.first()).copied().unwrap_or(Spot { page: prefer, shape: 0 })
    }

    /// The device with this name (any case), if there is one.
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
fn mbps_text(v: f64) -> String {
    if v >= 1000.0 { format!("{} Gbit/s", (v / 1000.0 * 100.0).round() / 100.0) } else { format!("{} Mbit/s", (v * 100.0).round() / 100.0) }
}

/// Run one analysis so that, if it ever fails on some odd drawing, the person gets a message and keeps their work instead of the program closing.
fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// A line of a results note that starts with this is a doubt about which shapes are the same device (shown in amber).
pub(super) const CHECK_MARK: &str = "Check: ";

const CHECK_FAILED: &str = "The network check could not finish on this drawing (your drawing is untouched)";

mod actions;
mod checks;
mod paths;
mod stp;
mod upstream;
mod window;
pub use checks::*;
pub use paths::*;
pub use stp::*;
pub use upstream::*;

#[cfg(test)]
mod tests;
