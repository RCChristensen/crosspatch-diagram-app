// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A built-in "Generic icons" stencil: plain, flat pictures of the things that turn up on network
//! and infrastructure drawings (cloud, internet, people, computers, phones, printers, servers,
//! storage, security, buildings...). They are ordinary shapes: resize, recolor (the main color is
//! the shape's fill), label and connect them like any other.

use crate::model::*;
use crate::stencils::CustomStencil;
use crate::vsdx_read::StencilItem;
use eframe::egui::{Color32, Pos2, pos2, vec2};

mod diagrams;
mod engineering;
mod facilities;
mod services;
mod storage;

pub use diagrams::*;
pub use engineering::*;
pub use facilities::*;
pub use services::*;
pub use storage::*;

type Pt = (f32, f32);

const WHITE: Color32 = Color32::WHITE;
const LIGHT: Color32 = Color32::from_rgb(0xCF, 0xD8, 0xDC);
const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x00);
const DARKER: Color32 = Color32::from_rgb(0x1F, 0x4E, 0x82);

fn pts(v: &[Pt]) -> Vec<Pos2> {
    v.iter().map(|p| pos2(p.0, p.1)).collect()
}

/// A filled shape in the icon's main color.
fn body(v: &[Pt]) -> GeomPath {
    GeomPath { pts: pts(v), closed: true, fill: true, line: false, fill_color: None, line_color: None, line_width: None }
}

/// A filled shape in its own color.
fn tint(v: &[Pt], c: Color32) -> GeomPath {
    GeomPath { fill_color: Some(c), ..body(v) }
}

/// A line (not closed) in its own color and thickness.
fn stroke(v: &[Pt], c: Color32, width: f32) -> GeomPath {
    GeomPath { pts: pts(v), closed: false, fill: false, line: true, fill_color: None, line_color: Some(c), line_width: Some(width) }
}

