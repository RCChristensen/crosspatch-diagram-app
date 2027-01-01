// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Writing draw.io / diagrams.net files (.drawio): every page becomes a diagram, shapes become
//! vertex cells with draw.io styles (colors, fonts, gradients, rotation...), devices keep their data as
//! custom properties, lines become edge cells glued to their shapes (with their bends, arrows, port
//! labels and link data), and pictures and icons travel as embedded SVG. The file is plain (uncompressed)
//! XML, which draw.io opens directly. `drawio_check::validate` re-reads every file written.

use crate::model::*;
use base64::Engine;
use eframe::egui::Color32;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Text for use inside an XML attribute.
/// draw.io's `dashPattern` for a line pattern (its own default dash is the plain Dash, so that one has none).
fn dash_pattern(p: LinePattern) -> Option<&'static str> {
    match p {
        LinePattern::Dot => Some("1 3"),
        LinePattern::LongDash => Some("12 4"),
        LinePattern::DashDot => Some("8 3 1 3"),
        LinePattern::Solid | LinePattern::Dash => None,
    }
}

fn attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in crate::limits::xml_clean(s).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#xa;"),
            '\r' | '\t' => out.push(' '),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

/// A label for a cell with html=1: HTML text, with line breaks as <br>.
fn html_label(text: &str) -> String {
    let escaped = crate::limits::xml_clean(text).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    attr(&escaped.replace("\r\n", "\n").replace('\n', "<br>"))
}

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// A property name draw.io (and XML) accepts as an attribute name.
fn prop_name(label: &str, used: &mut HashSet<String>) -> String {
    let mut n: String = label.trim().chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if n.is_empty() || !n.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
        n = format!("_{n}");
    }
    if matches!(n.as_str(), "label" | "id" | "placeholders" | "link" | "tooltip") || n.starts_with("xml") {
        n.push('_');
    }
    let base = n.clone();
    let mut k = 2;
    while !used.insert(n.clone()) {
        n = format!("{base}_{k}");
        k += 1;
    }
    n
}

fn kind_style(k: ShapeKind) -> &'static str {
    use ShapeKind::*;
    match k {
        Rectangle | Square => "rounded=0",
        RoundedRect => "rounded=1",
        Ellipse | Circle => "ellipse",
        Triangle | RightTriangle => "triangle",
        Diamond | Decision => "rhombus",
        Pentagon => "shape=mxgraph.basic.pentagon",
        Hexagon => "shape=hexagon;perimeter=hexagonPerimeter2",
        Octagon => "shape=mxgraph.basic.octagon",
        Star => "shape=mxgraph.basic.star",
        Cross => "shape=cross",
        Parallelogram | Data => "shape=parallelogram;perimeter=parallelogramPerimeter",
        Trapezoid => "shape=trapezoid;perimeter=trapezoidPerimeter",
        Process => "shape=process",
        Terminator => "rounded=1;arcSize=50",
        Document => "shape=document",
        MultiDocument => "shape=mxgraph.flowchart.multi-document",
        PredefinedProcess => "shape=process",
        ManualInput => "shape=manualInput",
        Preparation => "shape=hexagon;perimeter=hexagonPerimeter2",
        Database => "shape=cylinder3;boundedLbl=1;backgroundOutline=1;size=15",
        OnPageRef => "ellipse",
        OffPageRef => "shape=offPageConnector",
        Delay => "shape=delay",
        Display => "shape=display",
        ArrowRight => "shape=singleArrow;arrowWidth=0.5;arrowSize=0.3",
        ArrowLeft => "shape=singleArrow;direction=west;arrowWidth=0.5;arrowSize=0.3",
        ArrowUp => "shape=singleArrow;direction=north;arrowWidth=0.5;arrowSize=0.3",
        ArrowDown => "shape=singleArrow;direction=south;arrowWidth=0.5;arrowSize=0.3",
        ArrowLeftRight => "shape=doubleArrow;arrowWidth=0.5;arrowSize=0.2",
        Chevron | Pentagon5Arrow => "shape=step;perimeter=stepPerimeter;fixedSize=1",
        Person => "shape=umlActor;verticalLabelPosition=bottom;verticalAlign=top",
        Position => "rounded=1",
        Container => "swimlane;startSize=26;container=1;collapsible=0",
        Swimlane => "swimlane;horizontal=0;startSize=26;container=1;collapsible=0",
        Note => "shape=note;size=14",
        Callout => "shape=callout;position2=0.3",
        Cloud => "shape=cloud",
        Switch => "shape=mxgraph.cisco.switches.workgroup_switch;verticalLabelPosition=bottom;verticalAlign=top",
        Router => "shape=mxgraph.cisco.routers.router;verticalLabelPosition=bottom;verticalAlign=top",
        Firewall => "shape=mxgraph.cisco.security.firewall;verticalLabelPosition=bottom;verticalAlign=top",
        Server => "shape=mxgraph.cisco.servers.standard_server;verticalLabelPosition=bottom;verticalAlign=top",
        Monitor => "shape=mxgraph.cisco.computers_and_peripherals.pc;verticalLabelPosition=bottom;verticalAlign=top",
        Text => "text;strokeColor=none;fillColor=none",
        Custom => "shape=image;imageAspect=0",
    }
}

