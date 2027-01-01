// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Service dependencies: "A needs B". The needs are read from two places: a shape's `Depends on` data field (names, separated by `;` or `,`) and any line given
//! the Depends On role (it points from the thing that needs to the thing it needs). From them the window answers three questions: what stops if this one
//! fails (the blast radius), in what order to start everything (nothing before what it needs) and in what order to shut it down (the reverse).

use super::*;
use eframe::egui::{self, RichText};
use std::collections::{HashMap, HashSet, VecDeque};

/// Most needs read from one shape's field (the rest are ignored).
const MAX_NEEDS_PER_SHAPE: usize = 64;
/// Most shapes taken into the map.
const MAX_NODES: usize = 20_000;

/// The line role's value in the `Flow type` field.
pub const DEPENDS_FLOW: &str = "Depends on";

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub page: usize,
    pub shape: u64,
    pub name: String,
}

/// The dependency map of a drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DepMap {
    pub nodes: Vec<Node>,
    /// `needs[i]`: the nodes that node i needs.
    pub needs: Vec<Vec<usize>>,
    /// Names written in a `Depends on` field that match no shape: (node, the name).
    pub unresolved: Vec<(usize, String)>,
    /// The needs (a, b) that nobody wrote: worked out from the lines of the network drawing (a switch needs each device whose failure would cut it off
    /// from the way out). They are also in `needs`.
    pub implied: Vec<(usize, usize)>,
    /// The devices counted as the way out for `implied` (empty when none were worked out).
    pub exit: Vec<String>,
    /// The nodes that are network devices (a network line is drawn to them). They are part of what stops, but not of the start-up and shut-down order:
    /// looking after a host does not shut the network down.
    pub network: std::collections::BTreeSet<usize>,
}

/// Most shapes in a drawing for which the network's part of the needs is worked out (it is redone every time the window draws).
const MAX_SHAPES_FOR_NETWORK: usize = 5_000;

impl DepMap {
    /// Read the map from a drawing: each shape's `Depends on` field and the lines with the Depends On role.
    pub fn build(doc: &Document) -> DepMap {
        let mut m = DepMap::default();
        let mut by_key: HashMap<String, usize> = HashMap::new();
        let mut by_shape: HashMap<(usize, u64), usize> = HashMap::new();
        for (pi, s, name) in named_shapes(doc).into_iter().take(MAX_NODES) {
            let i = m.nodes.len();
            by_key.entry(host_key(&name)).or_insert(i);
            // A shape whose text differs from its Hostname is also found by the Hostname.
            if let Some(h) = field(s, HOSTNAME) {
                by_key.entry(host_key(h)).or_insert(i);
            }
            by_shape.insert((pi, s.id), i);
            m.nodes.push(Node { page: pi, shape: s.id, name });
        }
        m.needs = vec![Vec::new(); m.nodes.len()];
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        let mut add = |m: &mut DepMap, a: usize, b: usize| -> bool {
            if a != b && seen.insert((a, b)) {
                m.needs[a].push(b);
                return true;
            }
            false
        };
        for (pi, s, _) in named_shapes(doc) {
            let Some(&a) = by_shape.get(&(pi, s.id)) else { continue };
            let Some(list) = field(s, DEPENDS_ON) else { continue };
            for want in list.split([';', ',']).map(str::trim).filter(|w| !w.is_empty()).take(MAX_NEEDS_PER_SHAPE) {
                match by_key.get(&host_key(want)) {
                    Some(&b) => {
                        add(&mut m, a, b);
                    }
                    None => m.unresolved.push((a, want.chars().take(80).collect())),
                }
            }
        }
        for (pi, p) in doc.pages.iter().enumerate().filter(|(_, p)| !p.is_background) {
            for c in &p.connectors {
                if !c.data.iter().any(|d| d.label == crate::lineroles::FLOW_FIELD && d.value == DEPENDS_FLOW) {
                    continue;
                }
                let (Some(f), Some(t)) = (c.from.glued_shape(), c.to.glued_shape()) else { continue };
                if let (Some(&a), Some(&b)) = (by_shape.get(&(pi, f)), by_shape.get(&(pi, t))) {
                    add(&mut m, a, b);
                }
            }
        }
        // A host written as needing a switch also needs what that switch needs to reach the way out: the network's part is read from the drawn lines,
        // for every network device that something needs (and then for the devices those need).
        if m.needs.iter().any(|n| !n.is_empty()) && doc.pages.iter().map(|p| p.shapes.len()).sum::<usize>() <= MAX_SHAPES_FOR_NETWORK {
            let net = crate::netcheck::Net::build(doc, None);
            let up = crate::netcheck::upstream(&net, doc);
            let mut by_dev: HashMap<usize, Vec<usize>> = HashMap::new();
            for (d, x) in &up.needs {
                if let (Some(&a), Some(&b)) = (by_key.get(&host_key(d)), by_key.get(&host_key(x))) {
                    by_dev.entry(a).or_default().push(b);
                }
            }
            let mut todo: Vec<usize> = m.needs.iter().flatten().copied().filter(|b| by_dev.contains_key(b)).collect();
            let mut done: HashSet<usize> = HashSet::new();
            while let Some(d) = todo.pop() {
                if !done.insert(d) {
                    continue;
                }
                for &x in by_dev.get(&d).map(Vec::as_slice).unwrap_or_default() {
                    if add(&mut m, d, x) {
                        m.implied.push((d, x));
                    }
                    todo.push(x);
                }
            }
            m.network = up.devices.iter().filter_map(|d| by_key.get(&host_key(d)).copied()).collect();
            if !m.implied.is_empty() {
                m.exit = up.exit;
            }
        }
        m
    }

