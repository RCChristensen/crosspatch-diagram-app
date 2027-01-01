// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reading draw.io / diagrams.net files (.drawio, or .xml exported from the app).
//!
//! A file holds one or more diagrams; each is either plain XML or compressed
//! (base64 of raw-deflate of URL-encoded XML). Shapes, text, colors, containers,
//! layers, pictures and connectors (with exit/entry points) are turned into pages.

use crate::model::*;
use base64::Engine;
use eframe::egui::{Color32, Pos2, Vec2, pos2, vec2};
use std::collections::HashMap;

/// Does this text look like a draw.io file?
pub fn looks_like_drawio(text: &str) -> bool {
    let head: String = text.chars().take(2000).collect();
    head.contains("<mxfile") || head.contains("<mxGraphModel")
}

/// The line pattern for a draw.io `dashPattern` (numbers in pixels: dash, gap, dash, gap...); none given is the plain dash.
fn dash_of(pattern: Option<&String>) -> LinePattern {
    let n: Vec<f32> = pattern.map(|p| p.split_whitespace().filter_map(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite()).collect()).unwrap_or_default();
    match n.as_slice() {
        [d, _] if *d <= 2.0 => LinePattern::Dot,
        [d, _] if *d >= 10.0 => LinePattern::LongDash,
        [_, _, _, _] => LinePattern::DashDot,
        _ => LinePattern::Dash,
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The XML of a compressed diagram body.
fn inflate_body(body: &str) -> Result<String, String> {
    inflate_body_within(body, crate::limits::MAX_PART_BYTES as usize)
}

#[cfg(test)]
pub(crate) fn inflate_body_for_tests(body: &str, limit: usize) -> Result<String, String> {
    inflate_body_within(body, limit)
}

fn inflate_body_within(body: &str, limit: usize) -> Result<String, String> {
    let raw = base64::engine::general_purpose::STANDARD.decode(body.trim().replace(['\n', '\r', ' '], "")).map_err(|e| format!("the diagram data isn't valid: {e}"))?;
    let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(&raw, limit).map_err(|_| "the diagram data couldn't be unpacked (or unpacks to more than this app will open)".to_string())?;
    Ok(percent_decode(&String::from_utf8_lossy(&bytes)))
}

/// Entities and tags out of a label.
fn clean_label(v: &str, html: bool) -> String {
    let mut s = v.to_string();
    if html {
        for br in ["<br>", "<br/>", "<br />", "</div>", "</p>", "</li>", "<BR>"] {
            s = s.replace(br, "\n");
        }
        let mut out = String::new();
        let mut in_tag = false;
        for c in s.chars() {
            match c {
                '<' => in_tag = true,
                '>' if in_tag => in_tag = false,
                c if !in_tag => out.push(c),
                _ => {}
            }
        }
        s = out;
    }
    s = s.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    s.trim_matches('\n').trim().to_string()
}

fn parse_style(style: &str) -> HashMap<String, String> {
    style
        .split(';')
        .filter(|p| !p.trim().is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
            None => (p.trim().to_string(), "1".to_string()),
        })
        .collect()
}

fn color(st: &HashMap<String, String>, key: &str) -> Option<Option<Color32>> {
    let v = st.get(key)?;
    if v == "none" {
        return Some(None);
    }
    let h = v.strip_prefix('#')?;
    // Hex digits only: a multi-byte letter must not be cut in the middle, and a sign is not a digit.
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let h = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect::<String>() } else { h.to_string() };
    if h.len() < 6 {
        return None;
    }
    let n = u32::from_str_radix(&h[..6], 16).ok()?;
    Some(Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)))
}