/// A stroke in the icon's main color.
fn stroke_main(v: &[Pt], width: f32) -> GeomPath {
    GeomPath { line_color: None, ..stroke(v, WHITE, width) }
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Pt> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// A rectangle with rounded corners.
fn rrect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<Pt> {
    let mut v = Vec::new();
    for (cx, cy, a0) in [(x1 - r, y0 + r, -90.0f32), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)] {
        for k in 0..=5 {
            let a = (a0 + k as f32 * 18.0).to_radians();
            v.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    v
}

fn arc(cx: f32, cy: f32, rx: f32, ry: f32, from_deg: f32, to_deg: f32) -> Vec<Pt> {
    let n = ((to_deg - from_deg).abs() / 10.0).ceil().max(2.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (from_deg + (to_deg - from_deg) * i as f32 / n as f32).to_radians();
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

fn circle(cx: f32, cy: f32, r: f32) -> Vec<Pt> {
    let mut v = arc(cx, cy, r, r, 0.0, 360.0);
    v.pop();
    v
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Pt> {
    let mut v = arc(cx, cy, rx, ry, 0.0, 360.0);
    v.pop();
    v
}

fn cube_faces(cx: f32, cy: f32, s: f32) -> Vec<GeomPath> {
    // An isometric cube: light top, main-color left face, darker right face.
    let (top, left, right) = (
        vec![(cx, cy - s), (cx + 0.87 * s, cy - 0.5 * s), (cx, cy), (cx - 0.87 * s, cy - 0.5 * s)],
        vec![(cx - 0.87 * s, cy - 0.5 * s), (cx, cy), (cx, cy + s), (cx - 0.87 * s, cy + 0.5 * s)],
        vec![(cx + 0.87 * s, cy - 0.5 * s), (cx, cy), (cx, cy + s), (cx + 0.87 * s, cy + 0.5 * s)],
    );
    vec![tint(&top, LIGHT), body(&left), tint(&right, DARKER)]
}

/// Give an item connection points named like its ports (positions are fractions from the middle), so a line can end on
/// one specific port.
fn with_ports(mut it: StencilItem, ports: &[(f32, f32, String)]) -> StencilItem {
    it.shape.custom_points = ports.iter().map(|p| pos2(p.0, p.1)).collect();
    it.shape.custom_point_names = ports.iter().map(|p| p.2.clone()).collect();
    it
}

fn item(name: &str, size: (f32, f32), parts: Vec<GeomPath>) -> StencilItem {
    let mut s = Shape::new(0, ShapeKind::Custom, pos2(0.0, 0.0));
    s.size = vec2(size.0, size.1);
    s.paths = parts;
    s.text = name.into();
    s.text_below = true;
    s.style.fill = Color32::from_rgb(0x2F, 0x6F, 0xB5);
    s.style.text_color = Color32::from_gray(40);
    StencilItem { name: name.into(), shape: s, images: Default::default() }
}

fn cloud() -> StencilItem {
    item("Cloud", (88.0, 60.0), vec![body(&circle(-0.22, 0.04, 0.2)), body(&circle(0.0, -0.12, 0.26)), body(&circle(0.24, 0.04, 0.2)), body(&rect(-0.22, 0.04, 0.24, 0.24)), body(&circle(-0.12, 0.14, 0.1)), body(&circle(0.14, 0.14, 0.1))])
}

fn internet() -> StencilItem {
    item("Internet", (64.0, 64.0), vec![
        body(&circle(0.0, 0.0, 0.42)),
        stroke(&ellipse(0.0, 0.0, 0.18, 0.42), WHITE, 1.5),
        stroke(&[(-0.42, 0.0), (0.42, 0.0)], WHITE, 1.5),
        stroke(&arc(0.0, -0.5, 0.4, 0.3, 40.0, 140.0), WHITE, 1.5),
        stroke(&arc(0.0, 0.5, 0.4, 0.3, 220.0, 320.0), WHITE, 1.5),
    ])
}

fn person(cx: f32, scale: f32, shoulders: Color32) -> Vec<GeomPath> {
    let (head_y, head_r) = (-0.2 * scale, 0.15 * scale);
    let mut torso = arc(cx, 0.46, 0.3 * scale, 0.42 * scale, 180.0, 360.0);
    torso.push((cx + 0.3 * scale, 0.46));
    vec![tint(&circle(cx, head_y, head_r), shoulders), tint(&torso, shoulders)]
}

fn user() -> StencilItem {
    item("User", (52.0, 60.0), person(0.0, 1.0, Color32::from_rgb(0x2F, 0x6F, 0xB5)).into_iter().map(|mut p| {
        p.fill_color = None;
        p
    }).collect())
}

fn users() -> StencilItem {
    let mut parts: Vec<GeomPath> = person(-0.2, 0.8, Color32::from_rgb(0x78, 0x90, 0xA4));
    parts.extend(person(0.18, 1.0, Color32::from_rgb(0x2F, 0x6F, 0xB5)).into_iter().map(|mut p| {
        p.fill_color = None;
        p
    }));
    item("Users", (70.0, 60.0), parts)
}

fn laptop() -> StencilItem {
    item("Laptop", (72.0, 56.0), vec![body(&rrect(-0.34, -0.34, 0.34, 0.14, 0.04)), tint(&rect(-0.29, -0.29, 0.29, 0.09), WHITE), body(&[(-0.46, 0.2), (0.46, 0.2), (0.4, 0.32), (-0.4, 0.32)])])
}

fn desktop() -> StencilItem {
    item("Computer", (64.0, 64.0), vec![body(&rrect(-0.42, -0.38, 0.42, 0.14, 0.04)), tint(&rect(-0.36, -0.32, 0.36, 0.08), WHITE), body(&rect(-0.06, 0.14, 0.06, 0.28)), body(&rrect(-0.22, 0.28, 0.22, 0.36, 0.03))])
}

fn tablet() -> StencilItem {
    item("Tablet", (50.0, 64.0), vec![body(&rrect(-0.32, -0.42, 0.32, 0.42, 0.06)), tint(&rect(-0.26, -0.34, 0.26, 0.28), WHITE), tint(&circle(0.0, 0.35, 0.035), WHITE)])
}

fn smartphone() -> StencilItem {
    item("Smartphone", (36.0, 64.0), vec![body(&rrect(-0.2, -0.44, 0.2, 0.44, 0.06)), tint(&rect(-0.15, -0.34, 0.15, 0.3), WHITE), tint(&circle(0.0, 0.37, 0.035), WHITE)])
}

fn ip_phone() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.3, 0.46, -0.12, 0.06)), body(&[(-0.36, -0.12), (0.36, -0.12), (0.46, 0.4), (-0.46, 0.4)])];
    for r in 0..3 {
        for c in 0..3 {
            parts.push(tint(&rect(-0.25 + c as f32 * 0.18, 0.0 + r as f32 * 0.12, -0.13 + c as f32 * 0.18, 0.08 + r as f32 * 0.12), WHITE));
        }
    }
    item("IP phone", (64.0, 52.0), parts)
}

fn printer() -> StencilItem {
    item("Printer", (64.0, 56.0), vec![tint(&rect(-0.2, -0.4, 0.2, -0.1), LIGHT), body(&rrect(-0.44, -0.16, 0.44, 0.2, 0.06)), tint(&rect(-0.26, 0.08, 0.26, 0.4), WHITE), tint(&rect(-0.2, 0.16, 0.2, 0.2), LIGHT), tint(&circle(0.32, -0.04, 0.03), AMBER)])
}

fn server() -> StencilItem {
    let mut parts = Vec::new();
    for k in 0..3 {
        let y = -0.42 + k as f32 * 0.31;
        parts.push(body(&rrect(-0.36, y, 0.36, y + 0.26, 0.03)));
        parts.push(tint(&circle(-0.27, y + 0.13, 0.03), AMBER));
        parts.push(tint(&rect(-0.12, y + 0.08, 0.28, y + 0.12), WHITE));
        parts.push(tint(&rect(-0.12, y + 0.15, 0.28, y + 0.18), WHITE));
    }
    item("Server", (56.0, 64.0), parts)
}

fn database() -> StencilItem {
    item("Database", (52.0, 64.0), vec![
        body(&rect(-0.32, -0.3, 0.32, 0.3)),
        body(&ellipse(0.0, 0.3, 0.32, 0.12)),
        body(&ellipse(0.0, -0.3, 0.32, 0.12)),
        stroke(&arc(0.0, -0.3, 0.32, 0.12, 0.0, 180.0), WHITE, 1.5),
        stroke(&arc(0.0, -0.08, 0.32, 0.12, 0.0, 180.0), WHITE, 1.5),
        stroke(&arc(0.0, 0.14, 0.32, 0.12, 0.0, 180.0), WHITE, 1.5),
    ])
}

fn storage() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.42, -0.4, 0.42, 0.4, 0.04))];
    for k in 0..4 {
        let y = -0.33 + k as f32 * 0.18;
        parts.push(tint(&rect(-0.34, y, 0.12, y + 0.13), LIGHT));
        parts.push(tint(&circle(0.26, y + 0.065, 0.03), AMBER));
    }
    item("Storage", (64.0, 64.0), parts)
}

