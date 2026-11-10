//! Starter templates: File > From Template opens a small gallery. Each one makes a new drawing that
//! is ready to edit: a tiered network diagram, rack elevations, a floor plan with a drawing scale, or
//! the starter flowchart.

use crate::app::*;
use crate::model::*;
use crate::topology::{Device, Include, Link, Topology};
use eframe::egui::{self, Color32, RichText, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Network,
    Rack,
    FloorPlan,
    Flowchart,
}

pub const ALL: [(Template, &str, &str); 4] = [
    (Template::Network, "Network diagram", "Firewall, core, distribution and access switches in tiers, with port names on every link, IP addresses, link types, a legend and a title block. Replace the names and addresses, or redraw it from Neighbors."),
    (Template::Rack, "Rack layout", "Two equipment racks (24U and 12U) with numbered rack units and equipment that snaps into whole units. Right-click equipment > Rack unit height, then drag it into a rack. Data > Rack Report lists what is in every U."),
    (Template::FloorPlan, "Floor plan", "A 50 ft by 30 ft office on a 1/4 inch = 1 foot scale, with rooms, dimension lines that measure themselves, and network outlets and access points to place."),
    (Template::Flowchart, "Flowchart", "A small process flowchart and org chart to start from."),
];

fn put(doc: &mut Document, page: usize, kind: ShapeKind, at: eframe::egui::Pos2, text: &str) -> u64 {
    let id = doc.alloc_id();
    let mut s = Shape::new(id, kind, at);
    s.text = text.into();
    doc.pages[page].shapes.push(s);
    id
}

fn dev(name: &str, ip: &str, platform: &str, caps: &str) -> Device {
    Device { name: name.into(), ip: ip.into(), platform: platform.into(), caps: caps.into(), ..Default::default() }
}

fn link(a: &str, ap: &str, b: &str, bp: &str, t: Option<LinkType>) -> Link {
    Link { a: a.into(), a_port: ap.into(), b: b.into(), b_port: bp.into(), link_type: t, ..Default::default() }
}

/// The network template's devices and links.
pub fn network_topology() -> Topology {
    let devices = vec![
        dev("wan-rtr1", "203.0.113.2", "ISR4331", "Router"),
        dev("edge-fw1", "10.0.0.1", "FortiGate-100F", ""),
        dev("core-sw1", "10.0.0.11", "C9500-24Y4C", "Switch"),
        dev("core-sw2", "10.0.0.12", "C9500-24Y4C", "Switch"),
        dev("dist-sw1", "10.0.1.11", "C9300-48P", "Switch"),
        dev("dist-sw2", "10.0.1.12", "C9300-48P", "Switch"),
        dev("acc-sw1", "10.0.2.11", "C9200-48P", "Switch"),
        dev("acc-sw2", "10.0.2.12", "C9200-48P", "Switch"),
        dev("acc-sw3", "10.0.2.13", "C9200-48P", "Switch"),
        dev("acc-sw4", "10.0.2.14", "C9200-48P", "Switch"),
    ];
    let t = Some(LinkType::Trunk);
    let links = vec![
        link("wan-rtr1", "Gi0/0/1", "edge-fw1", "wan1", Some(LinkType::Wan)),
        link("edge-fw1", "port1", "core-sw1", "Te1/0/1", Some(LinkType::Fibre)),
        link("edge-fw1", "port2", "core-sw2", "Te1/0/1", Some(LinkType::Fibre)),
        link("core-sw1", "Te1/0/2", "core-sw2", "Te1/0/2", t),
        link("core-sw1", "Te1/0/3", "dist-sw1", "Te1/1/1", t),
        link("core-sw2", "Te1/0/3", "dist-sw2", "Te1/1/1", t),
        link("dist-sw1", "Te1/1/2", "dist-sw2", "Te1/1/2", t),
        link("dist-sw1", "Gi1/0/1", "acc-sw1", "Gi1/0/48", t),
        link("dist-sw1", "Gi1/0/2", "acc-sw2", "Gi1/0/48", t),
        link("dist-sw2", "Gi1/0/1", "acc-sw3", "Gi1/0/48", t),
        link("dist-sw2", "Gi1/0/2", "acc-sw4", "Gi1/0/48", t),
    ];
    Topology { devices, links, root: None, notes: Vec::new() }
}

fn network_doc(doc: &mut Document) {
    let topo = network_topology();
    let i = crate::topology::build_page_opts(doc, 0, &topo, Routing::RightAngle, &[], Include::default());
    let page = &mut doc.pages[i];
    page.name = "Network diagram".into();
    page.show_legend = true;
    page.title_block = Some(TitleBlock { title: "Network diagram".into(), site: "Main office".into(), author: String::new(), revision: "1".into(), date: String::new() });
}

