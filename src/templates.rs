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
    Uml,
    Erd,
    Bpmn,
    Electrical,
    Pid,
    Hvac,
}

pub const ALL: [(Template, &str, &str); 10] = [
    (Template::Network, "Network diagram", "Firewall, core, distribution and access switches in tiers, with port names on every link, IP addresses, link types, a legend and a title block. Replace the names and addresses, or redraw it from Neighbors."),
    (Template::Rack, "Rack layout", "Two equipment racks (24U and 12U) with numbered rack units and equipment that snaps into whole units. Right-click equipment > Rack unit height, then drag it into a rack. Data > Rack Report lists what is in every U."),
    (Template::FloorPlan, "Floor plan", "A 50 ft by 30 ft office on a 1/4 inch = 1 foot scale, with rooms, dimension lines that measure themselves, and network outlets and access points to place."),
    (Template::Flowchart, "Flowchart", "A small process flowchart and org chart to start from."),
    (Template::Uml, "UML class diagram", "An abstract class with two subclasses (hollow-triangle inheritance) and an association with its counts. The UML shapes (class, interface, actor, use case, state, lifeline...) are in the Shapes panel."),
    (Template::Erd, "Entity relationship diagram", "Customers, orders, order lines and products as tables, joined with crow's-foot lines (exactly one, zero or many). The Entity Relationship shapes are in the Shapes panel."),
    (Template::Electrical, "Electrical circuit", "A small circuit: battery, switch, resistor, lamp and ground, wired with lines that end on the symbols' leads. The Electrical shapes (resistor, capacitor, inductor, diode, transformer, meters...) are in the Shapes panel."),
    (Template::Pid, "Process and instrumentation (P&ID)", "A tank, valves, a pump, a heat exchanger and a control valve with its instrument bubble, piped together. The Process & Instrumentation shapes are in the Shapes panel."),
    (Template::Hvac, "HVAC air path", "Outside air through a damper, filter, heating and cooling coils and a fan to a VAV box and a diffuser, with a thermostat. The HVAC shapes are in the Shapes panel."),
    (Template::Bpmn, "BPMN process", "A small business process: start event, tasks, an either-or gateway with two outcomes, and end events. The BPMN shapes (events, tasks, gateways, data) are in the Shapes panel."),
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
    let dims: Vec<(eframe::egui::Pos2, eframe::egui::Pos2)> = vec![(pos2(x0, y0 - 24.0), pos2(x0 + 50.0 * FT, y0 - 24.0)), (pos2(x0 - 24.0, y0), pos2(x0 - 24.0, y0 + 30.0 * FT))];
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
    // Outer walls around the 50 by 30 ft office, with a door and windows that snap into them.
    let (w, h) = (50.0 * FT, 30.0 * FT);
    let corners = [pos2(x0, y0), pos2(x0 + w, y0), pos2(x0 + w, y0 + h), pos2(x0, y0 + h)];
    for i in 0..4 {
        let id = doc.alloc_id();
        if let Some(wall) = crate::floorplan::make_wall(id, corners[i], corners[(i + 1) % 4]) {
            doc.pages[0].shapes.push(wall);
        }
    }
    let set = crate::icons::floor_plan_icons();
    for (name, at) in [("Door", pos2(x0 + 7.0 * FT, y0 + h - 34.0)), ("Window", pos2(x0 + 24.0 * FT, y0)), ("Window", pos2(x0 + 40.0 * FT, y0)), ("Window", pos2(x0 + w, y0 + 8.0 * FT))] {
        if let Some(item) = set.items.iter().find(|i| i.name == name) {
            let id = doc.alloc_id();
            let mut s = item.shape.clone();
            s.id = id;
            s.center = at;
            if s.size.x > s.size.y && name == "Window" && at.x >= x0 + w - 1.0 {
                s.angle = 90.0;
            }
            doc.pages[0].shapes.push(s);
        }
    }
    doc.pages[0].refresh_dimensions();
}