    pub fn is_empty(&self) -> bool {
        self.needs.iter().all(|n| n.is_empty())
    }

    /// Who needs each node: the reverse of `needs`.
    fn needed_by(&self) -> Vec<Vec<usize>> {
        let mut r = vec![Vec::new(); self.nodes.len()];
        for (a, bs) in self.needs.iter().enumerate() {
            for &b in bs {
                r[b].push(a);
            }
        }
        r
    }

    /// Everything that stops when node `i` fails: the ones that need it, and those that need them, and so on, each with how many steps away it is
    /// (1 = needs it directly), nearest first.
    pub fn blast_radius(&self, i: usize) -> Vec<(usize, usize)> {
        let rev = self.needed_by();
        let mut dist: HashMap<usize, usize> = HashMap::new();
        let mut queue = VecDeque::from([i]);
        dist.insert(i, 0);
        let mut out = Vec::new();
        while let Some(n) = queue.pop_front() {
            let d = dist[&n];
            for &w in &rev[n] {
                if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(w) {
                    e.insert(d + 1);
                    out.push((w, d + 1));
                    queue.push_back(w);
                }
            }
        }
        out
    }

    /// What node `i` needs, directly and through the things it needs, with the steps away, nearest first.
    pub fn needs_chain(&self, i: usize) -> Vec<(usize, usize)> {
        let mut dist: HashMap<usize, usize> = HashMap::new();
        let mut queue = VecDeque::from([i]);
        dist.insert(i, 0);
        let mut out = Vec::new();
        while let Some(n) = queue.pop_front() {
            let d = dist[&n];
            for &w in &self.needs[n] {
                if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(w) {
                    e.insert(d + 1);
                    out.push((w, d + 1));
                    queue.push_back(w);
                }
            }
        }
        out
    }

    /// The start-up order of everything that is part of a need, in steps: step 0 needs nothing, every later one needs only earlier ones. What is left
    /// over (needs that go round in a circle) comes back as the error, with the nodes in the circle and those waiting on it.
    pub fn startup_order(&self) -> Result<Vec<Vec<usize>>, Vec<usize>> {
        let n = self.nodes.len();
        // Network devices are left out: what a host needs from them is not started or stopped with the host.
        let keep = |i: usize| !self.network.contains(&i);
        let mut rev: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut waiting: Vec<usize> = vec![0; n];
        for a in (0..n).filter(|&a| keep(a)) {
            for &b in self.needs[a].iter().filter(|&&b| keep(b)) {
                rev[b].push(a);
                waiting[a] += 1;
            }
        }
        let involved: Vec<bool> = (0..n).map(|i| keep(i) && (waiting[i] > 0 || !rev[i].is_empty())).collect();
        let mut layer: Vec<usize> = (0..n).filter(|&i| involved[i] && waiting[i] == 0).collect();
        let (mut layers, mut done) = (Vec::new(), 0);
        while !layer.is_empty() {
            let mut next = Vec::new();
            for &i in &layer {
                for &w in &rev[i] {
                    waiting[w] -= 1;
                    if waiting[w] == 0 {
                        next.push(w);
                    }
                }
            }
            done += layer.len();
            layers.push(std::mem::take(&mut layer));
            layer = next;
        }
        let total = involved.iter().filter(|b| **b).count();
        if done < total {
            return Err((0..n).filter(|&i| involved[i] && waiting[i] > 0).collect());
        }
        Ok(layers)
    }

