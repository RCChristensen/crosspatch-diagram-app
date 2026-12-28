// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Resilience Map (Network tab > Analyze): how well each device is protected against a failure, judged against the kind of network it is
//! meant to be. A hub-and-spoke network, a spine-and-leaf fabric and a three-tier campus are resilient in different ways, so what counts as
//! good depends on the design you choose (it is kept with the page):
//!
//! * **Hub and spoke**: every spoke needs two ways to the hub: bundled uplinks (a port-channel of two or more links) or links to two hubs.
//!   Parallel links that are not bundled are called out; a single hub is noted.
//! * **Spine and leaf**: every leaf should reach every spine, with at least one link to each; the advice names the spines a leaf is missing.
//!   Leaf-to-leaf links and a single spine are flagged.
//! * **Three tier** (core, distribution, access): every access and distribution switch needs two different devices above it; cores should be linked.
//! * **Ring**: every device has exactly two neighbors and the ring is closed.
//! * **Mesh**: how many of the possible links exist; every device should reach several others.
//! * **Any design**: how many separate devices lead to the most-connected device(s).
//!
//! Each device gets green, amber or red, and the page shows the colors as a heat map while the window is open. Only the drawing is read.

use crate::app::App;
use crate::netcheck::{LinkInfo, Net, Spot};
use eframe::egui::{self, Align2, Color32, RichText, Stroke};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Design {
    #[default]
    Generic,
    ThreeTier,
    HubSpoke,
    SpineLeaf,
    Ring,
    Mesh,
}

impl Design {
    pub const ALL: [Design; 6] = [Design::Generic, Design::ThreeTier, Design::HubSpoke, Design::SpineLeaf, Design::Ring, Design::Mesh];

    pub fn label(self) -> &'static str {
        match self {
            Design::Generic => "Not sure / any design",
            Design::ThreeTier => "Three tier (core, distribution, access)",
            Design::HubSpoke => "Hub and spoke",
            Design::SpineLeaf => "Spine and leaf",
            Design::Ring => "Ring",
            Design::Mesh => "Mesh",
        }
    }

    /// The short name kept with the page.
    pub fn id(self) -> &'static str {
        match self {
            Design::Generic => "generic",
            Design::ThreeTier => "three-tier",
            Design::HubSpoke => "hub-spoke",
            Design::SpineLeaf => "spine-leaf",
            Design::Ring => "ring",
            Design::Mesh => "mesh",
        }
    }

    pub fn from_id(id: &str) -> Design {
        Design::ALL.into_iter().find(|d| d.id() == id).unwrap_or_default()
    }

    /// What a resilient network of this kind looks like, in a sentence or two.
    pub fn about(self) -> &'static str {
        match self {
            Design::Generic => "Counts how many separate devices lead to the most-connected device. Choose a design for advice that fits it.",
            Design::ThreeTier => "Every access and distribution switch should have two different devices above it, and the cores should be linked to each other.",
            Design::HubSpoke => "Every spoke should have two ways to the hub: bundled uplinks (a port-channel of two or more links) or links to two hubs.",
            Design::SpineLeaf => "Every leaf should connect to every spine; more leaf-to-spine links is the way to add capacity and resilience. Leaves should not link to leaves.",
            Design::Ring => "Every device has exactly two neighbors and the ring is closed, so any one failure leaves a line, not two islands.",
            Design::Mesh => "Every device should link to several others; a full mesh has a link between every pair.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Red,
    Amber,
    Green,
}