/// A copy of a built-in diagram shape (by set and name) placed on a page, with its own text if given.
fn place_shape(doc: &mut Document, set: &crate::stencils::CustomStencil, name: &str, at: eframe::egui::Pos2, text: Option<&str>) -> u64 {
    let id = doc.alloc_id();
    let mut s = set.items.iter().find(|i| i.name == name).map(|i| i.shape.clone()).unwrap_or_else(|| Shape::new(id, ShapeKind::Rectangle, at));
    s.id = id;
    s.center = at;
    if let Some(t) = text {
        // The label changes, so the formatting that went with the old one is dropped (except an underline on the whole label).
        let underline = !s.rich.is_empty() && s.rich.iter().all(|c| c.underline);
        s.text = t.into();
        s.rich = if underline { vec![CharStyle { underline: true, ..CharStyle::default() }; t.chars().count()] } else { Vec::new() };
    }
    doc.pages[0].shapes.push(s);
    id
}

#[allow(clippy::too_many_arguments)]
fn join(doc: &mut Document, a: u64, b: u64, routing: Routing, start: ArrowHead, end: ArrowHead, text: &str, ends: (&str, &str)) {
    let id = doc.alloc_id();
    let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, routing);
    (c.start_arrow, c.end_arrow) = (start, end);
    c.text = text.into();
    (c.start_label, c.end_label) = (ends.0.into(), ends.1.into());
    c.style.line = Color32::from_gray(50);
    doc.pages[0].connectors.push(c);
}

fn uml_doc(doc: &mut Document) {
    let set = crate::icons::uml_icons();
    doc.pages[0].name = "UML class diagram".into();
    let animal = place_shape(doc, &set, "Abstract class", pos2(420.0, 200.0), Some("Animal\n- name: String\n+ speak(): void"));
    let dog = place_shape(doc, &set, "Class", pos2(250.0, 380.0), Some("Dog\n- breed: String\n+ fetch(): void"));
    let cat = place_shape(doc, &set, "Class", pos2(590.0, 380.0), Some("Cat\n- indoor: Boolean\n+ purr(): void"));
    let owner = place_shape(doc, &set, "Class", pos2(900.0, 380.0), Some("Owner\n- name: String\n+ adopt(a: Animal)"));
    let note = place_shape(doc, &set, "Note", pos2(900.0, 180.0), Some("An owner has one or more animals"));
    join(doc, dog, animal, Routing::RightAngle, ArrowHead::None, ArrowHead::Triangle, "", ("", ""));
    join(doc, cat, animal, Routing::RightAngle, ArrowHead::None, ArrowHead::Triangle, "", ("", ""));
    join(doc, owner, cat, Routing::Straight, ArrowHead::None, ArrowHead::None, "owns", ("1", "1..*"));
    join(doc, note, owner, Routing::Straight, ArrowHead::None, ArrowHead::None, "", ("", ""));
    if let Some(c) = doc.pages[0].connectors.last_mut() {
        c.style.pattern = LinePattern::Dash;
    }
}

fn erd_doc(doc: &mut Document) {
    let set = crate::icons::er_icons();
    doc.pages[0].name = "Entity relationship diagram".into();
    let customer = place_shape(doc, &set, "Table", pos2(200.0, 250.0), Some("Customer\n# id (PK)\nname\nemail"));
    let order = place_shape(doc, &set, "Table", pos2(520.0, 250.0), Some("Order\n# id (PK)\ncustomer_id (FK)\nplaced_on"));
    let line = place_shape(doc, &set, "Table", pos2(840.0, 250.0), Some("OrderLine\n# id (PK)\norder_id (FK)\nproduct_id (FK)"));
    let product = place_shape(doc, &set, "Table", pos2(840.0, 480.0), Some("Product\n# id (PK)\nname\nprice"));
    for id in [customer, order, line, product] {
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(170.0, 80.0);
        }
    }
    join(doc, customer, order, Routing::Straight, ArrowHead::CrowOne, ArrowHead::CrowZeroMany, "places", ("", ""));
    join(doc, order, line, Routing::Straight, ArrowHead::CrowOne, ArrowHead::CrowMany, "contains", ("", ""));
    join(doc, product, line, Routing::Straight, ArrowHead::CrowOne, ArrowHead::CrowZeroMany, "appears in", ("", ""));
}