fn rack_doc(doc: &mut Document) {
    doc.pages[0].name = "Racks".into();
    // A big page with the racks standing on its bottom edge: they grow upward, so there is room to add units.
    doc.pages[0].custom_size = Some(vec2(17.0, 11.0) * PX_PER_INCH);
    doc.pages[0].landscape = true;
    const FLOOR: f32 = 1000.0;
    let racks = [("Rack A", 24u32, 150.0f32), ("Rack B", 12u32, 520.0f32)];
    for (name, units, x) in racks {
        let h = 34.0 + units as f32 * crate::rack::U_H + 10.0;
        let top = FLOOR - h;
        let id = put(doc, 0, ShapeKind::Container, pos2(x + crate::rack::RACK_W / 2.0, top + h / 2.0), name);
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(crate::rack::RACK_W, h);
            s.data.push(DataField { label: "Rack units".into(), value: units.to_string() });
        }
    }
    // (name, kind, rack index, first unit, height)
    let kit: [(&str, ShapeKind, usize, u32, u32, &str); 8] = [
        ("patch-panel-1", ShapeKind::Rectangle, 0, 24, 1, ""),
        ("core-sw1", ShapeKind::Switch, 0, 23, 1, "C9500-24Y4C"),
        ("acc-sw1", ShapeKind::Switch, 0, 22, 1, "C9200-48P"),
        ("edge-fw1", ShapeKind::Firewall, 0, 20, 2, "FortiGate-100F"),
        ("srv-esx1", ShapeKind::Server, 0, 14, 2, "PowerEdge R650"),
        ("srv-esx2", ShapeKind::Server, 0, 12, 2, "PowerEdge R650"),
        ("ups-1", ShapeKind::Rectangle, 0, 1, 3, "SMT3000RM"),
        ("srv-backup", ShapeKind::Server, 1, 10, 2, "PowerEdge R550"),
    ];
    for (name, kind, rack, unit, height, model) in kit {
        let (_, units, x) = racks[rack];
        let top = FLOOR - (34.0 + units as f32 * crate::rack::U_H + 10.0) + 34.0;
        let rows_from_top = units as f32 - (unit + height - 1) as f32 + height as f32 / 2.0;
        let id = put(doc, 0, kind, pos2(x + crate::rack::RACK_W / 2.0, top + rows_from_top * crate::rack::U_H), name);
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(crate::rack::RACK_W - 24.0, height as f32 * crate::rack::U_H - 2.0);
            s.data.push(DataField { label: "Hostname".into(), value: name.into() });
            s.data.push(DataField { label: "U height".into(), value: height.to_string() });
            if !model.is_empty() {
                s.data.push(DataField { label: "Model".into(), value: model.into() });
            }
            if name == "ups-1" {
                s.style.fill = Color32::from_rgb(0x7F, 0x7F, 0x7F);
            }
        }
    }
    let note = put(doc, 0, ShapeKind::Note, pos2(1100.0, 600.0), "Right-click a rack > Rack size (U) to add or remove units, or drag its top edge.\nRight-click equipment > Rack unit height, then drag it into a rack: it snaps into whole units and stays on its U.\nData > Rack Report lists what is in every U.");
    if let Some(s) = doc.pages[0].shape_mut(note) {
        s.size = vec2(300.0, 140.0);
        s.style.font_size = 11.0;
    }
}