fn firewall() -> StencilItem {
    item("Firewall", (64.0, 60.0), vec![
        body(&rect(-0.42, -0.36, 0.42, 0.36)),
        stroke(&[(-0.42, -0.12), (0.42, -0.12)], WHITE, 1.5),
        stroke(&[(-0.42, 0.12), (0.42, 0.12)], WHITE, 1.5),
        stroke(&[(0.0, -0.36), (0.0, -0.12)], WHITE, 1.5),
        stroke(&[(-0.21, -0.12), (-0.21, 0.12)], WHITE, 1.5),
        stroke(&[(0.21, -0.12), (0.21, 0.12)], WHITE, 1.5),
        stroke(&[(0.0, 0.12), (0.0, 0.36)], WHITE, 1.5),
        tint(&[(0.0, -0.02), (0.06, 0.1), (0.0, 0.06), (-0.06, 0.1)], AMBER),
    ])
}

fn load_balancer() -> StencilItem {
    item("Load balancer", (72.0, 56.0), vec![
        body(&circle(-0.22, 0.0, 0.2)),
        stroke(&[(-0.34, 0.0), (-0.1, 0.0)], WHITE, 2.0),
        stroke(&[(-0.17, -0.06), (-0.1, 0.0), (-0.17, 0.06)], WHITE, 2.0),
        stroke_main(&[(-0.02, 0.0), (0.3, -0.26)], 3.0),
        stroke_main(&[(-0.02, 0.0), (0.3, 0.0)], 3.0),
        stroke_main(&[(-0.02, 0.0), (0.3, 0.26)], 3.0),
        body(&circle(0.36, -0.26, 0.07)),
        body(&circle(0.36, 0.0, 0.07)),
        body(&circle(0.36, 0.26, 0.07)),
    ])
}

fn access_point() -> StencilItem {
    item("Wireless AP", (64.0, 56.0), vec![
        body(&rrect(-0.4, 0.12, 0.4, 0.34, 0.06)),
        tint(&circle(-0.28, 0.23, 0.025), AMBER),
        body(&circle(0.0, 0.0, 0.045)),
        stroke_main(&arc(0.0, 0.0, 0.14, 0.14, 225.0, 315.0), 3.5),
        stroke_main(&arc(0.0, 0.0, 0.26, 0.26, 225.0, 315.0), 3.5),
        stroke_main(&arc(0.0, 0.0, 0.38, 0.38, 225.0, 315.0), 3.5),
    ])
}

