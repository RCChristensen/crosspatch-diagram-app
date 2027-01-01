// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The Network Checks window and the marks it draws on the page (outlines, colored lines, the traced path).

use super::*;

/// The numbered hops of a path as buttons; clicking one sets `pick` to the device it leaves.
fn hop_list(ui: &mut egui::Ui, hops: &[Hop], pick: &mut Option<Spot>) {
    for (i, h) in hops.iter().enumerate() {
        if ui.add(egui::Button::new(RichText::new(format!("{}.  {}", i + 1, h.text))).frame(false)).clicked() {
            *pick = Some(h.spot);
        }
    }
}


impl App {
    /// Red outlines on the weak devices and an amber line color on weak links, or the traced path in green, while the window is open.
    /// (Only what is on the page on screen.)
    pub fn draw_netcheck_marks(&self, painter: &egui::Painter, view: &crate::render::View) {
        if !self.netcheck.open {
            return;
        }
        let page = self.cur();
        let here = self.page;
        for f in &self.netcheck.findings {
            let (color, width) = match f.kind {
                Kind::DeviceCutsOff | Kind::Isolated | Kind::LosesRoot => (Color32::from_rgb(0xD9, 0x3B, 0x3B), 2.5),
                Kind::PortTwice | Kind::Oversubscribed => (Color32::from_rgb(0xE0, 0x9A, 0x1B), 2.5),
                Kind::LinkCutsOff | Kind::LinkProblem => (Color32::from_rgb(0xE0, 0x9A, 0x1B), 4.0),
                Kind::StpBlocked => (Color32::from_gray(140), 4.0),
                Kind::StpRoot => (Color32::from_rgb(0x1F, 0x6F, 0xD1), 3.0),
            };
            if matches!(f.kind, Kind::LinkCutsOff | Kind::LinkProblem | Kind::StpBlocked) {
                if let Some(c) = f.conn.filter(|(p, _)| *p == here).and_then(|(_, id)| page.connector(id)) {
                    let pts: Vec<_> = page.connector_path(c).into_iter().map(|p| view.to_screen(p)).collect();
                    painter.add(egui::epaint::PathShape::line(pts, Stroke::new(width, color)));
                }
            } else if f.spot.page == here
                && let Some(s) = page.shape(f.spot.shape)
            {
                painter.rect_stroke(view.rect_to_screen(s.bounds()).expand(4.0), 4.0, Stroke::new(width, color), egui::StrokeKind::Outside);
            }
        }
        if let Some(t) = &self.netcheck.trace {
            // Links the spanning tree blocks: gray.
            for (_, id) in t.blocked.iter().filter(|(p, _)| *p == here) {
                if let Some(c) = page.connector(*id) {
                    let pts: Vec<_> = page.connector_path(c).into_iter().map(|p| view.to_screen(p)).collect();
                    painter.add(egui::epaint::PathShape::line(pts, Stroke::new(3.0, Color32::from_gray(150))));
                }
            }
            // The other paths, each in its own color, under the main one.
            if self.net_show_alts {
                for (k, alt) in t.alternates.iter().enumerate() {
                    let col = ALT_COLORS[k % ALT_COLORS.len()];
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
        let mut answer: Option<(IpOffer, bool)> = None;
        let title = format!("Network Checks \u{2014} {}", self.netcheck.title);
        let multi_possible = self.doc.pages.len() > 1;
        crate::app::window(title).open(&mut open).resizable(true).default_width(540.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            if multi_possible && ui.checkbox(&mut self.netcheck.all_pages, &*crate::locale::t("Look across all pages (a device on two pages is the same device)")).changed() {
                rerun = true;
            }
            for line in self.netcheck.note.lines() {
                match line.strip_prefix(CHECK_MARK) {
                    // A doubt about which shapes are one device: amber, so it is not missed.
                    Some(doubt) => {
                        ui.label(RichText::new(format!("{} {doubt}", crate::locale::t("Check:"))).size(11.0).color(Color32::from_rgb(190, 110, 0)));
                    }
                    None => {
                        ui.label(RichText::new(line).size(11.0).color(Color32::from_gray(100)));
                    }
                }
            }
            // Questions: a device drawn with an IP address on one page and none on another. Yes copies the address; No is not asked again this session.
            let offers = self.ip_offers.clone();
            for o in &offers {
                let mut pages: Vec<String> = o.targets.iter().filter_map(|t| self.doc.pages.get(t.page)).map(|p| format!("\"{}\"", p.name)).collect();
                pages.dedup();
                let from = self.doc.pages.get(o.from_page).map(|p| p.name.clone()).unwrap_or_default();
                let q = crate::locale::tf("\"{}\" is drawn with the IP address {} on page \"{}\" and without one on {}. Is it the same device?", &[&o.name, &o.ip, &from, &pages.join(", ")]);
                ui.label(RichText::new(q).size(11.5).color(Color32::from_rgb(190, 110, 0)));
                ui.horizontal(|ui| {
                    if ui.button(&*crate::locale::t("Yes, add the IP address")).on_hover_text(&*crate::locale::t("Copies the address to the drawing of it that has none (one undo step)")).clicked() {
                        answer = Some((o.clone(), true));
                    }
                    if ui.button(&*crate::locale::t("No, they are different")).on_hover_text(&*crate::locale::t("The drawings on the different pages become separate devices, so Trace Path will not cross from one to the other (one undo step)")).clicked() {
                        answer = Some((o.clone(), false));
                    }
                });
            }
            if matches!(self.netcheck.last, Some(Action::Trace(..))) {
                let before = self.net_logic;
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Path logic:"));
                    egui::ComboBox::from_id_salt("netlogic")
                        .selected_text(match self.net_logic {
                            Logic::Shortest => "Shortest (fewest links)",
                            Logic::SpanningTree => "Spanning tree (flat VLAN)",
                            Logic::Routed => "Routed (routing tables)",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.net_logic, Logic::Shortest, &*crate::locale::t("Shortest (fewest links)")).on_hover_text(&*crate::locale::t("The path with the fewest links, whatever the switches would really do"));
                            ui.selectable_value(&mut self.net_logic, Logic::SpanningTree, &*crate::locale::t("Spanning tree (flat VLAN)")).on_hover_text(&*crate::locale::t("What a flat layer-2 network really does: the switches elect a root bridge and block every link the tree doesn't need, so traffic only follows the tree"));
                            ui.selectable_value(&mut self.net_logic, Logic::Routed, &*crate::locale::t("Routed (routing tables)")).on_hover_text(&*crate::locale::t("What the routers do: follow each router's Routing table (right-click > Add routing table) from the source's IP address to the destination's, through the switches between them"));
                        });
                });
                if self.net_logic != before {
                    rerun = true;
                }
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Only VLAN"));
                    let r = ui.add(egui::TextEdit::singleline(&mut self.net_trace_vlan).desired_width(60.0).hint_text(&*crate::locale::t("any")));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.pointer.any_click()) {
                        rerun = true;
                    }
                    ui.label(RichText::new(&*crate::locale::t("(a number: lines written not to carry it are not used, and if that cuts the path, the lines that block it are listed)")).size(10.5).color(Color32::from_gray(110)));
                });
            }
            if matches!(self.netcheck.last, Some(Action::Oversub { .. })) {
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Flag when down : up is more than"));
                    if ui.add(egui::DragValue::new(&mut self.net_oversub_limit).range(0.5..=100.0).speed(0.1).suffix(" : 1")).changed() {
                        rerun = true;
                    }
                });
                if ui.checkbox(&mut self.net_count_ports, &*crate::locale::t("Count each switch's undrawn access ports too")).on_hover_text(&*crate::locale::t("Adds the ports a switch has that no drawn line uses (from its Access ports data, like 48x1G, or its model: C9300-48P is 48 ports at 1G), so the ratio is what the switch could carry, not just what is drawn")).changed() {
                    rerun = true;
                }
            }
            if !self.netcheck.roots.is_empty() {
                let before = self.netcheck.root.clone();
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Keep reaching:"));
                    egui::ComboBox::from_id_salt("netroot").selected_text(self.netcheck.root.clone().unwrap_or_default()).show_ui(ui, |ui| {
                        for r in self.netcheck.roots.clone() {
                            ui.selectable_value(&mut self.netcheck.root, Some(r.clone()), r);
                        }
                    });
                });
                if self.netcheck.root != before {
                    match self.netcheck.last.clone() {
                        Some(Action::Fail { device, conn, .. }) => self.netcheck.last = Some(Action::Fail { device, conn, root: self.netcheck.root.clone() }),
                        Some(Action::Oversub { .. }) => self.netcheck.last = Some(Action::Oversub { root: self.netcheck.root.clone() }),
                        _ => {}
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
                            ui.label(RichText::new(format!("{name} {} ({} hop{}, {} lines on the drawing)", k + 1, alt.hops.len(), if alt.hops.len() == 1 { "" } else { "s" }, ALT_COLOR_NAMES[k % ALT_COLOR_NAMES.len()])).strong().color(ALT_COLORS[k % ALT_COLORS.len()]));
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
                if ui.button(&*crate::locale::t("Draw this path on a new page")).on_hover_text(&*crate::locale::t("Makes a new page with just the devices on this path (and the other paths, if shown), joined in order, with these hop-by-hop details underneath")).clicked() {
                    make_page = true;
                }
                if t.redundant {
                    ui.label(RichText::new(&*crate::locale::t("\u{2713} A second path exists that shares no link with this one.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
                } else {
                    ui.label(RichText::new(&*crate::locale::t("No second path: losing any link on this one cuts the two devices apart.")).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
                }
            } else if let Some(Action::Trace(a, b)) = self.netcheck.last {
                // No path: say so in red, where the Draw button would have been.
                let name = |s: Spot| self.doc.pages.get(s.page).and_then(|p| p.shape(s.shape)).map(name_of).unwrap_or_default();
                let msg = crate::locale::tf("There is no path from {} to {}, so there is nothing to draw on a new page.", &[&name(a), &name(b)]);
                ui.label(RichText::new(msg).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Weak)) {
                ui.label(RichText::new(&*crate::locale::t("\u{2713} No weak points found.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Stp)) {
                ui.label(RichText::new(&*crate::locale::t("No connected devices to build a spanning tree from.")).color(Color32::from_gray(90)));
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Trunks)) {
                ui.label(RichText::new(&*crate::locale::t("\u{2713} Nothing wrong is written on any line.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Oversub { .. })) {
                ui.label(RichText::new(&*crate::locale::t("\u{2713} No device has uplinks that fall that far short of the links below it.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            } else if self.netcheck.findings.is_empty() && matches!(self.netcheck.last, Some(Action::Fail { .. })) {
                ui.label(RichText::new(&*crate::locale::t("\u{2713} Everything still reaches the root.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            }
            egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                for f in &self.netcheck.findings {
                    let color = match f.kind {
                        Kind::DeviceCutsOff | Kind::Isolated | Kind::LosesRoot => Color32::from_rgb(0xC6, 0x28, 0x28),
                        Kind::LinkCutsOff | Kind::PortTwice | Kind::Oversubscribed | Kind::LinkProblem => Color32::from_rgb(0xB2, 0x6A, 0x00),
                        Kind::StpBlocked => Color32::from_gray(90),
                        Kind::StpRoot => Color32::from_rgb(0x1F, 0x6F, 0xD1),
                    };
                    if ui.add(egui::Button::new(RichText::new(&f.text).color(color)).frame(false)).clicked() {
                        pick = Some(f.spot);
                    }
                }
                if self.netcheck.more > 0 {
                    ui.label(format!("... and {} more", self.netcheck.more));
                }
            });
        });
        if let Some(s) = pick {
            self.reveal_spot(s);
        }
        if let Some((offer, yes)) = answer {
            self.answer_ip_offer(&offer, yes);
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