fn floor_doc(doc: &mut Document) {
    let p = &mut doc.pages[0];
    p.name = "Floor plan".into();
    p.custom_size = Some(vec2(17.0, 11.0) * PX_PER_INCH);
    p.landscape = true;
    p.scale = Some(crate::scale::DrawingScale { real_per_inch: 4.0, unit: crate::scale::LengthUnit::Feet });
    const FT: f32 = 24.0; // one foot at 1/4 inch = 1 foot
    let (x0, y0) = (160.0, 150.0);
    let room = |doc: &mut Document, name: &str, fx: f32, fy: f32, fw: f32, fh: f32, fill: Color32| {
        let id = put(doc, 0, ShapeKind::Rectangle, pos2(x0 + (fx + fw / 2.0) * FT, y0 + (fy + fh / 2.0) * FT), name);
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(fw * FT, fh * FT);
            s.style.fill = fill;
            s.style.fill2 = None;
            s.style.line = Color32::from_gray(50);
            s.style.line_width = 3.0;
            s.style.text_color = Color32::from_gray(40);
            s.data.push(DataField { label: "Size".into(), value: format!("{fw} ft x {fh} ft") });
        }
    };
    let c = Color32::from_rgb;
    room(doc, "Reception", 0.0, 0.0, 15.0, 12.0, c(0xF3, 0xF6, 0xFA));
    room(doc, "Open office", 15.0, 0.0, 20.0, 18.0, c(0xFB, 0xFB, 0xF2));
    room(doc, "Meeting room", 35.0, 0.0, 15.0, 12.0, c(0xF1, 0xF8, 0xF1));
    room(doc, "Server room", 35.0, 12.0, 15.0, 8.0, c(0xFD, 0xF1, 0xEE));
    room(doc, "Break room", 0.0, 12.0, 15.0, 18.0, c(0xF6, 0xF1, 0xFA));
    room(doc, "Storage", 15.0, 18.0, 20.0, 12.0, c(0xF4, 0xF4, 0xF4));
    room(doc, "Open area", 35.0, 20.0, 15.0, 10.0, c(0xFF, 0xFF, 0xFF));
    // Things to place.
    for (i, (kind, name)) in [(ShapeKind::Switch, "Access point"), (ShapeKind::Switch, "Access point"), (ShapeKind::Monitor, "Workstation")].into_iter().enumerate() {
        let id = put(doc, 0, kind, pos2(x0 + (22.0 + i as f32 * 5.0) * FT, y0 + 8.0 * FT), name);
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(48.0, 32.0);
        }
    }
    // Dimension lines that measure themselves in the page's scale.
    let mut dims: Vec<(eframe::egui::Pos2, eframe::egui::Pos2)> = Vec::new();
    dims.push((pos2(x0, y0 - 24.0), pos2(x0 + 50.0 * FT, y0 - 24.0)));
    dims.push((pos2(x0 - 24.0, y0), pos2(x0 - 24.0, y0 + 30.0 * FT)));
    for (a, b) in dims {
        let id = doc.alloc_id();
        let mut cn = Connector::new(id, End::Free(a), End::Free(b), Routing::Straight);
        cn.start_arrow = ArrowHead::Filled;
        cn.end_arrow = ArrowHead::Filled;
        cn.style.line = Color32::from_gray(60);
        cn.style.line_width = 1.0;
        cn.style.font_size = 11.0;
        cn.style.text_color = Color32::from_gray(20);
        cn.dimension = true;
        doc.pages[0].connectors.push(cn);
    }
    doc.pages[0].refresh_dimensions();
}

/// A new document for a template.
pub fn build(t: Template) -> Document {
    let mut doc = Document::blank();
    match t {
        Template::Network => network_doc(&mut doc),
        Template::Rack => rack_doc(&mut doc),
        Template::FloorPlan => floor_doc(&mut doc),
        Template::Flowchart => doc = Document::sample(),
    }
    doc
}

impl App {
    pub fn open_templates(&mut self) {
        self.templates_open = true;
    }

    /// Open a template as a new drawing (it replaces this one only if it is still an untouched blank).
    pub fn new_from_template(&mut self, t: Template) {
        if !self.is_pristine() {
            self.new_tab();
        }
        self.doc = build(t);
        self.page = 0;
        self.undo.clear();
        self.redo.clear();
        self.selection.clear();
        self.file = None;
        self.dirty = true;
        self.need_fit = true;
        if t == Template::Rack {
            self.snap_to_racks();
        }
        self.doc_name = ALL.iter().find(|a| a.0 == t).map(|a| a.1.to_string()).unwrap_or_else(|| "Drawing".into());
        self.status = format!("New {} \u{2014} edit it and save when you are ready", self.doc_name.to_lowercase());
    }

    pub fn templates_window(&mut self, ctx: &egui::Context) {
        if !self.templates_open {
            return;
        }
        let mut open = true;
        let mut pick: Option<Template> = None;
        egui::Window::new("New from template").open(&mut open).collapsible(false).resizable(false).default_width(560.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new("Pick a starting point. It opens as a new drawing you can change however you like.").size(11.0).color(Color32::from_gray(100)));
            ui.add_space(6.0);
            for (t, name, about) in ALL {
                egui::Frame::new().stroke(egui::Stroke::new(1.0, Color32::from_gray(200))).corner_radius(4.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(520.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(400.0);
                            ui.label(RichText::new(name).strong().size(14.0));
                            ui.label(RichText::new(about).size(11.5).color(Color32::from_gray(80)));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Use this").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                                pick = Some(t);
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });
        if let Some(t) = pick {
            self.new_from_template(t);
            open = false;
        }
        self.templates_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::with_ctx(&egui::Context::default(), None, vec![], false)
    }

    #[test]
    fn every_template_builds_saves_as_visio_and_reopens() {
        for (t, name, _) in ALL {
            let mut app = app();
            app.new_from_template(t);
            assert!(app.dirty && !app.cur().shapes.is_empty(), "{name} has content");
            let path = std::env::temp_dir().join(format!("ds_template_{t:?}.vsdx"));
            crate::vsdx_write::write(&app.doc, &path).unwrap();
            assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new(), "{name}");
            let back = crate::vsdx_read::read(&path).unwrap().doc;
            assert_eq!(back.pages.len(), app.doc.pages.len(), "{name}");
            assert!(!back.pages[0].shapes.is_empty(), "{name}");
        }
    }