fn cell_tower() -> StencilItem {
    item("Cell tower", (56.0, 68.0), vec![
        stroke_main(&[(-0.2, 0.44), (0.0, -0.16), (0.2, 0.44)], 3.5),
        stroke_main(&[(-0.14, 0.26), (0.14, 0.26)], 2.5),
        stroke_main(&[(-0.08, 0.06), (0.08, 0.06)], 2.5),
        body(&circle(0.0, -0.22, 0.06)),
        stroke_main(&arc(0.0, -0.22, 0.2, 0.2, 140.0, 220.0), 3.0),
        stroke_main(&arc(0.0, -0.22, 0.2, 0.2, -40.0, 40.0), 3.0),
        stroke_main(&arc(0.0, -0.22, 0.34, 0.34, 140.0, 220.0), 3.0),
        stroke_main(&arc(0.0, -0.22, 0.34, 0.34, -40.0, 40.0), 3.0),
    ])
}

fn camera() -> StencilItem {
    item("Camera", (64.0, 52.0), vec![
        body(&rrect(-0.42, -0.24, 0.16, 0.08, 0.05)),
        body(&[(0.16, -0.1), (0.44, -0.24), (0.44, 0.12), (0.16, 0.0)]),
        tint(&circle(-0.14, -0.08, 0.07), WHITE),
        body(&rect(-0.16, 0.08, -0.08, 0.28)),
        body(&rrect(-0.3, 0.28, 0.02, 0.36, 0.03)),
    ])
}

fn lock() -> StencilItem {
    item("Lock", (48.0, 60.0), vec![
        stroke_main(&{
            let mut v = vec![(-0.16, -0.04)];
            v.extend(arc(0.0, -0.14, 0.16, 0.16, 180.0, 360.0));
            v.push((0.16, -0.04));
            v
        }, 5.0),
        body(&rrect(-0.3, -0.06, 0.3, 0.4, 0.05)),
        tint(&circle(0.0, 0.1, 0.055), WHITE),
        tint(&rect(-0.018, 0.1, 0.018, 0.26), WHITE),
    ])
}

fn building() -> StencilItem {
    let mut parts = vec![body(&rect(-0.28, -0.44, 0.28, 0.44))];
    for r in 0..4 {
        for c in 0..3 {
            parts.push(tint(&rect(-0.2 + c as f32 * 0.15, -0.36 + r as f32 * 0.17, -0.12 + c as f32 * 0.15, -0.26 + r as f32 * 0.17), WHITE));
        }
    }
    parts.push(tint(&rect(-0.07, 0.3, 0.07, 0.44), LIGHT));
    item("Building", (48.0, 68.0), parts)
}

fn home() -> StencilItem {
    item("Home", (64.0, 60.0), vec![body(&[(-0.46, -0.04), (0.0, -0.42), (0.46, -0.04)]), body(&rect(-0.34, -0.06, 0.34, 0.38)), tint(&rect(-0.07, 0.12, 0.07, 0.38), WHITE)])
}

fn mail() -> StencilItem {
    item("Mail", (60.0, 44.0), vec![body(&rrect(-0.44, -0.3, 0.44, 0.3, 0.04)), stroke(&[(-0.44, -0.26), (0.0, 0.08), (0.44, -0.26)], WHITE, 2.0)])
}

fn document() -> StencilItem {
    let mut parts = vec![body(&[(-0.28, -0.44, ), (0.1, -0.44), (0.3, -0.24), (0.3, 0.44), (-0.28, 0.44)]), tint(&[(0.1, -0.44), (0.1, -0.24), (0.3, -0.24)], LIGHT)];
    for k in 0..4 {
        let y = -0.08 + k as f32 * 0.13;
        parts.push(stroke(&[(-0.18, y), (0.2, y)], WHITE, 2.0));
    }
    item("Document", (48.0, 64.0), parts)
}

/// A labeled box for a drawing's title area: its text can hold fields ({date}, {file}, {page}, {pages}), which
/// fill themselves in on every page.
fn field_box(name: &str, text: &str) -> StencilItem {
    let mut s = Shape::new(0, ShapeKind::Rectangle, pos2(0.0, 0.0));
    s.size = vec2(168.0, 30.0);
    s.text = text.into();
    s.style.fill = Color32::WHITE;
    s.style.line = Color32::from_gray(70);
    s.style.line_width = 1.0;
    s.style.text_color = Color32::from_gray(30);
    s.style.font_size = 11.0;
    s.style.align = HAlign::Left;
    StencilItem { name: name.into(), shape: s, images: Default::default() }
}

