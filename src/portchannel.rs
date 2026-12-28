// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A port channel (link aggregation): one line turned into a bundle of several that run side by side, with an oval round them to mark the bundle. The extra lines
//! are copies of the first that follow its route (the same way the lines drawn from neighbor data for a dual uplink do), so they stay together when anything moves.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, vec2};

/// How far apart the lines of a bundle run (pixels).
const GAP: f32 = 7.0;
/// How far (pixels) another line of a bundle can be from the first and still be ringed with it by the oval.
const NEAR: f32 = 90.0;
/// The most lines a bundle can have.
pub const MAX_LINKS: usize = 16;

/// Where each extra line (the 2nd, 3rd...) runs, as its sideways distance from the first: alternately to one side and the other, so the bundle is centred on the
/// original line.
pub fn offsets(links: usize) -> Vec<f32> {
    (1..links.clamp(1, MAX_LINKS)).map(|j| if j % 2 == 1 { j.div_ceil(2) as f32 * GAP } else { -((j / 2) as f32) * GAP }).collect()
}

/// The answer to the stack question: the switches at each end and, for each extra link, which one it uses at each end.
pub type StackPicks<'a> = (&'a [(u64, String)], &'a [(u64, String)], &'a [(usize, usize)]);

/// The question asked before a port channel is made on a line whose end is a stack: which switch of the stack each extra link should come from.
#[derive(Clone, Debug)]
pub struct BundleAsk {
    pub lead: u64,
    pub links: usize,
    pub ring: bool,
    /// The switches at each end (more than one for a stack, one for an ordinary device) with a name to show for each.
    pub a_units: Vec<(u64, String)>,
    pub b_units: Vec<(u64, String)>,
    /// For each extra link: which switch (a place in the lists above) it uses at each end.
    pub picks: Vec<(usize, usize)>,
    /// The names of the devices at each end, for the question.
    pub a_name: String,
    pub b_name: String,
}

