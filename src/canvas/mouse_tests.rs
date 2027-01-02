// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests of the mouse handling: dragging, resizing, snapping, lanes, guide lines, junctions, block handles, copy-drag and zoom to area.

use super::*;

fn app() -> App {
    let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
    a.doc = Document::blank();
    a.snap = false;
    a
}

fn view() -> View {
    View { origin: pos2(0.0, 0.0), zoom: 1.0 }
}

fn lane(a: &mut App, y: f32) -> u64 {
    let id = a.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Swimlane, pos2(500.0, y + 50.0));
    s.size = vec2(800.0, 100.0);
    a.cur_mut().shapes.push(s);
    id
}

fn start_resize(a: &mut App, id: u64, handle: usize) {
    let orig = a.cur().shape(id).unwrap().clone();
    let lanes = a.cur().shapes.iter().filter(|s| s.kind == ShapeKind::Swimlane && s.id != id).map(|s| (s.id, s.bounds())).collect();
    a.drag = Drag::Resize { id, handle, orig, lanes };
}

#[test]
fn dragging_the_bottom_edge_of_a_lane_moves_the_top_edge_of_the_lane_below() {
    let mut a = app();
    let (l1, l2, l3) = (lane(&mut a, 100.0), lane(&mut a, 200.0), lane(&mut a, 300.0));
    // The bottom-middle handle (5) of the first lane, dragged 30 down.
    start_resize(&mut a, l1, 5);
    update_drag(&mut a, pos2(500.0, 230.0), &view(), false, false);
    let b = |a: &App, id: u64| a.cur().shape(id).unwrap().bounds();
    assert_eq!((b(&a, l1).min.y, b(&a, l1).max.y), (100.0, 230.0));
    assert_eq!((b(&a, l2).min.y, b(&a, l2).max.y), (230.0, 300.0), "the lane below starts where the first now ends");
    assert_eq!((b(&a, l3).min.y, b(&a, l3).max.y), (300.0, 400.0), "the third is untouched");
    // Too far is held back so the lane below keeps its minimum height.
    update_drag(&mut a, pos2(500.0, 290.0), &view(), false, false);
    assert!(b(&a, l2).height() >= crate::lanes::MIN_LANE_HEIGHT - 0.01, "{:?}", b(&a, l2));
    // Holding Option moves only the lane that is grabbed.
    start_resize(&mut a, l1, 5);
    update_drag(&mut a, pos2(500.0, 240.0), &view(), false, true);
    assert_eq!(b(&a, l1).max.y, 240.0);
    assert_eq!(b(&a, l2).min.y, 260.0, "unchanged from the last drag: {:?}", b(&a, l2));
}

#[test]
fn dragging_the_right_edge_of_a_lane_widens_every_lane_in_its_column() {
    let mut a = app();
    let (l1, l2) = (lane(&mut a, 100.0), lane(&mut a, 200.0));
    a.show_guides = false;
    start_resize(&mut a, l1, 3);
    update_drag(&mut a, pos2(1000.0, 150.0), &view(), false, false);
    assert_eq!(a.cur().shape(l1).unwrap().bounds().max.x, 1000.0);
    assert_eq!(a.cur().shape(l2).unwrap().bounds().max.x, 1000.0);
    assert_eq!(a.cur().shape(l2).unwrap().bounds().min.x, 100.0);
}

#[test]
fn a_resized_edge_snaps_to_another_shape_and_a_moved_selection_snaps_as_one_box() {
    let mut a = app();
    let target = a.add_shape(ShapeKind::Rectangle, pos2(600.0, 300.0));
    a.cur_mut().shape_mut(target).unwrap().size = vec2(100.0, 60.0);
    let id = a.add_shape(ShapeKind::Rectangle, pos2(200.0, 300.0));
    a.cur_mut().shape_mut(id).unwrap().size = vec2(100.0, 60.0);
    // Its right edge (handle 3) dragged to 546: within 6 of the other shape's left edge, at 550.
    start_resize(&mut a, id, 3);
    update_drag(&mut a, pos2(546.0, 300.0), &view(), false, false);
    assert!((a.cur().shape(id).unwrap().bounds().max.x - 550.0).abs() < 0.01, "{:?}", a.cur().shape(id).unwrap().bounds());
    assert_eq!(a.guides, vec![(true, 550.0)]);
    // Two shapes moved together: the box around both snaps, so the pair's top lines up with the other shape's top (270).
    let (p, q) = (a.add_shape(ShapeKind::Rectangle, pos2(100.0, 500.0)), a.add_shape(ShapeKind::Rectangle, pos2(260.0, 540.0)));
    for (i, s) in [(p, 40.0), (q, 40.0)] {
        a.cur_mut().shape_mut(i).unwrap().size = vec2(80.0, s);
    }
    a.selection = vec![Sel::Shape(p), Sel::Shape(q)];
    let orig = vec![(p, pos2(100.0, 500.0)), (q, pos2(260.0, 540.0))];
    a.drag = Drag::Move { start: pos2(100.0, 500.0), orig, conn_orig: Vec::new(), wp_orig: Vec::new(), moved: false, primary: p, copy: false };
    // The box is 480..560 high (centers 500 and 540, heights 40): moving it up by 205 puts its top at 275, 5 below 270.
    update_drag(&mut a, pos2(100.0, 295.0), &view(), false, false);
    let top = a.cur().shape(p).unwrap().bounds().min.y;
    assert!((top - 270.0).abs() < 0.01, "the box's top snapped to 270, got {top}");
}

#[test]
fn dragging_a_guide_line_or_a_line_label_goes_through_the_normal_drag_path() {
    let mut a = app();
    a.canvas_rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(900.0, 700.0));
    a.cur_mut().ruler_guides = vec![crate::rulerguides::RulerGuide { vertical: true, pos: 200.0 }];
    a.drag = Drag::Guide { idx: 0 };
    update_drag(&mut a, pos2(260.0, 100.0), &view(), false, false);
    assert_eq!(a.cur().ruler_guides[0].pos, 260.0);
    // A shape moved near the guide snaps to it.
    let id = a.add_shape(ShapeKind::Rectangle, pos2(600.0, 400.0));
    a.cur_mut().shape_mut(id).unwrap().size = vec2(100.0, 60.0);
    a.cur_mut().shape_mut(id).unwrap().center = pos2(600.0, 400.0);
    a.selection = vec![Sel::Shape(id)];
    a.drag = Drag::Move { start: pos2(600.0, 400.0), orig: vec![(id, pos2(600.0, 400.0))], conn_orig: Vec::new(), wp_orig: Vec::new(), moved: false, primary: id, copy: false };
    // Its left edge would be at 264 after moving by -286: within 6 of the guide at 260.
    update_drag(&mut a, pos2(314.0, 400.0), &view(), false, false);
    assert!((a.cur().shape(id).unwrap().bounds().min.x - 260.0).abs() < 0.01, "{:?}", a.cur().shape(id).unwrap().bounds());
    assert!(a.guides.contains(&(true, 260.0)));
    // Letting go of the guide on a ruler (left of the drawing area) takes it away.
    a.drag = Drag::Guide { idx: 0 };
    finish_drag(&mut a, pos2(5.0, 100.0), &view(), false, false);
    assert!(a.cur().ruler_guides.is_empty());
}

