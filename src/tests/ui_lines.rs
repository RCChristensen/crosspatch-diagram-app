// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reshaping lines through the simulated window: dragging a stretch or the body of a line, a bend added while drawing, straight and right-angle
//! lines, the narrow step back, attaching a line to another side of its device, and custom line paths that survive a Visio save. (How lines and
//! ports look is in `line_looks.rs`; the harness is in `harness.rs`.)

use super::harness::Harness;
use crate::app::*;
use crate::model::*;
use eframe::egui::{Key, Modifiers, Pos2, pos2, vec2};

/// Two switches joined by a right-angle line, for the line-reshaping tests.
fn reshape_demo(h: &mut Harness) -> (u64, u64, u64) {
    h.app.doc = Document::blank();
    h.app.page = 0;
    h.app.selection.clear();
    let mk = |h: &mut Harness, x: f32, y: f32| {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(80.0, 40.0);
        h.app.cur_mut().shapes.push(s);
        id
    };
    let (a, b) = (mk(h, 200.0, 200.0), mk(h, 600.0, 400.0));
    let id = h.app.doc.alloc_id();
    let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::RightAngle);
    c.end_arrow = ArrowHead::None;
    h.app.cur_mut().connectors.push(c);
    for _ in 0..3 {
        h.frame();
    }
    (a, b, id)
}

fn square(path: &[Pos2]) -> bool {
    path.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.6 || (w[0].y - w[1].y).abs() < 0.6)
}

#[test]
fn dragging_a_stretch_of_a_selected_line_pushes_it_sideways_and_undo_puts_it_back() {
    let mut h = Harness::new();
    let (_, _, id) = reshape_demo(&mut h);
    h.app.selection = vec![Sel::Conn(id)];
    h.frame();
    let page = h.app.cur().clone();
    let route = page.route_points(page.connector(id).unwrap());
    // Across, down, across: drag each of the three stretches by its own handle.
    for (k, push, check_y) in [(0usize, vec2(0.0, 70.0), true), (1, vec2(70.0, 0.0), false), (2, vec2(0.0, -70.0), true)] {
        h.app.doc = Document::blank();
        h.app.doc.pages[0] = page.clone();
        h.app.selection = vec![Sel::Conn(id)];
        h.frame();
        let (at, _) = h.app.cur().reshape_handles(id).into_iter().find(|(_, hd)| *hd == crate::reshape::Handle::Segment(k)).expect("a handle on every stretch");
        h.drag(h.screen(at), h.screen(at) + push * h.app.zoom);
        let c = h.app.cur().connector(id).unwrap().clone();
        assert!(!c.waypoints.is_empty(), "stretch {k}: the line now has its own route");
        let path = h.app.cur().connector_path(&c);
        assert!(square(&path), "stretch {k}: {path:?}");
        assert!(path.windows(3).all(|w| {
            let (d1, d2) = (w[1] - w[0], w[2] - w[1]);
            !(d1.dot(d2) < -0.01 && (d1.x * d2.y - d1.y * d2.x).abs() < 0.01)
        }), "stretch {k} doubles back: {path:?}");
        assert!(path[0].distance(route[0]) < 0.5 && path.last().unwrap().distance(*route.last().unwrap()) < 0.5);
        let target = if check_y { route[k].y + push.y } else { route[k].x + push.x };
        let hit = path.iter().any(|p| ((if check_y { p.y } else { p.x }) - target).abs() <= 6.0);
        assert!(hit, "stretch {k}: nothing runs along {target}: {path:?}");
        // Undo is one step; the line is automatic again.
        h.app.do_undo();
        assert!(h.app.cur().connector(id).unwrap().waypoints.is_empty());
    }
}