    /// The nodes that sit in a circle of needs (each needs itself, through others). Empty when there is none.
    pub fn circles(&self) -> Vec<usize> {
        match self.startup_order() {
            Ok(_) => Vec::new(),
            Err(stuck) => {
                // `stuck` also holds the nodes that merely wait on a circle; keep those that can reach themselves.
                stuck.into_iter().filter(|&i| self.needs_chain(i).iter().any(|&(w, _)| w == i) || self.reaches_self(i)).collect()
            }
        }
    }

    fn reaches_self(&self, i: usize) -> bool {
        let mut seen = HashSet::new();
        let mut stack: Vec<usize> = self.needs[i].clone();
        while let Some(n) = stack.pop() {
            if n == i {
                return true;
            }
            if seen.insert(n) {
                stack.extend(self.needs[n].iter().copied());
            }
        }
        false
    }

    pub fn name(&self, i: usize) -> &str {
        &self.nodes[i].name
    }
}

/// The text of a start-up and shut-down order, for copying into a runbook.
pub fn order_text(map: &DepMap) -> String {
    match map.startup_order() {
        Err(_) => "The needs go round in a circle: there is no start-up order until it is broken.".into(),
        Ok(layers) if layers.is_empty() => "No needs are written yet.".into(),
        Ok(layers) => {
            let names = |l: &Vec<usize>| l.iter().map(|&i| map.name(i)).collect::<Vec<_>>().join(", ");
            let mut t = String::from("Start-up order (the ones in a step can start together):\n");
            for (i, l) in layers.iter().enumerate() {
                t.push_str(&format!("  {}. {}\n", i + 1, names(l)));
            }
            t.push_str("Shut-down order:\n");
            for (i, l) in layers.iter().rev().enumerate() {
                t.push_str(&format!("  {}. {}\n", i + 1, names(l)));
            }
            t
        }
    }
}