fn place(a: &mut App, x: f32, y: f32) -> u64 {
    let id = a.add_shape(ShapeKind::Process, pos2(x, y));
    let s = a.cur_mut().shape_mut(id).unwrap();
    s.size = vec2(80.0, 40.0);
    s.center = pos2(x, y);
    id
}

/// Two shapes joined by a straight line, and a third shape below it.
fn junction_world() -> (App, u64, u64, u64, u64) {
    let mut a = app();
    let (l, r, below) = (place(&mut a, 100.0, 200.0), place(&mut a, 500.0, 200.0), place(&mut a, 300.0, 400.0));
    let host = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(host, End::Shape { shape: l }, End::Shape { shape: r }, Routing::Straight));
    (a, l, r, below, host)
}

fn drop_new_line(a: &mut App, from: u64, at: Pos2) -> u64 {
    a.drag = Drag::NewConnector { from: End::Shape { shape: from }, start: a.cur().shape(from).unwrap().center, bends: Vec::new(), auto: false };
    finish_drag(a, at, &view(), false, false);
    a.cur().connectors.last().unwrap().id
}

#[test]
fn a_line_dropped_on_another_line_joins_it_and_follows_it() {
    let (mut a, l, _r, below, host) = junction_world();
    let t_line = drop_new_line(&mut a, below, pos2(300.0, 201.0));
    let c = a.cur().connector(t_line).unwrap().clone();
    let End::Line { conn, t } = c.to else { panic!("{:?}", c.to) };
    assert_eq!(conn, host);
    assert!((t - 0.5).abs() < 0.1, "about the middle: {t}");
    // The line ends on the other line's route, and leaves it square on (straight down to the shape below).
    let ((_, _), (end, dir)) = a.cur().connector_ends(&c);
    let hp = a.cur().connector_path_alone(a.cur().connector(host).unwrap());
    assert!(crate::model::dist_to_polyline(end, &hp) < 0.5, "{end:?}");
    assert_eq!(dir, vec2(0.0, 1.0));
    // Move the left shape: the junction slides along the host line.
    a.cur_mut().shape_mut(l).unwrap().center = pos2(100.0, 100.0);
    let moved = a.cur().connector_ends(a.cur().connector(t_line).unwrap()).1.0;
    let hp2 = a.cur().connector_path_alone(a.cur().connector(host).unwrap());
    assert!(crate::model::dist_to_polyline(moved, &hp2) < 0.5 && (moved.y - end.y).abs() > 20.0, "{moved:?} vs {end:?}");
    // Saved and read back, and drawn with a dot in the picture export.
    let back: Document = serde_json::from_str(&serde_json::to_string(&a.doc).unwrap()).unwrap();
    assert!(matches!(back.pages[0].connectors[1].to, End::Line { conn: h, .. } if h == host));
    let svg = crate::export::page_to_svg(a.cur(), &Default::default());
    assert!(svg.contains("<circle"), "the junction dot");
}

#[test]
fn deleting_or_copying_the_line_a_junction_is_on() {
    let (mut a, _l, _r, below, host) = junction_world();
    let t_line = drop_new_line(&mut a, below, pos2(300.0, 200.0));
    let spot = a.cur().connector_ends(a.cur().connector(t_line).unwrap()).1.0;
    // Copy both lines: the pasted junction line is on the pasted host.
    a.selection = vec![Sel::Conn(host), Sel::Conn(t_line)];
    a.copy_selection();
    a.paste();
    let pasted: Vec<Connector> = a.cur().connectors.iter().skip(2).cloned().collect();
    assert_eq!(pasted.len(), 2);
    let on_copy = pasted.iter().find_map(|c| c.to.glued_line()).expect("a junction among the copies");
    assert!(pasted.iter().any(|c| c.id == on_copy) && on_copy != host, "it joins the copy of the line, not the original");
    // Copy only the junction line: its end stays where it was, loose.
    a.selection = vec![Sel::Conn(t_line)];
    a.copy_selection();
    assert!(matches!(a.clipboard.1[0].to, End::Free(p) if p.distance(spot) < 0.5));
    // Delete the host: the junction line keeps its end where it was.
    a.selection = vec![Sel::Conn(host)];
    a.delete_selection();
    let c = a.cur().connector(t_line).unwrap();
    assert!(matches!(c.to, End::Free(p) if p.distance(spot) < 0.5), "{:?}", c.to);
}

#[test]
fn lines_cannot_be_joined_in_a_ring_and_a_line_with_a_junction_is_not_split() {
    let (mut a, _l, _r, below, host) = junction_world();
    let t_line = drop_new_line(&mut a, below, pos2(300.0, 200.0));
    // Dragging the host's end onto the junction line would make a ring: refused (the end is left loose).
    let on_t = a.cur().connector_path_alone(a.cur().connector(t_line).unwrap());
    let mid = crate::model::polyline_at(&on_t, 0.5);
    let end = glue_end_at(a.cur(), mid, 1.0, None, Some(host));
    assert!(matches!(end, End::Free(_)), "{end:?}");
    // A ring made by hand (two lines on each other) does not hang or crash anything.
    a.cur_mut().connectors[0].to = End::Line { conn: t_line, t: 0.5 };
    let _ = a.cur().connector_path(a.cur().connector(host).unwrap());
    let _ = a.cur().connector_paths();
    // The line with a junction on it is not cut in two by a shape dropped on it.
    a.cur_mut().connectors[0].to = End::Shape { shape: _r };
    let drop = place(&mut a, 150.0, 200.0);
    assert!(!a.split_line_with_shape(drop));
}