/// A picture of a custom shape (an icon, a drawn line, an imported picture) as SVG, without its label.
fn shape_svg(s: &Shape, images: &std::collections::BTreeMap<String, String>) -> String {
    let mut one = s.clone();
    one.text.clear();
    one.angle = 0.0;
    one.flip_x = false;
    one.flip_y = false;
    one.center = (s.size / 2.0).to_pos2();
    let mut page = Page::new("shape".into());
    page.shapes.push(one);
    page.custom_size = Some(s.size);
    let svg = crate::export::page_to_svg(&page, images);
    // Without the page's own white background.
    svg.lines().filter(|l| !l.starts_with("<rect width=\"100%\"")).collect::<Vec<_>>().join("\n")
}

fn shape_style(s: &Shape, images: &std::collections::BTreeMap<String, String>) -> String {
    let st = &s.style;
    let mut v = vec![kind_style(s.kind).to_string(), "html=1".into(), "whiteSpace=wrap".into()];
    if s.kind == ShapeKind::Custom {
        let svg = shape_svg(s, images);
        let b64 = base64::engine::general_purpose::STANDARD.encode(svg.as_bytes());
        // (a ';' would end the style, so the data address has no ";base64" part)
        v.push(format!("image=data:image/svg+xml,{b64}"));
        if s.label_below() {
            v.push("verticalLabelPosition=bottom".into());
            v.push("verticalAlign=top".into());
        }
    } else {
        v.push(format!("fillColor={}", if st.no_fill { "none".to_string() } else { hex(st.fill) }));
        v.push(format!("strokeColor={}", if st.no_line { "none".to_string() } else { hex(st.line) }));
        if (st.line_width - 1.0).abs() > 0.01 {
            v.push(format!("strokeWidth={}", st.line_width));
        }
        if let (Some(c2), false) = (st.fill2, st.no_fill) {
            v.push(format!("gradientColor={}", hex(c2)));
            v.push(format!("gradientDirection={}", if st.grad_vertical { "south" } else { "east" }));
        }
        if st.pattern != LinePattern::Solid {
            v.push("dashed=1".into());
            if let Some(p) = dash_pattern(st.pattern) {
                v.push(format!("dashPattern={p}"));
            }
        }
        if st.shadow {
            v.push("shadow=1".into());
        }
        // Where the label sits up and down (draw.io has no vertical text direction that matches ours, so that stays out).
        match st.valign {
            VAlign::Top => v.push("verticalAlign=top".into()),
            VAlign::Bottom => v.push("verticalAlign=bottom".into()),
            VAlign::Middle => {}
        }
    }
    v.push(format!("fontColor={}", hex(st.text_color)));
    v.push(format!("fontSize={}", st.font_size.round().max(1.0)));
    if let Some(n) = crate::fonts::export_name(st.font) {
        v.push(format!("fontFamily={n}"));
    }
    let bits = u8::from(st.bold) | (u8::from(st.italic) << 1);
    if bits != 0 {
        v.push(format!("fontStyle={bits}"));
    }
    v.push(format!("align={}", match st.align {
        HAlign::Left => "left",
        HAlign::Center => "center",
        HAlign::Right => "right",
    }));
    let rotation = s.angle.rem_euclid(360.0);
    if rotation.abs() > 0.01 {
        v.push(format!("rotation={}", (rotation * 100.0).round() / 100.0));
    }
    if s.flip_x {
        v.push("flipH=1".into());
    }
    if s.flip_y {
        v.push("flipV=1".into());
    }
    if s.text_below && s.kind != ShapeKind::Custom {
        v.push("verticalLabelPosition=bottom".into());
        v.push("verticalAlign=top".into());
    }
    v.join(";") + ";"
}