fn kind_for(st: &HashMap<String, String>, size: Vec2) -> ShapeKind {
    let has = |k: &str| st.contains_key(k);
    let shape = st.get("shape").map(|s| s.to_lowercase()).unwrap_or_default();
    let image = st.get("image").map(|s| s.to_lowercase()).unwrap_or_default();
    let both = format!("{shape} {image}");
    if has("swimlane") {
        return if st.get("horizontal").is_some_and(|v| v == "0") { ShapeKind::Swimlane } else { ShapeKind::Container };
    }
    if both.contains("router") {
        return ShapeKind::Router;
    }
    if both.contains("firewall") {
        return ShapeKind::Firewall;
    }
    if both.contains("switch") {
        return ShapeKind::Switch;
    }
    if both.contains("server") {
        return ShapeKind::Server;
    }
    if both.contains("laptop") || both.contains("workstation") || both.contains("monitor") || both.contains(".pc") {
        return ShapeKind::Monitor;
    }
    match shape.as_str() {
        "cloud" => return ShapeKind::Cloud,
        "hexagon" => return ShapeKind::Hexagon,
        "triangle" => return ShapeKind::Triangle,
        "parallelogram" => return ShapeKind::Parallelogram,
        "trapezoid" => return ShapeKind::Trapezoid,
        "process" => return ShapeKind::Process,
        "document" => return ShapeKind::Document,
        "note" => return ShapeKind::Note,
        "step" => return ShapeKind::Chevron,
        "umlactor" | "actor" => return ShapeKind::Person,
        "cylinder" | "cylinder3" | "datastore" => return ShapeKind::Database,
        "text" => return ShapeKind::Text,
        "pentagon" => return ShapeKind::Pentagon,
        "octagon" => return ShapeKind::Octagon,
        "star" => return ShapeKind::Star,
        "cross" => return ShapeKind::Cross,
        _ => {}
    }
    if has("ellipse") {
        return if (size.x - size.y).abs() < 1.0 { ShapeKind::Circle } else { ShapeKind::Ellipse };
    }
    if has("rhombus") {
        return ShapeKind::Diamond;
    }
    if has("triangle") {
        return ShapeKind::Triangle;
    }
    if has("hexagon") {
        return ShapeKind::Hexagon;
    }
    if has("cloud") {
        return ShapeKind::Cloud;
    }
    if has("text") {
        return ShapeKind::Text;
    }
    if has("note") {
        return ShapeKind::Note;
    }
    if has("parallelogram") {
        return ShapeKind::Parallelogram;
    }
    if st.get("rounded").is_some_and(|v| v == "1") {
        return ShapeKind::RoundedRect;
    }
    if st.get("container").is_some_and(|v| v == "1") {
        return ShapeKind::Container;
    }
    ShapeKind::Rectangle
}

struct Cell<'a> {
    node: roxmltree::Node<'a, 'a>,
    /// The element that holds the id, label and custom properties (the cell itself, or an <object> around it).
    wrapper: roxmltree::Node<'a, 'a>,
}

impl Cell<'_> {
    fn id(&self) -> &str {
        self.wrapper.attribute("id").unwrap_or("")
    }
    fn attr(&self, k: &str) -> Option<&str> {
        self.node.attribute(k)
    }
    fn geometry(&self) -> Option<(f32, f32, f32, f32)> {
        let g = self.node.children().find(|c| c.tag_name().name() == "mxGeometry")?;
        let f = |k: &str| g.attribute(k).and_then(crate::limits::bounded_f32).unwrap_or(0.0);
        Some((f("x"), f("y"), f("width"), f("height")))
    }
    /// A label hanging on a line (a port name near one end), not a shape of its own.
    fn is_edge_label(&self) -> bool {
        self.attr("vertex") == Some("1") && self.attr("style").unwrap_or("").contains("edgeLabel")
    }
    fn point(&self, name: &str) -> Option<Pos2> {
        let g = self.node.children().find(|c| c.tag_name().name() == "mxGeometry")?;
        let p = g.children().find(|c| c.tag_name().name() == "mxPoint" && c.attribute("as") == Some(name))?;
        Some(pos2(crate::limits::bounded_f32(p.attribute("x")?)?, crate::limits::bounded_f32(p.attribute("y")?)?))
    }
}