#[test]
fn the_box_around_two_selected_shapes_has_handles_that_scale_and_turn_the_block() {
    let mut a = app();
    let (p, q) = (place(&mut a, 200.0, 200.0), place(&mut a, 400.0, 200.0));
    a.selection = vec![Sel::Shape(p), Sel::Shape(q)];
    // The box is 160..440 by 180..220: its right middle handle is a block handle, and a point well outside the box is not.
    assert!(matches!(hit_test(&a, &view(), pos2(440.0, 200.0), None), Hit::BlockResize(3)));
    assert!(matches!(hit_test(&a, &view(), pos2(160.0, 180.0), None), Hit::BlockResize(0)));
    assert!(matches!(hit_test(&a, &view(), pos2(456.0, 164.0), None), Hit::BlockRotate), "the turn handle sits outside the top right corner");
    assert!(!matches!(hit_test(&a, &view(), pos2(300.0, 500.0), None), Hit::BlockResize(_) | Hit::BlockRotate));
    // One shape selected: its own handles, not a block's.
    a.selection = vec![Sel::Shape(p)];
    assert!(!matches!(hit_test(&a, &view(), pos2(440.0, 200.0), None), Hit::BlockResize(_)));
    // A drag from the handle goes through the normal drag path.
    a.selection = vec![Sel::Shape(p), Sel::Shape(q)];
    a.drag = a.begin_block(Some(3), pos2(440.0, 200.0));
    update_drag(&mut a, pos2(720.0, 200.0), &view(), false, false);
    assert_eq!(a.cur().shape(q).unwrap().center.x, 640.0, "the box doubled in width about its left side");
    a.drag = Drag::None;
}

#[test]
fn dragging_with_option_held_leaves_the_original_and_moves_a_copy_in_one_undo_step() {
    let mut a = app();
    let (p, q) = (place(&mut a, 200.0, 200.0), place(&mut a, 400.0, 200.0));
    a.cur_mut().shape_mut(p).unwrap().text = "A".into();
    let cid = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: p }, End::Shape { shape: q }, Routing::Straight));
    a.selection = vec![Sel::Shape(p), Sel::Shape(q)];
    let mut d = begin_move(&mut a, pos2(200.0, 200.0), Some(p));
    if let Drag::Move { copy, .. } = &mut d {
        *copy = true;
    }
    a.drag = d;
    let undo_before = a.undo.len();
    update_drag(&mut a, pos2(200.0, 400.0), &view(), false, true);
    finish_drag(&mut a, pos2(200.0, 400.0), &view(), false, false);
    a.drag = Drag::None;
    assert_eq!(a.cur().shapes.len(), 4, "two originals and two copies");
    assert_eq!(a.cur().connectors.len(), 2, "the line between them was copied too");
    let originals: Vec<Pos2> = [p, q].iter().map(|i| a.cur().shape(*i).unwrap().center).collect();
    assert_eq!(originals, vec![pos2(200.0, 200.0), pos2(400.0, 200.0)], "the originals did not move");
    let sel = a.selected_shapes();
    assert_eq!(sel.len(), 2);
    assert!(sel.iter().all(|i| *i != p && *i != q), "the copies are selected");
    let copy_a = a.cur().shapes.iter().find(|s| sel.contains(&s.id) && s.text == "A").unwrap();
    assert_eq!(copy_a.center, pos2(200.0, 400.0));
    let new_line = a.cur().connectors.last().unwrap();
    assert!(sel.contains(&new_line.from.glued_shape().unwrap()) && sel.contains(&new_line.to.glued_shape().unwrap()), "the copied line joins the copies");
    assert_eq!(a.undo.len(), undo_before, "one undo step (made when the drag began) covers copy and move");
    a.do_undo();
    assert_eq!(a.cur().shapes.len(), 2);
    // Option held but no movement: nothing is copied and no undo step is left.
    a.selection = vec![Sel::Shape(p)];
    let before = a.undo.len();
    let mut d = begin_move(&mut a, pos2(200.0, 200.0), Some(p));
    if let Drag::Move { copy, .. } = &mut d {
        *copy = true;
    }
    a.drag = d;
    finish_drag(&mut a, pos2(200.0, 200.0), &view(), false, false);
    assert_eq!((a.cur().shapes.len(), a.undo.len()), (2, before));
}

#[test]
fn zoom_to_area_draws_a_box_and_zooms_to_it_and_a_tiny_box_does_nothing() {
    let mut a = app();
    a.canvas_rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(920.0, 620.0));
    a.zoom = 1.0;
    a.start_zoom_area();
    assert!(a.zoom_area_armed);
    // The next drag is the box (the pointer tool under it is not touched).
    let id = place(&mut a, 300.0, 300.0);
    a.selection.clear();
    a.drag = Drag::ZoomBox { start: pos2(250.0, 250.0) };
    finish_drag(&mut a, pos2(350.0, 330.0), &view(), false, false);
    assert!(a.zoom > 2.0, "zoomed in on a 100 by 80 box: {}", a.zoom);
    assert!(a.selection.is_empty() && a.cur().shape(id).is_some(), "nothing was selected or moved");
    // The middle of the box is the middle of the drawing area.
    let on_screen = a.pan + pos2(300.0, 290.0).to_vec2() * a.zoom;
    assert!((on_screen.x - 450.0).abs() < 1.0 && (on_screen.y - 300.0).abs() < 1.0, "{on_screen:?}");
    let z = a.zoom;
    a.drag = Drag::ZoomBox { start: pos2(250.0, 250.0) };
    finish_drag(&mut a, pos2(252.0, 251.0), &view(), false, false);
    assert_eq!(a.zoom, z, "a click is not a box");
}

#[test]
fn the_depends_on_pen_makes_every_line_dragged_a_needs_line_until_escape() {
    let mut a = app();
    let (web, db) = (place(&mut a, 100.0, 200.0), place(&mut a, 400.0, 200.0));
    let app_server = place(&mut a, 250.0, 400.0);
    for (id, n) in [(web, "web01"), (db, "db01"), (app_server, "app01")] {
        a.cur_mut().shape_mut(id).unwrap().text = n.into();
    }
    a.selection.clear();
    a.depends_on_line_tool();
    assert!(a.tool == Tool::Connector && a.draw_role.is_some(), "the pen is armed");
    // Two lines dragged: web01 to db01, app01 to db01. Both are Depends On lines, dashed, with an arrow at what is needed.
    for from in [web, app_server] {
        a.drag = Drag::NewConnector { from: End::Shape { shape: from }, start: a.cur().shape(from).unwrap().center, bends: Vec::new(), auto: false };
        finish_drag(&mut a, pos2(400.0, 200.0), &view(), false, false);
    }
    assert_eq!(a.cur().connectors.len(), 2);
    for c in &a.cur().connectors {
        assert!(c.data.iter().any(|d| d.label == crate::lineroles::FLOW_FIELD && d.value == crate::servers::DEPENDS_FLOW), "{:?}", c.data);
        assert_eq!((c.style.pattern, c.end_arrow), (LinePattern::Dash, ArrowHead::Filled));
        assert_eq!(c.to.glued_shape(), Some(db));
    }
    // The dependency map reads them: db01 failing stops both.
    let m = crate::servers::DepMap::build(&a.doc);
    let db_i = m.nodes.iter().position(|n| n.name == "db01").unwrap();
    assert_eq!(m.blast_radius(db_i).len(), 2);
    // Escape puts the ordinary pen back: the next line is plain.
    crate::servers::example_servers();
    a.draw_role = None;
    a.drag = Drag::NewConnector { from: End::Shape { shape: web }, start: a.cur().shape(web).unwrap().center, bends: Vec::new(), auto: false };
    finish_drag(&mut a, pos2(250.0, 400.0), &view(), false, false);
    assert!(a.cur().connectors.last().unwrap().data.is_empty(), "an ordinary line");
    // With a line selected the button gives it the role instead of arming the pen.
    let plain = a.cur().connectors.last().unwrap().id;
    a.selection = vec![Sel::Conn(plain)];
    a.tool = Tool::Pointer;
    a.depends_on_line_tool();
    assert!(a.draw_role.is_none() && a.cur().connector(plain).unwrap().data.iter().any(|d| d.value == crate::servers::DEPENDS_FLOW));
    // Clicking the button again while the pen is armed puts it down.
    a.selection.clear();
    a.depends_on_line_tool();
    a.depends_on_line_tool();
    assert!(a.draw_role.is_none() && a.tool == Tool::Pointer);
}