impl Level {
    pub fn color(self) -> Color32 {
        match self {
            Level::Red => Color32::from_rgb(0xD9, 0x3B, 0x3B),
            Level::Amber => Color32::from_rgb(0xE0, 0x9A, 0x1B),
            Level::Green => Color32::from_rgb(0x2E, 0x9E, 0x5B),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Level::Red => "weak",
            Level::Amber => "could be better",
            Level::Green => "good",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Hub, spine or core: what the rest should be able to reach.
    Top,
    /// Distribution (three tier only).
    Middle,
    /// Spoke, leaf or access.
    Edge,
}

#[derive(Clone, Debug)]
pub struct DeviceScore {
    pub spot: Spot,
    pub name: String,
    pub role: Role,
    pub level: Level,
    /// Separate devices that lead to the top tier, and separate links that do (each counted up to 3).
    pub device_paths: usize,
    pub link_paths: usize,
    pub advice: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub scores: Vec<DeviceScore>,
    pub summary: Vec<String>,
    /// How much of the network is green, 0 to 100 (amber counts half).
    pub percent: u32,
}

/// Does the text name this device as a whole word (so "sw1" is not found in "sw10")?
fn names_device(text: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let (text, name) = (text.to_lowercase(), name.to_lowercase());
    let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_' || c == '.';
    // A full stop after the name ends the sentence; one followed by more letters ("core.lan") is part of the name.
    let continues = |after: &str| {
        let mut c = after.chars();
        match c.next() {
            Some('.') => c.next().is_some_and(|n| n.is_alphanumeric()),
            Some(x) => word(x),
            None => false,
        }
    };
    text.match_indices(&name).any(|(i, m)| !text[..i].chars().next_back().is_some_and(word) && !continues(&text[i + m.len()..]))
}

fn has_word(text: &str, words: &[&str]) -> bool {
    let t = text.to_lowercase();
    words.iter().any(|w| t.contains(w))
}

/// The role of every device for a design: from its Role data or its name, else inferred from how connected it is.
pub fn roles(net: &Net, design: Design) -> Vec<Role> {
    let n = net.device_count();
    let links = net.links();
    let mut degree = vec![0usize; n];
    for l in &links {
        degree[l.a] += 1;
        degree[l.b] += 1;
    }
    let by_name = |d: usize| -> Option<Role> {
        let text = format!("{} {}", net.device_name(d), net.device_role(d));
        match design {
            Design::HubSpoke => has_word(&text, &["hub"]).then_some(Role::Top).or_else(|| has_word(&text, &["spoke", "branch"]).then_some(Role::Edge)),
            Design::SpineLeaf => has_word(&text, &["spine"]).then_some(Role::Top).or_else(|| has_word(&text, &["leaf", "tor"]).then_some(Role::Edge)),
            Design::ThreeTier => has_word(&text, &["core"]).then_some(Role::Top).or_else(|| has_word(&text, &["dist"]).then_some(Role::Middle)).or_else(|| has_word(&text, &["access", "edge"]).then_some(Role::Edge)),
            _ => has_word(&text, &["internet", "core", "hub", "spine", "wan"]).then_some(Role::Top),
        }
    };
    let named: Vec<Option<Role>> = (0..n).map(by_name).collect();
    let mut role: Vec<Role> = named.iter().map(|r| r.unwrap_or(Role::Edge)).collect();
    // Nothing called a hub, spine or core: the busiest devices are the top.
    if !named.contains(&Some(Role::Top)) && n > 0 {
        let max = degree.iter().copied().max().unwrap_or(0);
        for d in 0..n {
            if degree[d] > 0 && degree[d] as f64 >= max as f64 * 0.6 && (design != Design::ThreeTier || degree[d] == max) {
                role[d] = Role::Top;
            }
        }
    }
    // Three tier: devices not named as distribution or access sit by their distance from the core: next to it is distribution.
    if design == Design::ThreeTier {
        let mut dist = vec![usize::MAX; n];
        let mut queue: VecDeque<usize> = (0..n).filter(|d| role[*d] == Role::Top).collect();
        for d in &queue {
            dist[*d] = 0;
        }
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for l in &links {
            adj[l.a].push(l.b);
            adj[l.b].push(l.a);
        }
        while let Some(x) = queue.pop_front() {
            for &y in &adj[x] {
                if dist[y] == usize::MAX {
                    dist[y] = dist[x] + 1;
                    queue.push_back(y);
                }
            }
        }
        for d in 0..n {
            if named[d].is_none() && role[d] != Role::Top {
                role[d] = if dist[d] == 1 && degree[d] > 1 { Role::Middle } else { Role::Edge };
            }
        }
    }
    role
}

/// A small max-flow network for counting separate paths (each path of one unit).
struct Flow {
    to: Vec<usize>,
    cap: Vec<i32>,
    adj: Vec<Vec<usize>>,
}

impl Flow {
    fn new(nodes: usize) -> Flow {
        Flow { to: Vec::new(), cap: Vec::new(), adj: vec![Vec::new(); nodes] }
    }

    fn arc(&mut self, u: usize, v: usize, c: i32) {
        self.adj[u].push(self.to.len());
        self.to.push(v);
        self.cap.push(c);
        self.adj[v].push(self.to.len());
        self.to.push(u);
        self.cap.push(0);
    }

    /// Up to `limit` units of flow from `s` to `t`, found one path at a time.
    fn run(&mut self, s: usize, t: usize, limit: usize) -> usize {
        let mut flow = 0;
        while flow < limit {
            let mut prev: Vec<Option<usize>> = vec![None; self.adj.len()];
            let mut seen = vec![false; self.adj.len()];
            seen[s] = true;
            let mut queue = VecDeque::from([s]);
            while let Some(x) = queue.pop_front() {
                if x == t {
                    break;
                }
                for &a in &self.adj[x] {
                    let y = self.to[a];
                    if self.cap[a] > 0 && !seen[y] {
                        seen[y] = true;
                        prev[y] = Some(a);
                        queue.push_back(y);
                    }
                }
            }
            if !seen[t] {
                break;
            }
            let mut at = t;
            while let Some(a) = prev[at] {
                self.cap[a] -= 1;
                self.cap[a ^ 1] += 1;
                at = self.to[a ^ 1];
            }
            flow += 1;
        }
        flow
    }
}

/// How many paths with no device in common (`by_device`) or no line in common (otherwise) lead from `from` to any of the `tops`, up to `limit`.
pub fn separate_paths(links: &[LinkInfo], devices: usize, from: usize, tops: &[usize], by_device: bool, limit: usize) -> usize {
    if tops.contains(&from) {
        return limit;
    }
    // Device d is node 2d (in) and 2d+1 (out); the sink is the last node. Without splitting, in and out are joined freely.
    let sink = devices * 2;
    let mut f = Flow::new(devices * 2 + 1);
    for d in 0..devices {
        f.arc(2 * d, 2 * d + 1, if by_device && d != from { 1 } else { 99 });
    }
    for l in links {
        f.arc(2 * l.a + 1, 2 * l.b, 1);
        f.arc(2 * l.b + 1, 2 * l.a, 1);
    }
    for &t in tops {
        f.arc(2 * t, sink, 99);
    }
    f.run(2 * from + 1, sink, limit)
}

fn names(net: &Net, ds: &[usize]) -> String {
    let list: Vec<&str> = ds.iter().take(5).map(|d| net.device_name(*d)).collect();
    format!("{}{}", list.join(", "), if ds.len() > 5 { ", ..." } else { "" })
}

/// Score every device of the network for a design. `here` is the page on screen (where a device's place is taken from).
pub fn analyze(net: &Net, design: Design, here: usize) -> Analysis {
    let n = net.device_count();
    let links = net.links();
    let role = roles(net, design);
    let tops: Vec<usize> = (0..n).filter(|d| role[*d] == Role::Top).collect();
    // Lines between each pair of devices, and how many of those are written as a bundle.
    let mut pair: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for l in &links {
        let e = pair.entry((l.a.min(l.b), l.a.max(l.b))).or_default();
        e.0 += 1;
        e.1 += usize::from(l.channel);
    }
    let between = |a: usize, b: usize| pair.get(&(a.min(b), a.max(b))).copied().unwrap_or((0, 0));
    let neighbors = |d: usize| -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).filter(|o| *o != d && between(d, *o).0 > 0).collect();
        v.sort();
        v
    };
    let mut scores = Vec::new();
    let mut summary = Vec::new();
    for d in 0..n {
        let (dp, lp) = (separate_paths(&links, n, d, &tops, true, 3), separate_paths(&links, n, d, &tops, false, 3));
        let mut advice: Vec<String> = Vec::new();
        let me = neighbors(d);
        let level = match design {
            Design::Generic => {
                if role[d] == Role::Top || dp >= 2 {
                    Level::Green
                } else if lp >= 2 {
                    advice.push("Two links, but both lead through one device: add a link that reaches the top by another device.".into());
                    Level::Amber
                } else {
                    advice.push("Only one way to the most-connected device: add a second link, to a different device if you can.".into());
                    Level::Red
                }
            }
            Design::HubSpoke => {
                if role[d] == Role::Top {
                    let hubs = tops.len();
                    if hubs < 2 {
                        advice.push("The only hub: every spoke depends on it. Two hubs, or at least a spare, remove that single point of failure.".into());
                        Level::Amber
                    } else {
                        Level::Green
                    }
                } else {
                    let hubs_reached: Vec<usize> = tops.iter().copied().filter(|t| between(d, *t).0 > 0).collect();
                    let total_links: usize = hubs_reached.iter().map(|t| between(d, *t).0).sum();
                    let bundled = hubs_reached.iter().any(|t| between(d, *t).0 >= 2 && between(d, *t).1 >= 1);
                    let parallel_unbundled = hubs_reached.iter().any(|t| between(d, *t).0 >= 2 && between(d, *t).1 == 0);
                    if hubs_reached.is_empty() {
                        advice.push("Not linked to any hub directly: add an uplink to the hub.".into());
                        Level::Red
                    } else if total_links < 2 {
                        advice.push("One uplink: add a second, bundled with the first in a port-channel, or to a second hub.".into());
                        Level::Red
                    } else if hubs_reached.len() >= 2 || bundled {
                        Level::Green
                    } else if parallel_unbundled {
                        advice.push("Parallel uplinks that are not bundled: put them in a port-channel (LACP) so they act as one link and spanning tree does not block one.".into());
                        Level::Amber
                    } else {
                        Level::Amber
                    }
                }
            }
            Design::SpineLeaf => {
                if role[d] == Role::Top {
                    let leaves: Vec<usize> = (0..n).filter(|x| role[*x] == Role::Edge).collect();
                    let missing: Vec<usize> = leaves.iter().copied().filter(|l| between(d, *l).0 == 0).collect();
                    if tops.len() < 2 {
                        advice.push("Only one spine: a fabric needs at least two so a spine can fail.".into());
                        Level::Red
                    } else if !missing.is_empty() {
                        advice.push(format!("Not linked to {}: every spine should link to every leaf.", names(net, &missing)));
                        Level::Amber
                    } else {
                        Level::Green
                    }
                } else {
                    let reached: Vec<usize> = tops.iter().copied().filter(|t| between(d, *t).0 > 0).collect();
                    let missing: Vec<usize> = tops.iter().copied().filter(|t| between(d, *t).0 == 0).collect();
                    let leaf_to_leaf: Vec<usize> = me.iter().copied().filter(|o| role[*o] == Role::Edge).collect();
                    if !leaf_to_leaf.is_empty() {
                        advice.push(format!("Linked to other leaves ({}): in a leaf-and-spine fabric traffic goes through the spines, so these links are unusual.", names(net, &leaf_to_leaf)));
                    }
                    if reached.len() < 2 {
                        advice.push(format!("Reaches {} spine{}: connect it to every spine{}.", reached.len(), if reached.len() == 1 { "" } else { "s" }, if missing.is_empty() { String::new() } else { format!(" ({})", names(net, &missing)) }));
                        Level::Red
                    } else if !missing.is_empty() {
                        advice.push(format!("Reaches {} of {} spines: add links to {} to complete the fabric.", reached.len(), tops.len(), names(net, &missing)));
                        Level::Amber
                    } else if !leaf_to_leaf.is_empty() {
                        Level::Amber
                    } else {
                        Level::Green
                    }
                }
            }
            Design::ThreeTier => match role[d] {
                Role::Top => {
                    let other_cores: Vec<usize> = tops.iter().copied().filter(|t| *t != d && between(d, *t).0 > 0).collect();
                    if tops.len() >= 2 && other_cores.is_empty() {
                        advice.push("Not linked to the other core: link the cores to each other.".into());
                        Level::Amber
                    } else if tops.len() < 2 {
                        advice.push("The only core: a second core removes the single point of failure.".into());
                        Level::Amber
                    } else {
                        Level::Green
                    }
                }
                _ => {
                    let above = me.iter().copied().filter(|o| role[*o] == Role::Top || (role[d] == Role::Edge && role[*o] == Role::Middle)).collect::<Vec<_>>();
                    if above.len() >= 2 {
                        Level::Green
                    } else if above.len() == 1 && between(d, above[0]).0 >= 2 {
                        advice.push("Two links but to the same device above: link to a second distribution switch or core so one device can fail.".into());
                        Level::Amber
                    } else {
                        advice.push(if above.is_empty() { "Nothing above it: link it to a distribution switch or core.".into() } else { "One device above it: add a second uplink to a different switch.".to_string() });
                        Level::Red
                    }
                }
            },
            Design::Ring => {
                let deg = me.len();
                let links_here: usize = me.iter().map(|o| between(d, *o).0).sum();
                if links_here == 2 && deg == 2 {
                    Level::Green
                } else if links_here < 2 {
                    advice.push("Fewer than two neighbors: the ring is open here. Link it to both of its neighbors.".into());
                    Level::Red
                } else {
                    advice.push(format!("{links_here} links: in a ring each device has exactly two."));
                    Level::Amber
                }
            }
            Design::Mesh => {
                let deg = me.len();
                let want = (n.saturating_sub(1)).min(3);
                if deg >= want && deg > 1 {
                    Level::Green
                } else if deg >= 2 {
                    advice.push(format!("Linked to {deg} of {} others: a mesh should link each device to several more.", n - 1));
                    Level::Amber
                } else {
                    advice.push("Linked to at most one other device: add links to more of the mesh.".into());
                    Level::Red
                }
            }
        };
        scores.push(DeviceScore { spot: net.spot_on(d, here), name: net.device_name(d).to_string(), role: role[d], level, device_paths: dp, link_paths: lp, advice });
    }
    // The network as a whole.
    let total: f64 = scores.iter().map(|s| match s.level { Level::Green => 1.0, Level::Amber => 0.5, Level::Red => 0.0 }).sum();
    let percent = if scores.is_empty() { 100 } else { (total / scores.len() as f64 * 100.0).round() as u32 };
    let count = |l: Level| scores.iter().filter(|s| s.level == l).count();
    summary.push(format!("{} devices: {} good, {} could be better, {} weak ({percent}% resilient for a {} design).", scores.len(), count(Level::Green), count(Level::Amber), count(Level::Red), design.label().to_lowercase()));
    match design {
        Design::HubSpoke if tops.len() >= 2 => summary.push(format!("{} hubs: {}.", tops.len(), names(net, &tops))),
        Design::SpineLeaf => summary.push(format!("{} spine{}, {} leaves.", tops.len(), if tops.len() == 1 { "" } else { "s" }, scores.iter().filter(|s| s.role == Role::Edge).count())),
        Design::Ring => {
            let closed = scores.iter().all(|s| s.level == Level::Green) && n >= 3;
            summary.push(if closed { "The ring is closed.".into() } else { "The ring is not closed, or some device has more or fewer than two neighbors.".into() });
        }
        Design::Mesh if n > 1 => {
            let possible = n * (n - 1) / 2;
            let present = pair.len();
            summary.push(format!("{present} of {possible} possible device pairs are linked ({}%).", present * 100 / possible));
        }
        Design::ThreeTier => summary.push(format!("{} core, {} distribution, {} access.", tops.len(), scores.iter().filter(|s| s.role == Role::Middle).count(), scores.iter().filter(|s| s.role == Role::Edge).count())),
        _ => {}
    }
    scores.sort_by_key(|s| (s.level, s.name.clone()));
    Analysis { scores, summary, percent }
}