fn read_model(model: roxmltree::Node, name: String, doc: &mut Document) -> Page {
    let mut page = Page::new(name);
    let Some(root) = model.children().find(|c| c.tag_name().name() == "root") else { return page };
    let mut cells: Vec<Cell> = Vec::new();
    for n in root.children().filter(|c| c.is_element()) {
        match n.tag_name().name() {
            "mxCell" => cells.push(Cell { node: n, wrapper: n }),
            "object" | "UserObject" | "XMLLabel" => {
                if let Some(inner) = n.children().find(|c| c.tag_name().name() == "mxCell") {
                    cells.push(Cell { node: inner, wrapper: n });
                }
            }
            _ => {}
        }
    }
    let by_id: HashMap<&str, usize> = cells.iter().enumerate().map(|(i, c)| (c.id(), i)).collect();

    // Layers are the cells hanging off the root cell; the first is the plain page.
    let root_id = cells.iter().find(|c| c.attr("parent").is_none()).map(|c| c.id().to_string()).unwrap_or_else(|| "0".into());
    let layers: Vec<usize> = (0..cells.len()).filter(|i| cells[*i].attr("parent") == Some(root_id.as_str()) && cells[*i].attr("vertex") != Some("1") && cells[*i].attr("edge") != Some("1")).collect();
    let mut layer_of: HashMap<String, Option<u32>> = HashMap::new();
    for (k, i) in layers.iter().enumerate() {
        if k == 0 {
            layer_of.insert(cells[*i].id().to_string(), None);
        } else {
            let id = page.layers.len() as u32 + 1;
            let name = cells[*i].wrapper.attribute("label").or(cells[*i].attr("value")).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| format!("Layer {}", k + 1));
            page.layers.push(Layer { id, name, visible: cells[*i].attr("visible") != Some("0"), locked: false });
            layer_of.insert(cells[*i].id().to_string(), Some(id));
        }
    }

    // Absolute positions (children of containers are relative to their parent).
    let mut abs: HashMap<String, Pos2> = HashMap::new();
    fn origin(i: usize, cells: &[Cell], by_id: &HashMap<&str, usize>, abs: &mut HashMap<String, Pos2>, depth: usize) -> Pos2 {
        let id = cells[i].id().to_string();
        if let Some(p) = abs.get(&id) {
            return *p;
        }
        let (x, y, _, _) = cells[i].geometry().unwrap_or((0.0, 0.0, 0.0, 0.0));
        let mut p = pos2(x, y);
        if depth < 50
            && let Some(&pi) = cells[i].attr("parent").and_then(|pid| by_id.get(pid))
                && cells[pi].attr("vertex") == Some("1") {
                    p += origin(pi, cells, by_id, abs, depth + 1).to_vec2();
                }
        abs.insert(id, p);
        p
    }
    for i in 0..cells.len() {
        if cells[i].attr("vertex") == Some("1") && !cells[i].is_edge_label() {
            origin(i, &cells, &by_id, &mut abs, 0);
        }
    }
    // Everything is shifted so nothing sits at negative coordinates.
    let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
    for i in 0..cells.len() {
        if cells[i].attr("vertex") == Some("1") && !cells[i].is_edge_label() {
            let p = abs[cells[i].id()];
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
        }
    }
    for c in cells.iter().filter(|c| c.attr("edge") == Some("1")) {
        for p in [c.point("sourcePoint"), c.point("targetPoint")].into_iter().flatten() {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
        }
    }
    let margin = 48.0;
    let shift = if min_x == f32::MAX { vec2(0.0, 0.0) } else { vec2(margin - min_x, margin - min_y) };

    let mut ids: HashMap<String, u64> = HashMap::new();
    let mut extent = vec2(0.0f32, 0.0);
    for c in &cells {
        if c.attr("vertex") != Some("1") || c.is_edge_label() {
            continue;
        }
        let Some((_, _, w, h)) = c.geometry() else { continue };
        let (w, h) = (w.max(1.0), h.max(1.0));
        let st = parse_style(c.attr("style").unwrap_or(""));
        let kind = kind_for(&st, vec2(w, h));
        let top_left = abs[c.id()] + shift;
        let id = doc.alloc_id();
        ids.insert(c.id().to_string(), id);
        let mut s = Shape::new(id, kind, top_left + vec2(w, h) / 2.0);
        s.size = vec2(w, h);
        // Pictures embedded in the style.
        if let Some(img) = st.get("image").and_then(|v| v.strip_prefix("data:image/"))
            && let Some((meta, data)) = img.split_once(',') {
                let ext = if meta.starts_with("svg") { "svg" } else if meta.starts_with("jpeg") || meta.starts_with("jpg") { "jpg" } else if meta.starts_with("gif") { "gif" } else { "png" };
                let data = data.replace(['\n', ' '], "");
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data.trim_end_matches('=')).or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(data.trim_end_matches('=')))
                    && let Some(item) = crate::stencils::picture_item(std::path::Path::new(&format!("picture.{ext}")), bytes) {
                        for (k, v) in item.images {
                            doc.images.entry(k).or_insert(v);
                        }
                        let (mut p, size) = (item.shape, vec2(w, h));
                        p.id = id;
                        p.center = s.center;
                        p.size = size;
                        s = p;
                    }
            }
        let label = c.wrapper.attribute("label").or(c.attr("value")).unwrap_or("");
        s.text = clean_label(label, st.get("html").is_some_and(|v| v == "1") || label.contains('<'));
        // Custom properties on <object> elements become shape data.
        if c.wrapper.tag_name().name() != "mxCell" {
            for a in c.wrapper.attributes() {
                if !matches!(a.name(), "id" | "label" | "placeholders" | "tooltip" | "link") {
                    s.data.push(DataField { label: a.name().to_string(), value: a.value().to_string() });
                }
            }
        }
        // Looks (draw.io shapes default to a white box with a black outline).
        if s.images.is_empty() {
            if !matches!(kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Container | ShapeKind::Swimlane) {
                s.style.fill = Color32::WHITE;
                s.style.line = Color32::BLACK;
                s.style.text_color = Color32::BLACK;
            }
            match color(&st, "fillColor") {
                Some(Some(c)) => {
                    s.style.fill = c;
                    s.style.no_fill = false;
                }
                Some(None) => s.style.no_fill = true,
                None => {}
            }
            match color(&st, "strokeColor") {
                Some(Some(c)) => {
                    s.style.line = c;
                    s.style.no_line = false;
                }
                Some(None) => s.style.no_line = true,
                None => {}
            }
        }
        if let Some(Some(c)) = color(&st, "fontColor") {
            s.style.text_color = c;
        }
        if let Some(sz) = st.get("fontSize").and_then(|v| crate::limits::bounded_f32(v)) {
            s.style.font_size = sz;
        } else if !matches!(kind, ShapeKind::Swimlane) {
            s.style.font_size = 12.0;
        }
        let bits = st.get("fontStyle").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        s.style.bold |= bits & 1 != 0;
        s.style.italic |= bits & 2 != 0;
        if let Some(wd) = st.get("strokeWidth").and_then(|v| crate::limits::bounded_f32(v)) {
            s.style.line_width = wd;
        }
        if st.get("dashed").is_some_and(|v| v == "1") {
            s.style.pattern = dash_of(st.get("dashPattern"));
        }
        s.style.shadow = st.get("shadow").is_some_and(|v| v == "1");
        s.style.align = match st.get("align").map(String::as_str) {
            Some("left") => HAlign::Left,
            Some("right") => HAlign::Right,
            _ => HAlign::Center,
        };
        if let Some(a) = st.get("rotation").and_then(|v| crate::limits::bounded_f32(v)) {
            s.angle = a.rem_euclid(360.0);
        }
        s.flip_x = st.get("flipH").is_some_and(|v| v == "1");
        s.flip_y = st.get("flipV").is_some_and(|v| v == "1");
        if st.get("verticalLabelPosition").is_some_and(|v| v == "bottom") {
            s.text_below = true;
        }
        s.layer = c.attr("parent").and_then(|p| layer_of.get(p).copied().flatten());
        let b = s.bounds();
        extent = extent.max(b.max.to_vec2());
        page.shapes.push(s);
    }

    for c in cells.iter().filter(|c| c.attr("edge") == Some("1")) {
        let st = parse_style(c.attr("style").unwrap_or(""));
        let end_for = |terminal: Option<&str>, point: Option<Pos2>, fx: &str, fy: &str| -> End {
            let sid = terminal.and_then(|t| ids.get(t)).copied();
            match sid {
                Some(shape) => match (st.get(fx).and_then(|v| crate::limits::bounded_f32(v)), st.get(fy).and_then(|v| crate::limits::bounded_f32(v))) {
                    (Some(x), Some(y)) => End::Edge { shape, fx: x - 0.5, fy: y - 0.5 },
                    _ => End::Shape { shape },
                },
                None => End::Free(point.map(|p| p + shift).unwrap_or(pos2(margin, margin))),
            }
        };
        let from = end_for(c.attr("source"), c.point("sourcePoint"), "exitX", "exitY");
        let to = end_for(c.attr("target"), c.point("targetPoint"), "entryX", "entryY");
        let routing = if st.get("curved").is_some_and(|v| v == "1") {
            Routing::Curved
        } else if st.get("edgeStyle").is_some_and(|v| v.contains("orthogonal") || v.contains("elbow") || v.contains("Elbow")) {
            Routing::RightAngle
        } else {
            Routing::Straight
        };
        let id = doc.alloc_id();
        let mut conn = Connector::new(id, from, to, routing);
        let arrow = |k: &str, default: ArrowHead| match st.get(k).map(String::as_str) {
            None => default,
            Some("none") => ArrowHead::None,
            Some("open" | "openThin" | "async") => ArrowHead::Open,
            Some(_) => ArrowHead::Filled,
        };
        if let Some(px) = st.get("endSize").or_else(|| st.get("startSize")).and_then(|v| crate::limits::bounded_f32(v)) {
            // draw.io's arrow size is in pixels (6 is its usual); the nearest of our four sizes.
            conn.arrow_size = (0..4u8).min_by(|a, b| ((ARROW_SCALES[*a as usize] * 6.0 - px).abs()).total_cmp(&(ARROW_SCALES[*b as usize] * 6.0 - px).abs())).unwrap_or(1);
        }
        conn.end_arrow = arrow("endArrow", ArrowHead::Filled);
        conn.start_arrow = arrow("startArrow", ArrowHead::None);
        conn.style.line = color(&st, "strokeColor").flatten().unwrap_or(Color32::BLACK);
        conn.style.line_width = st.get("strokeWidth").and_then(|v| crate::limits::bounded_f32(v)).unwrap_or(1.0);
        if st.get("dashed").is_some_and(|v| v == "1") {
            conn.style.pattern = dash_of(st.get("dashPattern"));
        }
        conn.rounded = st.get("rounded").is_some_and(|v| v == "1");
        let label = c.wrapper.attribute("label").or(c.attr("value")).unwrap_or("");
        conn.text = clean_label(label, true);
        conn.layer = c.attr("parent").and_then(|p| layer_of.get(p).copied().flatten());
        // Waypoints of the line become its own route.
        if let Some(g) = c.node.children().find(|n| n.tag_name().name() == "mxGeometry") {
            for arr in g.children().filter(|n| n.tag_name().name() == "Array" && n.attribute("as") == Some("points")) {
                for p in arr.children().filter(|n| n.tag_name().name() == "mxPoint") {
                    if let (Some(x), Some(y)) = (p.attribute("x").and_then(crate::limits::bounded_f32), p.attribute("y").and_then(crate::limits::bounded_f32)) {
                        conn.waypoints.push(pos2(x, y) + shift);
                    }
                }
            }
            conn.waypoints.truncate(crate::limits::MAX_BENDS);
        }
        // Port names (labels hanging on the line near its ends) and the line's custom properties.
        for lc in cells.iter().filter(|l| l.is_edge_label() && l.attr("parent") == Some(c.id())) {
            let text = clean_label(lc.wrapper.attribute("label").or(lc.attr("value")).unwrap_or(""), true);
            let x = lc.geometry().map(|g| g.0).unwrap_or(0.0);
            if text.is_empty() {
                continue;
            }
            if x < -0.05 {
                conn.start_label = text;
            } else if x > 0.05 {
                conn.end_label = text;
            } else if conn.text.is_empty() {
                conn.text = text;
            }
        }
        if c.wrapper.tag_name().name() != "mxCell" {
            for a in c.wrapper.attributes() {
                if matches!(a.name(), "id" | "label" | "placeholders" | "tooltip" | "link") {
                    continue;
                }
                if a.name() == "Link_type" || a.name() == "Link type" {
                    conn.link_type = LinkType::ALL.into_iter().find(|t| t.label() == a.value());
                } else {
                    conn.data.push(DataField { label: a.name().to_string(), value: a.value().to_string() });
                }
            }
        }
        page.connectors.push(conn);
    }

    // Page size: everything plus a margin, never smaller than a letter page.
    let size = vec2((extent.x + margin).max(11.0 * PX_PER_INCH), (extent.y + margin).max(8.5 * PX_PER_INCH));
    page.custom_size = Some(size);
    page.landscape = size.x > size.y;
    page
}

