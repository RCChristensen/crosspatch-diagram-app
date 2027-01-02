// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The From Neighbors / From Config window, its settings, and putting a config on the devices that are already drawn.

use super::*;

#[derive(Default)]
pub struct TopoState {
    pub open: bool,
    pub text: String,
    pub local: String,
    pub note: String,
    /// Draw matching devices with their vendor stencil instead of the generic icon.
    pub use_stencils: bool,
    /// Model of the root device, typed in (neighbor output never says what the device itself is).
    pub root_model: String,
    /// Address of the root device, typed in.
    pub root_ip: String,
    pub include: Include,
    /// Was the window showing last time round? (A close is noticed when this was true and `open` isn't.)
    pub was_open: bool,
    /// Opened from a device's right-click menu: what is pasted is added around that device on the current page.
    pub attach_to: Option<u64>,
    /// The second paste: a running-config in the neighbors window, or neighbor output in the config window.
    pub extra_text: String,
    /// The size the person dragged the window to (None: it is as big as its contents, up to the screen). Double-click the corner grip to go back.
    pub size: Option<egui::Vec2>,
    /// How big the window was last frame.
    pub last_size: egui::Vec2,
    /// Bumped each time the grip is double-clicked: a new window identity makes the window forget its dragged size and fit its contents.
    pub size_epoch: u32,
    /// Leave out the links on access ports (printers, phones, PCs): only for devices whose config was given.
    pub skip_access: bool,
    /// Keep only the links on ports matching these patterns (for example `1/1/*`, a switch's uplink module); empty keeps all.
    pub only_ports: String,
    /// What the pasted text was read as, kept until the text or a setting that matters changes: reading a big paste
    /// on every screen refresh made typing in the window sluggish.
    pub read_cache: Option<ReadCache>,
}

/// A pasted text, read once: the key says what it was read from.
#[derive(Clone)]
pub struct ReadCache {
    pub key: u64,
    pub found: std::rc::Rc<Topology>,
    pub matched: std::rc::Rc<Vec<Option<(usize, usize)>>>,
}


/// The ids of the two paste boxes in a builder window, so what the text boxes remember (their undo history keeps earlier
/// versions of the text) can be cleared when the window closes.
pub(super) fn paste_box_ids(config: bool) -> [egui::Id; 2] {
    [egui::Id::unique(("topo-paste", config)), egui::Id::unique(("topo-paste-extra", config))]
}

/// What to say when text was pasted but nothing could be read from it.
pub fn nothing_found_message(config: bool) -> &'static str {
    if config {
        "No device configuration found in this text. Paste the output of show running-config (IOS, IOS-XE, NX-OS, ASA, Arista, Aruba, Juniper, MikroTik, FortiGate or FortiSwitch)."
    } else {
        "No neighbors found in this text. Paste the output of show cdp neighbors or show lldp neighbors (Cisco IOS, IOS-XE, NX-OS), show lldp neighbors from Arista, Juniper or Aruba, or /ip neighbor print from MikroTik (or a CSV of Device, Port, Neighbor, Neighbor port)."
    }
}

impl TopoState {
    /// Empty what belongs to one paste. The choices (addresses, ports, stack, stencils) are kept for next time.
    pub fn reset_paste(&mut self) {
        // The pasted texts are overwritten before they are let go, not just dropped.
        crate::privacy::wipe(&mut self.text);
        crate::privacy::wipe(&mut self.extra_text);
        crate::privacy::wipe(&mut self.local);
        self.note = String::new();
        self.root_model = String::new();
        self.root_ip = String::new();
        self.attach_to = None;
        self.read_cache = None;
    }

    /// A number that changes whenever what the window shows would change: the pasted texts, the typed names and
    /// the stencils available.
    pub fn read_key(&self, config: bool, stencils: usize) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (config, &self.text, &self.extra_text, &self.local, &self.root_model, &self.root_ip, stencils, self.skip_access, &self.only_ports).hash(&mut h);
        h.finish()
    }
}

/// Most bytes of one text file the paste box takes.
pub(super) const MAX_PASTE_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Write one device's configuration (hostname, addresses, subnets, VLANs, described ports) into a shape's data.
pub(super) fn put_device_config(shape: &mut Shape, dev: &Device, include: Include) -> bool {
    let Some(cfg) = &dev.cfg else { return false };
    let mut put = |label: &str, value: String| {
        if value.trim().is_empty() {
            return;
        }
        match shape.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(label)) {
            Some(d) => d.value = value,
            None => shape.data.push(DataField { label: label.into(), value }),
        }
    };
    put("Hostname", dev.name.clone());
    if include.ips {
        put("IP address", dev.ip.clone());
    }
    for f in crate::runconfig::device_fields(cfg, include, &std::collections::HashSet::new(), None) {
        put(&f.label, f.value);
    }
    if shape.text.trim().is_empty() {
        shape.text = dev.name.clone();
    }
    true
}