/// The names in a `Depends on` value.
fn needs_in(value: &str) -> Vec<String> {
    value.split([';', ',']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect()
}

impl App {
    /// Set dependencies from the selection, without drawing a line. Select with clicks, in order: with `others_need_last`, the first shapes selected all depend
    /// on the last one selected ("these need that"); otherwise the first shape selected depends on all the others ("this needs those"). The names go into the
    /// `Depends on` data field of whoever needs something, next to what is already there.
    pub fn set_dependencies(&mut self, others_need_last: bool) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            self.status = "Depends On: select the shapes in order first (click one, then Shift-click the others)".into();
            return;
        }
        let (needers, needed): (Vec<u64>, Vec<u64>) = if others_need_last { (ids[..ids.len() - 1].to_vec(), vec![ids[ids.len() - 1]]) } else { (vec![ids[0]], ids[1..].to_vec()) };
        let page = self.cur();
        let mut names: Vec<(u64, String)> = Vec::new();
        for id in &needed {
            match page.shape(*id).map(|s| (s, name_of(s))) {
                Some((s, n)) if !(s.text.trim().is_empty() && field(s, HOSTNAME).is_none()) => names.push((*id, n)),
                _ => {
                    self.status = "Depends On: every shape needs a name (its text or a Hostname) to be named as what is needed".into();
                    return;
                }
            }
        }
        self.checkpoint();
        let mut changed = 0;
        for id in &needers {
            let own = self.cur().shape(*id).map(|s| host_key(&name_of(s))).unwrap_or_default();
            let Some(current) = self.cur().shape(*id).map(|s| field(s, DEPENDS_ON).unwrap_or("").to_string()) else { continue };
            let mut list = needs_in(&current);
            let before = list.len();
            for (_, n) in &names {
                if host_key(n) != own && !list.iter().any(|w| host_key(w) == host_key(n)) {
                    list.push(n.clone());
                }
            }
            if list.len() != before {
                if let Some(s) = self.cur_mut().shape_mut(*id) {
                    crate::multifield::set_field(s, DEPENDS_ON, &list.join("; "));
                }
                changed += 1;
            }
        }
        if changed == 0 {
            self.undo.pop();
            self.status = "Depends On: those dependencies are already set".into();
            return;
        }
        let what = if names.len() == 1 { names[0].1.clone() } else { format!("{} shapes", names.len()) };
        self.status = format!("{changed} shape{} now depend{} on {what} (see Servers > Dependencies)", if changed == 1 { "" } else { "s" }, if changed == 1 { "s" } else { "" });
    }

    /// Take the `Depends on` field off the selected shapes.
    pub fn clear_dependencies(&mut self) {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|i| self.cur().shape(*i).is_some_and(|s| field(s, DEPENDS_ON).is_some())).collect();
        if ids.is_empty() {
            self.status = "Depends On: none of the selected shapes has a Depends on field".into();
            return;
        }
        self.checkpoint();
        for id in &ids {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                s.data.retain(|d| !d.label.eq_ignore_ascii_case(DEPENDS_ON));
            }
        }
        self.status = format!("Cleared what {} shape{} depend{} on", ids.len(), if ids.len() == 1 { "" } else { "s" }, if ids.len() == 1 { "s" } else { "" });
    }

    /// Open the window; with one shape selected, it is the one asked about.
    pub fn open_dependencies(&mut self) {
        let one = self.selected_shapes().first().copied();
        self.feat.servers.deps_open = true;
        self.feat.servers.deps_focus = one.map(|id| (self.page, id));
    }

    /// Select what stops when the chosen shape fails.
    fn select_blast(&mut self, map: &DepMap, i: usize) {
        let page = map.nodes[i].page;
        let ids: Vec<u64> = map.blast_radius(i).iter().filter(|(w, _)| map.nodes[*w].page == page).map(|(w, _)| map.nodes[*w].shape).collect();
        if page != self.page {
            self.switch_page(page);
        }
        self.selection = ids.iter().map(|id| Sel::Shape(*id)).collect();
        self.status = format!("Selected the {} shape(s) on this page that stop if {} fails", ids.len(), map.name(i));
    }

    pub fn dependencies_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.servers.deps_open;
        let map = DepMap::build(&self.doc);
        let focus = self.feat.servers.deps_focus.and_then(|(p, id)| map.nodes.iter().position(|n| n.page == p && n.shape == id));
        let mut new_focus: Option<usize> = None;
        let mut select = false;
        let mut copy = false;
        let mut draw = false;
        let mut go: Option<(usize, u64)> = None;
        crate::app::window("Service Dependencies").open(&mut open).default_width(520.0).default_height(520.0).default_pos(egui::pos2(300.0, 120.0)).show(ctx, |ui| {
            if map.is_empty() {
                ui.label(&*crate::locale::t("No needs are written yet. Three ways: click one shape, then Shift-click the others, and use Depends On Selected (Servers tab) to say who needs whom; click Depends On Line and drag from the thing that needs to the thing it needs; or type a Depends on data field (names separated by ; or ,). Once a host needs a switch, what the switch needs to reach the edge is worked out for you from the network lines."));
                if !map.unresolved.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("{} name(s) in Depends on fields match no shape, for example {}.", map.unresolved.len(), map.unresolved[0].1)).color(egui::Color32::from_rgb(0xB2, 0x6A, 0x00)));
                }
                return;
            }
            let edges: usize = map.needs.iter().map(|n| n.len()).sum();
            ui.label(RichText::new(format!("{} needs between {} shapes.", edges, map.nodes.iter().enumerate().filter(|(i, _)| !map.needs[*i].is_empty() || map.needs.iter().any(|n| n.contains(i))).count())).size(11.0).weak());
            if !map.implied.is_empty() {
                ui.label(RichText::new(crate::locale::tf("{} of them were worked out from the lines of the network drawing: a device needs each device whose failure would cut it off from {}.", &[&map.implied.len(), &map.exit.join(", ")])).size(11.0).weak());
            }
            let circle = map.circles();
            if !circle.is_empty() {
                ui.label(RichText::new(format!("\u{26A0} These need each other round in a circle, so there is no start-up order: {}", circle.iter().take(8).map(|&i| map.name(i)).collect::<Vec<_>>().join(", "))).color(egui::Color32::from_rgb(0xC6, 0x28, 0x28)));
            }
            if !map.unresolved.is_empty() {
                let (n, name) = &map.unresolved[0];
                ui.label(RichText::new(format!("\u{26A0} {} name(s) in Depends on fields match no shape (first: {} needs \"{}\").", map.unresolved.len(), map.name(*n), name)).color(egui::Color32::from_rgb(0xB2, 0x6A, 0x00)));
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("If this fails:"));
                let current = focus.map(|i| map.name(i).to_string()).unwrap_or_else(|| "choose a shape".into());
                egui::ComboBox::from_id_salt("dep_focus").selected_text(current).width(220.0).show_ui(ui, |ui| {
                    let mut idx: Vec<usize> = (0..map.nodes.len()).filter(|&i| !map.needs[i].is_empty() || map.needs.iter().any(|n| n.contains(&i))).collect();
                    idx.sort_by_key(|&i| map.name(i).to_lowercase());
                    for i in idx.into_iter().take(500) {
                        if ui.selectable_label(focus == Some(i), map.name(i)).clicked() {
                            new_focus = Some(i);
                        }
                    }
                });
            });
            egui::ScrollArea::vertical().id_salt("dep_scroll").max_height(340.0).show(ui, |ui| {
                if let Some(f) = focus {
                    let blast = map.blast_radius(f);
                    ui.label(RichText::new(if blast.is_empty() { format!("Nothing needs {}: its failure stops nothing else.", map.name(f)) } else { format!("{} stop{} with it ({} directly):", blast.len(), if blast.len() == 1 { "s" } else { "" }, blast.iter().filter(|b| b.1 == 1).count()) }).strong());
                    for (w, d) in blast.iter().take(300) {
                        let n = &map.nodes[*w];
                        if ui.add(egui::Button::new(format!("{}{}", "    ".repeat(d - 1), n.name)).frame(false)).on_hover_text(if *d == 1 { "Needs it directly. Click to go to it" } else { "Needs it through other shapes. Click to go to it" }).clicked() {
                            go = Some((n.page, n.shape));
                        }
                    }
                    let up = map.needs_chain(f);
                    if !up.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("{} needs: {}", map.name(f), up.iter().take(40).map(|(w, _)| map.name(*w)).collect::<Vec<_>>().join(", "))).size(11.0).weak());
                    }
                    ui.add_space(6.0);
                }
                ui.label(RichText::new(&*crate::locale::t("Order")).strong());
                if !map.network.is_empty() {
                    ui.label(RichText::new(&*crate::locale::t("Network devices are left out of the order: looking after a host does not shut the network down.")).size(11.0).weak());
                }
                for line in order_text(&map).lines() {
                    ui.label(RichText::new(line).monospace().size(11.5));
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(focus.is_some(), egui::Button::new(&*crate::locale::t("Select what stops"))).on_hover_text(&*crate::locale::t("Select the shapes on the page that stop when the chosen one fails")).clicked() {
                    select = true;
                }
                if ui.button(&*crate::locale::t("Draw as a page")).on_hover_text(&*crate::locale::t("Make a new page that draws the needs: what everything stands on at the top, an arrow from each shape to what it needs. With a shape chosen above, only it, what it needs and what stops with it")).clicked() {
                    draw = true;
                }
                if ui.button(&*crate::locale::t("Copy the order")).on_hover_text(&*crate::locale::t("Copy the start-up and shut-down order as text for a runbook")).clicked() {
                    copy = true;
                }
            });
        });
        self.feat.servers.deps_open = open;
        if let Some(i) = new_focus {
            self.feat.servers.deps_focus = Some((map.nodes[i].page, map.nodes[i].shape));
        }
        if select && let Some(f) = focus {
            self.select_blast(&map, f);
        }
        if draw {
            self.draw_dependency_page(self.feat.servers.deps_focus);
        }
        if copy {
            ctx.copy_text(order_text(&map));
            self.status = "Copied the start-up and shut-down order".into();
        }
        if let Some((p, id)) = go {
            self.go_to_shape(p, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn add(a: &mut App, name: &str, needs: &str, x: f32) -> u64 {
        let id = a.add_shape(ShapeKind::Server, eframe::egui::pos2(x, 300.0));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.text = name.into();
        if !needs.is_empty() {
            crate::multifield::set_field(s, DEPENDS_ON, needs);
        }
        id
    }

    fn index(m: &DepMap, name: &str) -> usize {
        m.nodes.iter().position(|n| n.name == name).unwrap_or_else(|| panic!("{name} is not in the map"))
    }

    #[test]
    fn blast_radius_and_start_order_follow_the_needs() {
        let mut a = app();
        // The web site needs the app and the cache; the app needs the database and the directory; the database needs storage.
        add(&mut a, "web", "app; cache", 100.0);
        add(&mut a, "app", "db, dc", 200.0);
        add(&mut a, "cache", "", 300.0);
        add(&mut a, "db", "storage", 400.0);
        add(&mut a, "dc", "", 500.0);
        add(&mut a, "storage", "", 600.0);
        add(&mut a, "lonely", "", 700.0);
        let m = DepMap::build(&a.doc);
        let names = |v: Vec<(usize, usize)>| v.into_iter().map(|(i, d)| (m.name(i).to_string(), d)).collect::<Vec<_>>();
        assert_eq!(names(m.blast_radius(index(&m, "storage"))), [("db".to_string(), 1), ("app".to_string(), 2), ("web".to_string(), 3)]);
        assert!(m.blast_radius(index(&m, "lonely")).is_empty());
        assert_eq!(m.blast_radius(index(&m, "web")).len(), 0);
        assert_eq!(names(m.needs_chain(index(&m, "app"))).len(), 3);
        // Start-up: what needs nothing first, every shape after what it needs; the unrelated one is not listed.
        let layers = m.startup_order().unwrap();
        let step_of = |n: &str| layers.iter().position(|l| l.contains(&index(&m, n))).unwrap();
        assert!(step_of("storage") < step_of("db") && step_of("db") < step_of("app") && step_of("app") < step_of("web"));
        assert!(step_of("cache") < step_of("web") && step_of("dc") < step_of("app"));
        assert!(layers.iter().flatten().all(|&i| m.name(i) != "lonely"));
        let text = order_text(&m);
        assert!(text.starts_with("Start-up order"));
        // The shut-down list is the start-up list backwards: web first, storage last among the chain.
        let shut = text.split("Shut-down order:").nth(1).unwrap();
        assert!(shut.find("web").unwrap() < shut.find("storage").unwrap());
        assert!(m.circles().is_empty());
    }

    #[test]
    fn lines_with_the_role_and_domains_and_unknown_names_are_handled() {
        let mut a = app();
        let w = add(&mut a, "Web01", "db01.corp.local; ghost", 100.0);
        let _db = add(&mut a, "db01", "", 300.0);
        let b = add(&mut a, "batch", "", 500.0);
        // A line from the batch server to the web server with the role: batch needs web.
        let cid = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: b }, End::Shape { shape: w }, Routing::Straight));
        a.selection = vec![Sel::Conn(cid)];
        a.set_line_role(crate::lineroles::Role::DependsOn);
        let m = DepMap::build(&a.doc);
        assert_eq!(m.blast_radius(index(&m, "db01")).len(), 2, "web needs db01 by its domain name, batch needs web");
        assert_eq!(m.unresolved.len(), 1);
        assert_eq!(m.unresolved[0].1, "ghost");
        // The first line of a plain line (no role) does not count.
        let cid2 = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(cid2, End::Shape { shape: w }, End::Shape { shape: b }, Routing::Straight));
        assert_eq!(DepMap::build(&a.doc).needs.iter().map(|n| n.len()).sum::<usize>(), 2);
    }

    #[test]
    fn a_circle_of_needs_has_no_start_order_and_is_named() {
        let mut a = app();
        add(&mut a, "a", "b", 100.0);
        add(&mut a, "b", "c", 200.0);
        add(&mut a, "c", "a", 300.0);
        add(&mut a, "waits", "a", 400.0);
        let m = DepMap::build(&a.doc);
        assert!(m.startup_order().is_err());
        let circle: Vec<&str> = m.circles().into_iter().map(|i| m.name(i)).collect();
        assert_eq!(circle.len(), 3, "{circle:?}");
        assert!(!circle.contains(&"waits"));
        assert!(order_text(&m).contains("circle"));
        // A shape that needs itself is ignored, and an empty drawing has no needs.
        let mut b = app();
        add(&mut b, "x", "x", 100.0);
        assert!(DepMap::build(&b.doc).is_empty());
        assert!(order_text(&DepMap::build(&b.doc)).contains("No needs"));
    }

    #[test]
    fn selecting_what_stops_selects_those_shapes_on_the_page() {
        let mut a = app();
        let w = add(&mut a, "web", "db", 100.0);
        let d = add(&mut a, "db", "", 300.0);
        let _o = add(&mut a, "other", "", 500.0);
        a.selection = vec![Sel::Shape(d)];
        a.open_dependencies();
        assert!(a.feat.servers.deps_open);
        assert_eq!(a.feat.servers.deps_focus, Some((a.page, d)));
        let m = DepMap::build(&a.doc);
        a.select_blast(&m, index(&m, "db"));
        assert_eq!(a.selection, vec![Sel::Shape(w)]);
    }

    #[test]
    fn dependencies_are_set_from_the_selection_in_both_directions_without_drawing() {
        let mut a = app();
        let (w1, w2, db, san) = (add(&mut a, "web01", "", 100.0), add(&mut a, "web02", "dc01", 200.0), add(&mut a, "db01", "", 300.0), add(&mut a, "san01", "", 400.0));
        // Click web01 and web02, then Shift-click db01: the first two need the last one.
        a.selection = vec![Sel::Shape(w1), Sel::Shape(w2), Sel::Shape(db)];
        a.set_dependencies(true);
        let needs = |a: &App, id: u64| field(a.cur().shape(id).unwrap(), DEPENDS_ON).map(str::to_string);
        assert_eq!(needs(&a, w1).as_deref(), Some("db01"));
        assert_eq!(needs(&a, w2).as_deref(), Some("dc01; db01"), "what was there stays");
        assert_eq!(needs(&a, db), None, "the one needed gets nothing");
        assert!(a.status.contains("2 shapes now depend on db01"), "{}", a.status);
        // The same again changes nothing and leaves no undo step.
        let undo = a.undo.len();
        a.set_dependencies(true);
        assert_eq!(a.undo.len(), undo);
        assert!(a.status.contains("already set"));
        // The other direction: db01 first, then everything it needs.
        a.selection = vec![Sel::Shape(db), Sel::Shape(san)];
        a.set_dependencies(false);
        assert_eq!(needs(&a, db).as_deref(), Some("san01"));
        // The map reads them like any other need: what stops with san01 is db01 and the web shapes.
        let m = DepMap::build(&a.doc);
        let stops: Vec<&str> = m.blast_radius(index(&m, "san01")).into_iter().map(|(i, _)| m.name(i)).collect();
        assert!(stops.contains(&"db01") && stops.contains(&"web01") && stops.contains(&"web02"), "{stops:?}");
        // A shape never depends on itself, one shape is not enough, and a nameless shape cannot be named as needed.
        a.selection = vec![Sel::Shape(db), Sel::Shape(db)];
        a.set_dependencies(true);
        a.selection = vec![Sel::Shape(w1)];
        a.set_dependencies(true);
        assert!(a.status.contains("select the shapes in order"));
        let blank = a.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(500.0, 300.0));
        a.cur_mut().shape_mut(blank).unwrap().text.clear();
        a.selection = vec![Sel::Shape(w1), Sel::Shape(blank)];
        a.set_dependencies(true);
        assert!(a.status.contains("needs a name"), "{}", a.status);
        // Clearing, and undo.
        a.selection = vec![Sel::Shape(w1), Sel::Shape(w2)];
        a.clear_dependencies();
        assert!(needs(&a, w1).is_none() && needs(&a, w2).is_none());
        a.do_undo();
        assert!(needs(&a, w1).is_some());
    }
}