#[test]
fn dragging_the_body_of_an_unselected_line_reshapes_it_and_both_devices_moving_carry_its_bends() {
    let mut h = Harness::new();
    let (a, b, id) = reshape_demo(&mut h);
    h.app.selection.clear();
    h.frame();
    let page = h.app.cur().clone();
    let bends = page.bend_points(page.connector(id).unwrap());
    // A spot on the long middle stretch, away from its handle.
    let k = (0..bends.len() - 1).max_by(|i, j| bends[*i].distance(bends[*i + 1]).total_cmp(&bends[*j].distance(bends[*j + 1]))).unwrap();
    let spot = bends[k].lerp(bends[k + 1], 0.25);
    let vertical = (bends[k].x - bends[k + 1].x).abs() < 0.5;
    let push = if vertical { vec2(-60.0, 0.0) } else { vec2(0.0, -60.0) };
    h.drag(h.screen(spot), h.screen(spot) + push * h.app.zoom);
    assert_eq!(h.app.selection, vec![Sel::Conn(id)], "the line is selected by the drag");
    let own = h.app.cur().connector(id).unwrap().waypoints.clone();
    assert!(!own.is_empty());
    // Moving both devices together keeps the line's shape.
    h.app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
    h.frame();
    let from = h.app.cur().shape(a).unwrap().center;
    h.drag(h.screen(from), h.screen(from + vec2(90.0, 30.0)));
    let delta = h.app.cur().shape(a).unwrap().center - from;
    assert!(delta.length() > 20.0, "the devices moved: {delta:?}");
    let now = &h.app.cur().connector(id).unwrap().waypoints;
    for (o, n) in own.iter().zip(now.iter()) {
        assert!(((*n - *o) - delta).length() < 0.6, "bend moved with the devices: {o:?} -> {n:?} for {delta:?}");
    }
}

#[test]
fn space_while_dragging_a_new_line_adds_a_bend_that_is_kept() {
    let mut h = Harness::new();
    let (a, b, _) = reshape_demo(&mut h);
    h.app.cur_mut().connectors.clear();
    h.app.tool = Tool::Connector;
    h.frame();
    let from = h.app.cur().shape(a).unwrap().center;
    let to = h.app.cur().shape(b).unwrap().center;
    h.move_to(h.screen(from));
    h.button(true);
    let bend = pos2(600.0, 120.0);
    for i in 1..=8 {
        h.move_to(h.screen(from.lerp(bend, i as f32 / 8.0)));
    }
    h.key(Key::Space, Modifiers::NONE);
    for i in 1..=8 {
        h.move_to(h.screen(bend.lerp(to, i as f32 / 8.0)));
    }
    h.button(false);
    h.frame();
    let page = h.app.cur();
    assert_eq!(page.connectors.len(), 1, "{}", h.app.status);
    let c = &page.connectors[0];
    assert_eq!(c.waypoints.len(), 1, "one bend kept");
    assert!(c.waypoints[0].distance(bend) < 80.0, "near where Space was pressed: {:?}", c.waypoints);
    assert!(page.connector_path(c).iter().any(|p| p.distance(c.waypoints[0]) < 0.6));
    assert_eq!(c.routing, Routing::Straight, "a line with a bend of its own is Straight");
}