/// Title-area boxes that fill themselves in.
fn title_fields() -> Vec<StencilItem> {
    vec![
        field_box("Drawn by", "Drawn by: Your name"),
        field_box("Drawn for", "Drawn for: Asaana Admin"),
        field_box("Date", "Date: {date}"),
        field_box("File name", "File: {file}"),
        field_box("Page number", "Page {page} of {pages}"),
    ]
}

/// Every generic icon, in the order they are shown.
pub fn generic_icons() -> CustomStencil {
    let items = vec![
        cloud(), internet(), user(), users(), laptop(), desktop(), tablet(), smartphone(), ip_phone(), printer(), server(), database(), storage(), firewall(), load_balancer(), access_point(), cell_tower(), camera(), lock(), building(), home(), mail(), document(),
    ];
    CustomStencil { name: "Generic icons".into(), items, bundled: true }
}

/// The "Labeling" stencil: the title-area boxes (drawn by / for, date, file name, page number).
pub fn labeling_icons() -> CustomStencil {
    CustomStencil { name: "Labeling".into(), items: title_fields(), bundled: true }
}

/// Every built-in picture set, for tests.
#[cfg(test)]
fn all_sets() -> Vec<CustomStencil> {
    vec![generic_icons(), labeling_icons(), power_icons(), office_icons(), cloud_icons(), cabling_icons(), wireless_icons(), security_icons(), datacenter_icons(), san_icons(), host_icons(), wan_icons(), voice_icons(), project_icons()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_name_a_size_and_outlines_inside_its_box() {
        assert!(generic_icons().items.len() >= 20);
        let sets = all_sets();
        assert!(sets.iter().all(|s| s.bundled && !s.items.is_empty()) && power_icons().items.len() >= 8 && office_icons().items.len() >= 8);
        // A name is used once within a category (the plain wireless AP is in two categories on purpose).
        for set in &sets {
            let mut names = std::collections::HashSet::new();
            for it in &set.items {
                assert!(names.insert(it.name.clone()), "{} is listed twice in {}", it.name, set.name);
            }
        }
        for it in sets.iter().flat_map(|s| s.items.iter()) {
            let s = &it.shape;
            assert!(s.kind == ShapeKind::Custom || s.kind == ShapeKind::Rectangle, "{}", it.name);
            assert!(s.size.x >= 30.0 && s.size.y >= 28.0 && s.size.x <= 200.0 && s.size.y <= 100.0, "{} is a sensible size: {:?}", it.name, s.size);
            if s.kind == ShapeKind::Rectangle {
                continue; // a text box, no outlines
            }
            assert!(!s.paths.is_empty(), "{}", it.name);
            for p in &s.paths {
                assert!(p.pts.len() >= 2 && p.pts.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.x.abs() <= 0.5 + 1e-3 && q.y.abs() <= 0.5 + 1e-3), "{}: a point is outside the icon's box: {:?}", it.name, p.pts.iter().find(|q| q.x.abs() > 0.5 || q.y.abs() > 0.5));
                assert!(p.fill || p.line, "{}", it.name);
            }
        }
    }

    #[test]
    fn icons_draw_export_and_survive_a_visio_save() {
        let mut doc = Document::blank();
        for (i, it) in all_sets().iter().flat_map(|s| s.items.iter()).enumerate() {
            let id = doc.alloc_id();
            let mut s = it.shape.clone();
            s.id = id;
            s.center = pos2(80.0 + (i % 8) as f32 * 110.0, 100.0 + (i / 8) as f32 * 110.0);
            doc.pages[0].shapes.push(s);
        }
        let n = doc.pages[0].shapes.len();
        let svg = crate::export::page_to_svg(&doc.pages[0], &doc.images);
        assert!(svg.matches("<path").count() + svg.matches("<polygon").count() + svg.matches("<polyline").count() >= n, "every icon draws something");
        let path = std::env::temp_dir().join("ds_icons.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[0].shapes.len(), n);
        assert!(back.pages[0].shapes.iter().filter(|s| s.kind == ShapeKind::Custom).all(|s| !s.paths.is_empty()), "outlines kept");
    }
}