/// One random mouse action: a drag of some kind, started and finished the way the mouse code does it.
fn mouse_step(a: &mut App, rng: &mut crate::tests::random_edits::Rng) -> &'static str {
    let page = a.cur();
    let at = pos2(rng.range(-100.0, 1300.0), rng.range(-100.0, 900.0));
    let shape = (!page.shapes.is_empty()).then(|| page.shapes[rng.below(page.shapes.len())].id);
    let line = (!page.connectors.is_empty()).then(|| page.connectors[rng.below(page.connectors.len())].id);
    let center_of = |a: &App, id: u64| a.cur().shape(id).map(|s| s.center).unwrap_or_default();
    match rng.below(9) {
        0 | 1 => {
            // Drag a shape (or a few), sometimes with Option held so a copy is dragged.
            let Some(id) = shape else { return "nothing to drag" };
            a.selection = if rng.chance(30) { a.cur().shapes.iter().filter(|_| rng.chance(30)).map(|s| Sel::Shape(s.id)).collect() } else { vec![Sel::Shape(id)] };
            if !a.selected_shapes().contains(&id) {
                a.selection.push(Sel::Shape(id));
            }
            let mut d = begin_move(a, center_of(a, id), Some(id));
            if let Drag::Move { copy, .. } = &mut d {
                *copy = rng.chance(40);
            }
            a.drag = d;
            for _ in 0..1 + rng.below(3) {
                update_drag(a, at, &view(), rng.chance(20), rng.chance(20));
            }
            finish_drag(a, at, &view(), false, false);
            a.drag = Drag::None;
            "drag shapes"
        }
        2 => {
            // Resize one shape by a handle (a lane's neighbors follow it).
            let Some(id) = shape else { return "nothing to resize" };
            let orig = a.cur().shape(id).unwrap().clone();
            let lanes = if orig.kind == ShapeKind::Swimlane && orig.angle == 0.0 { a.cur().shapes.iter().filter(|s| s.kind == ShapeKind::Swimlane && s.id != id && s.angle == 0.0 && !s.lock.size && !s.lock.pos).map(|s| (s.id, s.bounds())).collect() } else { Vec::new() };
            a.selection = vec![Sel::Shape(id)];
            a.drag = Drag::Resize { id, handle: rng.below(8), orig, lanes };
            for _ in 0..1 + rng.below(3) {
                update_drag(a, at, &view(), rng.chance(30), rng.chance(20));
            }
            finish_drag(a, at, &view(), false, false);
            a.drag = Drag::None;
            "resize"
        }
        3 => {
            // A new line from a shape, dropped on a shape, a line or the open page.
            let Some(id) = shape else { return "no shape" };
            let from = if rng.chance(30) { End::Free(at) } else { End::Shape { shape: id } };
            a.draw_role = rng.chance(30).then_some(crate::lineroles::Role::DependsOn);
            a.tool = Tool::Connector;
            a.drag = Drag::NewConnector { from, start: center_of(a, id), bends: Vec::new(), auto: false };
            let drop = if let (Some(l), true) = (line, rng.chance(50)) { crate::model::polyline_at(&a.cur().connector_path(a.cur().connector(l).unwrap()), rng.range(0.0, 1.0)) } else { at };
            finish_drag(a, drop, &view(), false, false);
            a.drag = Drag::None;
            a.draw_role = None;
            a.tool = Tool::Pointer;
            "new line"
        }
        4 => {
            // Drag the end of an existing line somewhere, including onto another line.
            let Some(id) = line else { return "no line" };
            a.drag = Drag::ConnEnd { id, end_is_to: rng.chance(50) };
            let drop = if let (Some(l), true) = (page_line_other(a, id, rng), rng.chance(50)) { crate::model::polyline_at(&a.cur().connector_path(a.cur().connector(l).unwrap()), rng.range(0.0, 1.0)) } else { at };
            finish_drag(a, drop, &view(), false, false);
            a.drag = Drag::None;
            "move a line end"
        }
        5 => {
            // Pull a guide line out of the ruler, move it, maybe put it back on the ruler.
            a.canvas_rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(1300.0, 900.0));
            if a.cur().ruler_guides.len() < 10 {
                a.cur_mut().ruler_guides.push(crate::rulerguides::RulerGuide { vertical: rng.chance(50), pos: 0.0 });
            }
            let idx = a.cur().ruler_guides.len() - 1;
            a.drag = Drag::Guide { idx };
            update_drag(a, at, &view(), false, false);
            finish_drag(a, if rng.chance(30) { pos2(5.0, 5.0) } else { at }, &view(), false, false);
            a.drag = Drag::None;
            "guide line"
        }
        6 => {
            // Slide a line's label.
            let Some(id) = line else { return "no line" };
            a.cur_mut().connectors.iter_mut().filter(|c| c.id == id).for_each(|c| c.text = "label".into());
            a.drag = Drag::Label { id };
            update_drag(a, at, &view(), false, false);
            finish_drag(a, at, &view(), false, false);
            a.drag = Drag::None;
            "slide a label"
        }
        7 => {
            // Scale or turn the selection as a block, through the real drag path.
            a.selection = a.cur().shapes.iter().filter(|_| rng.chance(40)).map(|s| Sel::Shape(s.id)).collect();
            let handle = if rng.chance(30) { None } else { Some(rng.below(8)) };
            a.drag = a.begin_block(handle, at);
            update_drag(a, at + vec2(rng.range(-300.0, 300.0), rng.range(-300.0, 300.0)), &view(), rng.chance(30), false);
            finish_drag(a, at, &view(), false, false);
            a.drag = Drag::None;
            "block drag"
        }
        _ => {
            // A zoom box, and a plain click-select.
            a.canvas_rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(1300.0, 900.0));
            a.drag = Drag::ZoomBox { start: at };
            finish_drag(a, at + vec2(rng.range(-200.0, 400.0), rng.range(-200.0, 400.0)), &view(), false, false);
            a.drag = Drag::None;
            if let Some(id) = shape {
                a.click_select(id, rng.chance(30));
            }
            a.select_underneath(at);
            "zoom box and click"
        }
    }
}