impl App {
    /// The name that makes two units "the same device": a stack's name for each of its units, otherwise the shape itself.
    fn device_key(&self, shape: u64) -> String {
        self.cur().shape(shape).and_then(|s| s.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()).map(|d| format!("stack:{}", d.value))).unwrap_or_else(|| format!("shape:{shape}"))
    }

    /// The switches a device is made of: every unit of its stack, top to bottom (one entry for an ordinary device), each with a name to show.
    pub fn stack_units(&self, shape: u64) -> Vec<(u64, String)> {
        let page = self.cur();
        let Some(me) = page.shape(shape) else { return Vec::new() };
        let name_of = |s: &Shape, k: usize| {
            let host = s.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string());
            host.or_else(|| Some(s.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty())).unwrap_or_else(|| crate::locale::tf("Switch {}", &[&(k + 1)]))
        };
        let Some(stack) = me.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()).map(|d| d.value.clone()) else { return vec![(shape, name_of(me, 0))] };
        let mut units: Vec<&Shape> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Stack" && d.value == stack)).collect();
        units.sort_by(|a, b| a.center.y.total_cmp(&b.center.y).then(a.center.x.total_cmp(&b.center.x)));
        units.iter().enumerate().map(|(k, s)| (s.id, name_of(s, k))).collect()
    }

    /// The name of the device at a line's end, for the question: its stack's name, or its label.
    fn end_device_name(&self, shape: u64) -> String {
        let Some(s) = self.cur().shape(shape) else { return String::new() };
        s.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()).map(|d| d.value.clone()).or_else(|| s.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string())).unwrap_or_else(|| s.text.lines().next().unwrap_or("").trim().to_string())
    }

    /// The one action behind the "Port channel" buttons: one selected line becomes a bundle of 2; two or more selected lines between the same two devices are merged into
    /// one bundle (lines between the same two units become side-by-side lines, each keeping its own labels and port names; lines between the units of two stacks stay
    /// exactly where they are and only get the oval).
    pub fn bundle_selected_lines(&mut self) {
        let lines = self.selected_conns();
        match lines.len() {
            0 => self.status = "Port channel: select a line first".into(),
            1 => {
                let ring = self.bundle_ring;
                self.make_port_channel(2, ring);
            }
            n => {
                let page = self.cur();
                // Page order decides which is the first.
                let ordered: Vec<&Connector> = page.connectors.iter().filter(|c| lines.contains(&c.id)).collect();
                let exact = |c: &Connector| c.from.glued_shape().zip(c.to.glued_shape()).map(|(a, b)| (a.min(b), a.max(b)));
                // Each end is a device (a stack counts as one) or loose; a loose end is no reason to refuse (lines are often left ending in the air near a device).
                let key = |e: &End| e.glued_shape().map(|s| self.device_key(s));
                let ends = |c: &Connector| (key(&c.from), key(&c.to));
                let agree = |x: &Option<String>, y: &Option<String>| x.is_none() || y.is_none() || x == y;
                let lead_ends = ends(ordered[0]);
                let compatible = |c: &Connector| {
                    let (f, t) = ends(c);
                    (agree(&lead_ends.0, &f) && agree(&lead_ends.1, &t)) || (agree(&lead_ends.0, &t) && agree(&lead_ends.1, &f))
                };
                // Lines that do not run between the same two devices can still be a bundle when they all start at one device (a core switch with a line to each of two
                // firewalls): the oval then goes beside that device, where the lines are still together.
                let mut shared: Vec<String> = [lead_ends.0.clone(), lead_ends.1.clone()].into_iter().flatten().collect();
                for c in &ordered[1..] {
                    let (f, t) = ends(c);
                    shared.retain(|k| f.as_ref() == Some(k) || t.as_ref() == Some(k));
                }
                let same_two = ordered.iter().all(|c| compatible(c));
                // Which end of the first line the shared device is at (decided now, while the lines are still borrowed).
                let near_start = shared.first().is_none_or(|k| lead_ends.0.as_ref() == Some(k));
                let has_shared = !shared.is_empty();
                if !same_two && shared.is_empty() {
                    self.status = "Port channel: select two or more lines between the same two devices".into();
                    return;
                }
                let first_exact = exact(ordered[0]);
                // Pulled tight together only when they are plain whole-device lines to the same two units; lines to their own ports (or loose, or to the units of stacks)
                // are bundled where they are.
                let own_port = |e: &End| matches!(e, End::Point { idx, .. } if *idx >= 4);
                let same_units = same_two && first_exact.is_some() && ordered.iter().all(|c| exact(c) == first_exact && !own_port(&c.from) && !own_port(&c.to));
                let lead = ordered[0].id;
                if !same_units {
                    // To their own ports, loose, or between the units of stacks (switch 1 to switch 1, switch 2 to switch 2): the lines stay as they are; they only become one
                    // bundle with an oval.
                    let others: Vec<u64> = ordered[1..].iter().map(|c| c.id).collect();
                    self.checkpoint();
                    for c in self.cur_mut().connectors.iter_mut().filter(|c| others.contains(&c.id)) {
                        c.bundle_of = Some((lead, false));
                    }
                    self.drop_shapes_and_lines(|s| s.bundle_of == Some(lead), &[]);
                    if self.bundle_ring {
                        self.add_bundle_oval(lead);
                        // Lines that part company (to different devices) are ringed next to the device they share, not in the middle of the lead.
                        if !same_two && has_shared {
                            if let Some(o) = self.cur_mut().shapes.iter_mut().find(|s| s.bundle_of == Some(lead)) {
                                o.bundle_at = Some(if near_start { 0.07 } else { 0.93 });
                            }
                            let oval = self.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).map(|s| s.id);
                            if let Some(id) = oval {
                                self.place_bundle_oval(id);
                            }
                        }
                    }
                    self.selection = vec![Sel::Conn(lead)];
                    self.status = crate::locale::tf("Bundled {} lines as a port channel", &[&n]);
                    return;
                }
                // What the other lines say (their text and port names), to put on the new side-by-side lines in the same order.
                let said: Vec<(String, String, String)> = ordered[1..].iter().map(|c| (c.text.clone(), c.start_label.clone(), c.end_label.clone())).collect();
                let gone: Vec<u64> = ordered[1..].iter().map(|c| c.id).collect();
                self.checkpoint();
                self.drop_shapes_and_lines(|_| false, &gone);
                self.selection = vec![Sel::Conn(lead)];
                let before = self.undo.len();
                let ring = self.bundle_ring;
                self.build_port_channel(lead, n, ring, None);
                // build_port_channel made its own undo step; drop it so that one undo takes back the whole merge.
                if self.undo.len() > before {
                    self.undo.pop();
                }
                let followers: Vec<u64> = self.cur().connectors.iter().filter(|c| c.parallel.is_some_and(|(l, _)| l == lead)).map(|c| c.id).collect();
                for (id, (text, start, end)) in followers.iter().zip(said) {
                    if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == *id) {
                        (c.text, c.start_label, c.end_label) = (text, start, end);
                    }
                }
                self.selection = vec![Sel::Conn(lead)];
                self.status = crate::locale::tf("Bundled {} lines as a port channel", &[&n]);
            }
        }
    }

    /// The line a bundle is made on: the selected line, or the line it runs beside (or is bundled with).
    fn bundle_lead(&self) -> Option<u64> {
        let [Sel::Conn(id)] = self.selection[..] else { return None };
        let c = self.cur().connector(id)?;
        let lead = c.parallel.map(|(lead, _)| lead).or(c.bundle_of.map(|(lead, _)| lead)).unwrap_or(id);
        Some(lead).filter(|l| self.cur().connector(*l).is_some())
    }

    /// An end of a line moved to the point `at`: still on the same device (at the nearest spot of its outline), or loose where it is.
    fn shifted_end(&self, end: &End, at: Pos2) -> End {
        match *end {
            End::Shape { shape } | End::Point { shape, .. } | End::Edge { shape, .. } => match self.cur().shape(shape) {
                Some(s) => {
                    let (_, _, fx, fy) = s.nearest_edge(at);
                    End::Edge { shape, fx, fy }
                }
                None => *end,
            },
            End::Free(_) => End::Free(at),
            End::Line { .. } => *end,
        }
    }

    /// How many lines the bundle on the selected line has now (1 for a plain line).
    pub fn bundle_size(&self) -> usize {
        self.bundle_lead().map_or(1, |lead| 1 + self.cur().connectors.iter().filter(|c| c.parallel.is_some_and(|(l, _)| l == lead) || c.bundle_of.is_some_and(|(l, _)| l == lead)).count())
    }

    /// Make the selected line a bundle of `links` lines (2 or more), or take the bundle back to a single line (1). `ring` adds an oval round the bundle. An
    /// existing bundle on the line is rebuilt, so this can be used to change the number. When an end of the line is a stack of switches this first asks which
    /// switch each extra link should come from.
    pub fn make_port_channel(&mut self, links: usize, ring: bool) {
        let Some(lead) = self.bundle_lead() else {
            self.status = "Port channel: select one line first".into();
            return;
        };
        let links = links.clamp(1, MAX_LINKS);
        if links >= 2
            && let Some(first) = self.cur().connector(lead)
            && let (Some(a), Some(b)) = (first.from.glued_shape(), first.to.glued_shape())
        {
            let (a_units, b_units) = (self.stack_units(a), self.stack_units(b));
            if a_units.len() >= 2 || b_units.len() >= 2 {
                // The extra links start on the next switch after the first line's, round and round.
                let at = |units: &[(u64, String)], shape: u64| units.iter().position(|u| u.0 == shape).unwrap_or(0);
                let (ia, ib) = (at(&a_units, a), at(&b_units, b));
                let picks = (0..links - 1).map(|j| ((ia + 1 + j) % a_units.len().max(1), (ib + 1 + j) % b_units.len().max(1))).collect();
                self.bundle_ask = Some(BundleAsk { lead, links, ring, a_name: self.end_device_name(a), b_name: self.end_device_name(b), a_units, b_units, picks });
                return;
            }
        }
        self.build_port_channel(lead, links, ring, None);
    }

    /// Build (or take back) the bundle on `lead`. `units` is the stack answer: the switches at each end and, for each extra link, which one it uses.
    pub fn build_port_channel(&mut self, lead: u64, links: usize, ring: bool, units: Option<StackPicks>) {
        let links = links.clamp(1, MAX_LINKS);
        self.checkpoint();
        // Whatever bundle is there goes first: the extra lines (the ones it made) and the oval; lines that were only grouped in it are let go.
        let page = self.cur();
        let old: Vec<u64> = page.connectors.iter().filter(|c| c.parallel.is_some_and(|(l, _)| l == lead) || c.bundle_of == Some((lead, true))).map(|c| c.id).collect();
        for c in self.cur_mut().connectors.iter_mut().filter(|c| c.bundle_of.is_some_and(|(l, _)| l == lead)) {
            c.bundle_of = None;
        }
        self.drop_shapes_and_lines(|s| s.bundle_of == Some(lead), &old);
        self.selection = vec![Sel::Conn(lead)];
        if links < 2 {
            self.status = "Back to one link".into();
            return;
        }
        let Some(first) = self.cur().connector(lead).cloned() else { return };
        let offs = offsets(links);
        let ((a, da), (b, db)) = self.cur().connector_ends(&first);
        // Each extra line's two ends sit a little way along the side of the device from the first line's, on the line's own left or right.
        let (na, nb) = (vec2(-da.y, da.x), vec2(db.y, -db.x));
        for (k, off) in offs.iter().enumerate() {
            let mut c = first.clone();
            // At a stack, the extra link leaves from the switch that was picked for it; otherwise from beside the first line's end.
            let (from_unit, to_unit) = match units {
                Some((au, bu, picks)) => {
                    let (pa, pb) = picks.get(k).copied().unwrap_or((0, 0));
                    (if au.len() >= 2 { au.get(pa).map(|u| u.0) } else { None }, if bu.len() >= 2 { bu.get(pb).map(|u| u.0) } else { None })
                }
                None => (None, None),
            };
            c.from = match from_unit {
                Some(u) => End::Shape { shape: u },
                None => self.shifted_end(&first.from, a + na * *off),
            };
            c.to = match to_unit {
                Some(u) => End::Shape { shape: u },
                None => self.shifted_end(&first.to, b + nb * *off),
            };
            c.id = self.doc.alloc_id();
            // The extra lines carry no label of their own.
            c.text.clear();
            c.start_label.clear();
            c.end_label.clear();
            c.label_at = None;
            c.start_label_at = None;
            c.end_label_at = None;
            c.waypoints.clear();
            c.snap_undo = None;
            c.bundle_end = None;
            if from_unit.is_some() || to_unit.is_some() {
                // Its own route and ends (from a different switch of a stack): bundled with the first line, not drawn along it.
                c.parallel = None;
                c.bundle_of = Some((lead, true));
            } else {
                // The first line's route, a little to the side.
                c.parallel = Some((lead, off.abs()));
                c.bundle_of = None;
            }
            self.cur_mut().connectors.push(c);
        }
        if ring {
            self.add_bundle_oval(lead);
        }
        self.status = crate::locale::tf("Port channel of {} links", &[&links]);
    }

    /// The oval round the bundle on `lead`, in front of the lines, at the middle of the line.
    fn add_bundle_oval(&mut self, lead: u64) {
        let Some(first) = self.cur().connector(lead).cloned() else { return };
        let id = self.doc.alloc_id();
        let mut oval = Shape::new(id, ShapeKind::Ellipse, Pos2::ZERO);
        oval.size = vec2(16.0, 24.0);
        oval.style.no_fill = true;
        oval.style.line = first.style.line;
        oval.style.line_width = 1.5;
        oval.text.clear();
        oval.over_lines = true;
        oval.bundle_of = Some(lead);
        self.cur_mut().shapes.push(oval);
        self.place_bundle_oval(id);
    }

    /// The window that asks which switch of a stack each extra link should come from.
    pub fn bundle_ask_ui(&mut self, ctx: &eframe::egui::Context) {
        let Some(mut ask) = self.bundle_ask.take() else { return };
        if self.cur().connector(ask.lead).is_none() {
            return;
        }
        let (mut make, mut cancel) = (false, false);
        let mut open = true;
        crate::app::window("Set up the port channel").open(&mut open).collapsible(false).resizable(false).default_width(420.0).pivot(eframe::egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let units_line = |units: &[(u64, String)]| units.iter().map(|u| u.1.as_str()).collect::<Vec<_>>().join(", ");
            for (name, units, first_unit) in [(&ask.a_name, &ask.a_units, self.cur().connector(ask.lead).and_then(|c| c.from.glued_shape())), (&ask.b_name, &ask.b_units, self.cur().connector(ask.lead).and_then(|c| c.to.glued_shape()))] {
                if units.len() >= 2 {
                    let on = first_unit.and_then(|f| units.iter().find(|u| u.0 == f)).map(|u| u.1.clone()).unwrap_or_default();
                    ui.label(crate::locale::tf("{} is a stack of {} switches ({}). The first link is on {}.", &[name, &units.len(), &units_line(units), &on]));
                }
            }
            ui.label(eframe::egui::RichText::new(&*crate::locale::t("Where should each extra link go?")).strong());
            eframe::egui::Grid::new("bundle-picks").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
                for (j, pick) in ask.picks.iter_mut().enumerate() {
                    ui.label(crate::locale::tf("Link {}", &[&(j + 2)]));
                    for (side, units, p) in [(0, &ask.a_units, &mut pick.0), (1, &ask.b_units, &mut pick.1)] {
                        if units.len() >= 2 {
                            let shown = units.get(*p).map(|u| u.1.clone()).unwrap_or_default();
                            eframe::egui::ComboBox::from_id_salt(("bundle-pick", j, side)).selected_text(shown).show_ui(ui, |ui| {
                                for (k, u) in units.iter().enumerate() {
                                    ui.selectable_value(p, k, &u.1);
                                }
                            });
                        } else {
                            ui.label(&*crate::locale::t("the same device"));
                        }
                    }
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.add(primary_button(&*crate::locale::t("Make the port channel"))).clicked() {
                    make = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if make {
            let (a, b, picks) = (ask.a_units.clone(), ask.b_units.clone(), ask.picks.clone());
            self.build_port_channel(ask.lead, ask.links, ask.ring, Some((&a, &b, &picks)));
        } else if !cancel && open {
            self.bundle_ask = Some(ask);
        }
    }
}

impl App {
    /// Put the oval round a port channel on its line: at its place along the line, turned to run across the lines, centred on the bundle and as long as the bundle is wide.
    pub fn place_bundle_oval(&mut self, oval: u64) {
        let Some((lead, f)) = self.cur().shape(oval).and_then(|s| s.bundle_of.map(|l| (l, s.bundle_at.filter(|f| f.is_finite()).unwrap_or(0.5).clamp(0.02, 0.98)))) else { return };
        let page = self.cur();
        let Some(lead_conn) = page.connector(lead) else { return };
        let path = page.connector_path(lead_conn);
        if path.len() < 2 {
            return;
        }
        let at = crate::model::polyline_at(&path, f);
        let angle = tangent_at(&path, at);
        let normal = vec2(-angle.sin(), angle.cos());
        // Which lines of the bundle are beside the first one at this place, and how far to its side: the nearest point of each line to this spot (not "the same
        // fraction of its length", which lands somewhere else for lines of different length or route). A line that is far away here (the lines have parted company)
        // is left out, so the oval rings what is really together.
        let mut across: Vec<f32> = vec![0.0];
        for c in page.connectors.iter().filter(|c| c.parallel.is_some_and(|(l, _)| l == lead) || c.bundle_of.is_some_and(|(l, _)| l == lead)) {
            let p = page.connector_path(c);
            if p.len() >= 2 {
                let there = crate::model::polyline_at(&p, crate::model::polyline_fraction(&p, at));
                if there.distance(at) <= NEAR {
                    across.push((there - at).dot(normal));
                }
            }
        }
        let (lo, hi) = across.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        if let Some(s) = self.cur_mut().shape_mut(oval) {
            s.center = at + normal * ((lo + hi) / 2.0);
            s.angle = angle.to_degrees();
            s.size = vec2(s.size.x.max(8.0), hi - lo + 18.0);
        }
    }

    /// Take away the shapes `gone` picks and the lines numbered in `lines`; a line that was attached to one of them (someone drew a line to a bundle's oval) stays
    /// where its end was, as a free end, like after Delete.
    fn drop_shapes_and_lines(&mut self, gone: impl Fn(&Shape) -> bool, lines: &[u64]) {
        let shapes: Vec<u64> = self.cur().shapes.iter().filter(|s| gone(s)).map(|s| s.id).collect();
        if shapes.is_empty() && lines.is_empty() {
            return;
        }
        let page = self.cur_mut();
        let ends: Vec<(u64, Pos2, Pos2)> = page
            .connectors
            .iter()
            .map(|c| {
                let ((a, _), (b, _)) = page.connector_ends(c);
                (c.id, a, b)
            })
            .collect();
        for c in &mut page.connectors {
            let Some(&(_, a, b)) = ends.iter().find(|u| u.0 == c.id) else { continue };
            let off = |e: &End| e.glued_shape().is_some_and(|s| shapes.contains(&s)) || e.glued_line().is_some_and(|l| lines.contains(&l));
            if off(&c.from) {
                c.from = End::Free(a);
            }
            if off(&c.to) {
                c.to = End::Free(b);
            }
        }
        page.shapes.retain(|s| !shapes.contains(&s.id));
        page.connectors.retain(|c| !lines.contains(&c.id));
    }

    /// Keep every port-channel oval on its line (they follow the lines when devices move).
    pub fn refresh_bundle_ovals(&mut self) {
        // An oval whose line has been deleted goes with it.
        if self.cur().shapes.iter().any(|s| s.bundle_of.is_some_and(|l| self.cur().connector(l).is_none())) {
            let alive: std::collections::HashSet<u64> = self.cur().connectors.iter().map(|c| c.id).collect();
            self.drop_shapes_and_lines(|s| s.bundle_of.is_some_and(|l| !alive.contains(&l)), &[]);
        }
        let ovals: Vec<u64> = self.cur().shapes.iter().filter(|s| s.bundle_of.is_some()).map(|s| s.id).collect();
        for id in ovals {
            self.place_bundle_oval(id);
        }
    }

    /// An oval dragged: it slides along its line to the spot nearest where it was dragged to, and stays on the line.
    pub fn slide_bundle_oval(&mut self, oval: u64) {
        let Some((lead, at)) = self.cur().shape(oval).and_then(|s| s.bundle_of.map(|l| (l, s.center))) else { return };
        let Some(c) = self.cur().connector(lead) else { return };
        let path = self.cur().connector_path(c);
        if path.len() < 2 {
            return;
        }
        let f = crate::model::polyline_fraction(&path, at);
        if let Some(s) = self.cur_mut().shape_mut(oval) {
            s.bundle_at = Some(f);
        }
        self.place_bundle_oval(oval);
    }
}

/// The direction (radians) of the line at the point `at` on it.
fn tangent_at(path: &[Pos2], at: Pos2) -> f32 {
    let mut best = (f32::MAX, 0.0);
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let len2 = ab.length_sq();
        if len2 <= f32::EPSILON {
            continue;
        }
        let t = ((at - a).dot(ab) / len2).clamp(0.0, 1.0);
        let d = at.distance(a + ab * t);
        if d < best.0 {
            best = (d, ab.y.atan2(ab.x));
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn app_with_line() -> (App, u64) {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let mk = |a: &mut App, x: f32| {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 300.0));
            s.size = vec2(80.0, 60.0);
            a.cur_mut().shapes.push(s);
            id
        };
        let (l, r) = (mk(&mut a, 100.0), mk(&mut a, 500.0));
        let id = a.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: l }, End::Shape { shape: r }, Routing::Straight);
        c.start_label = "Gi1/0/1".into();
        c.text = "uplink".into();
        a.cur_mut().connectors.push(c);
        a.selection = vec![Sel::Conn(id)];
        (a, id)
    }

    #[test]
    fn a_line_someone_attached_to_an_oval_stays_where_it_was_when_the_bundle_goes() {
        let (mut a, lead) = app_with_line();
        a.make_port_channel(2, true);
        let oval = a.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).expect("the oval").id;
        let extra = a.doc.alloc_id();
        let mut c = Connector::new(extra, End::Shape { shape: oval }, End::Free(pos2(300.0, 600.0)), Routing::Straight);
        c.text = "note".into();
        a.cur_mut().connectors.push(c);
        a.make_port_channel(1, false);
        assert!(a.cur().shapes.iter().all(|s| s.bundle_of.is_none()), "the oval went with the bundle");
        let kept = a.cur().connector(extra).expect("the line is still there");
        assert!(kept.from.glued_shape().is_none(), "its end is free, not attached to a shape that is gone");
    }

    #[test]
    fn the_extra_lines_of_a_bundle_run_on_both_sides_of_the_first_line() {
        assert_eq!(offsets(1), Vec::<f32>::new());
        assert_eq!(offsets(2), [7.0]);
        assert_eq!(offsets(3), [7.0, -7.0]);
        assert_eq!(offsets(4), [7.0, -7.0, 14.0]);
        assert_eq!(offsets(99).len(), MAX_LINKS - 1, "never more than the limit");
    }

    #[test]
    fn one_button_bundles_a_single_line_into_two_or_merges_selected_lines_keeping_their_port_names() {
        // One line: a bundle of 2.
        let (mut a, _lead) = app_with_line();
        a.bundle_selected_lines();
        assert_eq!(a.bundle_size(), 2);
        // Two lines already drawn between the same devices: merged into one bundle, each keeping its port names.
        let (mut a, first) = app_with_line();
        let (l, r) = {
            let c = a.cur().connector(first).unwrap();
            (c.from.glued_shape().unwrap(), c.to.glued_shape().unwrap())
        };
        let second = a.doc.alloc_id();
        let mut c2 = Connector::new(second, End::Shape { shape: l }, End::Shape { shape: r }, Routing::Straight);
        c2.start_label = "Gi1/0/2".into();
        c2.end_label = "Gi1/0/9".into();
        a.cur_mut().connectors.push(c2);
        a.selection = vec![Sel::Conn(first), Sel::Conn(second)];
        a.bundle_selected_lines();
        assert_eq!(a.bundle_size(), 2, "{}", a.status);
        let page = a.cur();
        assert!(page.connector(second).is_none(), "the second line was folded into the bundle");
        let side = page.connectors.iter().find(|c| c.parallel.is_some()).unwrap();
        assert_eq!((side.start_label.as_str(), side.end_label.as_str()), ("Gi1/0/2", "Gi1/0/9"), "it kept its own port names");
        assert_eq!(page.connector(first).unwrap().start_label, "Gi1/0/1");
        assert!(page.shapes.iter().any(|s| s.bundle_of == Some(first)));
        // The whole merge is one undo step.
        a.do_undo();
        assert_eq!(a.cur().connectors.len(), 2);
        assert!(a.cur().connector(second).is_some() && a.cur().connectors.iter().all(|c| c.parallel.is_none()));
        // Lines that do not join the same two devices are refused, and nothing changes.
        let (mut a, first) = app_with_line();
        let (x, y) = (a.add_shape(ShapeKind::Switch, pos2(300.0, 600.0)), a.add_shape(ShapeKind::Switch, pos2(500.0, 600.0)));
        let stray = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(stray, End::Shape { shape: x }, End::Shape { shape: y }, Routing::Straight));
        a.selection = vec![Sel::Conn(first), Sel::Conn(stray)];
        a.bundle_selected_lines();
        assert_eq!(a.cur().connectors.len(), 2);
        assert!(a.status.contains("same two devices"), "{}", a.status);
        // No line selected: says so.
        a.selection.clear();
        a.bundle_selected_lines();
        assert!(a.status.contains("select a line"), "{}", a.status);
    }

    /// Two stacks of two switches facing each other, and a line from the top switch of one to the top switch of the other.
    fn two_stacks() -> (App, [u64; 4], u64) {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let mut ids = [0u64; 4];
        for (k, (x, y, stack, host)) in [(100.0, 200.0, "sw-a", "sw-a-1"), (100.0, 260.0, "sw-a", "sw-a-2"), (600.0, 200.0, "sw-b", "sw-b-1"), (600.0, 260.0, "sw-b", "sw-b-2")].into_iter().enumerate() {
            let id = a.doc.alloc_id();
            let mut sh = Shape::new(id, ShapeKind::Switch, pos2(x, y));
            sh.size = vec2(80.0, 50.0);
            sh.text = host.into();
            sh.data = vec![DataField { label: "Stack".into(), value: stack.into() }, DataField { label: "Hostname".into(), value: host.into() }];
            a.cur_mut().shapes.push(sh);
            ids[k] = id;
        }
        let line = a.doc.alloc_id();
        let mut c = Connector::new(line, End::Shape { shape: ids[0] }, End::Shape { shape: ids[2] }, Routing::Straight);
        c.start_label = "Gi1/0/1".into();
        a.cur_mut().connectors.push(c);
        a.selection = vec![Sel::Conn(line)];
        (a, ids, line)
    }

    #[test]
    fn making_a_second_line_at_a_stack_asks_which_switch_it_should_come_from() {
        let (mut a, ids, lead) = two_stacks();
        a.make_port_channel(2, true);
        let ask = a.bundle_ask.clone().expect("a stack at the end asks first");
        assert_eq!(a.cur().connectors.len(), 1, "nothing is made until it is answered");
        assert_eq!((ask.a_units.len(), ask.b_units.len(), ask.links), (2, 2, 2));
        assert_eq!((ask.a_name.as_str(), ask.b_name.as_str()), ("sw-a", "sw-b"));
        assert_eq!(ask.a_units[1].1, "sw-a-2", "units are named by their hostname, top to bottom");
        assert_eq!(ask.picks, [(1, 1)], "the second link starts on the next switch at each end");
        // Taking the default: switch 2 to switch 2, a line of its own bundled with the first, and the oval.
        a.build_port_channel(ask.lead, ask.links, ask.ring, Some((&ask.a_units, &ask.b_units, &ask.picks)));
        let page = a.cur();
        assert_eq!(page.connectors.len(), 2);
        let second = page.connectors.iter().find(|c| c.id != lead).unwrap();
        assert_eq!((second.from.glued_shape(), second.to.glued_shape()), (Some(ids[1]), Some(ids[3])));
        assert_eq!((second.bundle_of, second.parallel), (Some((lead, true)), None));
        assert!(page.shapes.iter().any(|s| s.bundle_of == Some(lead)));
        a.selection = vec![Sel::Conn(lead)];
        assert_eq!(a.bundle_size(), 2);
        // A different choice: the second link from switch 1 of the first stack to switch 2 of the other.
        a.make_port_channel(2, false);
        let ask = a.bundle_ask.clone().unwrap();
        a.build_port_channel(ask.lead, 2, false, Some((&ask.a_units, &ask.b_units, &[(0, 1)])));
        let second = a.cur().connectors.iter().find(|c| c.id != lead).unwrap();
        assert_eq!((second.from.glued_shape(), second.to.glued_shape()), (Some(ids[0]), Some(ids[3])));
        assert!(a.cur().shapes.iter().all(|s| s.bundle_of.is_none()), "no oval this time");
        // Back to one link takes away the line the bundle made.
        a.selection = vec![Sel::Conn(lead)];
        a.build_port_channel(lead, 1, false, None);
        assert_eq!(a.cur().connectors.len(), 1);
        // Only one end a stack: only that end is asked about.
        let (mut a, ids, lead) = two_stacks();
        a.cur_mut().shapes.retain(|s| s.id != ids[3]);
        a.cur_mut().shape_mut(ids[2]).unwrap().data.retain(|d| d.label != "Stack");
        a.make_port_channel(3, true);
        let ask = a.bundle_ask.clone().unwrap();
        assert_eq!((ask.a_units.len(), ask.b_units.len(), ask.picks.len()), (2, 1, 2));
        a.build_port_channel(lead, 3, true, Some((&ask.a_units, &ask.b_units, &ask.picks)));
        assert_eq!(a.cur().connectors.len(), 3);
        // A device that is not a stack does not ask.
        let (mut a, ids, _) = two_stacks();
        for id in ids {
            a.cur_mut().shape_mut(id).unwrap().data.retain(|d| d.label != "Stack");
        }
        a.make_port_channel(2, true);
        assert!(a.bundle_ask.is_none() && a.bundle_size() == 2);
    }

    #[test]
    fn a_container_does_not_stretch_to_hold_the_oval_of_a_line_that_leaves_it() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let cid = a.doc.alloc_id();
        let mut c = Shape::new(cid, ShapeKind::Container, pos2(300.0, 300.0));
        c.size = vec2(400.0, 300.0);
        a.cur_mut().shapes.push(c);
        let free = |a: &mut App, from: Pos2, to: Pos2| {
            let id = a.doc.alloc_id();
            a.cur_mut().connectors.push(Connector::new(id, End::Free(from), End::Free(to), Routing::Straight));
            id
        };
        // Two lines that start inside the container and run far out of it.
        let lead = free(&mut a, pos2(200.0, 300.0), pos2(1500.0, 300.0));
        let other = free(&mut a, pos2(200.0, 320.0), pos2(1500.0, 320.0));
        a.selection = vec![Sel::Conn(lead), Sel::Conn(other)];
        a.bundle_selected_lines();
        let oval = a.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).unwrap().id;
        let before = a.cur().shape(cid).unwrap().bounds();
        // Slid so that its middle is still inside the container but its edge is not, then out; the container never changes.
        for f in [0.05f32, 0.1, 0.12, 0.15, 0.5, 0.9] {
            a.cur_mut().shape_mut(oval).unwrap().bundle_at = Some(f);
            a.place_bundle_oval(oval);
            assert!(!a.cur_mut().fit_containers() || a.cur().shape(cid).unwrap().bounds() == before, "the container stretched at {f}");
            assert_eq!(a.cur().shape(cid).unwrap().bounds(), before, "at {f}");
        }
    }

    #[test]
    fn the_oval_stays_on_the_lines_keeps_its_size_while_it_slides_and_ignores_a_line_that_has_gone_elsewhere() {
        let free = |a: &mut App, from: Pos2, to: Pos2| {
            let id = a.doc.alloc_id();
            a.cur_mut().connectors.push(Connector::new(id, End::Free(from), End::Free(to), Routing::Straight));
            id
        };
        // Two loose lines of different lengths, 30 apart.
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let lead = free(&mut a, pos2(100.0, 300.0), pos2(900.0, 300.0));
        let short = free(&mut a, pos2(100.0, 330.0), pos2(500.0, 330.0));
        a.selection = vec![Sel::Conn(lead), Sel::Conn(short)];
        a.bundle_selected_lines();
        let oval = a.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).expect("an oval").id;
        let mut sizes = Vec::new();
        for f in [0.1f32, 0.25, 0.4, 0.5] {
            a.cur_mut().shape_mut(oval).unwrap().bundle_at = Some(f);
            a.place_bundle_oval(oval);
            let o = a.cur().shape(oval).unwrap();
            sizes.push(o.size.y);
            // Centred between the two lines (y 300 and 330), at the spot along the lead where it was put.
            assert!((o.center.y - 315.0).abs() < 1.0, "between the lines at {f}: {:?}", o.center);
            assert!((o.center.x - (100.0 + 800.0 * f)).abs() < 1.0, "at its place along the line at {f}: {:?}", o.center);
        }
        assert!(sizes.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01), "the same size all along where the lines keep the same distance: {sizes:?}");
        // Slid past the end of the short line (x 500): the short line is no longer beside the lead, so the oval rings just the lead, a smaller oval, on it.
        a.cur_mut().shape_mut(oval).unwrap().bundle_at = Some(0.8);
        a.place_bundle_oval(oval);
        let o = a.cur().shape(oval).unwrap();
        assert!((o.center.y - 300.0).abs() < 1.0 && o.size.y < sizes[0], "{:?} {:?}", o.center, o.size);
        // A line that has gone far away is not ringed at all.
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let lead = free(&mut a, pos2(100.0, 300.0), pos2(900.0, 300.0));
        let far = free(&mut a, pos2(100.0, 700.0), pos2(900.0, 700.0));
        a.selection = vec![Sel::Conn(lead), Sel::Conn(far)];
        a.bundle_selected_lines();
        let o = a.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).unwrap();
        assert!((o.center.y - 300.0).abs() < 1.0 && o.size.y < 30.0, "just the lead: {:?} {:?}", o.center, o.size);
    }

    #[test]
    fn lines_from_one_device_to_two_different_ones_are_bundled_with_the_oval_beside_the_shared_device() {
        let (mut a, ids, first) = two_stacks();
        // Core (unit 0 of the first stack) to the other stack's two units: the second line goes to a different device than the first.
        for id in ids {
            a.cur_mut().shape_mut(id).unwrap().data.retain(|d| d.label != "Stack");
        }
        let second = a.doc.alloc_id();
        // Drawn from the far device back to the shared one: the other way round.
        a.cur_mut().connectors.push(Connector::new(second, End::Shape { shape: ids[3] }, End::Shape { shape: ids[0] }, Routing::Straight));
        a.selection = vec![Sel::Conn(first), Sel::Conn(second)];
        a.bundle_selected_lines();
        let page = a.cur();
        assert_eq!(page.connectors.len(), 2, "{}", a.status);
        assert_eq!(page.connector(second).unwrap().bundle_of, Some((first, false)));
        let oval = page.shapes.iter().find(|s| s.bundle_of == Some(first)).expect("an oval");
        // The shared device is the first one, at the left (x 100); the oval is beside it, not half way across to x 600.
        assert!(oval.center.x < 250.0, "beside the shared device: {:?}", oval.center);
        assert!(oval.bundle_at.is_some_and(|f| f < 0.2));
        // Lines that share no device are still refused.
        let (mut a, ids, first) = two_stacks();
        for id in ids {
            a.cur_mut().shape_mut(id).unwrap().data.retain(|d| d.label != "Stack");
        }
        let apart = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(apart, End::Shape { shape: ids[1] }, End::Shape { shape: ids[3] }, Routing::Straight));
        a.selection = vec![Sel::Conn(first), Sel::Conn(apart)];
        a.bundle_selected_lines();
        assert!(a.status.contains("same two devices"), "{}", a.status);
    }

    #[test]
    fn lines_to_their_own_ports_or_ending_in_the_air_are_bundled_where_they_are() {
        // Two lines between the same two devices, each on its own pair of ports: nothing is moved or lost.
        let (mut a, first) = app_with_line();
        let (l, r) = {
            let c = a.cur().connector(first).unwrap();
            (c.from.glued_shape().unwrap(), c.to.glued_shape().unwrap())
        };
        for sh in [l, r] {
            a.cur_mut().shape_mut(sh).unwrap().custom_points = vec![pos2(-0.3, 0.5), pos2(0.3, 0.5), pos2(-0.3, -0.5), pos2(0.3, -0.5)];
        }
        a.cur_mut().connectors.clear();
        let (c1, c2) = (a.doc.alloc_id(), a.doc.alloc_id());
        a.cur_mut().connectors.push(Connector::new(c1, End::Point { shape: l, idx: 4 }, End::Point { shape: r, idx: 4 }, Routing::Straight));
        a.cur_mut().connectors.push(Connector::new(c2, End::Point { shape: l, idx: 5 }, End::Point { shape: r, idx: 5 }, Routing::Straight));
        a.selection = vec![Sel::Conn(c1), Sel::Conn(c2)];
        a.bundle_selected_lines();
        let page = a.cur();
        assert_eq!(page.connectors.len(), 2, "{}", a.status);
        assert_eq!((page.connector(c2).unwrap().from, page.connector(c2).unwrap().to), (End::Point { shape: l, idx: 5 }, End::Point { shape: r, idx: 5 }), "its ports are untouched");
        assert_eq!(page.connector(c2).unwrap().bundle_of, Some((c1, false)));
        assert!(page.shapes.iter().any(|s| s.bundle_of == Some(c1)));
        // A line that ends in the air at one end, with a line glued at both: bundled too (and either order, either way round).
        let (mut a, first) = app_with_line();
        let r = a.cur().connector(first).unwrap().to.glued_shape().unwrap();
        let loose = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(loose, End::Free(pos2(300.0, 200.0)), End::Shape { shape: r }, Routing::Straight));
        a.selection = vec![Sel::Conn(loose), Sel::Conn(first)];
        a.bundle_selected_lines();
        assert_eq!(a.bundle_size(), 2, "{}", a.status);
        assert!(a.cur().connectors.len() == 2 || a.cur().connectors.iter().all(|c| c.parallel.is_some() || c.id == first || c.id == loose));
        // A loose line to a device that is not the other's device is still refused.
        let (mut a, first) = app_with_line();
        let (x, y) = (a.add_shape(ShapeKind::Switch, pos2(300.0, 700.0)), a.add_shape(ShapeKind::Switch, pos2(500.0, 700.0)));
        let stray = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(stray, End::Shape { shape: x }, End::Shape { shape: y }, Routing::Straight));
        a.selection = vec![Sel::Conn(first), Sel::Conn(stray)];
        a.bundle_selected_lines();
        assert!(a.status.contains("same two devices"), "{}", a.status);
    }

    #[test]
    fn lines_between_the_units_of_two_stacks_are_bundled_where_they_are_with_only_an_oval_added() {
        let (mut a, ids, first) = two_stacks();
        let second = a.doc.alloc_id();
        let mut c2 = Connector::new(second, End::Shape { shape: ids[1] }, End::Shape { shape: ids[3] }, Routing::Straight);
        c2.start_label = "Gi2/0/1".into();
        a.cur_mut().connectors.push(c2);
        a.selection = vec![Sel::Conn(first), Sel::Conn(second)];
        a.bundle_selected_lines();
        let page = a.cur();
        assert_eq!(page.connectors.len(), 2, "both lines stay: {}", a.status);
        let c2 = page.connector(second).unwrap();
        assert_eq!((c2.from.glued_shape(), c2.to.glued_shape(), c2.start_label.as_str()), (Some(ids[1]), Some(ids[3]), "Gi2/0/1"), "switch 2 to switch 2, untouched");
        assert_eq!((c2.bundle_of, c2.parallel), (Some((first, false)), None));
        let oval = page.shapes.iter().find(|s| s.bundle_of == Some(first)).expect("the oval");
        assert!(oval.size.y > 40.0, "it spans both lines, which are 60 apart: {:?}", oval.size);
        a.selection = vec![Sel::Conn(second)];
        assert_eq!(a.bundle_size(), 2, "either line is the bundle");
        // Back to one link lets the lines go; neither is deleted.
        a.make_port_channel(1, false);
        assert_eq!(a.cur().connectors.len(), 2);
        assert!(a.cur().connectors.iter().all(|c| c.bundle_of.is_none()));
        assert!(a.cur().shapes.iter().all(|s| s.bundle_of.is_none()));
        // Lines that have no device in common are still refused.
        let (mut a, ids, first) = two_stacks();
        let (x, y) = (a.add_shape(ShapeKind::Switch, pos2(600.0, 600.0)), a.add_shape(ShapeKind::Switch, pos2(800.0, 600.0)));
        let _ = ids;
        let stray = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(stray, End::Shape { shape: x }, End::Shape { shape: y }, Routing::Straight));
        a.selection = vec![Sel::Conn(first), Sel::Conn(stray)];
        a.bundle_selected_lines();
        assert!(a.status.contains("same two devices") && a.cur().connectors.iter().all(|c| c.bundle_of.is_none()));
    }

    #[test]
    fn the_oval_slides_along_its_line_follows_it_when_devices_move_and_is_copied_with_it() {
        let (mut a, lead) = app_with_line();
        a.make_port_channel(3, true);
        let oval = a.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).unwrap().id;
        let x = |a: &App| a.cur().shape(oval).unwrap().center.x;
        assert!((x(&a) - 300.0).abs() < 1.0, "in the middle at first: {}", x(&a));
        // Dragged toward the right-hand device (and off to one side): it ends on the line, nearer that device.
        a.cur_mut().shape_mut(oval).unwrap().center = pos2(430.0, 380.0);
        a.slide_bundle_oval(oval);
        let o = a.cur().shape(oval).unwrap();
        assert!(o.bundle_at.is_some_and(|f| f > 0.6), "{:?}", o.bundle_at);
        assert!((o.center.y - 300.0).abs() < 12.0, "back on the line, not at the pointer: {:?}", o.center);
        // The right-hand device moves: the oval stays at the same fraction of the (now longer) line.
        let right = a.cur().connector(lead).unwrap().to.glued_shape().unwrap();
        let f = a.cur().shape(oval).unwrap().bundle_at.unwrap();
        a.cur_mut().shape_mut(right).unwrap().center = pos2(900.0, 300.0);
        a.refresh_bundle_ovals();
        let o = a.cur().shape(oval).unwrap();
        assert!(o.center.x > 450.0 && (o.center.y - 300.0).abs() < 12.0, "it followed the line: {:?}", o.center);
        assert_eq!(o.bundle_at, Some(f));
        // A copy of the line and its oval is a bundle with its own oval.
        a.selection = vec![Sel::Conn(lead), Sel::Shape(oval), Sel::Shape(right), Sel::Shape(a.cur().connector(lead).unwrap().from.glued_shape().unwrap())];
        a.copy_selection();
        a.paste();
        let copies: Vec<&Shape> = a.cur().shapes.iter().filter(|s| s.bundle_of.is_some() && s.id != oval).collect();
        assert_eq!(copies.len(), 1);
        let new_lead = copies[0].bundle_of.unwrap();
        assert_ne!(new_lead, lead);
        assert!(a.cur().connector(new_lead).is_some(), "its oval belongs to the copied line");
    }

    #[test]
    fn one_line_becomes_a_port_channel_of_several_with_an_oval_and_goes_back() {
        let (mut a, lead) = app_with_line();
        assert_eq!(a.bundle_size(), 1);
        a.make_port_channel(3, true);
        assert_eq!(a.bundle_size(), 3);
        let page = a.cur();
        let extra: Vec<&Connector> = page.connectors.iter().filter(|c| c.parallel.is_some()).collect();
        assert_eq!(extra.len(), 2);
        assert!(extra.iter().all(|c| c.parallel.unwrap().0 == lead && c.text.is_empty() && c.start_label.is_empty()), "no copied labels");
        assert_eq!(page.connector(lead).unwrap().start_label, "Gi1/0/1", "the first line keeps its labels");
        // The lines really run side by side (a few pixels apart), and meet the same two devices.
        let (p0, p1, p2) = (page.connector_path(page.connector(lead).unwrap()), page.connector_path(extra[0]), page.connector_path(extra[1]));
        let ys = [p0[0].y, p1[0].y, p2[0].y];
        assert!((ys[1] - ys[0]).abs() > 5.0 && (ys[2] - ys[0]).abs() > 5.0 && (ys[1] - ys[2]).abs() > 12.0, "spread either side: {ys:?}");
        let ye = [p0.last().unwrap().y, p1.last().unwrap().y, p2.last().unwrap().y];
        assert!((ye[1] - ye[0]).abs() > 5.0 && (ye[2] - ye[0]).abs() > 5.0, "and at the far end: {ye:?}");
        // The oval is in front of the lines, rings the bundle, and belongs to it.
        let oval = page.shapes.iter().find(|s| s.bundle_of == Some(lead)).expect("an oval");
        assert!(oval.over_lines && oval.style.no_fill && oval.kind == ShapeKind::Ellipse);
        assert!(oval.size.y > 14.0 + 10.0 && oval.size.x < oval.size.y, "long across the lines: {:?}", oval.size);
        assert!((oval.center.x - 300.0).abs() < 60.0, "in the middle of the line: {:?}", oval.center);
        // Changing the number rebuilds it; no oval when not asked for.
        a.selection = vec![Sel::Conn(lead)];
        a.make_port_channel(2, false);
        assert_eq!(a.bundle_size(), 2);
        assert!(a.cur().shapes.iter().all(|s| s.bundle_of.is_none()), "the old oval went");
        // Selecting an extra line works on its bundle.
        let follower = a.cur().connectors.iter().find(|c| c.parallel.is_some()).unwrap().id;
        a.selection = vec![Sel::Conn(follower)];
        a.make_port_channel(4, true);
        assert_eq!(a.bundle_size(), 4);
        // Back to one line takes everything away; one undo brings the bundle back.
        a.selection = vec![Sel::Conn(lead)];
        a.make_port_channel(1, true);
        assert_eq!(a.cur().connectors.len(), 1);
        assert!(a.cur().shapes.iter().all(|s| s.bundle_of.is_none()));
        a.do_undo();
        assert_eq!(a.bundle_size(), 4);
        // With no line selected nothing happens.
        a.selection.clear();
        a.make_port_channel(3, true);
        assert_eq!(a.bundle_size(), 1);
    }
}