#[derive(Default)]
pub struct ResState {
    pub open: bool,
    pub all_pages: bool,
    pub analysis: Analysis,
    /// The design chosen for the page when the analysis was made.
    pub design: Design,
}

impl App {
    /// Network tab > Analyze > Resilience Map.
    pub fn open_resilience(&mut self) {
        self.res.open = true;
        self.res.all_pages = self.doc.pages.len() > 1;
        self.res.design = Design::from_id(&self.cur().design);
        self.run_resilience();
    }

    pub fn run_resilience(&mut self) {
        let net = Net::build(&self.doc, if self.res.all_pages && self.doc.pages.len() > 1 { None } else { Some(self.page) });
        self.res.analysis = analyze(&net, self.res.design, self.page);
        self.status = format!("Resilience Map: {}% resilient", self.res.analysis.percent);
    }

    /// A colored dot on every device of the page on screen with the number of separate devices that lead to the top, while the window is open.
    pub fn draw_resilience_marks(&self, painter: &egui::Painter, view: &crate::render::View) {
        if !self.res.open {
            return;
        }
        let page = self.cur();
        for s in self.res.analysis.scores.iter().filter(|s| s.spot.page == self.page) {
            let Some(shape) = page.shape(s.spot.shape) else { continue };
            let r = view.rect_to_screen(shape.bounds());
            painter.rect_stroke(r.expand(3.0), 4.0, Stroke::new(2.5, s.level.color()), egui::StrokeKind::Outside);
            let c = r.right_top() + egui::vec2(2.0, -2.0);
            painter.circle_filled(c, 9.0, s.level.color());
            painter.text(c, Align2::CENTER_CENTER, if s.role == Role::Top { "\u{2605}".to_string() } else { s.device_paths.to_string() }, egui::FontId::proportional(11.0), Color32::WHITE);
        }
    }