fn page_line_other(a: &App, not: u64, rng: &mut crate::tests::random_edits::Rng) -> Option<u64> {
    let others: Vec<u64> = a.cur().connectors.iter().map(|c| c.id).filter(|i| *i != not).collect();
    (!others.is_empty()).then(|| others[rng.below(others.len())])
}

#[test]
fn random_mouse_drags_mixed_with_other_edits_never_break_the_drawing() {
    use crate::tests::random_edits::{Rng, damage, export_everything, step};
    let mut seen: std::collections::BTreeMap<&str, usize> = Default::default();
    for seed in 1..=5u64 {
        let mut rng = Rng(seed * 7_919 + 88172645463325252);
        let mut a = crate::tests::random_edits::app();
        a.cur_mut().no_smart_routing = true;
        a.snap = false;
        for n in 0..300 {
            let what = if rng.chance(55) { mouse_step(&mut a, &mut rng) } else { step(&mut a, &mut rng) };
            *seen.entry(what).or_default() += 1;
            if let Some(bad) = damage(&a) {
                panic!("mouse seed {seed}, step {n} ({what}): {bad}");
            }
            if n % 70 == 69
                && let Err(e) = export_everything(&a, &format!("mouse_{seed}_{n}"))
            {
                panic!("mouse seed {seed}, step {n} ({what}): {e}");
            }
        }
    }
    // The run really did drag things about: every kind of mouse action happened many times.
    for kind in ["drag shapes", "resize", "new line", "move a line end", "guide line", "slide a label", "block drag", "zoom box and click"] {
        assert!(seen.get(kind).copied().unwrap_or(0) >= 20, "{kind} happened only {:?} times: {seen:?}", seen.get(kind));
    }
}

/// Two devices with one port each, a line between the ports; the first is the one dragged.
fn two_ported() -> (App, u64, u64) {
    let mut a = app();
    let mk = |a: &mut App, x: f32, y: f32| {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(200.0, 100.0);
        s.custom_points = vec![pos2(0.3, -0.5)];
        a.cur_mut().shapes.push(s);
        id
    };
    let (l, r) = (mk(&mut a, 200.0, 400.0), mk(&mut a, 800.0, 400.0));
    // The dragged one is narrower, so the shapes' own edges and middles do not happen to line up when the ports do.
    a.cur_mut().shape_mut(l).unwrap().size = vec2(160.0, 100.0);
    let id = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(id, End::Point { shape: l, idx: 4 }, End::Point { shape: r, idx: 4 }, Routing::RightAngle));
    (a, l, r)
}

fn start_move(a: &mut App, id: u64) {
    let c = a.cur().shape(id).unwrap().center;
    a.drag = Drag::Move { start: c, orig: vec![(id, c)], conn_orig: Vec::new(), wp_orig: Vec::new(), moved: false, primary: id, copy: false };
}

#[test]
fn a_joined_port_lines_up_exactly_with_the_port_it_goes_to_so_the_line_can_be_dead_straight() {
    let (mut a, l, r) = two_ported();
    // The port on the right device is at x = 800 + 0.3 * 200 = 860; the left one starts at 260. Dragged to within a few pixels of 860 - 60 + ...
    let target_x = 812.0; // the left device's centre that puts its port (0.3 * 160 right of the middle) at x = 860
    start_move(&mut a, l);
    let c0 = a.cur().shape(l).unwrap().center;
    update_drag(&mut a, c0 + vec2(target_x - c0.x - 4.0, 0.0), &view(), false, false);
    let ports = |a: &App| (a.cur().shape(l).unwrap().connection_points()[4], a.cur().shape(r).unwrap().connection_points()[4]);
    let (pl, pr) = ports(&a);
    assert_eq!(pl.x, pr.x, "held exactly in line: {pl:?} {pr:?}");
    assert!(a.guides.contains(&(true, pr.x)), "the red alignment line is drawn through the two ports: {:?}", a.guides);
    // Further away it moves freely, and with ⌘ held it never snaps.
    start_move(&mut a, l);
    update_drag(&mut a, c0 + vec2(target_x - c0.x - 30.0, 0.0), &view(), false, false);
    assert!((ports(&a).0.x - ports(&a).1.x).abs() > 20.0);
    start_move(&mut a, l);
    a.free_move = true;
    update_drag(&mut a, c0 + vec2(target_x - c0.x - 4.0, 0.0), &view(), false, false);
    let (pl, pr) = ports(&a);
    assert!((pl.x - pr.x + 4.0).abs() < 0.01, "⌘: exactly where the pointer put it, 4 short: {pl:?} {pr:?}");
}

#[test]
fn free_movement_with_command_ignores_the_grid_and_the_alignment_guides() {
    let mut a = app();
    a.snap = true;
    let id = a.doc.alloc_id();
    a.cur_mut().shapes.push(Shape::new(id, ShapeKind::Switch, pos2(300.0, 300.0)));
    start_move(&mut a, id);
    a.free_move = true;
    update_drag(&mut a, pos2(300.0 + 3.0, 300.0 + 1.0), &view(), false, false);
    assert_eq!(a.cur().shape(id).unwrap().center, pos2(303.0, 301.0));
    start_move(&mut a, id);
    a.free_move = false;
    update_drag(&mut a, pos2(303.0, 301.0), &view(), false, false);
    assert_ne!(a.cur().shape(id).unwrap().center, pos2(303.0, 301.0), "without ⌘ the grid takes over");
}

#[test]
fn a_line_drawn_from_one_of_your_ports_to_another_is_a_port_link_with_small_dots() {
    let (mut a, l, r) = two_ported();
    let page = a.cur();
    assert!(crate::ops::is_port_link(page, &End::Point { shape: l, idx: 4 }, &End::Point { shape: r, idx: 4 }));
    assert!(!crate::ops::is_port_link(page, &End::Point { shape: l, idx: 4 }, &End::Shape { shape: r }), "to a whole device it keeps its arrow");
    assert!(!crate::ops::is_port_link(page, &End::Point { shape: l, idx: 1 }, &End::Point { shape: r, idx: 3 }), "the four sides are not ports");
    assert!(!crate::ops::is_port_link(page, &End::Point { shape: l, idx: 4 }, &End::Point { shape: l, idx: 4 }));
    let id = a.cur().connectors[0].id;
    let c = a.cur_mut().connectors.iter_mut().find(|c| c.id == id).unwrap();
    crate::ops::apply_port_link_look(c);
    assert_eq!((c.routing, c.start_arrow, c.end_arrow, c.arrow_size), (Routing::RightAngle, ArrowHead::Dot, ArrowHead::Dot, 0), "the route stays as drawn");
}