fn arrow(h: ArrowHead) -> &'static str {
    match h {
        ArrowHead::None => "none",
        ArrowHead::Filled => "classic",
        ArrowHead::Open => "open",
        ArrowHead::Diamond => "diamond",
        ArrowHead::Dot => "oval",
        ArrowHead::Bar => "dash",
        ArrowHead::Triangle => "block",
        ArrowHead::DiamondOpen => "diamond",
        ArrowHead::CrowMany => "ERmany",
        ArrowHead::CrowOne => "ERmandOne",
        ArrowHead::CrowZeroMany => "ERzeroToMany",
        ArrowHead::CrowZeroOne => "ERzeroToOne",
        ArrowHead::CirclePlus => "circlePlus",
        ArrowHead::HalfCircle => "halfCircle",
        ArrowHead::DoubleArrow => "doubleBlock",
        ArrowHead::Cross => "cross",
        ArrowHead::HalfArrow => "async",
    }
}

/// Where on a shape an end is attached, as fractions of its box (what draw.io calls exitX / entryX).
fn end_anchor(page: &Page, e: &End) -> Option<(f32, f32)> {
    match *e {
        End::Point { shape, idx } => {
            let s = page.shape(shape)?;
            Some(match idx {
                0 => (0.5, 0.0),
                1 => (1.0, 0.5),
                2 => (0.5, 1.0),
                3 => (0.0, 0.5),
                n => {
                    let p = s.custom_points.get(n - 4)?;
                    (p.x + 0.5, p.y + 0.5)
                }
            })
        }
        End::Edge { fx, fy, .. } => Some((fx + 0.5, fy + 0.5)),
        _ => None,
    }
}

fn edge_style(c: &Connector, page: &Page) -> String {
    let mut v: Vec<String> = Vec::new();
    match c.routing {
        Routing::RightAngle => v.push("edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto".into()),
        Routing::Curved => v.push("edgeStyle=orthogonalEdgeStyle;curved=1;orthogonalLoop=1;jettySize=auto".into()),
        Routing::Straight => {}
    }
    v.push("html=1".into());
    v.push(format!("strokeColor={}", hex(c.style.line)));
    v.push(format!("strokeWidth={}", (c.style.line_width * 100.0).round() / 100.0));
    v.push(format!("startArrow={}", arrow(c.start_arrow)));
    v.push(format!("endArrow={}", arrow(c.end_arrow)));
    if c.arrow_size != 1 {
        let px = (6.0 * c.arrow_scale()).round();
        v.push(format!("startSize={px}"));
        v.push(format!("endSize={px}"));
    }
    v.push(format!("startFill={}", u8::from(!c.start_arrow.is_hollow())));
    v.push(format!("endFill={}", u8::from(!c.end_arrow.is_hollow())));
    if c.style.pattern != LinePattern::Solid {
        v.push("dashed=1".into());
        if let Some(p) = dash_pattern(c.style.pattern) {
            v.push(format!("dashPattern={p}"));
        }
    }
    if c.rounded {
        v.push("rounded=1".into());
    }
    v.push(format!("fontColor={}", hex(c.style.text_color)));
    v.push(format!("fontSize={}", c.style.font_size.round().max(1.0)));
    if let Some(n) = crate::fonts::export_name(c.style.font) {
        v.push(format!("fontFamily={n}"));
    }
    if let Some((x, y)) = end_anchor(page, &c.from) {
        v.push(format!("exitX={x:.4};exitY={y:.4};exitDx=0;exitDy=0"));
    }
    if let Some((x, y)) = end_anchor(page, &c.to) {
        v.push(format!("entryX={x:.4};entryY={y:.4};entryDx=0;entryDy=0"));
    }
    v.join(";") + ";"
}