/// Put what a pasted running-config says (subnets, VLANs, extra addresses, described ports, the main address) on one device.
/// The configuration whose hostname matches the device is used, or the first one if none does.
pub fn add_config_to_shape(shape: &mut Shape, topo: &Topology, include: Include) -> bool {
    let want = shape_host(shape).to_lowercase();
    let Some(dev) = topo.devices.iter().find(|d| d.cfg.is_some() && d.name.to_lowercase() == want).or_else(|| topo.devices.iter().find(|d| d.cfg.is_some())) else { return false };
    put_device_config(shape, dev, include)
}

/// How a bulk import of pasted configs onto the drawn devices went.
#[derive(Default)]
pub struct ConfigImport {
    /// Configs pasted.
    pub configs: usize,
    /// Drawn devices (shapes, on any page) that were given a config.
    pub devices: usize,
    /// Names of configs that match no drawn device.
    pub unmatched: Vec<String>,
}

pub(super) fn is_drawn_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

/// Which pasted configs belong to devices already in the drawing (any page), matched by hostname. Changes nothing.
pub fn existing_matches(doc: &Document, topo: &Topology) -> ConfigImport {
    let drawn: std::collections::HashSet<String> = doc.pages.iter().flat_map(|p| p.shapes.iter().filter(|s| is_drawn_device(s)).map(|s| shape_host(s).to_lowercase())).collect();
    let mut out = ConfigImport::default();
    for d in topo.devices.iter().filter(|d| d.cfg.is_some()) {
        out.configs += 1;
        if !drawn.contains(&d.name.to_lowercase()) {
            out.unmatched.push(d.name.clone());
        }
    }
    out
}

/// From Config > Add to drawn devices: each pasted config goes into the data of the device with the same hostname, wherever it is drawn
/// (a device on several pages gets it on each). Nothing is added to the drawing and no page is made.
pub fn apply_configs_to_existing(doc: &mut Document, topo: &Topology, include: Include) -> ConfigImport {
    let mut out = existing_matches(doc, topo);
    let by_name: std::collections::HashMap<String, &Device> = topo.devices.iter().filter(|d| d.cfg.is_some()).map(|d| (d.name.to_lowercase(), d)).collect();
    for p in &mut doc.pages {
        for s in p.shapes.iter_mut().filter(|s| is_drawn_device(s)) {
            if let Some(dev) = by_name.get(&shape_host(s).to_lowercase()) {
                // Keep the name the person drew it with: only its data is filled in.
                let drawn_name = shape_host(s);
                if put_device_config(s, dev, include) {
                    if let Some(h) = s.data.iter_mut().find(|d| d.label == "Hostname") {
                        h.value = drawn_name;
                    }
                    out.devices += 1;
                }
            }
        }
    }
    out
}

impl App {
    /// Right-click > Add neighbors: the neighbors window opens for this device.
    pub fn open_neighbors_for(&mut self, id: u64) {
        let Some(name) = self.cur().shape(id).map(shape_host) else { return };
        self.net.topo.reset_paste();
        self.net.topo.attach_to = Some(id);
        self.net.topo.local = name;
        self.net.topo.open = true;
    }

    /// Right-click > Add running config: the config window opens for this device.
    pub fn open_config_for(&mut self, id: u64) {
        let Some(name) = self.cur().shape(id).map(shape_host) else { return };
        self.net.cfg.reset_paste();
        self.net.cfg.attach_to = Some(id);
        self.net.cfg.local = name;
        self.net.cfg.open = true;
    }

    /// The neighbors builder and the running-config builder: one dialog, two separate sets of settings.
    pub fn topology_window(&mut self, ctx: &egui::Context) {
        self.topology_dialog(ctx, false);
        std::mem::swap(&mut self.net.topo, &mut self.net.cfg);
        self.topology_dialog(ctx, true);
        std::mem::swap(&mut self.net.topo, &mut self.net.cfg);
    }