    pub fn resilience_window(&mut self, ctx: &egui::Context) {
        if !self.res.open {
            return;
        }
        let mut open = true;
        let mut rerun = false;
        let mut pick: Option<Spot> = None;
        crate::app::window("Resilience Map").open(&mut open).resizable(true).default_width(560.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("This network is a"));
                let before = self.res.design;
                egui::ComboBox::from_id_salt("resdesign").selected_text(self.res.design.label()).show_ui(ui, |ui| {
                    for d in Design::ALL {
                        ui.selectable_value(&mut self.res.design, d, d.label());
                    }
                });
                if self.res.design != before {
                    // The choice is kept with the page.
                    let id = self.res.design.id().to_string();
                    if self.cur().design != id {
                        self.checkpoint();
                        self.cur_mut().design = id;
                    }
                    rerun = true;
                }
            });
            ui.label(RichText::new(self.res.design.about()).size(11.0).color(Color32::from_gray(100)));
            if self.doc.pages.len() > 1 && ui.checkbox(&mut self.res.all_pages, &*crate::locale::t("Look across all pages (a device on two pages is the same device)")).changed() {
                rerun = true;
            }
            ui.add_space(2.0);
            for l in &self.res.analysis.summary {
                ui.label(RichText::new(l).strong().size(12.0));
            }
            ui.label(RichText::new(&*crate::locale::t("On the page: green is good, amber could be better, red is weak; the number is how many separate devices lead to the top (\u{2605}).")).size(10.5).color(Color32::from_gray(110)));
            egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                for s in &self.res.analysis.scores {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.5, s.level.color());
                        let label = format!("{}  \u{2014} {}{}", s.name, s.level.word(), if s.role == Role::Top { " (top)" } else { "" });
                        let tip = if s.role == Role::Top { "A hub, spine or core: what the others should reach.".to_string() } else { format!("{} separate device{} and {} separate link{} lead to the top (counted up to 3)", s.device_paths, if s.device_paths == 1 { "" } else { "s" }, s.link_paths, if s.link_paths == 1 { "" } else { "s" }) };
                        if ui.add(egui::Button::new(RichText::new(label).color(crate::appearance::gray(30))).frame(false)).on_hover_text(tip).clicked() {
                            pick = Some(s.spot);
                        }
                    });
                    for a in &s.advice {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("      {a}")).size(11.0).color(Color32::from_gray(90)));
                            // Every other device the advice names is a button that goes to it (so "missing spine2" can be followed).
                            for other in self.res.analysis.scores.iter().filter(|o| o.name != s.name && names_device(a, &o.name)) {
                                if ui.small_button(format!("\u{2192} {}", other.name)).on_hover_text(&*crate::locale::t("Show it on the map")).clicked() {
                                    pick = Some(other.spot);
                                }
                            }
                        });
                    }
                }
            });
        });
        if let Some(s) = pick {
            self.reveal_spot(s);
        }
        self.res.open = open;
        if rerun {
            self.run_resilience();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;
    use eframe::egui::pos2;

    /// Devices by name and lines as (a, b, port at a, port at b).
    fn net(devices: &[&str], links: &[(&str, &str, &str, &str)]) -> Net {
        let mut p = Page::new("n".to_string());
        for (i, d) in devices.iter().enumerate() {
            let mut s = Shape::new(i as u64 + 1, ShapeKind::Switch, pos2(100.0 * i as f32, 100.0));
            s.text = (*d).into();
            p.shapes.push(s);
        }
        for (k, (a, b, pa, pb)) in links.iter().enumerate() {
            let id = |n: &str| p.shapes.iter().find(|s| s.text == n).unwrap().id;
            let mut c = Connector::new(100 + k as u64, End::Shape { shape: id(a) }, End::Shape { shape: id(b) }, Routing::Straight);
            c.start_label = (*pa).into();
            c.end_label = (*pb).into();
            p.connectors.push(c);
        }
        let mut d = Document::blank();
        d.pages = vec![p];
        Net::build(&d, None)
    }

    fn level(a: &Analysis, name: &str) -> Level {
        a.scores.iter().find(|s| s.name == name).unwrap().level
    }

    fn advice<'a>(a: &'a Analysis, name: &str) -> Vec<&'a str> {
        a.scores.iter().find(|s| s.name == name).unwrap().advice.iter().map(String::as_str).collect()
    }

    #[test]
    fn hub_and_spoke_wants_bundled_uplinks_or_two_hubs() {
        let n = net(
            &["hub1", "spoke-a", "spoke-b", "spoke-c", "spoke-d"],
            &[
                ("hub1", "spoke-a", "Gi1", "Gi1"),                 // one uplink
                ("hub1", "spoke-b", "Po1", "Po1"),                 // a bundle...
                ("hub1", "spoke-b", "Gi2", "Gi2"),                 // ...of two links
                ("hub1", "spoke-c", "Gi3", "Gi3"),                 // two parallel links, not bundled
                ("hub1", "spoke-c", "Gi4", "Gi4"),
            ],
        );
        let a = analyze(&n, Design::HubSpoke, 0);
        assert_eq!(level(&a, "spoke-a"), Level::Red);
        assert!(advice(&a, "spoke-a")[0].contains("One uplink") && advice(&a, "spoke-a")[0].contains("port-channel"));
        assert_eq!(level(&a, "spoke-b"), Level::Green, "a port-channel of two links is good for a hub and spoke");
        assert_eq!(level(&a, "spoke-c"), Level::Amber);
        assert!(advice(&a, "spoke-c")[0].contains("not bundled") && advice(&a, "spoke-c")[0].contains("LACP"));
        assert_eq!(level(&a, "hub1"), Level::Amber, "a single hub is a single point of failure");
        // Two hubs, a spoke linked to both: good without a bundle.
        let two = net(&["hub1", "hub2", "spoke-a"], &[("hub1", "spoke-a", "", ""), ("hub2", "spoke-a", "", "")]);
        let a2 = analyze(&two, Design::HubSpoke, 0);
        assert_eq!(level(&a2, "spoke-a"), Level::Green);
        assert_eq!(level(&a2, "hub1"), Level::Green);
        // The same network is judged differently as a spine and leaf: this one-hub shape is no fabric.
        assert!(a.percent < 100 && a2.percent == 100);
    }

    #[test]
    fn spine_and_leaf_wants_every_leaf_on_every_spine() {
        let n = net(
            &["spine1", "spine2", "spine3", "leaf1", "leaf2", "leaf3"],
            &[
                ("spine1", "leaf1", "", ""), ("spine2", "leaf1", "", ""), ("spine3", "leaf1", "", ""), // leaf1 reaches all three
                ("spine1", "leaf2", "", ""), ("spine2", "leaf2", "", ""),                              // leaf2 reaches two of three
                ("spine1", "leaf3", "", ""),                                                           // leaf3 reaches one
                ("leaf2", "leaf3", "", ""),                                                            // and leaves are linked
            ],
        );
        let a = analyze(&n, Design::SpineLeaf, 0);
        assert_eq!(level(&a, "leaf1"), Level::Green);
        assert_eq!(level(&a, "leaf2"), Level::Amber);
        assert!(advice(&a, "leaf2").iter().any(|t| t.contains("Reaches 2 of 3 spines") && t.contains("spine3")), "{:?}", advice(&a, "leaf2"));
        assert!(advice(&a, "leaf2").iter().any(|t| t.contains("Linked to other leaves")));
        assert_eq!(level(&a, "leaf3"), Level::Red);
        assert!(advice(&a, "leaf3").iter().any(|t| t.contains("Reaches 1 spine:") && t.contains("spine2")), "{:?}", advice(&a, "leaf3"));
        assert_eq!(level(&a, "spine3"), Level::Amber, "spine3 is missing leaf2 and leaf3");
        assert!(advice(&a, "spine3")[0].contains("leaf2"));
        // One spine only is red.
        let one = net(&["spine1", "leaf1"], &[("spine1", "leaf1", "", "")]);
        assert_eq!(level(&analyze(&one, Design::SpineLeaf, 0), "spine1"), Level::Red);
        // A complete fabric is all green and says so.
        let full = net(&["spine1", "spine2", "leaf1", "leaf2"], &[("spine1", "leaf1", "", ""), ("spine1", "leaf2", "", ""), ("spine2", "leaf1", "", ""), ("spine2", "leaf2", "", "")]);
        let f = analyze(&full, Design::SpineLeaf, 0);
        assert_eq!(f.percent, 100);
        assert!(f.summary.iter().any(|s| s.contains("2 spines, 2 leaves")), "{:?}", f.summary);
    }

    #[test]
    fn three_tier_wants_two_different_devices_above_each_switch() {
        let n = net(
            &["core1", "core2", "dist1", "dist2", "acc1", "acc2", "acc3"],
            &[("core1", "core2", "", ""), ("core1", "dist1", "", ""), ("core2", "dist1", "", ""), ("core1", "dist2", "", ""), ("core2", "dist2", "", ""), ("dist1", "acc1", "", ""), ("dist2", "acc1", "", ""), ("dist1", "acc2", "", ""), ("dist1", "acc2", "", ""), ("dist1", "acc3", "", "")],
        );
        let a = analyze(&n, Design::ThreeTier, 0);
        assert_eq!(level(&a, "acc1"), Level::Green);
        assert_eq!(level(&a, "acc2"), Level::Amber, "two links to the same distribution switch");
        assert!(advice(&a, "acc2")[0].contains("same device above"));
        assert_eq!(level(&a, "acc3"), Level::Red);
        assert_eq!(level(&a, "dist1"), Level::Green);
        assert_eq!(level(&a, "core1"), Level::Green);
        // Roles with no names: the busiest device is the core, devices next to it are distribution.
        let plain = net(&["a", "b", "c", "d", "e"], &[("a", "b", "", ""), ("a", "c", "", ""), ("b", "d", "", ""), ("b", "e", "", ""), ("c", "d", "", ""), ("c", "e", "", ""), ("a", "d", "", ""), ("a", "e", "", ""), ("a", "b", "", "")]);
        let roles = roles(&plain, Design::ThreeTier);
        assert_eq!(roles.iter().filter(|r| **r == Role::Top).count(), 1);
    }

    #[test]
    fn rings_meshes_and_the_generic_count_of_separate_paths() {
        let ring = net(&["a", "b", "c", "d"], &[("a", "b", "", ""), ("b", "c", "", ""), ("c", "d", "", ""), ("d", "a", "", "")]);
        let r = analyze(&ring, Design::Ring, 0);
        assert!(r.percent == 100 && r.summary.iter().any(|s| s.contains("closed")), "{:?}", r.summary);
        let open = net(&["a", "b", "c", "d"], &[("a", "b", "", ""), ("b", "c", "", ""), ("c", "d", "", "")]);
        let o = analyze(&open, Design::Ring, 0);
        assert_eq!(level(&o, "a"), Level::Red);
        assert!(o.summary.iter().any(|s| s.contains("not closed")));
        let mesh = net(&["a", "b", "c", "d"], &[("a", "b", "", ""), ("a", "c", "", ""), ("a", "d", "", ""), ("b", "c", "", ""), ("b", "d", "", ""), ("c", "d", "", "")]);
        let m = analyze(&mesh, Design::Mesh, 0);
        assert!(m.percent == 100 && m.summary.iter().any(|s| s.contains("6 of 6")), "{:?}", m.summary);
        // Generic: two links through one device are amber (device-disjoint 1, link-disjoint 2), two devices are green.
        let g = net(&["core", "mid", "x", "y", "z"], &[("core", "mid", "", ""), ("core", "mid", "", ""), ("mid", "x", "", ""), ("mid", "x", "", ""), ("core", "y", "", ""), ("mid", "y", "", ""), ("core", "z", "", "")]);
        let ga = analyze(&g, Design::Generic, 0);
        assert_eq!(level(&ga, "y"), Level::Green);
        assert_eq!(level(&ga, "x"), Level::Amber);
        assert_eq!(level(&ga, "z"), Level::Red);
    }

    #[test]
    fn counting_separate_paths_by_device_and_by_line() {
        let n = net(&["top", "m1", "m2", "d"], &[("top", "m1", "", ""), ("top", "m2", "", ""), ("m1", "d", "", ""), ("m2", "d", "", "")]);
        let links = n.links();
        let d = (0..n.device_count()).find(|i| n.device_name(*i) == "d").unwrap();
        let top = (0..n.device_count()).find(|i| n.device_name(*i) == "top").unwrap();
        assert_eq!(separate_paths(&links, n.device_count(), d, &[top], true, 3), 2);
        assert_eq!(separate_paths(&links, n.device_count(), d, &[top], false, 3), 2);
        // A device that is itself a top has "plenty"; a device cut off has none.
        assert_eq!(separate_paths(&links, n.device_count(), top, &[top], true, 3), 3);
        let island = net(&["a", "b", "c"], &[("a", "b", "", "")]);
        let c = island.links();
        assert_eq!(separate_paths(&c, island.device_count(), 0, &[1], true, 3), 1);
    }

    #[test]
    fn channels_are_recognized_by_port_name_or_data_and_designs_are_kept_with_the_page() {
        for p in ["Po1", "Port-channel10", "ae0", "Bundle-Ether5", "bond0", "LAG1"] {
            assert!(crate::netcheck::is_channel(p), "{p}");
        }
        for p in ["Gi1/0/1", "Te1", "Ethernet1/1", "Port1", "", "pos0/1"] {
            assert!(!crate::netcheck::is_channel(p) || p == "Port-channel1", "{p}");
        }
        for d in Design::ALL {
            assert_eq!(Design::from_id(d.id()), d);
        }
        assert_eq!(Design::from_id("nonsense"), Design::Generic);
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app.cur_mut().design = "spine-leaf".into();
        let back: Document = serde_json::from_str(&serde_json::to_string(&app.doc).unwrap()).unwrap();
        assert_eq!(back.pages[0].design, "spine-leaf");
        app.open_resilience();
        assert_eq!(app.res.design, Design::SpineLeaf);
    }

    #[test]
    fn advice_names_a_device_only_as_a_whole_word() {
        assert!(names_device("Not linked to spine2, spine3: every spine should link to every leaf.", "spine2"));
        assert!(!names_device("Not linked to spine10.", "spine1"));
        assert!(names_device("link to SPINE2.", "spine2"));
        assert!(!names_device("anything", ""));
    }

    #[test]
    fn clicking_a_device_in_the_map_window_goes_to_it_changing_page_and_moving_the_view_only_when_it_is_out_of_sight() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.new_from_template(crate::templates::Template::Example);
        h.app.need_fit = true;
        for _ in 0..3 {
            h.frame();
        }
        h.app.open_resilience();
        for _ in 0..3 {
            h.frame();
        }
        // A device on this page that is in view is selected and the view stays where it is.
        let first = h.app.res.analysis.scores.iter().find(|s| s.spot.page == h.app.page).map(|s| s.spot).expect("a device on the first page");
        let pan = h.app.pan;
        h.app.reveal_spot(first);
        assert_eq!(h.app.selection, vec![crate::app::Sel::Shape(first.shape)]);
        assert_eq!(h.app.pan, pan, "already in view: the view is left alone");
        // Zoomed in far and panned away, it is brought to the middle of the drawing area.
        h.app.zoom = 2.0;
        h.app.pan = eframe::egui::vec2(-50_000.0, -50_000.0);
        h.app.reveal_spot(first);
        let center = h.app.cur().shape(first.shape).unwrap().center;
        let on_screen = h.app.canvas_rect.min + h.app.pan + center.to_vec2() * h.app.zoom;
        assert!((on_screen - h.app.canvas_rect.center()).length() < 2.0, "{on_screen:?} vs {:?}", h.app.canvas_rect.center());
        // A device on another page opens that page.
        let other = h.app.res.analysis.scores.iter().find(|s| s.spot.page != h.app.page).map(|s| s.spot).expect("a device on another page");
        h.app.reveal_spot(other);
        assert_eq!(h.app.page, other.page);
        assert_eq!(h.app.selection, vec![crate::app::Sel::Shape(other.shape)]);
        // A device that is no longer there changes nothing.
        let before = (h.app.page, h.app.selection.clone());
        h.app.reveal_spot(crate::netcheck::Spot { page: 99, shape: 1 });
        h.app.reveal_spot(crate::netcheck::Spot { page: 0, shape: 987_654 });
        assert_eq!((h.app.page, h.app.selection.clone()), before);
        for _ in 0..3 {
            h.frame();
        }
    }
}