fn num(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn write_page(out: &mut String, doc: &Document, pi: usize) {
    let page = &doc.pages[pi];
    let size = page.size();
    let diagram_id = format!("page{pi}");
    let _ = writeln!(out, "  <diagram id=\"{diagram_id}\" name=\"{}\">", attr(&page.name));
    let _ = writeln!(
        out,
        "    <mxGraphModel dx=\"1422\" dy=\"800\" grid=\"1\" gridSize=\"12\" guides=\"1\" tooltips=\"1\" connect=\"1\" arrows=\"1\" fold=\"1\" page=\"1\" pageScale=\"1\" pageWidth=\"{}\" pageHeight=\"{}\" background=\"{}\" math=\"0\" shadow=\"0\">",
        size.x.round().max(1.0),
        size.y.round().max(1.0),
        hex(page.background)
    );
    out.push_str("      <root>\n        <mxCell id=\"0\"/>\n        <mxCell id=\"1\" parent=\"0\"/>\n");
    // Layers.
    let mut layer_cell: HashMap<u32, String> = HashMap::new();
    for l in &page.layers {
        let id = format!("layer{}", l.id);
        let _ = writeln!(out, "        <mxCell id=\"{id}\" value=\"{}\" parent=\"0\"{}/>", attr(&l.name), if l.visible { "" } else { " visible=\"0\"" });
        layer_cell.insert(l.id, id);
    }
    let parent_of = |layer: Option<u32>| layer.and_then(|l| layer_cell.get(&l).cloned()).unwrap_or_else(|| "1".into());
    let page_ids: HashMap<&str, String> = doc.pages.iter().enumerate().map(|(i, p)| (p.name.as_str(), format!("page{i}"))).collect();
    let shape_ids: HashSet<u64> = page.shapes.iter().map(|s| s.id).collect();

    // Containers first, so what sits in them is drawn on top.
    let mut order: Vec<&Shape> = page.shapes.iter().collect();
    order.sort_by_key(|s| !s.kind.is_container());
    for s in order {
        let id = format!("s{}", s.id);
        let (w, h) = (s.size.x.max(1.0), s.size.y.max(1.0));
        let geometry = format!("<mxGeometry x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" as=\"geometry\"/>", num(s.center.x - w / 2.0), num(s.center.y - h / 2.0), num(w), num(h));
        let link = s.page_link.as_deref().and_then(|n| page_ids.get(n)).map(|d| format!("data:page/id,{d}")).or_else(|| s.link_url.clone().filter(|u| crate::pagelinks::allowed_url(u)));
        let label = if crate::richtext::is_rich(s) { attr(&crate::richtext::html(&s.text, &s.rich, crate::richtext::Marks::of(s))) } else { html_label(&s.text) };
        if s.data.is_empty() && link.is_none() {
            let _ = writeln!(out, "        <mxCell id=\"{id}\" value=\"{label}\" style=\"{}\" vertex=\"1\" parent=\"{}\">{geometry}</mxCell>", attr(&shape_style(s, &doc.images)), parent_of(s.layer));
        } else {
            let mut used: HashSet<String> = HashSet::new();
            let mut props = String::new();
            for d in &s.data {
                let _ = write!(props, " {}=\"{}\"", prop_name(&d.label, &mut used), attr(&d.value));
            }
            if let Some(l) = &link {
                let _ = write!(props, " link=\"{}\"", attr(l));
            }
            let cell = format!("<mxCell style=\"{}\" vertex=\"1\" parent=\"{}\">{geometry}</mxCell>", attr(&shape_style(s, &doc.images)), parent_of(s.layer));
            let _ = writeln!(out, "        <object label=\"{label}\" id=\"{id}\"{props}>{cell}</object>");
        }
    }
    // Lines.
    for c in &page.connectors {
        let id = format!("c{}", c.id);
        let (source, target) = (c.from.glued_shape().filter(|s| shape_ids.contains(s)), c.to.glued_shape().filter(|s| shape_ids.contains(s)));
        let ((a, _), (b, _)) = page.connector_ends(c);
        let mut geometry = String::from("<mxGeometry relative=\"1\" as=\"geometry\">");
        if source.is_none() {
            let _ = write!(geometry, "<mxPoint x=\"{}\" y=\"{}\" as=\"sourcePoint\"/>", num(a.x), num(a.y));
        }
        if target.is_none() {
            let _ = write!(geometry, "<mxPoint x=\"{}\" y=\"{}\" as=\"targetPoint\"/>", num(b.x), num(b.y));
        }
        if !c.waypoints.is_empty() {
            geometry.push_str("<Array as=\"points\">");
            for w in c.waypoints.iter().filter(|w| w.x.is_finite() && w.y.is_finite()) {
                let _ = write!(geometry, "<mxPoint x=\"{}\" y=\"{}\"/>", num(w.x), num(w.y));
            }
            geometry.push_str("</Array>");
        }
        geometry.push_str("</mxGeometry>");
        let ends = format!("{}{}", source.map(|s| format!(" source=\"s{s}\"")).unwrap_or_default(), target.map(|t| format!(" target=\"s{t}\"")).unwrap_or_default());
        let cell = format!("<mxCell style=\"{}\" edge=\"1\" parent=\"{}\"{ends}>{geometry}</mxCell>", attr(&edge_style(c, page)), parent_of(c.layer));
        let mut used: HashSet<String> = HashSet::new();
        let mut props = String::new();
        if let Some(t) = c.link_type {
            let _ = write!(props, " {}=\"{}\"", prop_name("Link type", &mut used), attr(t.label()));
        }
        for d in &c.data {
            let _ = write!(props, " {}=\"{}\"", prop_name(&d.label, &mut used), attr(&d.value));
        }
        let label = html_label(&c.text);
        if props.is_empty() {
            let _ = writeln!(out, "        <mxCell id=\"{id}\" value=\"{label}\" style=\"{}\" edge=\"1\" parent=\"{}\"{ends}>{geometry}</mxCell>", attr(&edge_style(c, page)), parent_of(c.layer));
        } else {
            let _ = writeln!(out, "        <object label=\"{label}\" id=\"{id}\"{props}>{cell}</object>");
        }
        // Port names near each end.
        for (suffix, text, at) in [("a", &c.start_label, -0.8f32), ("b", &c.end_label, 0.8f32)] {
            if text.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "        <mxCell id=\"{id}-{suffix}\" value=\"{}\" style=\"edgeLabel;html=1;align=center;verticalAlign=middle;resizable=0;points=[];fontSize=10;\" vertex=\"1\" connectable=\"0\" parent=\"{id}\"><mxGeometry x=\"{at}\" relative=\"1\" as=\"geometry\"><mxPoint as=\"offset\"/></mxGeometry></mxCell>",
                html_label(text)
            );
        }
    }
    out.push_str("      </root>\n    </mxGraphModel>\n  </diagram>\n");
}

