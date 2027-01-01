// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! What the Network tab buttons and the right-click entries do to the app: run a check, open its window, select around a device.

use super::*;

impl App {
    /// The network to examine: every page when the window says so (and there are several), else the page on screen.
    pub(super) fn net_for_check(&mut self) -> Net {
        let net = Net::build(&self.doc, if self.netcheck.all_pages && self.doc.pages.len() > 1 { None } else { Some(self.page) });
        // The questions this drawing raises (an answer of "no" splits the device, so it does not come back).
        self.ip_offers = net.ip_offers.clone();
        net
    }

    /// An answer to the question in the results window. The check that is showing is run again at once, so the window (and the path that Draw would draw)
    /// is never left showing a result from before the answer.
    pub fn answer_ip_offer(&mut self, offer: &IpOffer, yes: bool) {
        if yes {
            self.accept_ip_offer(offer);
        } else {
            self.decline_ip_offer(offer);
        }
        self.rerun_netcheck();
        if !yes {
            // (The rerun sets its own status; the answer's is the one to read.)
            self.status = crate::locale::tf("\"{}\" on different pages is now treated as different devices: Trace Path will not cross from one to the other", &[&offer.name]);
        }
    }

    /// "Yes, the same device": the IP address goes to the drawings of it that have none. One undo step.
    pub fn accept_ip_offer(&mut self, offer: &IpOffer) {
        self.checkpoint();
        let mut n = 0;
        for t in &offer.targets {
            let Some(s) = self.doc.pages.get_mut(t.page).and_then(|p| p.shape_mut(t.shape)) else { continue };
            match s.data.iter_mut().find(|d| matches!(d.label.trim().to_lowercase().as_str(), "ip address" | "ip")) {
                Some(d) => d.value = offer.ip.clone(),
                None => s.data.push(DataField { label: "IP Address".into(), value: offer.ip.clone() }),
            }
            n += 1;
        }
        self.ip_offers.retain(|o| o.key != offer.key);
        self.status = crate::locale::tf("Added the IP address {} to {} shape(s) named \"{}\"", &[&offer.ip, &n, &offer.name]);
    }

    /// "No, different devices": each page's drawing of it becomes its own device (saved with the drawing, one undo step), so a trace does not cross between them.
    pub fn decline_ip_offer(&mut self, offer: &IpOffer) {
        self.checkpoint();
        self.doc.apart.insert(offer.key.clone());
        self.ip_offers.retain(|o| o.key != offer.key);
        self.status = crate::locale::tf("\"{}\" on different pages is now treated as different devices: Trace Path will not cross from one to the other", &[&offer.name]);
    }

    pub(super) fn multi_page(&self) -> bool {
        self.netcheck.all_pages && self.doc.pages.len() > 1
    }

    pub(super) fn scope_note(&self, net: &Net) -> String {
        // (The warnings come from the name checks in Net::build.)
        let scope = if self.multi_page() { format!("all {} pages", self.doc.pages.len()) } else { "this page".to_string() };
        let mut s = format!("Looking across {scope}: {} devices, {} links.", net.device_count(), net.line_count());
        if self.multi_page() && !net.shared.is_empty() {
            let list: Vec<&str> = net.shared.iter().take(8).map(String::as_str).collect();
            s += &format!(" Drawn on more than one page and treated as the same device: {}{}.", list.join(", "), if net.shared.len() > 8 { ", ..." } else { "" });
        }
        // Doubts about which shapes are the same device, each on a line of its own (the window shows them in amber).
        for w in &net.warnings {
            s += &format!("\n{CHECK_MARK}{w}");
        }
        s
    }