fn bpmn_doc(doc: &mut Document) {
    let set = crate::icons::bpmn_icons();
    doc.pages[0].name = "BPMN process".into();
    let start = place_shape(doc, &set, "Start event", pos2(120.0, 260.0), Some("Request received"));
    let review = place_shape(doc, &set, "Task", pos2(300.0, 260.0), Some("Review request"));
    let gate = place_shape(doc, &set, "Exclusive gateway", pos2(480.0, 260.0), Some("Approved?"));
    let approve = place_shape(doc, &set, "Task", pos2(680.0, 160.0), Some("Carry out the request"));
    let reject = place_shape(doc, &set, "Task", pos2(680.0, 360.0), Some("Tell the requester why not"));
    let done = place_shape(doc, &set, "End event", pos2(900.0, 160.0), Some("Done"));
    let closed = place_shape(doc, &set, "End event", pos2(900.0, 360.0), Some("Closed"));
    for (a, b, t) in [(start, review, ""), (review, gate, ""), (gate, approve, "Yes"), (gate, reject, "No"), (approve, done, ""), (reject, closed, "")] {
        join(doc, a, b, Routing::RightAngle, ArrowHead::None, ArrowHead::Filled, t, ("", ""));
    }
}

/// Attach a line between two sides (0 top, 1 right, 2 bottom, 3 left) of two shapes.
#[allow(clippy::too_many_arguments)] // a plain list of numbers or flags; grouping them into a struct would only move the same list elsewhere
fn wire(doc: &mut Document, a: u64, a_side: usize, b: u64, b_side: usize, routing: Routing, width: f32, dashed: bool) {
    let id = doc.alloc_id();
    let mut c = Connector::new(id, End::Point { shape: a, idx: a_side }, End::Point { shape: b, idx: b_side }, routing);
    (c.start_arrow, c.end_arrow) = (ArrowHead::None, ArrowHead::None);
    c.style.line = Color32::from_gray(50);
    c.style.line_width = width;
    if dashed {
        c.style.pattern = LinePattern::Dash;
    }
    doc.pages[0].connectors.push(c);
}

fn electrical_doc(doc: &mut Document) {
    let set = crate::icons::electrical_icons();
    doc.pages[0].name = "Electrical circuit".into();
    let at = |x: f32| pos2(x, 260.0);
    let battery = place_shape(doc, &set, "Battery", at(180.0), Some("9 V"));
    let switch = place_shape(doc, &set, "Switch", at(360.0), Some("S1"));
    let resistor = place_shape(doc, &set, "Resistor", at(540.0), Some("R1  330 \u{3a9}"));
    let lamp = place_shape(doc, &set, "Lamp", at(720.0), Some("LP1"));
    let amm = place_shape(doc, &set, "Ammeter", at(900.0), None);
    let g1 = place_shape(doc, &set, "Ground", pos2(1020.0, 400.0), None);
    let g2 = place_shape(doc, &set, "Ground", pos2(60.0, 400.0), None);
    for pair in [(battery, switch), (switch, resistor), (resistor, lamp), (lamp, amm)] {
        wire(doc, pair.0, 1, pair.1, 3, Routing::Straight, 1.6, false);
    }
    wire(doc, amm, 1, g1, 0, Routing::RightAngle, 1.6, false);
    wire(doc, battery, 3, g2, 0, Routing::RightAngle, 1.6, false);
}

fn pid_doc(doc: &mut Document) {
    let set = crate::icons::pid_icons();
    doc.pages[0].name = "P&ID".into();
    let at = |x: f32| pos2(x, 300.0);
    let tank1 = place_shape(doc, &set, "Tank", at(120.0), Some("T-101"));
    let gate = place_shape(doc, &set, "Gate valve", at(270.0), Some("V-101"));
    let pump = place_shape(doc, &set, "Pump", at(420.0), Some("P-101"));
    let check = place_shape(doc, &set, "Check valve", at(570.0), Some("V-102"));
    let hx = place_shape(doc, &set, "Heat exchanger", at(720.0), Some("E-101"));
    let control = place_shape(doc, &set, "Control valve", at(870.0), Some("FV-101"));
    let tank2 = place_shape(doc, &set, "Tank", at(1020.0), Some("T-102"));
    let bubble = place_shape(doc, &set, "Instrument", pos2(870.0, 140.0), Some("FIC\n101"));
    for (a, b) in [(tank1, gate), (gate, pump), (pump, check), (check, hx), (hx, control), (control, tank2)] {
        wire(doc, a, 1, b, 3, Routing::Straight, 2.2, false);
    }
    // The signal from the controller to its valve is dashed.
    wire(doc, bubble, 2, control, 0, Routing::Straight, 1.0, true);
}