#[test]
fn centring_one_shape_on_another_shows_the_red_line_through_both_middles() {
    for grid in [false, true] {
        let mut a = app();
        a.snap = grid;
        let mk = |a: &mut App, x: f32, y: f32| {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
            s.size = vec2(200.0, 100.0);
            a.cur_mut().shapes.push(s);
            id
        };
        let (fixed, moving) = (mk(&mut a, 300.0, 300.0), mk(&mut a, 700.0, 600.0));
        let _ = fixed;
        start_move(&mut a, moving);
        // Dragged to 3 pixels left of being exactly under the fixed shape's middle.
        update_drag(&mut a, pos2(303.0, 600.0), &view(), false, false);
        assert_eq!(a.cur().shape(moving).unwrap().center.x, 300.0, "centred (grid {grid})");
        assert!(a.guides.contains(&(true, 300.0)), "the vertical red line through both middles (grid {grid}): {:?}", a.guides);
        // And across: the middles level, one to the side.
        start_move(&mut a, moving);
        update_drag(&mut a, pos2(700.0, 297.0), &view(), false, false);
        assert_eq!(a.cur().shape(moving).unwrap().center.y, 300.0);
        assert!(a.guides.contains(&(false, 300.0)), "the horizontal red line (grid {grid}): {:?}", a.guides);
    }
}

#[test]
fn a_narrower_shape_centred_under_a_wider_one_shows_the_middle_line_and_a_level_edge_shows_its_own() {
    let mut a = app();
    let mk = |a: &mut App, x: f32, y: f32, w: f32| {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(w, 100.0);
        a.cur_mut().shapes.push(s);
        id
    };
    let (_wide, narrow) = (mk(&mut a, 300.0, 300.0, 300.0), mk(&mut a, 800.0, 600.0, 100.0));
    start_move(&mut a, narrow);
    update_drag(&mut a, pos2(304.0, 600.0), &view(), false, false);
    assert_eq!(a.cur().shape(narrow).unwrap().center.x, 300.0);
    assert_eq!(a.guides.iter().filter(|g| g.0).map(|g| g.1).collect::<Vec<_>>(), [300.0], "just the middle line: {:?}", a.guides);
}

#[test]
fn a_shape_set_to_sit_in_front_of_the_lines_is_drawn_after_them_in_the_exports() {
    let (mut a, s1, _s2, line) = two_boxes_and_a_free_line();
    a.cur_mut().connectors.clear();
    let l = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(l, End::Free(pos2(100.0, 500.0)), End::Free(pos2(900.0, 500.0)), Routing::Straight));
    let _ = line;
    let oval = a.doc.alloc_id();
    let mut o = Shape::new(oval, ShapeKind::Ellipse, pos2(500.0, 500.0));
    o.size = vec2(120.0, 60.0);
    o.style.no_fill = true;
    a.cur_mut().shapes.push(o);
    let order = |a: &App| {
        let svg = crate::export::page_to_svg(a.cur(), &Default::default());
        let oval_at = svg.find("<ellipse").or_else(|| svg.find("<polygon points=\"4")).or_else(|| svg.find("<polygon")).unwrap_or(usize::MAX);
        let line_at = svg.find("<polyline").unwrap_or(0);
        (oval_at, line_at)
    };
    // The usual: the shape is drawn first, so the line goes over it.
    let (oval_at, line_at) = order(&a);
    assert!(oval_at < line_at, "behind the line");
    a.selection = vec![Sel::Shape(oval)];
    a.set_over_lines(true);
    assert!(a.cur().shape(oval).unwrap().over_lines);
    let _ = s1;
    // Now the last polygon of the page is the oval, after the line.
    let svg = crate::export::page_to_svg(a.cur(), &Default::default());
    let last_polygon = svg.rfind("<polygon").unwrap();
    let line_end = svg.find("<polyline").unwrap();
    assert!(last_polygon > line_end, "in front of the line");
    // One undo takes it back; and it is saved and kept by a copy.
    a.do_undo();
    assert!(!a.cur().shape(oval).unwrap().over_lines);
    a.selection = vec![Sel::Shape(oval)];
    a.set_over_lines(true);
    let json = serde_json::to_string(a.cur().shape(oval).unwrap()).unwrap();
    assert!(json.contains("over_lines"));
    a.copy_selection();
    assert!(a.clipboard.0[0].over_lines);
}

fn two_boxes_and_a_free_line() -> (App, u64, u64, u64) {
    let mut a = app();
    let mk = |a: &mut App, x: f32| {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 300.0));
        s.size = vec2(100.0, 60.0);
        a.cur_mut().shapes.push(s);
        id
    };
    let (s1, s2) = (mk(&mut a, 200.0), mk(&mut a, 500.0));
    let line = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(line, End::Free(pos2(700.0, 280.0)), End::Free(pos2(820.0, 280.0)), Routing::Straight));
    (a, s1, s2, line)
}

#[test]
fn a_line_selected_with_shapes_joins_their_group_follows_it_and_selecting_one_selects_all() {
    let (mut a, s1, s2, line) = two_boxes_and_a_free_line();
    a.selection = vec![Sel::Shape(s1), Sel::Shape(s2), Sel::Conn(line)];
    a.group();
    assert!(a.cur().connector(line).unwrap().group.is_some());
    assert_eq!(a.cur().connector(line).unwrap().group, a.cur().shape(s1).unwrap().group);
    // Clicking a shape of the group selects the line too, and clicking the line selects the shapes.
    a.select_shape(s1, false);
    assert!(a.selection.contains(&Sel::Conn(line)) && a.selection.contains(&Sel::Shape(s2)), "{:?}", a.selection);
    a.selection.clear();
    a.select_group_of_line(line);
    assert_eq!(a.selection.len(), 3, "{:?}", a.selection);
    // Moving the group moves the loose line with it.
    let start = a.cur().shape(s1).unwrap().center;
    a.drag = begin_move(&mut a, start, Some(s1));
    update_drag(&mut a, start + vec2(40.0, 25.0), &view(), false, false);
    let c = a.cur().connector(line).unwrap();
    assert_eq!((c.from, c.to), (End::Free(pos2(740.0, 305.0)), End::Free(pos2(860.0, 305.0))));
    // A copy of the group is a group of its own, line included.
    a.copy_selection();
    let before = a.cur().connectors.len();
    a.paste();
    assert_eq!(a.cur().connectors.len(), before + 1);
    let new_line = a.cur().connectors.last().unwrap();
    let new_group = new_line.group.expect("the copy is grouped");
    assert_ne!(Some(new_group), a.cur().connector(line).unwrap().group, "a new group, not the old one");
    assert_eq!(a.cur().shapes.iter().filter(|s| s.group == Some(new_group)).count(), 2);
    // Ungroup takes the line out too.
    a.selection = vec![Sel::Shape(s1)];
    a.add_group_lines();
    a.ungroup();
    assert_eq!(a.cur().connector(line).unwrap().group, None);
    assert_eq!(a.cur().shape(s1).unwrap().group, None);
}

