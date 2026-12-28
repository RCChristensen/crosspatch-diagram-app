// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! How lines and ports look and behave on the page: the direct link between stacked devices, the box behind a line's text, the dot on a port, and which way a port
//! on a long thin device lets a line leave. (The code they test is in `connpoints.rs`, `ops/edit.rs` and `model/`.)

use crate::app::*;
use crate::model::*;
use eframe::egui::{pos2, vec2};

fn two(app: &mut App) -> (u64, u64) {
    let mk = |app: &mut App, x: f32| {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 200.0));
        s.size = vec2(200.0, 100.0);
        app.cur_mut().shapes.push(s);
        id
    };
    (mk(app, 200.0), mk(app, 700.0))
}

fn app() -> App {
    let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    app
}

#[test]
fn a_port_on_a_long_thin_device_leaves_through_the_near_edge_not_along_the_length() {
    let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
    s.size = vec2(800.0, 60.0);
    s.custom_points = vec![pos2(-0.4, 0.2), pos2(-0.4, -0.2), pos2(0.45, 0.0), pos2(-0.5, 0.1)];
    assert_eq!(s.connection_dir(4), vec2(0.0, 1.0), "a lower port goes down");
    assert_eq!(s.connection_dir(5), vec2(0.0, -1.0), "an upper port goes up");
    assert_eq!(s.connection_dir(7), vec2(-1.0, 0.0), "a port on the end edge still leaves through the end");
    // A squarer device keeps behaving as before.
    s.size = vec2(100.0, 100.0);
    s.custom_points = vec![pos2(0.4, 0.1)];
    assert_eq!(s.connection_dir(4), vec2(1.0, 0.0));
}

#[test]
fn a_line_between_ports_of_devices_stacked_against_each_other_is_a_small_straight_direct_link() {
    let mut app = app();
    let (a, far) = two(&mut app);
    let stacked = app.doc.alloc_id();
    let mut s = Shape::new(stacked, ShapeKind::Switch, pos2(200.0, 300.0));
    s.size = vec2(200.0, 100.0);
    app.cur_mut().shapes.push(s);
    let pt = |shape: u64| End::Point { shape, idx: 2 };
    assert!(crate::ops::is_direct_pair(app.cur(), &pt(a), &pt(stacked)), "touching devices");
    assert!(!crate::ops::is_direct_pair(app.cur(), &pt(a), &pt(far)), "far apart: an ordinary routed line");
    assert!(!crate::ops::is_direct_pair(app.cur(), &End::Shape { shape: a }, &End::Shape { shape: stacked }), "only ports count");
    assert!(!crate::ops::is_direct_pair(app.cur(), &pt(a), &pt(a)));
    // The menu action turns an existing routed line into one.
    let id = app.doc.alloc_id();
    app.cur_mut().connectors.push(Connector::new(id, pt(a), pt(stacked), Routing::RightAngle));
    app.selection = vec![Sel::Conn(id)];
    app.make_direct_link();
    let c = app.cur().connector(id).unwrap();
    assert_eq!((c.routing, c.start_arrow, c.end_arrow, c.arrow_size), (Routing::Straight, ArrowHead::Dot, ArrowHead::Dot, 0));
    app.do_undo();
    assert_eq!(app.cur().connector(id).unwrap().routing, Routing::RightAngle);
}

#[test]
fn the_box_behind_a_lines_text_has_its_own_opacity_that_is_kept_and_reaches_the_exports() {
    let mut app = app();
    let (a, b) = two(&mut app);
    let id = app.doc.alloc_id();
    let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    c.text = "uplink".into();
    c.start_label = "Gi1/0/1".into();
    assert_eq!((c.label_box, c.label_box_color().a()), (92, 235), "as it always was");
    app.cur_mut().connectors.push(c);
    let plain = crate::export::page_to_svg(app.cur(), &Default::default());
    assert!(plain.contains("rgba(255,255,255,0.922)"), "the usual box is the 92 % white it always was");
    app.cur_mut().connectors.iter_mut().find(|c| c.id == id).unwrap().label_box = 30;
    let svg = crate::export::page_to_svg(app.cur(), &Default::default());
    assert!(svg.matches("rgba(255,255,255,0.302)").count() >= 2, "the text box and the port name box are both see-through: {}", svg.lines().filter(|l| l.contains("rgba")).collect::<Vec<_>>().join("\n"));
    let c = app.cur().connector(id).unwrap();
    assert_eq!(c.label_box_color().a(), 77);
    // A saved copy keeps it, and one that never had it reads as the usual.
    let json = serde_json::to_string(c).unwrap();
    assert!(json.contains("label_box"));
    assert_eq!(serde_json::from_str::<Connector>(&json).unwrap().label_box, 30);
    let usual = serde_json::to_string(&Connector::new(9, End::Free(pos2(0.0, 0.0)), End::Free(pos2(5.0, 5.0)), Routing::Straight)).unwrap();
    assert!(!usual.contains("label_box"), "nothing extra is saved for the usual box");
    assert_eq!(serde_json::from_str::<Connector>(&usual).unwrap().label_box, 92);
    // A damaged number never gives a wild color.
    let mut c2 = c.clone();
    c2.label_box = 250;
    assert_eq!(c2.label_box_color().a(), 255);
}

#[test]
fn a_dot_on_one_of_your_ports_is_centred_on_the_port_and_a_dot_on_a_device_is_not() {
    let mut app = app();
    let (a, b) = two(&mut app);
    app.add_connection_point(a, pos2(240.0, 175.0));
    app.add_connection_point(b, pos2(740.0, 175.0));
    let id = app.doc.alloc_id();
    let mut c = Connector::new(id, End::Point { shape: a, idx: 4 }, End::Point { shape: b, idx: 4 }, Routing::Straight);
    crate::ops::apply_port_link_look(&mut c);
    assert!(c.dot_on_port(true) && c.dot_on_port(false));
    let svg_of = |c: &Connector| {
        let mut page = app.cur().clone();
        page.connectors.push(c.clone());
        crate::export::page_to_svg(&page, &Default::default())
    };
    let svg = svg_of(&c);
    assert!(svg.contains("refX=\"5\""), "the marker is anchored at the dot's middle");
    assert!(!svg.contains("refX=\"9\"") && !svg.contains("refX=\"1\""));
    // The same dots on a line that ends on whole devices keep sitting just short of the shape.
    let mut plain = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    crate::ops::apply_port_link_look(&mut plain);
    assert!(!plain.dot_on_port(true) && !plain.dot_on_port(false));
    let svg = svg_of(&plain);
    assert!(svg.contains("refX=\"9\"") && svg.contains("refX=\"1\""));
    // A side of a device (not one of your ports) is not centred either.
    let side = Connector::new(id, End::Point { shape: a, idx: 1 }, End::Free(pos2(0.0, 0.0)), Routing::Straight);
    assert!(!side.dot_on_port(true));
}