    pub(super) fn topology_dialog(&mut self, ctx: &egui::Context, config: bool) {
        if !self.net.topo.open {
            // Closed (X, the ribbon button or after drawing): the pasted text goes with the window.
            if self.net.topo.was_open {
                self.net.topo.was_open = false;
                self.net.topo.reset_paste();
                for id in paste_box_ids(config) {
                    crate::privacy::forget_text_state(ctx, id);
                }
            }
            return;
        }
        self.net.topo.was_open = true;
        let mut open = true;
        let mut build = false;
        let mut add_existing = false;
        let mut load = false;
        // The second paste (if any) is the other kind of output; the neighbor data is always the one that wins.
        let extra = if self.net.topo.extra_text.trim().is_empty() { None } else { Some(self.net.topo.extra_text.clone()) };
        // Read the paste only when it (or a setting that matters) changed, not on every screen refresh.
        let key = self.net.topo.read_key(config, self.custom_stencils.len());
        let cached = self.net.topo.read_cache.as_ref().filter(|c| c.key == key).cloned();
        let (found, matched) = match cached {
            Some(c) => (c.found, c.matched),
            None => {
                let mut f = match (config, &extra) {
                    (false, None) => parse(&self.net.topo.text, &self.net.topo.local),
                    (false, Some(cfg)) => parse_both(&self.net.topo.text, cfg, &self.net.topo.local),
                    (true, None) => parse_config(&self.net.topo.text, &self.net.topo.local),
                    (true, Some(nbrs)) => parse_both(nbrs, &self.net.topo.text, &self.net.topo.local),
                };
                apply_port_filter(&mut f, self.net.topo.skip_access, &self.net.topo.only_ports);
                apply_root_model(&mut f, &self.net.topo.root_model);
                apply_root_ip(&mut f, &self.net.topo.root_ip);
                let m = stencil_matches(&f, &self.custom_stencils);
                let (found, matched) = (std::rc::Rc::new(f), std::rc::Rc::new(m));
                self.net.topo.read_cache = Some(ReadCache { key, found: found.clone(), matched: matched.clone() });
                (found, matched)
            }
        };
        let root_name = found.root.clone();
        let n_matched = matched.iter().flatten().count();
        // From Config: how many of the pasted configs belong to devices that are already drawn.
        let existing = if config && self.net.topo.attach_to.is_none() { Some(existing_matches(&self.doc, &found)) } else { None };
        // The window opens big enough for every setting (it scrolls, and can be resized, on a screen too short for that);
        // the pasted-text boxes keep a fixed size and scroll only when their text is longer.
        // It opens in the middle of the window (and can be moved).
        let screen = ctx.content_rect();
        let room = (screen.height() - 24.0).max(240.0);
        let attached_name = self.net.topo.attach_to.and_then(|id| self.cur().shape(id)).map(shape_host);
        let title = match (&attached_name, config) {
            (Some(n), true) => format!("Add the running config of {n}"),
            (Some(n), false) => format!("Add the neighbors of {n}"),
            (None, true) => "Draw topology from running configs".to_string(),
            (None, false) => "Draw topology from neighbors".to_string(),
        };
        // By default the window is just big enough to show everything (or as tall as the screen allows). Drag the grip in its bottom-right
        // corner to make it bigger or smaller (a single scroll bar appears if it is smaller than its contents); double-click the grip to
        // fit the contents again.
        let user_size = self.net.topo.size;
        let mut window = crate::app::window(title).id(egui::Id::unique(("topo-window", config, self.net.topo.size_epoch))).open(&mut open).collapsible(false);
        window = match user_size {
            Some(sz) => window.resizable(false).fixed_size(sz),
            None => window.auto_sized().max_width(560.0).max_height(room),
        };
        let shown_window = window.pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center() + if config { vec2(40.0, 40.0) } else { vec2(0.0, 0.0) }).show(ctx, |ui| {
          // The grip is drawn last, in the window's bottom-right corner (see below); the content leaves room for it.
          let scroll_h = if user_size.is_some() { (ui.available_height() - 16.0).max(80.0) } else { room - 32.0 };
          egui::ScrollArea::vertical().max_height(scroll_h).auto_shrink([false, user_size.is_none()]).show(ui, |ui| {
            ui.label(RichText::new(&*crate::locale::t(if config { "Paste show running-config from one or several devices (or load several files at once)." } else { "Paste show cdp / lldp neighbors from one or several devices, or a CSV of device and port pairs." })).size(11.0).color(Color32::from_gray(100)))
                .on_hover_text(if config { "IOS, IOS-XE, NX-OS, ASA, Arista, Aruba, Juniper, MikroTik, FortiGate and FortiSwitch. Best for edge devices and for VLAN and address data. Links are only as good as the interface descriptions (\"to core-sw1 Te1/0/1\") and shared point-to-point subnets they come from; for switch-to-switch links use From Neighbors, whose data is live." } else { "Output of show cdp neighbors or show lldp neighbors (or their detail versions) on Cisco IOS, IOS-XE and NX-OS; show lldp neighbors (table or detail) on Arista, Juniper, Aruba CX and ArubaOS-Switch; /ip neighbor print on MikroTik (its table has no neighbor port, so those links show none); or a table of Device, Port, Neighbor, Neighbor port as CSV. Use the detail form to get model names. FortiGate and FortiSwitch neighbor output is not read yet (their configs are: use From Config)." });
            ui.add_space(4.0);
            // Nothing to paste yet? Fill the box with the made-up example network (28 devices) to try the Network tab with.
            if self.net.topo.text.trim().is_empty() && self.net.topo.attach_to.is_none() {
                if ui.button(&*crate::locale::t("Try the example network")).on_hover_text(&*crate::locale::t("Fills the box with made-up text for the example network (File > From Template > Demo Templates > Example network is the matching drawing)")).clicked() {
                    self.net.topo.text = if config { crate::examples::example_configs() } else { crate::examples::example_neighbors() };
                    // The other kind of output goes in the second box, so one click gives a complete picture.
                    self.net.topo.extra_text = if config { crate::examples::example_neighbors() } else { crate::examples::example_configs() };
                }
                ui.add_space(2.0);
            }
            // The text box scrolls itself only when its text is longer than the box: an empty or short one lets the wheel scroll the window instead.
            let main_overflows = self.net.topo.text.lines().count() > 12;
            egui::ScrollArea::vertical().id_salt("topo-text").min_scrolled_height(190.0).max_height(190.0).auto_shrink([false, false]).scroll([false, main_overflows]).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.net.topo.text).id(paste_box_ids(config)[0]).desired_rows(10).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(if config { "core-sw1#show running-config\nhostname core-sw1\ninterface GigabitEthernet1/0/1\n description to ap-lobby\n switchport access vlan 10\n..." } else { "core-sw1#show cdp neighbors\nDevice ID  Local Intrfce  Holdtme  Capability  Platform  Port ID\n..." }));
            });
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Load files\u{2026}")).on_hover_text(&*crate::locale::t("Choose one or several text files; each is added to the box")).clicked() {
                    load = true;
                }
                if !self.net.topo.text.is_empty() && ui.button(&*crate::locale::t("Clear")).clicked() {
                    crate::privacy::wipe(&mut self.net.topo.text);
                }
            });
            ui.separator();
            {
                let configured = found.devices.iter().filter(|d| d.cfg.is_some()).count();
                let summary = if found.devices.is_empty() {
                    // Only once something has been pasted, and only to say it wasn't found.
                    if self.net.topo.text.trim().is_empty() { crate::locale::t("Nothing recognized yet.").into_owned() } else { nothing_found_message(config).to_string() }
                } else if configured > 0 {
                    format!("Found {} devices and {} links; read the running-config of {configured}.", found.devices.len(), found.links.len())
                } else {
                    format!("Found {} devices and {} links.", found.devices.len(), found.links.len())
                };
                let problem = found.devices.is_empty() && !self.net.topo.text.trim().is_empty();
                ui.add(egui::Label::new(if problem { RichText::new(summary).color(Color32::from_rgb(0xC6, 0x28, 0x28)) } else { RichText::new(summary) }).wrap());
            }
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!found.devices.is_empty(), egui::Button::new(RichText::new(&*crate::locale::t(if attached_name.is_some() { "Add to the diagram" } else { "Draw the network" })).color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                        build = true;
                    }
                    // Configs only: put them on the devices that are already drawn instead of making a new page.
                    if config && attached_name.is_none() {
                        let hover = match &existing {
                            Some(m) if m.configs > 0 => format!("Puts each pasted config's addresses, subnets, VLANs and described ports into the data of the matching device already in the drawing (matched by hostname); nothing is drawn. {} of {} configs match.", m.configs - m.unmatched.len(), m.configs),
                            _ => "Puts each pasted config's data on the matching device already in the drawing (matched by hostname); nothing is drawn.".to_string(),
                        };
                        if ui.add_enabled(existing.as_ref().is_some_and(|m| m.configs > m.unmatched.len()), egui::Button::new(&*crate::locale::t("Add to drawn devices"))).on_hover_text(hover).clicked() {
                            add_existing = true;
                        }
                    }
                });
            });
            if let Some(m) = existing.as_ref().filter(|m| m.configs > 0) {
                ui.label(RichText::new(format!("{} of {} configs match a device already in the drawing{}.", m.configs - m.unmatched.len(), m.configs, if m.unmatched.is_empty() { String::new() } else { format!(" (no device called {}{})", m.unmatched.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if m.unmatched.len() > 3 { ", ..." } else { "" }) })).size(11.0).color(Color32::from_gray(100)));
            }
            // What the reader noticed (a description that disagrees with a neighbor, the two ends of a trunk that disagree).
            for n in found.notes.iter().take(2) {
                ui.label(RichText::new(format!("\u{26A0} {n}")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            }
            if found.notes.len() > 2 {
                egui::CollapsingHeader::new(format!("{} more notes", found.notes.len() - 2)).id_salt(("topo-notes", config)).show(ui, |ui| {
                    for n in found.notes.iter().skip(2).take(60) {
                        ui.label(RichText::new(format!("\u{26A0} {n}")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
                    }
                });
            }
            if found.links.is_empty() && found.devices.iter().any(|d| d.cfg.is_some()) {
                ui.label(RichText::new(&*crate::locale::t("No links could be worked out. Name the device at the far end in each interface description (for example \"to core-sw1 Te1/0/1\"), or paste show cdp neighbors too; the devices will be drawn without links.")).size(11.0).color(Color32::from_rgb(0xA0, 0x5A, 0x00)));
            }
            {
                let inc = self.net.topo.include;
                let mut kept: Vec<&str> = vec!["names", "links"];
                for (on, what) in [(inc.ips, "IPs"), (inc.ports, "ports"), (inc.descriptions, "descriptions"), (inc.vlans, "VLANs")] {
                    if on {
                        kept.push(what);
                    }
                }
                ui.label(RichText::new(crate::locale::tf("Keeps: {}. Passwords and keys are never read.", &[&kept.iter().map(|w| crate::locale::t(w).into_owned()).collect::<Vec<_>>().join(", ")])).size(11.0).color(Color32::from_gray(110)));
            }
            if attached_name.is_none() {
                let (title, hint, sample) = if config {
                    ("Also add neighbors", "Optional: paste show cdp neighbors / show lldp neighbors too. The links come from the neighbors; where an interface description says something different, the neighbor wins.", "core-sw1#show cdp neighbors\nDevice ID  Local Intrfce  Holdtme  Capability  Platform  Port ID\n...")
                } else {
                    ("Also add the root device's running config", "Optional: paste the show running-config of the device these neighbors came from (or of any of them). Its VLANs, addresses and described ports are added; the neighbors decide the links, and where an interface description says something different, the neighbor wins.", "core-sw1#show running-config\nhostname core-sw1\ninterface GigabitEthernet1/0/1\n description to ap-lobby\n...")
                };
                egui::CollapsingHeader::new(&*crate::locale::t(title)).id_salt(("topo-extra", config)).default_open(!self.net.topo.extra_text.trim().is_empty()).show(ui, |ui| {
                    ui.label(RichText::new(hint).size(11.0).color(Color32::from_gray(100)));
                    let extra_overflows = self.net.topo.extra_text.lines().count() > 5;
                    egui::ScrollArea::vertical().id_salt("topo-extra-text").min_scrolled_height(90.0).max_height(90.0).auto_shrink([false, false]).scroll([false, extra_overflows]).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut self.net.topo.extra_text).id(paste_box_ids(config)[1]).desired_rows(5).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(sample));
                    });
                });
            }
            egui::CollapsingHeader::new(&*crate::locale::t("Options: what to draw and include, stencils")).id_salt(("topo-options", config)).default_open(false).show(ui, |ui| {
            if attached_name.is_none() {
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("This device is called"));
                    ui.add(egui::TextEdit::singleline(&mut self.net.topo.local).desired_width(140.0).hint_text(&*crate::locale::t("if there's no prompt")));
                });
            }
            if !found.devices.is_empty() {
                ui.add_space(2.0);
                let with_model = found.devices.iter().filter(|d| !d.platform.is_empty()).count();
                if n_matched > 0 || with_model > 0 {
                    ui.label(format!("{n_matched} of {} entries match a vendor stencil. Would you like to use the vendor stencil?", found.devices.len()));
                    ui.radio_value(&mut self.net.topo.use_stencils, false, &*crate::locale::t("No \u{2014} use generic icons (default)"));
                    ui.radio_value(&mut self.net.topo.use_stencils, true, &*crate::locale::t("Yes \u{2014} use the vendor stencil where the model name matches exactly"));
                    // The device the output came from is never listed as its own neighbor, so say what it is.
                    if self.net.topo.use_stencils {
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            let who = root_name.as_deref().unwrap_or("the root device");
                            ui.label(format!("Model of {who}:"));
                            ui.add(egui::TextEdit::singleline(&mut self.net.topo.root_model).desired_width(170.0).hint_text(&*crate::locale::t("e.g. C9606R")));
                        });
                        // A typed model with no stencil of that name: say so and offer names that would match.
                        let typed = self.net.topo.root_model.trim().to_string();
                        let root_matched = root_name.as_ref().and_then(|r| found.devices.iter().position(|d| &d.name == r)).is_some_and(|i| matched[i].is_some());
                        if !typed.is_empty() && !root_matched {
                            let mut pick: Option<String> = None;
                            egui::Frame::new().fill(Color32::from_rgb(0xFF, 0xF4, 0xD6)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(0xE0, 0xB0, 0x40))).inner_margin(egui::Margin::same(6)).corner_radius(3.0).show(ui, |ui| {
                                ui.label(RichText::new(format!("\"{typed}\" didn't match a stencil.")).strong().size(11.5).color(Color32::from_gray(85)));
                                let hints = suggest_models(&typed, &self.custom_stencils);
                                if hints.is_empty() {
                                    ui.label(RichText::new(&*crate::locale::t("No stencil has a similar name, so the root keeps the generic icon.")).size(11.0).color(Color32::from_gray(85)));
                                } else {
                                    ui.label(RichText::new(&*crate::locale::t("Did you mean:")).size(11.0).color(Color32::from_gray(85)));
                                    ui.horizontal_wrapped(|ui| {
                                        for h in hints {
                                            if ui.small_button(&h).clicked() {
                                                pick = Some(h);
                                            }
                                        }
                                    });
                                }
                            });
                            if let Some(p) = pick {
                                self.net.topo.root_model = p;
                            }
                        }
                        if root_name.is_none() {
                            ui.label(RichText::new(&*crate::locale::t("The root device isn't known from this text; add a prompt line like core1#show cdp neighbors, or fill in \"This device is called\" above.")).size(11.0).color(Color32::from_gray(100)));
                        } else {
                            ui.label(RichText::new(&*crate::locale::t("Typed exactly as the stencil names it (front/back views are handled for you).")).size(11.0).color(Color32::from_gray(100)));
                        }
                    }
                } else if !config {
                    ui.label(RichText::new(&*crate::locale::t("Model names only appear in the detail form (show cdp neighbors detail), so generic icons are used.")).size(11.0).color(Color32::from_gray(100)));
                }
            }
            // Which ports to look at: a quick way to see the topology without every printer and phone.
            if config || !self.net.topo.extra_text.trim().is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new(&*crate::locale::t("Which ports to draw")).strong().size(12.0));
                ui.checkbox(&mut self.net.topo.skip_access, &*crate::locale::t("Leave out access ports (printers, phones, PCs)")).on_hover_text(&*crate::locale::t("Links on ports a pasted config says are access ports are not drawn, nor are devices only reached through them"));
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Only ports like:"));
                    ui.add(egui::TextEdit::singleline(&mut self.net.topo.only_ports).desired_width(150.0).hint_text(&*crate::locale::t("e.g. 1/1/*  or  Te*")));
                });
                ui.label(RichText::new(&*crate::locale::t("A pattern is matched against the port's numbers (1/1/* is the uplink module of a switch: Gi1/1/1, Te1/1/2...) or its whole name (Te*); * is any run of characters, ? is one; separate several with commas. Empty draws every port.")).size(11.0).color(Color32::from_gray(100)));
            }
            // What to include depends on what the pasted text contains.
            let any_ip = found.devices.iter().any(|d| !d.ip.is_empty());
            let any_ports = found.links.iter().any(|l| !l.a_port.is_empty() || !l.b_port.is_empty());
            // The root is a switch stack when its own interfaces use two or more member numbers (Twe1/0/46, Twe2/0/46).
            let root_members = found.root.as_ref().and_then(|r| found.devices.iter().find(|d| &d.name == r)).map(|d| d.members.len()).filter(|n| *n >= 2);
            let any_desc = found.devices.iter().any(|d| d.cfg.as_ref().is_some_and(|c| c.ifaces.iter().any(|i| !i.description.is_empty()))) || found.links.iter().any(|l| l.data.iter().any(|d| d.label.contains("escription")));
            let any_vlan = found.devices.iter().any(|d| d.cfg.as_ref().is_some_and(|c| !c.vlans.is_empty() || !c.vlans_in_use().is_empty())) || found.links.iter().any(|l| l.data.iter().any(|d| d.label.contains("VLAN")));
            if any_ip || any_ports || any_desc || any_vlan || root_members.is_some() || root_name.is_some() {
                ui.add_space(2.0);
                ui.label(RichText::new(&*crate::locale::t("Include on the drawing")).strong().size(12.0));
                if any_ip {
                    ui.checkbox(&mut self.net.topo.include.ips, &*crate::locale::t("Include IP addresses and subnets"));
                }
                if any_desc {
                    ui.checkbox(&mut self.net.topo.include.descriptions, &*crate::locale::t("Include interface descriptions"));
                }
                if any_vlan {
                    ui.checkbox(&mut self.net.topo.include.vlans, &*crate::locale::t("Include VLAN numbers and names"));
                }
                if let Some(r) = &root_name {
                    ui.horizontal(|ui| {
                        ui.label(format!("IP address of {r}:"));
                        ui.add(egui::TextEdit::singleline(&mut self.net.topo.root_ip).desired_width(130.0).hint_text(&*crate::locale::t("e.g. 10.1.0.1")));
                    });
                }
                if any_ports {
                    ui.checkbox(&mut self.net.topo.include.ports, &*crate::locale::t("Include port information"));
                }
                if any_ip || any_ports || any_desc || any_vlan {
                    ui.label(RichText::new(&*crate::locale::t("What you turn off is not stored in the drawing, its saved versions or its exports (not just hidden). Turn them off for a quick, clean view of the topology; leave them on for documentation.")).size(11.0).color(Color32::from_gray(100)));
                }
                // Say exactly what will be kept before anything is drawn.
                let inc = self.net.topo.include;
                let kept = |on: bool, what: &str| if on { format!("\u{2713} {what}") } else { format!("\u{2717} {what} (left out)") };
                let mut lines = vec!["\u{2713} Device names (hostnames), the kind of device, its model where the paste gives one, and which devices are linked (needed to draw the network)".to_string()];
                if any_ip {
                    lines.push(kept(inc.ips, "IP addresses and subnets"));
                }
                if any_ports {
                    lines.push(kept(inc.ports, "Port names at the ends of links"));
                }
                if any_desc {
                    lines.push(kept(inc.descriptions, "Interface descriptions, as typed on the devices"));
                }
                if any_vlan {
                    lines.push(kept(inc.vlans, "VLAN numbers, VLAN names and allowed / native VLANs"));
                }
                lines.push("Trunk or access, shown by how a link is drawn, is kept either way. Nothing else from the paste (passwords, keys, SNMP communities) is read or kept.".to_string());
                lines.push("The pasted text itself is cleared when this window closes. The app can't clear copies the system or the clipboard may hold.".to_string());
                egui::Frame::new().fill(Color32::from_rgb(0xF1, 0xF5, 0xFB)).inner_margin(egui::Margin::same(6)).corner_radius(3.0).show(ui, |ui| {
                    ui.label(RichText::new(&*crate::locale::t("What the drawing and its exports will contain")).strong().size(11.5));
                    for l in &lines {
                        ui.label(RichText::new(l).size(11.0));
                    }
                });
                // The stack question is its own group, after the addresses and ports.
                if root_members.is_some() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&*crate::locale::t("Switch stack")).strong().size(12.0));
                    ui.checkbox(&mut self.net.topo.include.stack, &*crate::locale::t("Treat the root as a switch stack"));
                    ui.label(RichText::new(&*crate::locale::t("Off: the stack is one device. On: each member is its own box inside a stack frame.")).size(11.0).color(Color32::from_gray(100)));
                }
            }
            });
            if !self.net.topo.note.is_empty() {
                ui.label(RichText::new(&self.net.topo.note).size(11.0).color(Color32::from_gray(90)));
            }
          });
          // The resize grip.
          let grip = egui::Rect::from_min_size(ui.max_rect().right_bottom() - vec2(16.0, 16.0), vec2(16.0, 16.0));
          let resp = ui.interact(grip, ui.scope_id().with("topo-grip"), egui::Sense::click_and_drag()).on_hover_text(&*crate::locale::t("Drag to make the window bigger or smaller. Double-click to fit its contents.")).on_hover_cursor(egui::CursorIcon::ResizeNwSe);
          for k in [4.0, 8.0, 12.0] {
              ui.painter().line_segment([grip.right_bottom() - vec2(k, 2.0), grip.right_bottom() - vec2(2.0, k)], egui::Stroke::new(1.2, Color32::from_gray(150)));
          }
          if resp.double_clicked() {
              self.net.topo.size = None;
              self.net.topo.size_epoch += 1;
          } else if resp.dragged() {
              let from = self.net.topo.size.unwrap_or(self.net.topo.last_size);
              self.net.topo.size = Some((from + resp.drag_delta()).clamp(vec2(380.0, 200.0), vec2(screen.width() - 16.0, room)));
          }
        });
        if let Some(w) = shown_window {
            self.net.topo.last_size = w.response.rect.size();
        }
        if load
            && let Some(files) = crate::dialog::FileDialog::new().add_filter("Text or CSV", &["txt", "log", "csv", "tsv", "out"]).pick_files() {
                // Several files at once are added one after the other.
                for p in files {
                    if std::fs::metadata(&p).is_ok_and(|m| m.len() > MAX_PASTE_FILE_BYTES) {
                        self.net.topo.note = format!("Skipped {}: it is larger than {} MB, which no pasted output is", p.file_name().unwrap_or_default().to_string_lossy(), MAX_PASTE_FILE_BYTES / (1024 * 1024));
                        continue;
                    }
                    match std::fs::read_to_string(&p) {
                        Ok(t) => {
                            if !self.net.topo.text.is_empty() && !self.net.topo.text.ends_with('\n') {
                                self.net.topo.text.push('\n');
                            }
                            self.net.topo.text.push_str(&t);
                        }
                        Err(e) => self.net.topo.note = format!("Couldn't read the file: {e}"),
                    }
                }
            }
        if add_existing {
            let include = self.net.topo.include;
            let m = existing_matches(&self.doc, &found);
            if m.configs > m.unmatched.len() {
                self.checkpoint();
                let r = apply_configs_to_existing(&mut self.doc, &found, include);
                self.status = format!("Added the configs to {} drawn device{} ({} config{} matched). No page was drawn.{}", r.devices, if r.devices == 1 { "" } else { "s" }, r.configs - r.unmatched.len(), if r.configs - r.unmatched.len() == 1 { "" } else { "s" }, if r.unmatched.is_empty() { String::new() } else { format!(" Not matched: {}{}.", r.unmatched.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if r.unmatched.len() > 5 { ", ..." } else { "" }) });
                open = false;
            }
        }
        if build && self.net.topo.attach_to.is_some() {
            // Opened from a device's right-click menu: add to the page, around that device.
            let root_id = self.net.topo.attach_to.unwrap_or(0);
            let include = self.net.topo.include;
            self.checkpoint();
            let page = self.page;
            if config {
                let done = self.cur_mut().shape_mut(root_id).map(|s| add_config_to_shape(s, &found, include)).unwrap_or(false);
                self.status = if done { "Added the configuration to the device: its subnets, VLANs, addresses and described ports are in its data.".to_string() } else { "That device is no longer on the page.".to_string() };
            } else {
                let (devices, links) = add_neighbors_to_page(&mut self.doc, page, root_id, &found, include);
                self.status = format!("Added {devices} device{} and {links} link{} around the device. The pasted text was cleared.", if devices == 1 { "" } else { "s" }, if links == 1 { "" } else { "s" });
            }
            self.selection = vec![Sel::Shape(root_id)];
            open = false;
        } else if build {
            self.checkpoint();
            let picks: Vec<Option<crate::vsdx_read::StencilItem>> = if self.net.topo.use_stencils {
                matched.iter().map(|m| m.and_then(|(si, ii)| self.custom_stencils.get(si).and_then(|st| st.items.get(ii)).cloned())).collect()
            } else {
                Vec::new()
            };
            let page = build_page_opts(&mut self.doc, self.page, &found, self.default_routing, &picks, self.net.topo.include);
            self.page = page;
            self.selection.clear();
            self.need_fit = true;
            self.status = format!("Drew {} devices and {} links. The pasted text was cleared; the details are stored on the devices (double-click an address to change it).", found.devices.len(), found.links.len());
            open = false;
        }
        self.net.topo.open = open;
        // Closing the window, by X or by drawing, empties it: a paste is not kept around.
        if !open {
            self.net.topo.was_open = false;
            self.net.topo.reset_paste();
            for id in paste_box_ids(config) {
                crate::privacy::forget_text_state(ctx, id);
            }
        }
    }
}