#[test]
fn custom_line_paths_survive_saving_to_visio_and_pass_the_file_check() {
    let mut h = Harness::new();
    let (_, _, id) = reshape_demo(&mut h);
    let bends = {
        let page = h.app.cur();
        
        page.bend_points(page.connector(id).unwrap())
    };
    let ends = {
        let page = h.app.cur();
        let ((a, _), (b, _)) = page.connector_ends(page.connector(id).unwrap());
        (a, b)
    };
    let moved = crate::reshape::reshape(Routing::RightAngle, ends, &bends, crate::reshape::Handle::Vertex(1), vec2(40.0, 25.0), false, 0.0);
    h.app.cur_mut().connectors[0].waypoints = moved;
    // A second, slanted line with its own bends.
    let c2 = h.app.doc.alloc_id();
    let (a, b) = (h.app.cur().shapes[0].id, h.app.cur().shapes[1].id);
    let mut slanted = Connector::new(c2, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    slanted.waypoints = vec![pos2(300.0, 100.0), pos2(500.0, 480.0)];
    h.app.cur_mut().connectors.push(slanted);
    let before: Vec<Vec<Pos2>> = h.app.cur().connectors.iter().map(|c| h.app.cur().connector_path(c)).collect();
    let path = std::env::temp_dir().join("ds_reshape.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let p = &back.pages[0];
    assert_eq!(p.connectors.len(), 2);
    for (c, orig) in p.connectors.iter().zip(h.app.cur().connectors.iter()) {
        assert_eq!(c.waypoints.len(), orig.waypoints.len());
        for (x, y) in c.waypoints.iter().zip(orig.waypoints.iter()) {
            assert!(x.distance(*y) < 0.02, "{x:?} vs {y:?}");
        }
        assert_eq!(c.routing, orig.routing);
    }
    // Reopened, the lines are drawn along the same route.
    for (c, orig_path) in p.connectors.iter().zip(before.iter()) {
        let again = p.connector_path(c);
        assert_eq!(again.len(), orig_path.len(), "{again:?} vs {orig_path:?}");
        assert!(again.iter().zip(orig_path.iter()).all(|(x, y)| x.distance(*y) < 1.0));
    }
}

#[test]
fn a_line_that_snapped_straight_can_be_given_its_narrow_step_back_from_the_right_click_menu() {
    let mut h = Harness::new();
    let (a, _, id) = reshape_demo(&mut h);
    // Full size, so a 4 px push is a 4 px drag.
    h.app.need_fit = false;
    h.app.zoom = 1.0;
    h.app.selection = vec![Sel::Conn(id)];
    h.frame();
    let page = h.app.cur().clone();
    let auto = page.connector_path(page.connector(id).unwrap());
    let (at, _) = page.reshape_handles(id).into_iter().find(|(_, hd)| *hd == crate::reshape::Handle::Segment(0)).unwrap();
    // Push the first run down by 4 px: a very small step, so it snaps back straight.
    // (A drag only starts once the pointer has moved a few pixels, so pull out to 12 px and come back to 4 px.)
    h.move_to(h.screen(at));
    h.button(true);
    for y in [3.0, 8.0, 12.0, 8.0, 4.0] {
        h.move_to(h.screen(at) + vec2(0.0, y));
    }
    h.button(false);
    h.frame();
    let c = h.app.cur().connector(id).unwrap().clone();
    assert_eq!(h.app.cur().connector_path(&c), auto, "snapped straight");
    assert!(c.snap_undo.is_some() && h.app.selection_can_undo_snap(), "the snap can be undone: {:?} / {:?}", c.snap_undo, c.waypoints);
    // Undo the snap: the narrow step is back, orthogonal, and this is one undoable step.
    h.app.undo_line_snap();
    let path = h.app.cur().connector_path(h.app.cur().connector(id).unwrap());
    assert!(path.len() > auto.len() && square(&path), "{path:?}");
    assert!(path.iter().any(|p| (p.y - (auto[0].y + 4.0)).abs() < 1.0), "the 4 px step is there: {path:?}");
    assert!(!h.app.selection_can_undo_snap(), "only once");
    h.app.do_undo();
    assert_eq!(h.app.cur().connector_path(h.app.cur().connector(id).unwrap()), auto, "undo puts the snap back");
    assert!(h.app.selection_can_undo_snap(), "and the option with it");
    // Once the route has changed another way (a device moved with it), the old step is no longer offered.
    h.app.cur_mut().connectors[0].waypoints[0].y += 30.0;
    assert!(!h.app.selection_can_undo_snap());
    h.app.undo_line_snap();
    assert!(h.app.status.contains("Nothing to undo"));
    // A drag that doesn't snap offers nothing; resetting the path forgets it.
    h.app.cur_mut().connectors[0].snap_undo = Some((vec![], vec![]));
    h.app.selection = vec![Sel::Conn(id)];
    h.app.reset_line_path();
    assert!(h.app.cur().connector(id).unwrap().snap_undo.is_none());
    let _ = a;
}

#[test]
fn pulling_a_right_angle_line_makes_it_straight_and_setting_right_angle_puts_it_back() {
    let mut h = Harness::new();
    let (_, _, id) = reshape_demo(&mut h);
    h.app.need_fit = false;
    h.app.zoom = 1.0;
    h.frame();
    let page = h.app.cur().clone();
    let auto = page.connector_path(page.connector(id).unwrap());
    // Grab the first long stretch a quarter of the way along, away from its round handle, and pull it up.
    let grab = auto[0].lerp(auto[1], 0.25);
    h.drag(h.screen(grab), h.screen(grab) + vec2(0.0, -50.0));
    let c = h.app.cur().connector(id).unwrap().clone();
    assert_eq!(c.routing, Routing::Straight, "{}", h.app.status);
    assert!(c.waypoints.len() >= 3 && c.waypoints.iter().any(|w| (w.y - (grab.y - 50.0)).abs() < 8.0));
    assert!(h.app.status.contains("Right angle") || h.app.status.contains("Bend added"), "{}", h.app.status);
    // Setting it to Right angle puts it back to the single automatic right-angle route.
    h.app.selection = vec![Sel::Conn(id)];
    h.app.set_routing(Routing::RightAngle);
    let c = h.app.cur().connector(id).unwrap().clone();
    assert!(c.waypoints.is_empty() && c.routing == Routing::RightAngle);
    assert_eq!(h.app.cur().connector_path(&c), auto);
    // Adding a bend again makes it Straight again; undo goes back one step at a time.
    h.drag(h.screen(grab), h.screen(grab) + vec2(0.0, 50.0));
    assert_eq!(h.app.cur().connector(id).unwrap().routing, Routing::Straight);
    h.app.do_undo();
    assert_eq!(h.app.cur().connector(id).unwrap().routing, Routing::RightAngle);
}

#[test]
fn a_line_can_be_attached_to_any_side_of_its_device_from_the_menu() {
    let mut h = Harness::new();
    let (a, b, id) = reshape_demo(&mut h);
    let side_of = |h: &Harness, start: bool| {
        let page = h.app.cur();
        let c = page.connector(id).unwrap();
        let ((p, _), (q, _)) = page.connector_ends(c);
        let (pt, shape) = if start { (p, a) } else { (q, b) };
        let s = page.shape(shape).unwrap();
        s.connection_points().iter().position(|cp| cp.distance(pt) < 0.5)
    };
    // Facing each other by default (right of the first, left of the second).
    assert_eq!((side_of(&h, true), side_of(&h, false)), (Some(1), Some(3)));
    h.app.attach_end_to_side(id, true, 0);
    h.app.attach_end_to_side(id, false, 2);
    assert_eq!((side_of(&h, true), side_of(&h, false)), (Some(0), Some(2)));
    h.app.do_undo();
    assert_eq!(side_of(&h, false), Some(3));
    // Nonsense changes nothing.
    h.app.attach_end_to_side(id, true, 9);
    h.app.attach_end_to_side(12345, true, 1);
    assert_eq!(side_of(&h, true), Some(0));
    // A line with a bend leaves by the side that faces its bend.
    h.app.cur_mut().connectors[0].from = End::Shape { shape: a };
    h.app.cur_mut().connectors[0].to = End::Shape { shape: b };
    h.app.cur_mut().connectors[0].routing = Routing::Straight;
    h.app.cur_mut().connectors[0].waypoints = vec![pos2(200.0, 40.0)];
    assert_eq!(side_of(&h, true), Some(0), "the bend is above the first device, so it leaves from the top");
}
