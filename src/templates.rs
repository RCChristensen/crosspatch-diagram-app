// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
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
    Example,
    ExampleServers,
    ExampleBoth,
    Calendar,
    Venn,
    Venn2,
    Venn4,
    Swot,
    Brainstorm,
}

pub const ALL: [(Template, &str, &str); 19] = [
    (Template::Network, "Network diagram", "Firewall, core, distribution and access switches in tiers, with port names on every link, IP addresses, link types, a legend and a title block. Replace the names and addresses, or redraw it from Neighbors."),
    (Template::Rack, "Rack layout", "Two equipment racks (24U and 12U) with numbered rack units and equipment that snaps into whole units. Right-click equipment > Rack unit height, then drag it into a rack. Network > Rack Report lists what is in every U."),
    (Template::FloorPlan, "Floor plan", "A 50 ft by 30 ft office on a 1/4 inch = 1 foot scale, with rooms, dimension lines that measure themselves, and network outlets and access points to place."),
    (Template::Flowchart, "Flowchart", "A small process flowchart and org chart to start from."),
    (Template::Uml, "UML class diagram", "An abstract class with two subclasses (hollow-triangle inheritance) and an association with its counts. The UML shapes (class, interface, actor, use case, state, lifeline...) are in the Shapes panel."),
    (Template::Erd, "Entity relationship diagram", "Customers, orders, order lines and products as tables, joined with crow's-foot lines (exactly one, zero or many). The Entity Relationship shapes are in the Shapes panel."),
    (Template::Electrical, "Electrical circuit", "A small circuit: battery, switch, resistor, lamp and ground, wired with lines that end on the symbols' leads. The Electrical shapes (resistor, capacitor, inductor, diode, transformer, meters...) are in the Shapes panel."),
    (Template::Pid, "Process and instrumentation (P&ID)", "A tank, valves, a pump, a heat exchanger and a control valve with its instrument bubble, piped together. The Process & Instrumentation shapes are in the Shapes panel."),
    (Template::Hvac, "HVAC air path", "Outside air through a damper, filter, heating and cooling coils and a fan to a VAV box and a diffuser, with a thermostat. The HVAC shapes are in the Shapes panel."),
    (Template::Calendar, "Calendar (this month)", "A month planner for the current month: a title, the days of the week, and one box per day with its date in the corner. Type plans, deadlines or notes into the day boxes; color a box to mark a day. Weekend boxes are shaded."),
    (Template::Venn, "Venn diagram", "Three overlapping, see-through circles with a title for each and a label where they all meet. Rename the sets, resize or move a circle to change the overlaps, and type items into the text boxes."),
    (Template::Venn2, "Venn diagram (two sets)", "Two overlapping, see-through circles with a title for each and a label for the overlap. Rename the sets, resize or move a circle to change the overlap, and type items into the text boxes."),
    (Template::Venn4, "Venn diagram (four sets)", "Four overlapping, see-through circles in a square, with a title for each, labels for the overlaps of neighbors and a label where all four meet. Rename the sets and move or resize the circles to change the overlaps."),
    (Template::Swot, "SWOT analysis", "Strengths, weaknesses, opportunities and threats in a four-box grid, with bullet lists to fill in: strengths and weaknesses are about the inside of the organization, opportunities and threats about the outside."),
    (Template::Brainstorm, "Brainstorm (mind map)", "A central topic with five branches, each with two idea boxes. Rename the topic, type your ideas, and add branches by copying one (Duplicate) and drawing a line from the topic."),
    (Template::Bpmn, "BPMN process", "A small business process: start event, tasks, an either-or gateway with two outcomes, and end events. The BPMN shapes (events, tasks, gateways, data) are in the Shapes panel."),
    (Template::Example, "Example network (27 devices)", "A made-up network on four pages to try the Network tab with: core and distribution, two access buildings and a hub-and-spoke WAN, with port names, speeds, roles and addresses, and a few planted mistakes (single uplinks, unbundled links, a port used twice, an island, a switch written with two different addresses on two pages) for the checks to find. Devices drawn on more than one page count as one device, and the checks say when they are not sure. The same drawing, configs to paste in From Config and neighbor text are in the examples folder of the source."),
    (Template::ExampleServers, "Example servers (a small data center)", "A made-up data center on two pages to try the Servers tab with: three virtualization hosts with their virtual machines inside, physical servers, and a disaster-recovery host, with planted problems (a host with more virtual machine memory than it has, a cluster that cannot lose two of its three hosts, a cluster of one, a machine on no host, a circle of needs, a need that names nothing) for Host Capacity and Dependencies to find. The matching inventory export for Server Drift and two host printouts for Read a Host are in the examples folder of the source, and the Read a Host and Server Drift windows have a Try the example button."),
    (Template::ExampleBoth, "Example network and servers (where they overlap)", "A small made-up drawing on two pages that shows the Network and Servers tabs working together: six switches where one access switch has a single uplink, and two virtualization hosts with their machines, each host written as needing the switch it plugs into. Find Weak Points flags the single uplink, and Dependencies shows which host and machines stop with that switch."),
];