#[test]
fn a_container_carries_the_loose_lines_inside_it_but_not_those_outside() {
    let (mut a, _s1, _s2, line) = two_boxes_and_a_free_line();
    let outside = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(outside, End::Free(pos2(100.0, 600.0)), End::Free(pos2(200.0, 600.0)), Routing::Straight));
    let cid = a.doc.alloc_id();
    let mut c = Shape::new(cid, ShapeKind::Container, pos2(500.0, 300.0));
    c.size = vec2(900.0, 200.0);
    a.cur_mut().shapes.insert(0, c);
    a.selection = vec![Sel::Shape(cid)];
    let start = pos2(500.0, 300.0);
    a.drag = begin_move(&mut a, start, Some(cid));
    update_drag(&mut a, start + vec2(30.0, 0.0), &view(), false, false);
    assert!(matches!(a.cur().connector(line).unwrap().from, End::Free(p) if (p.x - 730.0).abs() < 0.01), "the line inside moved with the container");
    assert!(matches!(a.cur().connector(outside).unwrap().from, End::Free(p) if (p.x - 100.0).abs() < 0.01), "the line outside stayed");
}

#[test]
fn grouping_a_stack_with_its_module_keeps_the_stack_a_group_of_its_own() {
    let mut a = app();
    let mk = |a: &mut App, x: f32, y: f32| {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(100.0, 40.0);
        a.cur_mut().shapes.push(s);
        id
    };
    let (u1, u2, module) = (mk(&mut a, 300.0, 300.0), mk(&mut a, 300.0, 345.0), mk(&mut a, 380.0, 300.0));
    // A stack: two units grouped.
    a.selection = vec![Sel::Shape(u1), Sel::Shape(u2)];
    a.group();
    let stack_group = a.cur().shape(u1).unwrap().group;
    assert!(stack_group.is_some() && a.cur().shape(u1).unwrap().outer_group.is_none());
    // Group the stack with the module: a group of groups.
    a.select_shape(u1, false);
    a.select_shape(module, true);
    assert_eq!(a.selected_shapes().len(), 3);
    a.group();
    assert_eq!(a.cur().shape(u1).unwrap().group, stack_group, "the stack is still its own group");
    let outer = a.cur().shape(module).unwrap().outer_group;
    assert!(outer.is_some() && a.cur().shape(u2).unwrap().outer_group == outer);
    assert_eq!(a.cur().shape(module).unwrap().group, None);
    // Clicking any one of them selects all three.
    a.selection.clear();
    a.select_shape(module, false);
    assert_eq!(a.selected_shapes().len(), 3);
    a.selection.clear();
    a.select_shape(u2, false);
    assert_eq!(a.selected_shapes().len(), 3);
    // A copy of the whole thing is a group of groups of its own.
    a.copy_selection();
    a.paste();
    let copies: Vec<&Shape> = a.cur().shapes.iter().filter(|s| s.id > module).collect();
    assert_eq!(copies.len(), 3);
    assert!(copies.iter().all(|s| s.outer_group.is_some() && s.outer_group != outer));
    assert_eq!(copies.iter().filter(|s| s.group.is_some()).count(), 2);
    assert_ne!(copies.iter().find_map(|s| s.group), stack_group);
    // Ungroup comes apart one level: the module is free again, the stack is still a stack.
    a.selection.clear();
    a.select_shape(u1, false);
    a.ungroup();
    assert!(a.cur().shape(u1).unwrap().outer_group.is_none() && a.cur().shape(module).unwrap().outer_group.is_none());
    assert_eq!(a.cur().shape(u1).unwrap().group, stack_group);
    a.selection.clear();
    a.select_shape(u1, false);
    assert_eq!(a.selected_shapes().len(), 2, "the stack alone");
    a.selection.clear();
    a.select_shape(module, false);
    assert_eq!(a.selected_shapes().len(), 1, "the module alone");
    // A second Ungroup takes the stack itself apart.
    a.selection.clear();
    a.select_shape(u1, false);
    a.ungroup();
    assert_eq!(a.cur().shape(u1).unwrap().group, None);
}

#[test]
fn dragging_a_port_channel_oval_slides_it_along_its_line_and_never_off_it() {
    let mut a = app();
    let mk = |a: &mut App, x: f32| {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 300.0));
        s.size = vec2(80.0, 60.0);
        a.cur_mut().shapes.push(s);
        id
    };
    let (l, r) = (mk(&mut a, 100.0), mk(&mut a, 700.0));
    let line = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(line, End::Shape { shape: l }, End::Shape { shape: r }, Routing::Straight));
    a.selection = vec![Sel::Conn(line)];
    a.make_port_channel(2, true);
    let oval = a.cur().shapes.iter().find(|s| s.bundle_of == Some(line)).unwrap().id;
    a.selection = vec![Sel::Shape(oval)];
    let start = a.cur().shape(oval).unwrap().center;
    a.drag = begin_move(&mut a, start, Some(oval));
    // Pulled right and a long way down: it slides right along the line and does not leave it.
    update_drag(&mut a, start + vec2(150.0, 90.0), &view(), false, false);
    let o = a.cur().shape(oval).unwrap();
    assert!(o.center.x > start.x + 100.0, "moved along the line: {:?}", o.center);
    assert!((o.center.y - 300.0).abs() < 12.0, "still on the line: {:?}", o.center);
    assert!(o.bundle_at.is_some_and(|f| f > 0.5));
}