/// The whole file as text.
pub fn to_xml(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str("<mxfile host=\"Crosspatch\" agent=\"Crosspatch\" version=\"24.0.0\" type=\"device\">\n");
    for pi in 0..doc.pages.len() {
        write_page(&mut out, doc, pi);
    }
    out.push_str("</mxfile>\n");
    out
}

pub fn write(doc: &Document, path: &std::path::Path) -> Result<(), String> {
    crate::privacy::write_replacing(path, to_xml(doc).as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::templates::Template;
    use eframe::egui::{pos2, vec2};

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(name)
    }

    #[test]
    fn every_template_exports_to_a_file_that_passes_the_check_and_reads_back_whole() {
        for (t, name, _) in crate::templates::ALL {
            let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
            app.new_from_template(t);
            let path = temp(&format!("ds_export_{t:?}.drawio"));
            // What is written is the drawing as printed (a footer with page numbers is a shape on each page).
            let out = app.output_doc();
            write(&out, &path).unwrap();
            assert_eq!(crate::drawio_check::validate(&path), Vec::<String>::new(), "{name}");
            let back = crate::drawio::read(&path).unwrap();
            assert_eq!(back.pages.len(), out.pages.len());
            let (shapes, lines): (usize, usize) = (out.pages.iter().map(|p| p.shapes.len()).sum(), out.pages.iter().map(|p| p.connectors.len()).sum());
            assert_eq!(back.pages.iter().map(|p| p.shapes.len()).sum::<usize>(), shapes, "{name}");
            assert_eq!(back.pages.iter().map(|p| p.connectors.len()).sum::<usize>(), lines, "{name}");
        }
    }

    fn rich_doc() -> Document {
        let mut doc = Document::blank();
        let add = |doc: &mut Document, kind: ShapeKind, x: f32, y: f32, text: &str| {
            let id = doc.alloc_id();
            let mut s = Shape::new(id, kind, pos2(x, y));
            s.text = text.into();
            doc.pages[0].shapes.push(s);
            id
        };
        let sw = add(&mut doc, ShapeKind::Switch, 200.0, 200.0, "core <sw> & \"1\"\nline two");
        let rt = add(&mut doc, ShapeKind::Router, 600.0, 400.0, "rtr1");
        let cloud = add(&mut doc, ShapeKind::Cloud, 600.0, 100.0, "Internet");
        let icon = add(&mut doc, ShapeKind::Custom, 300.0, 500.0, "Server icon");
        if let Some(s) = doc.pages[0].shape_mut(icon) {
            let item = crate::icons::generic_icons().items.into_iter().find(|i| i.name == "Server").unwrap();
            let (id, c) = (s.id, s.center);
            *s = item.shape;
            s.id = id;
            s.center = c;
        }
        if let Some(s) = doc.pages[0].shape_mut(sw) {
            s.data = vec![DataField { label: "Hostname".into(), value: "core-sw1".into() }, DataField { label: "IP address".into(), value: "10.0.0.1/24".into() }, DataField { label: "label".into(), value: "clash".into() }, DataField { label: "9 odd name!".into(), value: "x<y".into() }];
            s.style.fill2 = Some(Color32::from_rgb(10, 20, 30));
            s.style.bold = true;
            s.angle = 30.0;
            s.custom_points = vec![pos2(0.25, 0.1)];
            s.link_url = Some("https://10.0.0.1".into());
        }
        let mut c1 = Connector::new(doc.alloc_id(), End::Point { shape: sw, idx: 1 }, End::Point { shape: rt, idx: 3 }, Routing::RightAngle);
        c1.start_label = "Gi1/0/1".into();
        c1.end_label = "Te1/0/1".into();
        c1.link_type = Some(LinkType::Trunk);
        c1.data = vec![DataField { label: "Allowed VLANs".into(), value: "10,20".into() }];
        c1.waypoints = vec![pos2(400.0, 200.0), pos2(400.0, 400.0)];
        c1.end_arrow = ArrowHead::None;
        c1.text = "uplink".into();
        let mut c2 = Connector::new(doc.alloc_id(), End::Edge { shape: rt, fx: 0.3, fy: -0.5 }, End::Free(pos2(700.0, 50.0)), Routing::Curved);
        c2.style.pattern = LinePattern::Dash;
        let mut c3 = Connector::new(doc.alloc_id(), End::Point { shape: sw, idx: 4 }, End::Shape { shape: cloud }, Routing::Straight);
        c3.start_arrow = ArrowHead::Diamond;
        doc.pages[0].connectors.extend([c1, c2, c3]);
        doc.pages[0].layers.push(Layer { id: 1, name: "Cabling".into(), visible: true, locked: false });
        doc.pages[0].connectors[0].layer = Some(1);
        doc.pages.push(Page::new("Second".into()));
        let p = put_on(&mut doc, 1, "Back");
        doc.pages[1].shape_mut(p).unwrap().page_link = Some("Page-1".into());
        doc
    }

    fn put_on(doc: &mut Document, page: usize, text: &str) -> u64 {
        let id = doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::RoundedRect, pos2(100.0, 100.0));
        s.text = text.into();
        doc.pages[page].shapes.push(s);
        id
    }

    #[test]
    fn a_rich_drawing_exports_with_styles_data_icons_bends_ports_layers_and_links() {
        let doc = rich_doc();
        let xml = to_xml(&doc);
        // Text is escaped, line breaks become <br>, property names are made safe, data and links are kept.
        assert!(xml.contains("core &amp;lt;sw&amp;gt; &amp;amp; &quot;1&quot;&lt;br&gt;line two"), "{}", &xml[..xml.len().min(1500)]);
        assert!(xml.contains("Hostname=\"core-sw1\"") && xml.contains("IP_address=\"10.0.0.1/24\"") && xml.contains("label_=\"clash\"") && xml.contains("_9_odd_name_=\"x&lt;y\""));
        assert!(xml.contains("link=\"https://10.0.0.1\"") && xml.contains("link=\"data:page/id,page0\""));
        assert!(xml.contains("gradientColor=#0A141E") && xml.contains("fontStyle=1") && xml.contains("rotation=30"));
        assert!(xml.contains("shape=mxgraph.cisco.switches.workgroup_switch") && xml.contains("shape=mxgraph.cisco.routers.router") && xml.contains("shape=cloud"));
        assert!(xml.contains("image=data:image/svg+xml,"), "the icon travels as a picture");
        // Lines: glued ends with anchors, bends, arrows, dashes, port labels, properties, layers.
        assert!(xml.contains("source=\"s") && xml.contains("exitX=1.0000;exitY=0.5000") && xml.contains("entryX=0.0000;entryY=0.5000"));
        assert!(xml.contains("exitX=0.8000;exitY=0.0000"), "a spot on the outline");
        assert!(xml.contains("exitX=0.7500;exitY=0.6000"), "a connection point of your own");
        assert!(xml.contains("<Array as=\"points\"><mxPoint x=\"400\" y=\"200\"/><mxPoint x=\"400\" y=\"400\"/></Array>"));
        assert!(xml.contains("sourcePoint") || xml.contains("targetPoint"));
        assert!(xml.contains("startArrow=diamond") && xml.contains("endArrow=none") && xml.contains("dashed=1") && xml.contains("curved=1") && xml.contains("edgeStyle=orthogonalEdgeStyle"));
        assert!(xml.contains("value=\"Gi1/0/1\"") && xml.contains("Te1/0/1") && xml.contains("Link_type=\"Trunk\"") && xml.contains("Allowed_VLANs=\"10,20\""));
        assert!(xml.contains("id=\"layer1\" value=\"Cabling\"") && xml.contains("parent=\"layer1\""));
        let path = temp("ds_export_rich.drawio");
        write(&doc, &path).unwrap();
        assert_eq!(crate::drawio_check::validate(&path), Vec::<String>::new());
        // Opening it again here keeps what matters.
        let back = crate::drawio::read(&path).unwrap();
        assert_eq!(back.pages.len(), 2);
        let p = &back.pages[0];
        let sw = p.shapes.iter().find(|s| s.data.iter().any(|d| d.label == "Hostname")).unwrap();
        assert_eq!(sw.kind, ShapeKind::Switch);
        assert!(sw.text.starts_with("core <sw> & \"1\""), "{:?}", sw.text);
        assert!(sw.data.iter().any(|d| d.label == "IP_address" && d.value == "10.0.0.1/24"));
        assert!(p.shapes.iter().any(|s| s.kind == ShapeKind::Router) && p.shapes.iter().any(|s| s.kind == ShapeKind::Cloud));
        let trunk = p.connectors.iter().find(|c| c.start_label == "Gi1/0/1").expect("the port labels come back on the line");
        assert_eq!((trunk.end_label.as_str(), trunk.text.as_str(), trunk.link_type), ("Te1/0/1", "uplink", Some(LinkType::Trunk)));
        assert_eq!(trunk.waypoints.len(), 2);
        assert!(trunk.data.iter().any(|d| d.value == "10,20"));
        assert_eq!(p.connectors.iter().filter(|c| c.routing == Routing::Curved).count(), 1);
        assert!(p.layers.iter().any(|l| l.name == "Cabling"));
    }

    #[test]
    fn exports_of_odd_drawings_still_pass_the_check_and_the_check_catches_a_damaged_file() {
        // Empty pages, a line whose shape was deleted, NaN numbers, a huge page, background and field text.
        let mut doc = Document::blank();
        doc.pages.push(Page::new("Empty <&> page".into()));
        let id = doc.alloc_id();
        doc.pages[0].connectors.push(Connector::new(id, End::Shape { shape: 999 }, End::Free(pos2(f32::NAN, 5.0)), Routing::Straight));
        let sid = doc.alloc_id();
        let mut s = Shape::new(sid, ShapeKind::Star, pos2(f32::INFINITY, 4.0));
        s.size = vec2(0.0, f32::NAN);
        doc.pages[0].shapes.push(s);
        doc.pages[1].custom_size = Some(vec2(50_000.0, 40_000.0));
        let path = temp("ds_export_odd.drawio");
        write(&doc, &path).unwrap();
        assert_eq!(crate::drawio_check::validate(&path), Vec::<String>::new());
        // A damaged copy is refused with a plain reason.
        let text = std::fs::read_to_string(&path).unwrap();
        let broken = temp("ds_export_broken.drawio");
        std::fs::write(&broken, text.replace("parent=\"1\"", "parent=\"77\"")).unwrap();
        assert!(crate::drawio_check::validate(&broken).iter().any(|p| p.contains("\"77\"")));
        std::fs::write(&broken, &text[..text.len() / 2]).unwrap();
        assert!(crate::drawio_check::validate(&broken).iter().any(|p| p.contains("not well-formed")));
        assert!(crate::drawio_check::validate(&temp("ds_no_such_file.drawio")).iter().any(|p| p.contains("can't be read")));
    }

    #[test]
    fn saving_as_drawio_from_the_app_is_checked_and_does_not_change_the_open_drawing() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.new_from_template(Template::Network);
        let path = temp("ds_app_export.drawio");
        let before = (app.file.clone(), app.doc_name.clone());
        app.write_to_for_tests(path.clone(), 9);
        assert!(app.status.contains("checked: meets draw.io's file requirements"), "{}", app.status);
        assert_eq!((app.file.clone(), app.doc_name.clone()), before, "an export isn't the drawing's own file");
        assert!(app.dirty, "and doesn't count as saving it");
        assert!(std::fs::read_to_string(&path).unwrap().contains("<mxfile"));
    }
}