/// The made-up demo drawings for trying features (shown together in the "Demo Templates" folder at the end of the list).
pub fn is_example(t: Template) -> bool {
    matches!(t, Template::Example | Template::ExampleServers | Template::ExampleBoth)
}

/// Words a template can be found by, besides its name and its description.
pub fn keywords(t: Template) -> &'static str {
    match t {
        Template::Network => "network topology switch router firewall cisco lan wan ip vlan it infrastructure diagram",
        Template::Rack => "rack equipment server data center datacenter network cabling units patch panel it infrastructure",
        Template::FloorPlan => "floor plan office building rooms walls doors windows layout architecture space network outlets access points",
        Template::Flowchart => "flowchart flow chart process decision steps procedure org chart organization people",
        Template::Uml => "uml class software diagram inheritance object oriented design code programming",
        Template::Erd => "erd entity relationship database tables schema sql data model software",
        Template::Electrical => "electrical circuit wiring battery resistor lamp switch engineering power schematic",
        Template::Pid => "p&id pid process piping instrumentation valves pump tank pipes engineering plant industrial",
        Template::Hvac => "hvac air heating cooling ventilation duct fan coil engineering building",
        Template::Example => "example sample demo test testing practice network 27 devices switches cisco topology pages weak points resilience",
        Template::ExampleBoth => "example sample demo test testing practice network servers both hybrid overlap depends on dependencies weak points single uplink switch host virtual machines",
        Template::ExampleServers => "example sample demo test testing practice servers data center datacenter virtual machines vm esxi vcenter host cluster capacity dependencies drift inventory it infrastructure",
        Template::Calendar => "calendar month planner schedule dates planning year",
        Template::Venn => "venn diagram circles sets overlap comparison",
        Template::Venn2 => "venn diagram two circles sets overlap comparison",
        Template::Venn4 => "venn diagram four circles sets overlap comparison",
        Template::Swot => "swot analysis strengths weaknesses opportunities threats strategy planning business",
        Template::Brainstorm => "brainstorm mind map ideas topic branches planning creative",
        Template::Bpmn => "bpmn business process model workflow tasks gateway events notation",
    }
}

/// Does the template match what was typed? Every word typed must appear in its name, description or keywords (any case); nothing typed matches all.
pub fn matches_search(t: Template, name: &str, about: &str, query: &str) -> bool {
    let hay = format!("{name} {about} {}", keywords(t)).to_lowercase();
    query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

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
        link("edge-fw1", "port1", "core-sw1", "Te1/0/1", Some(LinkType::Fiber)),
        link("edge-fw1", "port2", "core-sw2", "Te1/0/1", Some(LinkType::Fiber)),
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

#[allow(clippy::too_many_arguments)] // a plain list of numbers and flags that belong together only in this one call; grouping them into a struct would only move the same list elsewhere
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

/// A month planner: the month's name, the seven weekday names and a box for each day, Sunday first.
pub(crate) fn calendar_doc(doc: &mut Document, year: i64, month: i64) {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    let (cw, ch) = (130.0, 90.0);
    let (x0, y0) = (80.0, 150.0);
    let name = format!("{} {year}", MONTHS[(month - 1).clamp(0, 11) as usize]);
    doc.pages[0].name = name.clone();
    doc.pages[0].landscape = true;
    let title = put(doc, 0, ShapeKind::Text, pos2(x0 + cw * 3.5, 80.0), &name);
    if let Some(s) = doc.pages[0].shape_mut(title) {
        s.size = vec2(cw * 7.0, 50.0);
        s.style.font_size = 30.0;
        s.style.bold = true;
    }
    for (i, d) in DAYS.iter().enumerate() {
        let id = put(doc, 0, ShapeKind::Rectangle, pos2(x0 + cw * (i as f32 + 0.5), y0 - 22.0), d);
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(cw, 34.0);
            s.style.fill = Color32::from_rgb(0x2B, 0x57, 0xA7);
            s.style.text_color = Color32::WHITE;
            s.style.bold = true;
        }
    }
    let first = crate::wizards::days_from_civil(year, month, 1);
    let next = if month >= 12 { crate::wizards::days_from_civil(year + 1, 1, 1) } else { crate::wizards::days_from_civil(year, month + 1, 1) };
    // 1970-01-01 was a Thursday; 0 is Sunday.
    let lead = (first + 4).rem_euclid(7);
    for day in 0..(next - first) {
        let slot = lead + day;
        let (col, row) = (slot % 7, slot / 7);
        let id = put(doc, 0, ShapeKind::Rectangle, pos2(x0 + cw * (col as f32 + 0.5), y0 + ch * (row as f32 + 0.5)), &(day + 1).to_string());
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.size = vec2(cw, ch);
            s.style.fill = if col == 0 || col == 6 { Color32::from_rgb(0xEE, 0xF1, 0xF6) } else { Color32::WHITE };
            s.style.line = Color32::from_gray(150);
            s.style.line_width = 1.0;
            s.style.text_color = Color32::from_gray(60);
            s.style.align = HAlign::Left;
        }
    }
}