    #[test]
    fn the_network_template_has_tiers_ports_addresses_types_and_a_legend() {
        let doc = build(Template::Network);
        let p = &doc.pages[0];
        assert_eq!(p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname")).count(), 10);
        assert!(p.shapes.iter().any(|s| s.data.iter().any(|d| d.label == "IP address" && d.value == "10.0.0.11")));
        assert_eq!(p.connectors.len(), 11);
        assert!(p.connectors.iter().all(|c| !c.start_label.is_empty() && !c.end_label.is_empty()));
        assert!(p.connectors.iter().any(|c| c.link_type == Some(LinkType::Trunk)) && p.connectors.iter().any(|c| c.link_type == Some(LinkType::Wan)));
        assert!(p.show_legend && p.title_block.is_some());
        // The firewall is above the core, the core above the access switches.
        let y = |n: &str| p.shapes.iter().find(|s| s.data.iter().any(|d| d.label == "Hostname" && d.value == n)).unwrap().center.y;
        assert!(y("edge-fw1") < y("core-sw1") && y("core-sw1") < y("dist-sw1") && y("dist-sw1") < y("acc-sw1"));
    }

    #[test]
    fn the_rack_template_places_equipment_in_numbered_units_without_clashes() {
        let mut app = app();
        app.new_from_template(Template::Rack);
        let rows = crate::rack::rack_rows(&app.doc);
        assert!(rows.iter().all(|r| !r.last().is_some_and(|n| n.starts_with("CONFLICT"))), "no double-booked units: {rows:?}");
        let filled: Vec<&Vec<String>> = rows.iter().filter(|r| !r[3].is_empty()).collect();
        assert!(filled.len() >= 14, "equipment is in rack units: {}", filled.len());
        assert!(rows.iter().any(|r| r[3] == "core-sw1" && r[2] == "23"), "core-sw1 sits in U23");
        assert!(rows.iter().any(|r| r[3] == "srv-backup"), "the second rack is used too");
    }

    #[test]
    fn the_floor_plan_has_a_scale_and_dimension_lines_that_read_in_feet() {
        let doc = build(Template::FloorPlan);
        let p = &doc.pages[0];
        assert_eq!(p.scale.as_ref().map(|s| s.label()).as_deref(), Some("1/4 in = 1 ft"));
        let texts: Vec<&str> = p.connectors.iter().filter(|c| c.dimension).map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["50'", "30'"], "{texts:?}");
        assert!(p.shapes.iter().filter(|s| s.kind == ShapeKind::Rectangle).count() >= 7);
    }

    #[test]
    fn the_gallery_window_draws_and_a_pick_opens_a_new_drawing_in_its_own_tab() {
        let ctx = egui::Context::default();
        let mut app = App::with_ctx(&ctx, None, vec![], false);
        app.dirty = true;
        let tabs = app.tabs.len();
        app.open_templates();
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() }, |ui| app.templates_window(ui.ctx()));
        out.textures_delta.clear();
        assert!(app.templates_open);
        app.new_from_template(Template::Rack);
        assert_eq!(app.tabs.len(), tabs + 1, "a used drawing is kept in its own tab");
        assert_eq!(app.doc_name, "Rack layout");
        // An untouched blank is replaced instead.
        let mut blank = App::with_ctx(&ctx, None, vec![], false);
        blank.doc = Document::blank();
        blank.dirty = false;
        blank.undo.clear();
        blank.file = None;
        blank.new_from_template(Template::FloorPlan);
        assert_eq!(blank.tabs.len(), 1);
    }
}

#[cfg(test)]
mod note_fit {
    use super::*;

    #[test]
    fn the_rack_templates_note_is_big_enough_for_its_words() {
        let doc = build(Template::Rack);
        let note = doc.pages[0].shapes.iter().find(|s| s.kind == ShapeKind::Note).unwrap();
        // About 6 px per character at 11 pt, and a line is about 15 px tall: count wrapped lines.
        let chars_per_line = ((note.size.x - 24.0) / 6.0).floor().max(1.0) as usize;
        let lines: usize = note.text.lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum();
        assert!(lines as f32 * 15.0 <= note.size.y - 16.0, "{lines} lines don't fit in {:?}", note.size);
    }
}