#[test]
fn letting_go_of_a_port_channel_oval_does_not_cut_its_lines_in_two_inside_a_container_or_out() {
    let mut a = app();
    // A container with two lines glued to its bottom edge, 160 apart, running down to two ports of a device: the oval rings only the first line (the other is too far
    // away to be ringed with it), so it sits right on it.
    let cid = a.doc.alloc_id();
    let mut c = Shape::new(cid, ShapeKind::Container, pos2(500.0, 200.0));
    c.size = vec2(800.0, 300.0);
    a.cur_mut().shapes.push(c);
    let dev = a.doc.alloc_id();
    let mut d = Shape::new(dev, ShapeKind::Switch, pos2(500.0, 700.0));
    d.size = vec2(600.0, 60.0);
    d.custom_points = vec![pos2(-0.1, -0.5), pos2(0.1, -0.5)];
    a.cur_mut().shapes.push(d);
    let mut ids = Vec::new();
    for (fx, idx) in [(-0.1f32, 4usize), (0.1, 5)] {
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Edge { shape: cid, fx, fy: 0.5 }, End::Point { shape: dev, idx }, Routing::RightAngle));
        ids.push(id);
    }
    a.selection = ids.iter().map(|i| Sel::Conn(*i)).collect();
    a.bundle_selected_lines();
    let lead = ids[0];
    let lines = a.cur().connectors.len();
    let oval = a.cur().shapes.iter().find(|s| s.bundle_of == Some(lead)).expect("an oval").id;
    a.selection = vec![Sel::Shape(oval)];
    let start = a.cur().shape(oval).unwrap().center;
    let container_before = a.cur().shape(cid).unwrap().bounds();
    a.drag = begin_move(&mut a, start, Some(oval));
    // Dragged down, out of the container along the line.
    for step in 1..=14 {
        update_drag(&mut a, start + vec2(0.0, 12.0 * step as f32), &view(), false, false);
    }
    let there = a.cur().shape(oval).unwrap().center;
    assert!(there.y > 400.0, "it followed the line out of the container: {there:?}");
    finish_drag(&mut a, there, &view(), false, false);
    assert_eq!(a.cur().connectors.len(), lines, "no line was cut");
    assert!(a.cur().connectors.iter().all(|c| c.from.glued_shape() != Some(oval) && c.to.glued_shape() != Some(oval)), "nothing is glued to the oval");
    assert_eq!(a.cur().shape(cid).unwrap().bounds(), container_before, "the container did not stretch");
    // The picture is steady: asking again and again gives the same place and the same lines.
    let (c1, s1) = (a.cur().shape(oval).unwrap().center, a.cur().shape(oval).unwrap().size);
    let paths: Vec<Vec<Pos2>> = ids.iter().map(|i| a.cur().connector_path(a.cur().connector(*i).unwrap())).collect();
    for _ in 0..5 {
        a.refresh_bundle_ovals();
    }
    assert_eq!((a.cur().shape(oval).unwrap().center, a.cur().shape(oval).unwrap().size), (c1, s1));
    assert_eq!(ids.iter().map(|i| a.cur().connector_path(a.cur().connector(*i).unwrap())).collect::<Vec<_>>(), paths);
}

/// No stretch of the line turns back over an earlier stretch of the same line.
fn line_doubles_back(path: &[Pos2]) -> bool {
    let segs: Vec<(Pos2, Pos2)> = path.windows(2).map(|w| (w[0], w[1])).collect();
    for (i, (a0, a1)) in segs.iter().enumerate() {
        for (b0, b1) in &segs[i + 1..] {
            let flat = (a0.y - a1.y).abs() < 0.5 && (b0.y - b1.y).abs() < 0.5 && (a0.y - b0.y).abs() < 0.5;
            let tall = (a0.x - a1.x).abs() < 0.5 && (b0.x - b1.x).abs() < 0.5 && (a0.x - b0.x).abs() < 0.5;
            let (da, db) = if flat { (a1.x - a0.x, b1.x - b0.x) } else if tall { (a1.y - a0.y, b1.y - b0.y) } else { continue };
            let (lo, hi) = if flat { ((a0.x.min(a1.x)).max(b0.x.min(b1.x)), (a0.x.max(a1.x)).min(b0.x.max(b1.x))) } else { ((a0.y.min(a1.y)).max(b0.y.min(b1.y)), (a0.y.max(a1.y)).min(b0.y.max(b1.y))) };
            if da * db < 0.0 && hi - lo > 1.0 {
                return true;
            }
        }
    }
    false
}

#[test]
fn moving_a_device_of_a_laned_drawing_past_where_its_line_bends_does_not_fold_the_line_back() {
    let mut a = app();
    let mut t = String::from("Core#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\n");
    for k in 1..=8 {
        t.push_str(&format!("acc-{k}.lan  Gig 1/0/{k}  150  S I  C9200  Gi1/0/48\n"));
    }
    let topo = crate::topology::parse(&t, "");
    crate::topology::build_page_opts(&mut a.doc, 0, &topo, Routing::RightAngle, &[], crate::topology::Include::default());
    assert!(a.cur().connectors.iter().all(|c| c.waypoints.len() == 3), "a laned drawing");
    let id = a.cur().shapes.iter().find(|s| s.text == "acc-5").unwrap().id;
    let c0 = a.cur().connectors.iter().find(|c| c.to.glued_shape() == Some(id) || c.from.glued_shape() == Some(id)).unwrap().id;
    assert!(!line_doubles_back(&a.cur().connector_path(a.cur().connector(c0).unwrap())));
    a.selection = vec![Sel::Shape(id)];
    let start = a.cur().shape(id).unwrap().center;
    a.drag = begin_move(&mut a, start, Some(id));
    // Left, past the gap the line came down, then right, past it the other way, then down and up.
    for delta in [vec2(-260.0, 0.0), vec2(260.0, 0.0), vec2(-40.0, 120.0), vec2(0.0, -90.0), vec2(300.0, 30.0)] {
        update_drag(&mut a, start + delta, &view(), false, true);
        let c = a.cur().connector(c0).unwrap();
        let path = a.cur().connector_path(c);
        assert!(!line_doubles_back(&path), "the line folds back after moving by {delta:?}: {path:?}");
        // It still ends on the device it belongs to.
        let s = a.cur().shape(id).unwrap();
        assert!(s.nearest_edge(*path.last().unwrap()).1 < 3.0 || s.nearest_edge(path[0]).1 < 3.0);
    }
}

#[test]
fn making_a_device_very_short_does_not_fold_its_line_back_either() {
    let mut a = app();
    let mut t = String::from("Core#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\n");
    for k in 1..=8 {
        t.push_str(&format!("acc-{k}.lan  Gig 1/0/{k}  150  S I  C9200  Gi1/0/48\nacc-{k}.lan  Gig 1/1/{k}  150  S I  C9200  Gi1/0/47\n"));
    }
    let topo = crate::topology::parse(&t, "");
    crate::topology::build_page_opts(&mut a.doc, 0, &topo, Routing::RightAngle, &[], crate::topology::Include::default());
    for name in ["acc-3", "acc-6"] {
        let id = a.cur().shapes.iter().find(|s| s.text == name).unwrap().id;
        for height in [60.0, 20.0, 6.0, 1.0] {
            for width in [100.0, 20.0, 4.0] {
                let page = a.cur_mut();
                let s = page.shape_mut(id).unwrap();
                let old = s.size;
                s.size = vec2(width, height);
                for c in page.connectors.iter().filter(|c| c.to.glued_shape() == Some(id) || c.from.glued_shape() == Some(id)) {
                    let path = page.connector_path(c);
                    assert!(!line_doubles_back(&path), "{name} made {width} x {height}: {path:?}");
                }
                page.shape_mut(id).unwrap().size = old;
            }
        }
    }
}