/// Set a shape's size, fill and text color in one go.
fn restyle(doc: &mut Document, id: u64, size: eframe::egui::Vec2, fill: Color32, text: Color32) {
    if let Some(s) = doc.pages[0].shape_mut(id) {
        s.size = size;
        s.style.fill = fill;
        s.style.text_color = text;
    }
}

fn venn_doc(doc: &mut Document) {
    doc.pages[0].name = "Venn diagram".into();
    doc.pages[0].landscape = true;
    let title = put(doc, 0, ShapeKind::Text, pos2(520.0, 50.0), "Venn diagram");
    if let Some(s) = doc.pages[0].shape_mut(title) {
        s.size = vec2(500.0, 44.0);
        s.style.font_size = 26.0;
        s.style.bold = true;
    }
    let d = 300.0;
    // Colors with some see-through, so the overlaps show.
    for (center, color, name, items) in [
        (pos2(400.0, 280.0), (0x2B, 0x57, 0xA7), "Set A", "Only in A"),
        (pos2(620.0, 280.0), (0xD9, 0x53, 0x2B), "Set B", "Only in B"),
        (pos2(510.0, 460.0), (0x2E, 0x9E, 0x5B), "Set C", "Only in C"),
    ] {
        let id = put(doc, 0, ShapeKind::Circle, center, "");
        restyle(doc, id, vec2(d, d), Color32::from_rgba_unmultiplied(color.0, color.1, color.2, 90), Color32::from_gray(30));
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.style.line = Color32::from_rgb(color.0, color.1, color.2);
            s.style.line_width = 2.0;
        }
        // The set's name and its own items sit on the outer part of its circle.
        let out = (center - pos2(510.0, 380.0)).normalized();
        let at = center + out * 85.0;
        let t = put(doc, 0, ShapeKind::Text, at, &format!("{name}\n{items}"));
        restyle(doc, t, vec2(110.0, 50.0), Color32::TRANSPARENT, Color32::from_gray(30));
    }
    let all = put(doc, 0, ShapeKind::Text, pos2(510.0, 340.0), "All three");
    restyle(doc, all, vec2(80.0, 30.0), Color32::TRANSPARENT, Color32::from_gray(30));
    if let Some(s) = doc.pages[0].shape_mut(all) {
        s.style.bold = true;
    }
    for (at, label) in [(pos2(510.0, 235.0), "A and B"), (pos2(430.0, 400.0), "A and C"), (pos2(590.0, 400.0), "B and C")] {
        let t = put(doc, 0, ShapeKind::Text, at, label);
        restyle(doc, t, vec2(70.0, 26.0), Color32::TRANSPARENT, Color32::from_gray(60));
        if let Some(s) = doc.pages[0].shape_mut(t) {
            s.style.font_size = 10.0;
        }
    }
}