pub fn read_text(text: &str) -> Result<Document, String> {
    let xml = roxmltree::Document::parse(text).map_err(|e| format!("not a draw.io file: {e}"))?;
    let root = xml.root_element();
    let mut doc = Document { pages: Vec::new(), next_id: 1, images: Default::default(), data_link: None, named_styles: Vec::new(), bates: Default::default(), info: Default::default(), visio_effect_cells: false, apart: Default::default() };
    match root.tag_name().name() {
        "mxGraphModel" => {
            let page = read_model(root, "Page-1".into(), &mut doc);
            doc.pages.push(page);
        }
        "mxfile" => {
            for (i, d) in root.children().filter(|c| c.tag_name().name() == "diagram").enumerate() {
                let name = d.attribute("name").map(str::to_string).unwrap_or_else(|| format!("Page-{}", i + 1));
                if let Some(model) = d.children().find(|c| c.tag_name().name() == "mxGraphModel") {
                    let page = read_model(model, name, &mut doc);
                    doc.pages.push(page);
                } else {
                    let body: String = d.text().unwrap_or("").to_string();
                    if body.trim().is_empty() {
                        continue;
                    }
                    let inner = inflate_body(&body)?;
                    let x = roxmltree::Document::parse(&inner).map_err(|e| format!("the diagram data isn't valid: {e}"))?;
                    let page = read_model(x.root_element(), name, &mut doc);
                    doc.pages.push(page);
                }
            }
        }
        other => return Err(format!("not a draw.io file (found <{other}>)")),
    }
    if doc.pages.is_empty() {
        return Err("the file has no diagrams".into());
    }
    Ok(doc)
}