    /// Right-click > Set as spanning tree root: this device gets STP priority 4096 wherever it is drawn (a device on several pages is one
    /// device), and any other device with a priority that low is moved to 8192 so this one wins.
    pub fn set_stp_root(&mut self, id: u64) {
        let Some(me) = self.cur().shape(id).map(|s| identity_in(&self.doc.apart, self.page, s)) else { return };
        self.checkpoint();
        let name = self.cur().shape(id).map(name_of).unwrap_or_default();
        let apart = self.doc.apart.clone();
        for (pi, p) in self.doc.pages.iter_mut().enumerate() {
            for s in p.shapes.iter_mut().filter(|s| is_device(s)) {
                let mine = identity_in(&apart, pi, s) == me;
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
        let Some(me) = self.cur().shape(id).map(|s| identity_in(&self.doc.apart, self.page, s)) else { return };
        self.checkpoint();
        let apart = self.doc.apart.clone();
        for (pi, p) in self.doc.pages.iter_mut().enumerate() {
            for s in p.shapes.iter_mut().filter(|s| is_device(s) && identity_in(&apart, pi, s) == me) {
                s.data.retain(|f| !STP_LABELS.contains(&f.label.to_lowercase().as_str()));
            }
        }
        self.status = "Spanning tree priority cleared: the root is guessed again".into();
    }

    /// Go to a device: its page opens (fitted, when the page changes), it is selected, and if it is out of sight or too near the edge of the
    /// drawing area the view is moved so it sits in the middle (the zoom is kept).
    pub fn reveal_spot(&mut self, s: Spot) {
        let Some(center) = self.doc.pages.get(s.page).and_then(|p| p.shape(s.shape)).map(|sh| sh.center) else { return };
        let changed_page = s.page != self.page;
        self.switch_page(s.page);
        self.selection = vec![Sel::Shape(s.shape)];
        let area = self.canvas_rect;
        if !changed_page && area != egui::Rect::NOTHING && area.width() > 0.0 && self.zoom.is_finite() && self.zoom > 0.0 {
            let on_screen = area.min + self.pan + center.to_vec2() * self.zoom;
            if !area.shrink(40.0).contains(on_screen) {
                self.pan = area.size() * 0.5 - center.to_vec2() * self.zoom;
            }
        }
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

    pub(super) fn run_trace(&mut self, a: Spot, b: Spot) {
        let net = self.net_for_check();
        let all = self.netcheck.all_pages;
        let resolve = |s: Spot| self.doc.pages.get(s.page).and_then(|p| p.shape(s.shape)).map(|sh| (net.find(s.page, sh), name_of(sh)));
        let (Some((da, na)), Some((db, nb))) = (resolve(a), resolve(b)) else { return };
        let title = format!("Path from {na} to {nb}");
        let note = self.scope_note(&net);
        let multi = self.multi_page();
        let logic = self.net_logic;
        let vlan = self.net_trace_vlan.trim().parse::<u16>().ok().filter(|v| (1..=4094).contains(v));
        let result = match (da, db) {
            (Some(x), Some(y)) => match guarded(|| trace_path_vlan(&net, &self.doc, x, y, multi, logic, vlan)) {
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
                // With a VLAN chosen: is it the VLAN that stops the path? Then name the lines on the way that do not carry it.
                let mut findings: Vec<Finding> = Vec::new();
                let mut why = String::new();
                // Routed logic that could not follow the packet says where it stopped.
                if logic == Logic::Routed
                    && let (Some(x), Some(y)) = (da, db)
                    && let Err(e) = routed_path(&net, &self.doc, x, y, &lines_blocking(&net, vlan))
                {
                    why = format!(" {e}.");
                }
                if let (Some(v), (Some(x), Some(y))) = (vlan, (da, db))
                    && let Some(open_path) = trace_path_vlan(&net, &self.doc, x, y, multi, logic, None)
                {
                    for h in &open_path.hops {
                        if let Some(e) = net.edges.iter().find(|e| (e.page, e.conn) == h.conn).filter(|e| e.blocks(v)) {
                            findings.push(Finding { kind: Kind::LinkProblem, spot: h.spot, conn: Some(h.conn), text: format!("{} carries {}, not VLAN {v}", h.text, e.carries_text()) });
                        }
                    }
                    why = format!("{why} VLAN {v} can't get from {na} to {nb}: {} the line{} on the way that {} it (listed below; click one to go to it).", findings.len(), if findings.len() == 1 { "" } else { "s" }, if findings.len() == 1 { "does not carry" } else { "do not carry" });
                }
                self.status = if findings.is_empty() { "No path: those two devices are not connected".into() } else { format!("VLAN {} is blocked on {} line{}", vlan.unwrap_or(0), findings.len(), if findings.len() == 1 { "" } else { "s" }) };
                let hint = if !all && self.doc.pages.len() > 1 { " Try \"Look across all pages\": they may be joined through another page." } else { "" };
                let text = if why.is_empty() { format!("{note} There is no path of lines between these two devices.{hint}") } else { format!("{note}{why}") };
                if logic == Logic::Routed && !why.is_empty() {
                    self.status = "Routed path: it cannot be followed (the window says where it stops)".into();
                }
                self.netcheck = NetCheckState { open: true, title, findings, more: 0, trace: None, note: text, all_pages: all, last: Some(Action::Trace(a, b)), roots: Vec::new(), root: None };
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

    pub(super) fn run_failure(&mut self, device: Option<Spot>, conn: Option<(usize, u64)>, root_name: Option<String>) {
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
            self.status = "Canceled".into();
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
            Some(Pick::TraceFirst) => crate::locale::t("Trace Path: click the first device").into_owned(),
            Some(Pick::TraceSecond(a)) => {
                let name = self.doc.pages.get(a.page).and_then(|p| p.shape(a.shape)).map(name_of).unwrap_or_default();
                format!("Trace Path: now click the second device (the path starts at {name})")
            }
            _ => crate::locale::t("Failure Test: click the device that fails").into_owned(),
        };
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("net-pick-banner")).order(egui::Order::Foreground).anchor(Align2::CENTER_TOP, egui::vec2(0.0, 150.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(Color32::from_rgb(0xE8, 0xF1, 0xFB)).stroke(Stroke::new(1.5, Color32::from_rgb(0x1F, 0x6F, 0xD1))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(text).strong().color(Color32::from_rgb(0x12, 0x3F, 0x7A)));
                    if ui.button(&*crate::locale::t("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        });
        if cancel {
            self.net_pick = None;
            self.status = "Canceled".into();
        }
        ctx.request_repaint();
    }

    /// Right-click > Select downstream / Select within N hops: the devices that depend on this one (further from the core, reached only by going
    /// further away), or those within N lines of it, on the page on screen.
    pub fn select_around(&mut self, id: u64, hops: Option<usize>) {
        let net = Net::build(&self.doc, if self.multi_page() { None } else { Some(self.page) });
        let Some(me) = self.cur().shape(id).and_then(|s| net.find(self.page, s)) else {
            self.status = "That device has no lines to follow".into();
            return;
        };
        let n = net.devices.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for e in &net.edges {
            adj[e.a].push(e.b);
            adj[e.b].push(e.a);
        }
        let mut reach = vec![false; n];
        reach[me] = true;
        let mut queue = VecDeque::from([(me, 0usize)]);
        match hops {
            Some(limit) => {
                while let Some((x, d)) = queue.pop_front() {
                    if d == limit {
                        continue;
                    }
                    for &y in &adj[x] {
                        if !reach[y] {
                            reach[y] = true;
                            queue.push_back((y, d + 1));
                        }
                    }
                }
            }
            None => {
                // Distance from the core; downstream only ever steps to a device further away.
                let Some(root) = guess_root(&net) else { return };
                let mut depth = vec![usize::MAX; n];
                depth[root] = 0;
                let mut q = VecDeque::from([root]);
                while let Some(x) = q.pop_front() {
                    for &y in &adj[x] {
                        if depth[y] == usize::MAX {
                            depth[y] = depth[x] + 1;
                            q.push_back(y);
                        }
                    }
                }
                while let Some((x, _)) = queue.pop_front() {
                    for &y in &adj[x] {
                        if !reach[y] && depth[y] != usize::MAX && depth[y] > depth[x] {
                            reach[y] = true;
                            queue.push_back((y, 0));
                        }
                    }
                }
            }
        }
        let ids: Vec<u64> = self.cur().shapes.iter().filter(|s| net.find(self.page, s).is_some_and(|d| reach[d])).map(|s| s.id).collect();
        self.status = match hops {
            Some(h) => format!("Selected {} device{} within {h} hop{} of {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, if h == 1 { "" } else { "s" }, net.name(me)),
            None => format!("Selected {} device{}: {} and everything below it (measured from {})", ids.len(), if ids.len() == 1 { "" } else { "s" }, net.name(me), guess_root(&net).map(|r| net.name(r).to_string()).unwrap_or_default()),
        };
        self.selection = ids.into_iter().map(Sel::Shape).collect();
    }

    /// Network tab > Spanning Tree: the root bridge and the blocked lines of every connected part of the drawing, marked on the page.
    pub fn run_stp(&mut self) {
        let net = self.net_for_check();
        let all = self.netcheck.all_pages;
        let page = self.page;
        let Some((findings, guessed)) = guarded(|| stp_findings(&net, &self.doc, page)) else {
            self.status = CHECK_FAILED.into();
            return;
        };
        let blocked = findings.iter().filter(|f| f.kind == Kind::StpBlocked).count();
        let mut note = format!("{} Each connected part elects a root bridge (the lowest STP priority; none written: the device that looks like the core); every other switch keeps its cheapest link to the root and the rest are blocked (gray). Blue is a root.", self.scope_note(&net));
        if guessed > 0 {
            note += &format!(" {guessed} part{} {} a loop but no STP priority is written anywhere in it, so the root is a guess (on real switches the lowest MAC address would win): right-click the device you want and choose Set as spanning tree root.", if guessed == 1 { "" } else { "s" }, if guessed == 1 { "has" } else { "have" });
        }
        self.status = format!("Spanning tree: {blocked} line{} blocked", if blocked == 1 { "" } else { "s" });
        self.netcheck = NetCheckState { open: true, title: "Spanning tree".into(), findings, more: 0, trace: None, note, all_pages: all, last: Some(Action::Stp), roots: Vec::new(), root: None };
    }

    /// Network tab > Trunk Check: lines whose two ends disagree, trunks that carry nothing, native VLANs outside their own allowed list.
    pub fn run_trunk_check(&mut self) {
        let all = self.netcheck.all_pages;
        let pages: Vec<usize> = if self.multi_page() { (0..self.doc.pages.len()).filter(|i| self.doc.pages[*i].generated.is_none() && !self.doc.pages[*i].is_background).collect() } else { vec![self.page] };
        let Some((findings, judged)) = guarded(|| trunk_findings(&self.doc, &pages)) else {
            self.status = CHECK_FAILED.into();
            return;
        };
        let note = format!("{} trunk and access lines with VLAN information were looked at. A line with none is not judged: the two ends can only disagree where From Config read both configs, so paste both ends' configs there (or write the VLAN data on the line) first.", judged);
        self.status = if findings.is_empty() { "Trunk check: nothing wrong written on any line".into() } else { format!("Trunk check: {} line{} to look at", findings.len(), if findings.len() == 1 { "" } else { "s" }) };
        self.netcheck = NetCheckState { open: true, title: "Trunk check".into(), findings, more: 0, trace: None, note, all_pages: all, last: Some(Action::Trunks), roots: Vec::new(), root: None };
    }

    /// Network tab > Uplink Load: the devices whose uplinks carry far less than the links below them (down : up above the limit).
    pub fn run_oversub(&mut self, root_name: Option<String>) {
        let net = self.net_for_check();
        let all = self.netcheck.all_pages;
        let root = root_name.as_ref().and_then(|n| net.devices.iter().position(|d| &d.name == n)).or_else(|| guess_root(&net));
        let Some(root) = root else {
            self.status = "Nothing to check: no devices are linked".into();
            return;
        };
        let roots: Vec<String> = net.devices.iter().map(|d| d.name.clone()).collect();
        let limit = self.net_oversub_limit;
        let page = self.page;
        // Ports a switch has beyond the lines drawn (its Access ports data or its model), when asked for.
        let mut ports: HashMap<usize, (u32, f64)> = HashMap::new();
        if self.net_count_ports {
            for (i, d) in net.devices.iter().enumerate() {
                if let Some(p) = d.spots.iter().find_map(|s| self.doc.pages.get(s.page).and_then(|p| p.shape(s.shape))).and_then(access_ports) {
                    ports.insert(i, p);
                }
            }
        }
        let Some((findings, judged, unknown)) = guarded(|| oversubscription_with(&net, root, limit, page, &ports)) else {
            self.status = CHECK_FAILED.into();
            return;
        };
        let unknown_note = if unknown > 0 { format!(" {unknown} link{} {} no Speed written and {} taken as 1 Gbit/s: set the Speed on {} (right-click the line > Set link speed, or From Config reads a speed hard-coded on a port) for a true ratio.", if unknown == 1 { "" } else { "s" }, if unknown == 1 { "has" } else { "have" }, if unknown == 1 { "is" } else { "are" }, if unknown == 1 { "it" } else { "them" }) } else { String::new() };
        let counted = if self.net_count_ports { format!(" Each switch's undrawn access ports are counted too ({} switches have a port count).", ports.len()) } else { String::new() };
        let note = format!("{} Measured toward {}: each device's drawn links up against the links below it, {judged} device{} with both.{counted} The speed of a link is the Speed written on it (what it really runs at: a 25G port with a 10G optic is a 10G link), not what the port could do; only drawn links count.{unknown_note}", self.scope_note(&net), net.name(root), if judged == 1 { "" } else { "s" });
        self.status = if findings.is_empty() { format!("Uplink load: nothing above {limit}:1") } else { format!("Uplink load: {} device{} above {limit}:1", findings.len(), if findings.len() == 1 { "" } else { "s" }) };
        let root_name = net.name(root).to_string();
        self.netcheck = NetCheckState { open: true, title: "Uplink load".into(), findings, more: 0, trace: None, note, all_pages: all, last: Some(Action::Oversub { root: Some(root_name.clone()) }), roots, root: Some(root_name) };
    }

    pub(super) fn rerun_netcheck(&mut self) {
        match self.netcheck.last.clone() {
            Some(Action::Weak) => self.find_weak_points(),
            Some(Action::Oversub { root }) => self.run_oversub(root),
            Some(Action::Trunks) => self.run_trunk_check(),
            Some(Action::Stp) => self.run_stp(),
            Some(Action::Trace(a, b)) => self.run_trace(a, b),
            Some(Action::Fail { device, conn, root }) => self.run_failure(device, conn, root),
            None => {}
        }
    }
}