/// A Venn diagram of two or four overlapping, see-through circles (the three-circle one is `venn_doc`).
fn venn_many_doc(doc: &mut Document, n: usize) {
    let name = if n == 2 { "Venn diagram (two sets)" } else { "Venn diagram (four sets)" };
    doc.pages[0].name = name.into();
    doc.pages[0].landscape = true;
    let title = put(doc, 0, ShapeKind::Text, pos2(520.0, 50.0), name);
    if let Some(s) = doc.pages[0].shape_mut(title) {
        s.size = vec2(560.0, 44.0);
        s.style.font_size = 26.0;
        s.style.bold = true;
    }
    let colors = [(0x2B, 0x57, 0xA7), (0xD9, 0x53, 0x2B), (0x2E, 0x9E, 0x5B), (0x8E, 0x44, 0xAD)];
    // (center, size) of each circle, the middle of the picture, and where the labels for the overlaps go.
    let (centers, d, middle, pairs): (Vec<eframe::egui::Pos2>, f32, eframe::egui::Pos2, Vec<(eframe::egui::Pos2, &str)>) = if n == 2 {
        (vec![pos2(400.0, 390.0), pos2(640.0, 390.0)], 340.0, pos2(520.0, 390.0), vec![(pos2(520.0, 360.0), "A and B")])
    } else {
        (
            vec![pos2(430.0, 300.0), pos2(590.0, 300.0), pos2(430.0, 460.0), pos2(590.0, 460.0)],
            260.0,
            pos2(510.0, 380.0),
            vec![(pos2(510.0, 255.0), "A and B"), (pos2(375.0, 380.0), "A and C"), (pos2(645.0, 380.0), "B and D"), (pos2(510.0, 505.0), "C and D")],
        )
    };
    for (i, center) in centers.iter().enumerate() {
        let color = colors[i];
        let letter = (b'A' + i as u8) as char;
        let id = put(doc, 0, ShapeKind::Circle, *center, "");
        restyle(doc, id, vec2(d, d), Color32::from_rgba_unmultiplied(color.0, color.1, color.2, 90), Color32::from_gray(30));
        if let Some(s) = doc.pages[0].shape_mut(id) {
            s.style.line = Color32::from_rgb(color.0, color.1, color.2);
            s.style.line_width = 2.0;
        }
        // The set's name and its own items sit on the outer part of its circle.
        let out = (*center - middle).normalized();
        let t = put(doc, 0, ShapeKind::Text, *center + out * (if n == 2 { 95.0 } else { 70.0 }), &format!("Set {letter}\nOnly in {letter}"));
        restyle(doc, t, vec2(110.0, 50.0), Color32::TRANSPARENT, Color32::from_gray(30));
    }
    let all = put(doc, 0, ShapeKind::Text, middle + if n == 2 { vec2(0.0, 22.0) } else { vec2(0.0, 0.0) }, if n == 2 { "Both" } else { "All four" });
    restyle(doc, all, vec2(80.0, 30.0), Color32::TRANSPARENT, Color32::from_gray(30));
    if let Some(s) = doc.pages[0].shape_mut(all) {
        s.style.bold = true;
    }
    for (at, label) in pairs {
        let t = put(doc, 0, ShapeKind::Text, at, label);
        restyle(doc, t, vec2(70.0, 26.0), Color32::TRANSPARENT, Color32::from_gray(60));
        if let Some(s) = doc.pages[0].shape_mut(t) {
            s.style.font_size = 10.0;
        }
    }
}

fn swot_doc(doc: &mut Document) {
    doc.pages[0].name = "SWOT analysis".into();
    doc.pages[0].landscape = true;
    let title = put(doc, 0, ShapeKind::Text, pos2(520.0, 50.0), "SWOT analysis");
    if let Some(s) = doc.pages[0].shape_mut(title) {
        s.size = vec2(500.0, 44.0);
        s.style.font_size = 26.0;
        s.style.bold = true;
    }
    let (w, h) = (400.0, 250.0);
    for (col, row, name, color, hint) in [
        (0, 0, "Strengths", (0x2E, 0x9E, 0x5B), "What do we do well?\nWhat do we have that others don't?"),
        (1, 0, "Weaknesses", (0xD9, 0x53, 0x2B), "What could we do better?\nWhere are we short of people, money or time?"),
        (0, 1, "Opportunities", (0x2B, 0x57, 0xA7), "What changes could help us?\nWhat are others not doing?"),
        (1, 1, "Threats", (0x8E, 0x44, 0xAD), "What could get in our way?\nWhat are others doing that worries us?"),
    ] {
        let center = pos2(120.0 + w * (col as f32 + 0.5) + 10.0 * col as f32, 130.0 + h * (row as f32 + 0.5) + 10.0 * row as f32);
        let head = put(doc, 0, ShapeKind::Rectangle, pos2(center.x, center.y - h / 2.0 + 18.0), name);
        restyle(doc, head, vec2(w, 36.0), Color32::from_rgb(color.0, color.1, color.2), Color32::WHITE);
        if let Some(s) = doc.pages[0].shape_mut(head) {
            s.style.bold = true;
            s.style.font_size = 16.0;
        }
        let body = put(doc, 0, ShapeKind::Rectangle, pos2(center.x, center.y + 18.0), hint);
        restyle(doc, body, vec2(w, h - 36.0), Color32::from_rgba_unmultiplied(color.0, color.1, color.2, 40), Color32::from_gray(70));
        if let Some(s) = doc.pages[0].shape_mut(body) {
            s.style.align = HAlign::Left;
            s.style.line = Color32::from_rgb(color.0, color.1, color.2);
            s.bullets = true;
        }
    }
}