pub fn read(path: &std::path::Path) -> Result<Document, String> {
    let text = crate::limits::read_text_capped(path, crate::limits::MAX_TEXT_DRAWING_BYTES)?;
    read_text(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = r##"<mxfile><diagram name="Core" id="a"><mxGraphModel><root>
<mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="2" value="core-sw1&lt;br&gt;10.0.0.1" style="rounded=1;whiteSpace=wrap;html=1;fillColor=#dae8fc;strokeColor=#6c8ebf;fontStyle=1;" vertex="1" parent="1"><mxGeometry x="100" y="80" width="120" height="60" as="geometry"/></mxCell>
<mxCell id="3" value="Internet" style="ellipse;shape=cloud;html=1;" vertex="1" parent="1"><mxGeometry x="400" y="80" width="120" height="80" as="geometry"/></mxCell>
<object label="edge-fw" id="4" Hostname="edge-fw" IP="10.0.0.254"><mxCell style="shape=mxgraph.cisco.firewalls.firewall;" vertex="1" parent="1"><mxGeometry x="250" y="240" width="60" height="60" as="geometry"/></mxCell></object>
<mxCell id="5" value="Gi1/0/1" style="edgeStyle=orthogonalEdgeStyle;endArrow=none;dashed=1;exitX=0.25;exitY=1;entryX=0;entryY=0.5;" edge="1" parent="1" source="2" target="3"><mxGeometry relative="1" as="geometry"/></mxCell>
<mxCell id="6" style="endArrow=open;" edge="1" parent="1" source="3" target="4"><mxGeometry relative="1" as="geometry"/></mxCell>
<mxCell id="7" value="Zone" style="swimlane;startSize=23;" vertex="1" parent="1"><mxGeometry x="40" y="340" width="300" height="160" as="geometry"/></mxCell>
<mxCell id="8" value="inside" style="rounded=0;" vertex="1" parent="7"><mxGeometry x="20" y="40" width="80" height="40" as="geometry"/></mxCell>
</root></mxGraphModel></diagram></mxfile>"##;

    #[test]
    fn plain_drawio_becomes_shapes_text_data_and_links() {
        let doc = read_text(PLAIN).unwrap();
        assert_eq!(doc.pages.len(), 1);
        let p = &doc.pages[0];
        assert_eq!(p.name, "Core");
        assert_eq!(p.shapes.len(), 5);
        assert_eq!(p.connectors.len(), 2);
        let sw = &p.shapes[0];
        assert_eq!(sw.kind, ShapeKind::RoundedRect);
        assert_eq!(sw.text, "core-sw1\n10.0.0.1");
        assert!(sw.style.bold);
        assert_eq!((sw.style.fill.r(), sw.style.fill.g(), sw.style.fill.b()), (0xDA, 0xE8, 0xFC));
        assert_eq!(p.shapes[1].kind, ShapeKind::Cloud);
        let fw = &p.shapes[2];
        assert_eq!(fw.kind, ShapeKind::Firewall);
        assert_eq!(fw.data.iter().find(|d| d.label == "IP").unwrap().value, "10.0.0.254");
        assert_eq!(fw.text, "edge-fw");
        // Containers: the child sits inside its parent's box.
        assert_eq!(p.shapes[3].kind, ShapeKind::Container);
        assert!(p.shapes[3].bounds().contains(p.shapes[4].center));
        // Link 1: orthogonal, dashed, no arrows, leaves from a spot on the bottom side, enters the left middle.
        let c = &p.connectors[0];
        assert_eq!(c.routing, Routing::RightAngle);
        assert_eq!(c.end_arrow, ArrowHead::None);
        assert_eq!(c.style.pattern, LinePattern::Dash);
        assert_eq!(c.text, "Gi1/0/1");
        match (c.from, c.to) {
            (End::Edge { fx, fy, .. }, End::Edge { fx: tx, fy: ty, .. }) => {
                assert!((fx + 0.25).abs() < 1e-4 && (fy - 0.5).abs() < 1e-4);
                assert!((tx + 0.5).abs() < 1e-4 && ty.abs() < 1e-4);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(p.connectors[1].end_arrow, ArrowHead::Open);
        assert!(matches!(p.connectors[1].from, End::Shape { .. }));
        // The page is big enough to show everything.
        let size = p.size();
        assert!(p.shapes.iter().all(|s| s.bounds().max.x < size.x && s.bounds().max.y < size.y));
        assert!(p.shapes.iter().all(|s| s.bounds().min.x >= 0.0 && s.bounds().min.y >= 0.0));
    }

    #[test]
    fn compressed_diagrams_are_unpacked() {
        use base64::Engine;
        // draw.io stores: URL-encode the XML, deflate it (raw), base64 it.
        let model = r##"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="2" value="A &amp; B" style="rounded=0;" vertex="1" parent="1"><mxGeometry x="10" y="10" width="80" height="40" as="geometry"/></mxCell></root></mxGraphModel>"##;
        let encoded: String = model.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let packed = miniz_oxide::deflate::compress_to_vec(encoded.as_bytes(), 6);
        let file = format!("<mxfile><diagram name=\"Packed\">{}</diagram></mxfile>", base64::engine::general_purpose::STANDARD.encode(packed));
        let doc = read_text(&file).unwrap();
        assert_eq!(doc.pages[0].name, "Packed");
        assert_eq!(doc.pages[0].shapes[0].text, "A & B");
        assert!(read_text("<html/>").is_err());
        assert!(looks_like_drawio(&file) && !looks_like_drawio("{\"pages\":[]}"));
    }
}