fn hvac_doc(doc: &mut Document) {
    let set = crate::icons::hvac_icons();
    doc.pages[0].name = "HVAC air path".into();
    let at = |x: f32| pos2(x, 300.0);
    let steps = [("Damper", "Outside air damper"), ("Air filter", "Filter"), ("Heating coil", "Heating coil"), ("Cooling coil", "Cooling coil"), ("Fan", "Supply fan"), ("VAV box", "VAV 2-1"), ("Diffuser", "Diffuser")];
    let ids: Vec<u64> = steps.iter().enumerate().map(|(i, (shape, text))| place_shape(doc, &set, shape, at(120.0 + i as f32 * 150.0), Some(text))).collect();
    for pair in ids.windows(2) {
        wire(doc, pair[0], 1, pair[1], 3, Routing::Straight, 5.0, false);
    }
    let tstat = place_shape(doc, &set, "Thermostat", pos2(120.0 + 5.0 * 150.0, 130.0), Some("T"));
    wire(doc, tstat, 2, ids[5], 0, Routing::Straight, 1.0, true);
}

/// A new document for a template.
pub fn build(t: Template) -> Document {
    let mut doc = Document::blank();
    match t {
        Template::Network => network_doc(&mut doc),
        Template::Rack => rack_doc(&mut doc),
        Template::FloorPlan => floor_doc(&mut doc),
        Template::Flowchart => doc = Document::sample(),
        Template::Uml => uml_doc(&mut doc),
        Template::Erd => erd_doc(&mut doc),
        Template::Bpmn => bpmn_doc(&mut doc),
        Template::Electrical => electrical_doc(&mut doc),
        Template::Pid => pid_doc(&mut doc),
        Template::Hvac => hvac_doc(&mut doc),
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
        if t == Template::FloorPlan {
            // Doors and windows line themselves up with the walls.
            let openings: Vec<u64> = self.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == crate::icons::OPENING)).map(|s| s.id).collect();
            self.snap_openings(&openings);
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
    fn the_engineering_templates_are_wired_with_lines_that_end_on_the_symbols() {
        for (t, parts) in [(Template::Electrical, 7), (Template::Pid, 8), (Template::Hvac, 8)] {
            let mut app = app();
            app.new_from_template(t);
            let p = app.cur();
            assert_eq!(p.shapes.len(), parts, "{t:?}");
            assert!(p.connectors.len() >= parts - 2, "{t:?} is wired up");
            assert!(p.connectors.iter().all(|c| c.from.glued_shape().is_some() && c.to.glued_shape().is_some()), "{t:?}: every line is on shapes at both ends");
            assert!(p.shapes.iter().all(|s| s.kind == ShapeKind::Custom && !s.paths.is_empty()));
        }
        // The P&ID signal line to the control valve is dashed; the HVAC ducts are thick.
        let pid = build(Template::Pid);
        assert!(pid.pages[0].connectors.iter().any(|c| c.style.pattern == LinePattern::Dash));
        assert!(build(Template::Hvac).pages[0].connectors.iter().any(|c| c.style.line_width >= 5.0));
    }

    #[test]
    fn the_floor_plan_has_outer_walls_and_its_door_and_windows_sit_in_them() {
        let mut app = app();
        app.new_from_template(Template::FloorPlan);
        let p = app.cur();
        let walls: Vec<&Shape> = p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Type" && d.value == "Wall")).collect();
        assert_eq!(walls.len(), 4);
        let openings: Vec<&Shape> = p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == crate::icons::OPENING)).collect();
        assert_eq!(openings.len(), 4);
        for o in &openings {
            // Its wall line is on a wall's centre line: the door's top edge, a window's middle.
            let anchor = if o.size.y > 20.0 { o.to_page(pos2(0.0, -(o.size.y / 2.0 - 4.0))) } else { o.center };
            let near = walls.iter().map(|w| { let (a, b) = crate::floorplan::wall_ends(w); let ab = b - a; let t = ((anchor - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0); (a + ab * t).distance(anchor) }).fold(f32::MAX, f32::min);
            assert!(near < 1.0, "{} is {near} px off the wall", o.text);
        }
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