fn brainstorm_doc(doc: &mut Document) {
    doc.pages[0].name = "Brainstorm".into();
    doc.pages[0].landscape = true;
    let center = pos2(520.0, 400.0);
    let topic = put(doc, 0, ShapeKind::Ellipse, center, "Topic");
    restyle(doc, topic, vec2(170.0, 90.0), Color32::from_rgb(0x2B, 0x57, 0xA7), Color32::WHITE);
    if let Some(s) = doc.pages[0].shape_mut(topic) {
        s.style.bold = true;
        s.style.font_size = 18.0;
    }
    let colors = [(0xD9, 0x53, 0x2B), (0x2E, 0x9E, 0x5B), (0x8E, 0x44, 0xAD), (0xE0, 0xA3, 0x1B), (0x17, 0x8F, 0xA8)];
    for (i, c) in colors.iter().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
        let dir = vec2(a.cos(), a.sin());
        let color = Color32::from_rgb(c.0, c.1, c.2);
        let branch = put(doc, 0, ShapeKind::RoundedRect, center + dir * vec2(260.0, 190.0), &format!("Branch {}", i + 1));
        restyle(doc, branch, vec2(130.0, 46.0), color, Color32::WHITE);
        join(doc, topic, branch, Routing::Curved, ArrowHead::None, ArrowHead::None, "", ("", ""));
        if let Some(l) = doc.pages[0].connectors.last_mut() {
            l.style.line = color;
            l.style.line_width = 3.0;
        }
        for k in 0..2 {
            let side = if k == 0 { -1.0 } else { 1.0 };
            let off = vec2(-dir.y, dir.x) * side * 62.0 + dir * 110.0;
            let idea = put(doc, 0, ShapeKind::RoundedRect, center + dir * vec2(260.0, 190.0) + off, "Idea");
            restyle(doc, idea, vec2(110.0, 36.0), Color32::from_rgba_unmultiplied(c.0, c.1, c.2, 50), Color32::from_gray(40));
            if let Some(s) = doc.pages[0].shape_mut(idea) {
                s.style.line = color;
            }
            join(doc, branch, idea, Routing::Straight, ArrowHead::None, ArrowHead::None, "", ("", ""));
            if let Some(l) = doc.pages[0].connectors.last_mut() {
                l.style.line = color;
            }
        }
    }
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
        Template::Example => doc = crate::examples::example_network(),
        Template::ExampleServers => doc = crate::servers::example_servers(),
        Template::ExampleBoth => doc = crate::servers::example_network_and_servers(),
        Template::Venn => venn_doc(&mut doc),
        Template::Venn2 => venn_many_doc(&mut doc, 2),
        Template::Venn4 => venn_many_doc(&mut doc, 4),
        Template::Swot => swot_doc(&mut doc),
        Template::Brainstorm => brainstorm_doc(&mut doc),
        Template::Calendar => {
            let (y, m, _) = crate::wizards::today_ymd();
            calendar_doc(&mut doc, y, m);
        }
    }
    doc
}

/// One template in the list: its name, what it is, and the button that uses it.
fn template_card(ui: &mut egui::Ui, card_w: f32, t: Template, name: &str, about: &str, calendar_month: &mut Option<(i64, i64)>, pick: &mut Option<Template>) {
    egui::Frame::new().stroke(egui::Stroke::new(1.0, Color32::from_gray(200))).corner_radius(4.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_width(card_w);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((card_w - 110.0).max(200.0));
                ui.label(RichText::new(&*crate::locale::t(name)).strong().size(14.0));
                ui.label(RichText::new(&*crate::locale::t(about)).size(11.5).color(crate::appearance::gray(80)));
                if t == Template::Calendar {
                    // Which month: this one unless changed here.
                    let (mut y, mut m) = calendar_month.unwrap_or_else(|| {
                        let (y, m, _) = crate::wizards::today_ymd();
                        (y, m)
                    });
                    ui.horizontal(|ui| {
                        ui.label(&*crate::locale::t("Month"));
                        ui.add(egui::DragValue::new(&mut m).range(1..=12).speed(0.1));
                        ui.label(&*crate::locale::t("Year"));
                        ui.add(egui::DragValue::new(&mut y).range(1900..=2200).speed(0.2));
                    });
                    *calendar_month = Some((y, m));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new(&*crate::locale::t("Use this")).color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    *pick = Some(t);
                }
            });
        });
    });
    ui.add_space(4.0);
}

impl App {
    pub fn open_templates(&mut self) {
        self.templates_open = true;
        self.template_search.clear();
        self.template_focus_pending = true;
    }

    /// Open a template as a new drawing (it replaces this one only if it is still an untouched blank).
    pub fn new_from_template(&mut self, t: Template) {
        if !self.is_pristine() {
            self.new_tab();
        }
        self.doc = build(t);
        if let (Template::Calendar, Some((y, m))) = (t, self.calendar_month) {
            self.doc = Document::blank();
            calendar_doc(&mut self.doc, y.clamp(1900, 2200), m.clamp(1, 12));
        }
        self.page = 0;
        self.undo.clear();
        self.redo.clear();
        self.saved_doc = None;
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
        // The window is only as tall as the screen allows and its list scrolls; a search box narrows the list by keyword.
        let list_h = (ctx.content_rect().height() * 0.6).clamp(160.0, 520.0);
        let query = self.template_search.clone();
        let shown = ALL.iter().filter(|(t, name, about)| matches_search(*t, name, about, &query)).count();
        let shown_window = crate::app::window("New from template").id(egui::Id::unique("new-from-template-v2")).open(&mut open).collapsible(false).resizable(true).default_width(560.0).default_height(list_h + 110.0).min_width(380.0).min_height(220.0).max_width(ctx.content_rect().width() * 0.96).max_height(ctx.content_rect().height() * 0.96).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Pick a starting point. It opens as a new drawing you can change however you like.")).size(11.0).color(Color32::from_gray(100)));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let resp = ui.add(egui::TextEdit::singleline(&mut self.template_search).hint_text(&*crate::locale::t("Search by keyword: network, database, plan, process...")).desired_width(380.0));
                if self.template_focus_pending {
                    resp.request_focus();
                    self.template_focus_pending = false;
                }
                if ui.add_enabled(!self.template_search.is_empty(), egui::Button::new(&*crate::locale::t("Clear"))).clicked() {
                    self.template_search.clear();
                }
                ui.label(RichText::new(crate::locale::tf("{} of {}", &[&shown, &ALL.len()])).size(11.0).color(Color32::from_gray(110)));
            });
            ui.add_space(4.0);
            if shown == 0 {
                ui.label(RichText::new(&*crate::locale::t("No template matches that. Try fewer or different words (network, rack, database, calendar, process, planning...).")).color(Color32::from_gray(90)));
            }
            // The list takes whatever height the window has: a bigger window shows more of it.
            egui::ScrollArea::vertical().max_height(ui.available_height().max(120.0)).auto_shrink([false, false]).show(ui, |ui| {
            let card_w = (ui.available_width() - 20.0).max(300.0);
            let cal = &mut self.calendar_month;
            for (t, name, about) in ALL.iter().filter(|(t, name, about)| !is_example(*t) && matches_search(*t, name, about, &query)).copied() {
                template_card(ui, card_w, t, name, about, cal, &mut pick);
            }
            // The made-up examples sit together in a folder at the end that starts closed (and opens by itself when a search finds one of them).
            let examples: Vec<(Template, &str, &str)> = ALL.iter().filter(|(t, name, about)| is_example(*t) && matches_search(*t, name, about, &query)).copied().collect();
            if !examples.is_empty() {
                let header = egui::CollapsingHeader::new(RichText::new(format!("{} ({})", crate::locale::t("Demo Templates"), examples.len())).strong().size(13.0)).id_salt("template-examples").default_open(false);
                let header = if query.trim().is_empty() { header } else { header.open(Some(true)) };
                header.show(ui, |ui| {
                    ui.label(RichText::new(&*crate::locale::t("Made-up drawings with planted problems, to try the Network and Servers tabs on without real equipment.")).size(11.0).color(Color32::from_gray(100)));
                    // (The folder indents what is inside it, so these cards are measured from the room left in here, not from the whole list.)
                    let inner_w = (ui.available_width() - 20.0).max(300.0);
                    for (t, name, about) in examples {
                        template_card(ui, inner_w, t, name, about, cal, &mut pick);
                    }
                });
            }
            });
        });
        if let Some(r) = shown_window {
            self.template_rect = r.response.rect;
        }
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
    fn the_venn_swot_and_brainstorm_templates_fit_their_pages_and_have_what_they_promise() {
        for t in [Template::Venn, Template::Venn2, Template::Venn4, Template::Swot, Template::Brainstorm] {
            let doc = build(t);
            let p = &doc.pages[0];
            let right = p.shapes.iter().map(|s| s.bounds().max.x).fold(0.0, f32::max);
            let bottom = p.shapes.iter().map(|s| s.bounds().max.y).fold(0.0, f32::max);
            let (left, top) = (p.shapes.iter().map(|s| s.bounds().min.x).fold(f32::MAX, f32::min), p.shapes.iter().map(|s| s.bounds().min.y).fold(f32::MAX, f32::min));
            assert!(left >= 0.0 && top >= 0.0 && right <= p.size().x && bottom <= p.size().y, "{t:?} fits the page: {left},{top} to {right},{bottom} on {:?}", p.size());
        }
        let venn = build(Template::Venn);
        let circles: Vec<&Shape> = venn.pages[0].shapes.iter().filter(|s| s.kind == ShapeKind::Circle).collect();
        assert_eq!(circles.len(), 3);
        assert!(circles.iter().all(|c| c.style.fill.a() < 255), "see-through, so the overlaps show");
        assert!(circles.iter().enumerate().all(|(i, a)| circles.iter().skip(i + 1).all(|b| a.center.distance(b.center) < a.size.x)), "every pair overlaps");
        let v2 = build(Template::Venn2);
        let c2: Vec<&Shape> = v2.pages[0].shapes.iter().filter(|s| s.kind == ShapeKind::Circle).collect();
        assert_eq!(c2.len(), 2);
        assert!(c2[0].center.distance(c2[1].center) < c2[0].size.x, "the two circles overlap");
        let v4 = build(Template::Venn4);
        let c4: Vec<&Shape> = v4.pages[0].shapes.iter().filter(|s| s.kind == ShapeKind::Circle).collect();
        assert_eq!(c4.len(), 4);
        assert!(c4.iter().enumerate().all(|(i, a)| c4.iter().skip(i + 1).all(|b| a.center.distance(b.center) < a.size.x)), "every pair of the four overlaps");
        assert!(v4.pages[0].shapes.iter().any(|s| s.text == "All four"));
        let swot = build(Template::Swot);
        for word in ["Strengths", "Weaknesses", "Opportunities", "Threats"] {
            assert!(swot.pages[0].shapes.iter().any(|s| s.text == word), "{word}");
        }
        let mind = build(Template::Brainstorm);
        assert_eq!(mind.pages[0].connectors.len(), 15, "five branches and ten ideas, each joined");
    }

    #[test]
    fn the_calendar_template_can_be_made_for_any_month() {
        let mut a = app();
        a.calendar_month = Some((2028, 2));
        a.new_from_template(Template::Calendar);
        assert_eq!(a.cur().name, "February 2028");
        assert_eq!(a.cur().shapes.iter().filter(|s| s.text.parse::<u32>().is_ok()).count(), 29);
        a.calendar_month = Some((2026, 99));
        a.new_from_template(Template::Calendar);
        assert_eq!(a.cur().name, "December 2026", "a month out of range is held to December");
    }

    #[test]
    fn the_demo_drawings_sit_together_at_the_end_of_the_list_and_open_by_themselves_when_searched() {
        let first_demo = ALL.iter().position(|a| is_example(a.0)).unwrap();
        assert!(ALL[first_demo..].iter().all(|a| is_example(a.0)), "nothing but demos after the first demo");
        assert_eq!(ALL.iter().filter(|a| is_example(a.0)).count(), 3);
        assert!(ALL[..first_demo].iter().all(|a| !is_example(a.0)));
        // They can be found by what they are for, and made.
        let find = |q: &str| -> Vec<Template> { ALL.iter().filter(|(t, n, a)| matches_search(*t, n, a, q)).map(|x| x.0).collect() };
        assert!(find("servers").contains(&Template::ExampleServers) && !find("servers").contains(&Template::Example));
        assert!(find("vcenter capacity").contains(&Template::ExampleServers));
        let mut a = app();
        a.new_from_template(Template::ExampleServers);
        assert_eq!(a.doc.pages.len(), 2);
        assert_eq!(a.doc_name, "Example servers (a small data center)");
    }

    #[test]
    fn searching_templates_by_keyword_finds_every_one_that_applies() {
        let find = |q: &str| -> Vec<Template> { ALL.iter().filter(|(t, n, a)| matches_search(*t, n, a, q)).map(|x| x.0).collect() };
        assert_eq!(find("").len(), ALL.len(), "nothing typed shows everything");
        let net = find("network");
        for want in [Template::Network, Template::Rack, Template::Example, Template::FloorPlan] {
            assert!(net.contains(&want), "{want:?} applies to network: {net:?}");
        }
        assert!(!net.contains(&Template::Venn) && !net.contains(&Template::Calendar));
        assert_eq!(find("NETWORK rack").len(), find("rack network").len(), "case and order don't matter");
        assert!(find("network rack").contains(&Template::Rack) && !find("network rack").contains(&Template::Venn));
        assert!(find("database").contains(&Template::Erd));
        assert!(find("sql").contains(&Template::Erd));
        assert!(find("mind map").contains(&Template::Brainstorm));
        assert!(find("zzzz-nothing").is_empty());
        // Every template can be found by its own name.
        for (t, name, about) in ALL {
            assert!(find(name).contains(&t), "{name}");
            assert!(!keywords(t).is_empty() && about.len() > 20);
        }
    }

    #[test]
    fn the_gallery_window_stays_inside_a_small_screen_and_keeps_its_size_when_searching() {
        let ctx = egui::Context::default();
        let mut app = App::with_ctx(&ctx, None, vec![], false);
        let screen = vec2(900.0, 560.0);
        let run = |app: &mut App| {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() }, |ui| app.templates_window(ui.ctx()));
            out.textures_delta.clear();
        };
        app.open_templates();
        run(&mut app);
        run(&mut app);
        let rect = app.template_rect;
        assert!(rect.is_positive(), "the window was drawn");
        assert!(rect.height() <= screen.y, "the window ({} points) fits a {} point screen: the list scrolls", rect.height(), screen.y);
        assert!(rect.min.y >= 0.0 && rect.max.y <= screen.y + 1.0, "{rect:?}");
        // Searching leaves the window the same size (it is the list inside that has less in it), and still on screen.
        app.template_search = "calendar".into();
        run(&mut app);
        run(&mut app);
        let after = app.template_rect;
        assert!((after.height() - rect.height()).abs() < 2.0 && after.max.y <= screen.y + 1.0, "{} vs {}", after.height(), rect.height());
    }

    #[test]
    fn the_window_does_not_grow_when_the_demo_templates_folder_is_open_and_never_remembers_a_size_bigger_than_the_screen() {
        let ctx = egui::Context::default();
        let mut app = App::with_ctx(&ctx, None, vec![], false);
        let screen = vec2(1200.0, 800.0);
        let run = |app: &mut App| {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() }, |ui| app.templates_window(ui.ctx()));
            out.textures_delta.clear();
        };
        app.open_templates();
        // A search that finds the demos opens their folder; the window must settle, not creep wider or taller with every frame.
        app.template_search = "example".into();
        for _ in 0..4 {
            run(&mut app);
        }
        let settled = app.template_rect;
        for _ in 0..30 {
            run(&mut app);
        }
        let later = app.template_rect;
        assert!((later.width() - settled.width()).abs() < 1.0 && (later.height() - settled.height()).abs() < 1.0, "the window kept growing: {settled:?} -> {later:?}");
        assert!(later.width() <= screen.x && later.height() <= screen.y, "{later:?}");
        // The cards in the folder fit inside the window (they used to be as wide as the whole list, so the indented folder pushed them out).
        assert!(later.width() < 700.0, "{later:?}");
    }

    #[test]
    fn the_calendar_has_a_box_for_every_day_in_the_right_weekday_column() {
        // November 2026 starts on a Sunday and has 30 days; February 2028 (a leap year) starts on a Tuesday and has 29.
        for (y, m, days, lead) in [(2026, 11, 30, 0), (2028, 2, 29, 2), (2026, 12, 31, 2)] {
            let mut doc = Document::blank();
            calendar_doc(&mut doc, y, m);
            let p = &doc.pages[0];
            let right = p.shapes.iter().map(|s| s.bounds().max.x).fold(0.0, f32::max);
            let bottom = p.shapes.iter().map(|s| s.bounds().max.y).fold(0.0, f32::max);
            assert!(right <= p.size().x && bottom <= p.size().y, "{y}-{m} fits the page: {right} x {bottom} on {:?}", p.size());
            let boxes: Vec<&Shape> = p.shapes.iter().filter(|s| s.text.parse::<u32>().is_ok()).collect();
            assert_eq!(boxes.len(), days, "{y}-{m}");
            let first = boxes.iter().find(|s| s.text == "1").unwrap();
            let left = boxes.iter().map(|s| s.center.x).fold(f32::MAX, f32::min);
            assert!(((first.center.x - left) / first.size.x - lead as f32).abs() < 0.01, "the 1st sits in column {lead}");
            // A week later is the same weekday, one row down.
            let ninth = boxes.iter().find(|s| s.text == "8").unwrap();
            assert!((ninth.center.x - first.center.x).abs() < 0.01 && (ninth.center.y - first.center.y - first.size.y).abs() < 0.01);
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
            // Its wall line is on a wall's center line: the door's top edge, a window's middle.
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
