// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
use super::*;

fn two_switches(app: &mut App, routing: Routing) -> (u64, u64, u64) {
    let mk = |app: &mut App, x: f32, y: f32| {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(80.0, 40.0);
        app.cur_mut().shapes.push(s);
        id
    };
    let (a, b) = (mk(app, 100.0, 100.0), mk(app, 500.0, 300.0));
    let id = app.doc.alloc_id();
    let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, routing);
    c.end_arrow = ArrowHead::None;
    app.cur_mut().connectors.push(c);
    (a, b, id)
}

fn app() -> App {
    let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    app
}

fn orthogonal(path: &[Pos2]) -> bool {
    path.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.6 || (w[0].y - w[1].y).abs() < 0.6)
}

#[test]
fn a_line_with_bends_keeps_square_corners_and_matches_the_automatic_route_when_untouched() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::RightAngle);
    let page = app.cur().clone();
    let auto = page.connector_path(page.connector(id).unwrap());
    // Storing the automatic route's own corners as the line's bends changes nothing.
    let mut with = page.clone();
    with.connectors[0].waypoints = page.bend_points(page.connector(id).unwrap());
    assert!(!with.connectors[0].waypoints.is_empty());
    assert_eq!(with.connector_path(&with.connectors[0]), auto);
    assert!(orthogonal(&auto));
}

fn no_backtrack(path: &[Pos2]) -> bool {
    path.windows(3).all(|w| {
        let (d1, d2) = (w[1] - w[0], w[2] - w[1]);
        !(d1.dot(d2) < -0.01 && (d1.x * d2.y - d1.y * d2.x).abs() < 0.01)
    })
}

fn ends_of(page: &Page, id: u64) -> (Pos2, Pos2) {
    let ((a, _), (b, _)) = page.connector_ends(page.connector(id).unwrap());
    (a, b)
}

fn with_bends(page: &Page, bends: Vec<Pos2>) -> Vec<Pos2> {
    let mut p2 = page.clone();
    p2.connectors[0].waypoints = bends;
    p2.connector_path(&p2.connectors[0])
}

#[test]
fn every_stretch_including_the_ones_at_the_devices_can_be_pushed_sideways_without_folding_back() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::RightAngle);
    let page = app.cur().clone();
    let (a, b) = ends_of(&page, id);
    let bends = page.bend_points(page.connector(id).unwrap());
    // The automatic route is across, down, across: three stretches, all with a handle.
    let segs: Vec<Handle> = page.reshape_handles(id).into_iter().filter_map(|(_, h)| if matches!(h, Handle::Segment(_)) { Some(h) } else { None }).collect();
    assert_eq!(segs.len(), 3, "{segs:?}");
    for h in segs {
        for d in [vec2(0.0, -50.0), vec2(0.0, 70.0), vec2(-40.0, 0.0), vec2(60.0, 0.0), vec2(0.0, 0.0)] {
            let moved = reshape(Routing::RightAngle, (a, b), &bends, h, d, false, 0.0);
            let path = with_bends(&page, moved);
            assert!(orthogonal(&path), "{h:?} {d:?}: {path:?}");
            assert!(no_backtrack(&path), "{h:?} {d:?} doubles back: {path:?}");
            assert!(path[0].distance(a) < 0.01 && path.last().unwrap().distance(b) < 0.01, "ends stay on the devices: {path:?}");
        }
    }
    // Pushing the first across-stretch down by 40 really changes how the line runs across: it
    // leaves the device level, jogs down beside it and runs across at the new height.
    let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(0), vec2(0.0, 40.0), false, 0.0);
    let path = with_bends(&page, moved);
    assert!(path.windows(2).any(|w| (w[0].y - w[1].y).abs() < 0.01 && (w[0].y - (a.y + 40.0)).abs() < 0.01 && (w[0].x - w[1].x).abs() > 50.0), "{path:?}");
    assert!((path[1].y - a.y).abs() < 0.01 && path[1].x < a.x + 30.0, "leaves the device level first: {path:?}");
    // The last across-stretch, pushed up, arrives level too.
    let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(2), vec2(0.0, -40.0), false, 0.0);
    let path = with_bends(&page, moved);
    let n = path.len();
    assert!((path[n - 2].y - b.y).abs() < 0.01 && (b.x - path[n - 2].x).abs() < 30.0, "arrives level: {path:?}");
    assert!(path.iter().any(|p| (p.y - (b.y - 40.0)).abs() < 0.01));
    // The middle stretch still moves sideways only.
    let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(1), vec2(60.0, 40.0), false, 0.0);
    assert_eq!((moved[0].y, moved[1].y), (bends[0].y, bends[1].y));
    assert!((moved[0].x - bends[0].x - 60.0).abs() < 0.01);
}

#[test]
fn dragging_a_corner_up_or_down_makes_a_jog_at_the_device_instead_of_looping_back() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::RightAngle);
    let page = app.cur().clone();
    let (a, b) = ends_of(&page, id);
    let bends = page.bend_points(page.connector(id).unwrap());
    for k in 0..bends.len() {
        for d in [vec2(0.0, -60.0), vec2(0.0, 60.0), vec2(0.0, 150.0), vec2(80.0, -45.0), vec2(-90.0, 30.0)] {
            let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Vertex(k), d, false, 0.0);
            let path = with_bends(&page, moved);
            assert!(orthogonal(&path), "corner {k} by {d:?}: {path:?}");
            assert!(no_backtrack(&path), "corner {k} by {d:?} doubles back: {path:?}");
            assert!(path[0].distance(a) < 0.01 && path.last().unwrap().distance(b) < 0.01);
        }
    }
    // The case from real use: the corner at the far end moved straight up. The line comes down level into the device.
    let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Vertex(1), vec2(0.0, -50.0), false, 0.0);
    let path = with_bends(&page, moved);
    let n = path.len();
    assert!((path[n - 2].y - b.y).abs() < 0.01, "{path:?}");
    assert!(path.iter().any(|p| (p.y - (bends[1].y - 50.0)).abs() < 0.01));
    // A straight line can be given a jog too.
    let mut app2 = self::app();
    let mk = |app: &mut App, x: f32, y: f32| {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(80.0, 40.0);
        app.cur_mut().shapes.push(s);
        id
    };
    let (p, q) = (mk(&mut app2, 100.0, 200.0), mk(&mut app2, 500.0, 200.0));
    let cid = app2.doc.alloc_id();
    app2.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: p }, End::Shape { shape: q }, Routing::RightAngle));
    let page2 = app2.cur().clone();
    let (a2, b2) = ends_of(&page2, cid);
    let hs: Vec<Handle> = page2.reshape_handles(cid).into_iter().map(|h| h.1).collect();
    assert_eq!(hs, vec![Handle::Segment(0)], "a straight line has one stretch to push");
    let moved = reshape(Routing::RightAngle, (a2, b2), &[], Handle::Segment(0), vec2(0.0, 50.0), false, 0.0);
    let path = with_bends(&page2, moved);
    assert!(orthogonal(&path) && no_backtrack(&path) && path.iter().any(|p| (p.y - 250.0).abs() < 0.01), "{path:?}");
}

#[test]
fn moving_a_device_keeps_the_route_square_and_bends_stay_put() {
    let mut app = app();
    let (a, _, id) = two_switches(&mut app, Routing::RightAngle);
    let bends = app.cur().bend_points(app.cur().connector(id).unwrap());
    app.cur_mut().connectors[0].waypoints = bends.clone();
    app.cur_mut().shape_mut(a).unwrap().center += vec2(37.0, 53.0);
    let page = app.cur();
    let path = page.connector_path(page.connector(id).unwrap());
    assert!(orthogonal(&path), "{path:?}");
    // The bends stay put, except one the device moved away from, which would make the line go out and straight back over itself.
    let kept = bends.iter().filter(|b| path.iter().any(|q| q.distance(**b) < 0.6)).count();
    assert!(kept + 1 >= bends.len() && kept >= 1, "{kept} of {bends:?} kept in {path:?}");
    assert!(no_backtrack(&path), "{path:?}");
}

#[test]
fn slanted_lines_get_new_bends_from_their_middle_and_follow_them() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::Straight);
    let page = app.cur().clone();
    let (_, h) = page.reshape_handles(id).into_iter().next().expect("a handle in the middle");
    assert!(matches!(h, Handle::Insert(0)));
    let mid = page.reshape_handles(id)[0].0;
    let (orig, resolved) = page.reshape_begin(id, h, mid).unwrap();
    assert_eq!((orig.len(), resolved), (1, Handle::Vertex(0)));
    let bent = reshape(Routing::Straight, ends_of(&page, id), &orig, resolved, vec2(0.0, -80.0), false, 0.0);
    let mut p2 = page;
    p2.connectors[0].waypoints = bent;
    let path = p2.connector_path(&p2.connectors[0]);
    assert_eq!(path.len(), 3);
    assert!((path[1].y - (mid.y - 80.0)).abs() < 0.01);
    // The handles then show the bend and two middles.
    assert_eq!(p2.reshape_handles(id).len(), 3);
}

#[test]
fn reset_and_bundles_and_pasting() {
    let mut app = app();
    let (a, b, lead) = two_switches(&mut app, Routing::RightAngle);
    // A second link in a bundle follows the first.
    let second = app.doc.alloc_id();
    let mut f = Connector::new(second, End::Shape { shape: a }, End::Shape { shape: b }, Routing::RightAngle);
    f.parallel = Some((lead, 8.0));
    app.cur_mut().connectors.push(f);
    assert_eq!(app.cur().reshape_lead(second), Some(lead));
    assert_eq!(app.cur().reshape_lead(lead), Some(lead));
    let before = app.cur().connector_path(app.cur().connector(second).unwrap());
    // Reshaping through the follower edits the lead; the follower travels with it.
    let bends = app.cur().bend_points(app.cur().connector(lead).unwrap());
    let ends = ends_of(app.cur(), lead);
    let moved = reshape(Routing::RightAngle, ends, &bends, Handle::Vertex(1), vec2(0.0, 70.0), false, 0.0);
    app.cur_mut().connectors[0].waypoints = moved;
    let after = app.cur().connector_path(app.cur().connector(second).unwrap());
    assert_ne!(before, after, "the second link follows the reshaped first link");
    assert!(app.cur().connector(second).unwrap().waypoints.is_empty());
    // Reset through the follower clears the lead.
    app.selection = vec![Sel::Conn(second)];
    assert!(app.selection_has_custom_path());
    app.reset_line_path();
    assert!(app.cur().connector(lead).unwrap().waypoints.is_empty());
    assert_eq!(app.cur().connector_path(app.cur().connector(second).unwrap()), before);
    // Nothing to reset the second time, and no undo step is wasted on it.
    let undo = app.undo.len();
    app.reset_line_path();
    assert_eq!(app.undo.len(), undo);
    // Pasting a copy moves its bends with it.
    app.cur_mut().connectors[0].waypoints = vec![pos2(300.0, 100.0), pos2(300.0, 300.0)];
    app.selection = vec![Sel::Shape(a), Sel::Shape(b), Sel::Conn(lead)];
    app.copy_selection();
    app.paste_from_clipboard();
    let pasted = app.cur().connectors.iter().filter(|c| c.id != lead && c.id != second && !c.waypoints.is_empty()).count();
    assert_eq!(pasted, 1);
    let c = app.cur().connectors.iter().find(|c| c.id != lead && c.id != second && !c.waypoints.is_empty()).unwrap();
    assert!(c.waypoints[0].x > 300.0 && c.waypoints[0].y > 100.0, "{:?}", c.waypoints);
}

#[test]
fn odd_bends_never_crash_and_a_changed_line_style_starts_over() {
    let a = pos2(0.0, 0.0);
    let b = pos2(100.0, 100.0);
    for routing in [Routing::RightAngle, Routing::Straight, Routing::Curved] {
        for bends in [vec![], vec![pos2(f32::NAN, 5.0)], vec![pos2(a.x, a.y)], vec![pos2(1e9, -1e9), pos2(-1e9, 1e9)], vec![b; 4]] {
            let p = custom_route(routing, a, vec2(1.0, 0.0), b, vec2(-1.0, 0.0), &bends);
            assert!(p.len() >= 2 && p.iter().all(|q| q.x.is_finite() && q.y.is_finite()), "{routing:?} {bends:?} {p:?}");
        }
    }
    // Handle indexes past the end are ignored.
    assert_eq!(reshape(Routing::RightAngle, (a, b), &[a], Handle::Segment(5), vec2(10.0, 10.0), false, 0.0), vec![a]);
    assert_eq!(reshape(Routing::Straight, (a, b), &[], Handle::Vertex(0), vec2(10.0, 10.0), true, 0.0), Vec::<Pos2>::new());
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::RightAngle);
    app.cur_mut().connectors[0].waypoints = vec![pos2(300.0, 100.0)];
    app.selection = vec![Sel::Conn(id)];
    app.set_routing(Routing::Straight);
    assert!(app.cur().connector(id).unwrap().waypoints.is_empty());
}

#[test]
fn hops_where_lines_cross_follow_a_reshaped_route() {
    let mut app = app();
    let (_, _, first) = two_switches(&mut app, Routing::RightAngle);
    // A second pair of devices whose line is pushed so that it crosses the first line's vertical run.
    let mk = |app: &mut App, x: f32, y: f32| {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(80.0, 40.0);
        app.cur_mut().shapes.push(s);
        id
    };
    let (c, d) = (mk(&mut app, 100.0, 380.0), mk(&mut app, 500.0, 60.0));
    let id = app.doc.alloc_id();
    let mut second = Connector::new(id, End::Shape { shape: c }, End::Shape { shape: d }, Routing::RightAngle);
    second.end_arrow = ArrowHead::None;
    app.cur_mut().connectors.push(second);
    let plain = app.cur().connector_paths().into_iter().find(|p| p.0 == id).unwrap().1;
    // Make the second line cross the first one's vertical stretch at x=300 with a horizontal run at y=250.
    let _ = first;
    app.cur_mut().connectors[1].waypoints = vec![pos2(130.0, 380.0 - 130.0), pos2(480.0, 380.0 - 130.0), pos2(480.0, 60.0 + 40.0)];
    let shaped = app.cur().connector_paths().into_iter().find(|p| p.0 == id).unwrap().1;
    let own = app.cur().connector_path(app.cur().connector(id).unwrap());
    assert_ne!(plain, shaped, "the new route is the one that is drawn");
    assert!(own.iter().any(|q| q.distance(pos2(480.0, 250.0)) < 0.6), "{own:?}");
    // Wherever it crosses the first line it hops (more points than the bare route), and without hops they match.
    app.cur_mut().no_line_jumps = true;
    let flat = app.cur().connector_paths().into_iter().find(|p| p.0 == id).unwrap().1;
    assert_eq!(flat, own);
    assert!(shaped.len() >= flat.len());
}

#[test]
fn a_very_small_step_in_a_dragged_line_snaps_straight_but_a_bigger_one_stays() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::RightAngle);
    let page = app.cur().clone();
    let (a, b) = ends_of(&page, id);
    let auto = page.connector_path(page.connector(id).unwrap());
    let bends = page.bend_points(page.connector(id).unwrap());
    let window = 6.0;
    // Pushing the first across-run down by 4 px would leave a tiny step beside the device: it snaps back to the auto route.
    let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(0), vec2(0.0, 4.0), false, window);
    assert_eq!(with_bends(&page, moved), auto, "a 4 px step is cut out");
    // Without the snap the step is there.
    let raw = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(0), vec2(0.0, 4.0), false, 0.0);
    assert!(with_bends(&page, raw).len() > auto.len());
    // 9 px is more than the window: a deliberate jog, kept.
    let kept = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(0), vec2(0.0, 9.0), false, window);
    let path = with_bends(&page, kept);
    assert!(path.len() > auto.len() && path.iter().any(|p| (p.y - (a.y + 9.0)).abs() < 0.01), "{path:?}");
    // Exactly at the edge of the window still snaps; just past it doesn't.
    let edge = with_bends(&page, reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(0), vec2(0.0, 6.0), false, window));
    let past = with_bends(&page, reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(0), vec2(0.0, 6.5), false, window));
    assert_eq!(edge, auto);
    assert!(past.len() > auto.len());
    // The same at the other end, and sideways for the middle run.
    let far = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(2), vec2(0.0, -3.0), false, window);
    assert_eq!(with_bends(&page, far), auto);
    // The middle run moved 5 px sideways leaves no step to cut (the devices' own levels are fixed): it just moves.
    let mid = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(1), vec2(5.0, 0.0), false, window);
    assert!(orthogonal(&with_bends(&page, mid)));
}

#[test]
fn corners_dragged_almost_in_line_snap_into_one_straight_run_and_real_offsets_between_devices_stay() {
    // A longer route: across, down, across, down, across. Pull the middle across-run to within 5 px of the first.
    let (a, b) = (pos2(100.0, 100.0), pos2(700.0, 400.0));
    let bends = vec![pos2(250.0, 100.0), pos2(250.0, 260.0), pos2(450.0, 260.0), pos2(450.0, 400.0)];
    let moved = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(2), vec2(0.0, -155.0), false, 6.0);
    // The step between the first and second run is 5 px: gone, so the line is across, down, across.
    let mut full = vec![a];
    full.extend(moved.iter().copied());
    full.push(b);
    assert!(full.windows(3).all(|w| {
        let (d1, d2) = (w[1] - w[0], w[2] - w[1]);
        (d1.x * d2.y - d1.y * d2.x).abs() > 0.5
    }), "no bend is left in the middle of a straight run: {full:?}");
    assert!(orthogonal(&full));
    // Two devices whose levels differ by 4 px: the step is real (neither end can move), so it stays.
    let (a, b) = (pos2(100.0, 100.0), pos2(500.0, 104.0));
    let bends = vec![pos2(300.0, 100.0), pos2(300.0, 104.0)];
    let kept = reshape(Routing::RightAngle, (a, b), &bends, Handle::Vertex(0), vec2(0.0, 0.0), false, 6.0);
    assert_eq!(kept, bends, "{kept:?}");
    // Odd input: zero window, huge window and NaN never crash.
    for w in [0.0, 1e9, f32::NAN, -5.0] {
        let _ = reshape(Routing::RightAngle, (a, b), &bends, Handle::Segment(1), vec2(3.0, 3.0), false, w);
    }
}

#[test]
fn grabbing_a_long_stretch_adds_a_bend_and_the_line_becomes_straight_through_its_bends() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::RightAngle);
    let page = app.cur().clone();
    let (a, b) = ends_of(&page, id);
    let corners = page.bend_points(page.connector(id).unwrap());
    // A long stretch grabbed away from its handle is a new bend, not a push.
    let grab = a.lerp(pos2(300.0, a.y), 0.3);
    let h = page.reshape_body_handle(id, grab, 6.0).expect("on the line");
    assert_eq!(h, Handle::Pull(0));
    let (orig, vertex) = page.reshape_begin(id, h, grab).unwrap();
    assert_eq!(orig.len(), corners.len() + 1, "the corners it had, plus one new bend");
    assert!(orig[0].distance(grab) < 0.01 && matches!(vertex, Handle::Vertex(0)));
    // The line is a Straight line through those points now; the new bend moves freely.
    let moved = reshape(Routing::Straight, (a, b), &orig, vertex, vec2(0.0, -60.0), false, 6.0);
    let mut p2 = page.clone();
    p2.connectors[0].routing = Routing::Straight;
    p2.connectors[0].waypoints = moved;
    let path = p2.connector_path(&p2.connectors[0]);
    assert_eq!(path.len(), corners.len() + 3, "a, the new bend, the old corners, b: {path:?}");
    assert!((path[1].y - (grab.y - 60.0)).abs() < 0.01 && (path[1].x - grab.x).abs() < 0.01);
    assert!(!orthogonal(&path), "straight stretches, not right angles: {path:?}");
    // The same on the vertical stretch and on a line with no corners at all.
    let (vo, vv) = page.reshape_begin(id, page.reshape_body_handle(id, pos2(300.0, 150.0), 6.0).unwrap(), pos2(300.0, 150.0)).unwrap();
    assert_eq!(vo.len(), corners.len() + 1);
    assert!(matches!(vv, Handle::Vertex(1)));
    let mut app2 = self::app();
    let mk = |app: &mut App, x: f32| {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 200.0));
        s.size = vec2(80.0, 40.0);
        app.cur_mut().shapes.push(s);
        id
    };
    let (p, q) = (mk(&mut app2, 100.0), mk(&mut app2, 600.0));
    let cid = app2.doc.alloc_id();
    app2.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: p }, End::Shape { shape: q }, Routing::RightAngle));
    let pg = app2.cur().clone();
    let g = pos2(350.0, 200.0);
    let (o2, _) = pg.reshape_begin(cid, pg.reshape_body_handle(cid, g, 6.0).unwrap(), g).unwrap();
    assert_eq!(o2.len(), 1, "a straight right-angle line gets its first bend");
    // Short stretches and curves still behave as before.
    assert!(page.reshape_handles(id).iter().find(|(_, hd)| matches!(hd, Handle::Segment(_))).is_some());
}

fn max_turn_degrees(path: &[Pos2]) -> f32 {
    path.windows(3)
        .filter(|w| w[0].distance(w[1]) > 1e-3 && w[1].distance(w[2]) > 1e-3)
        .map(|w| {
            let (d1, d2) = ((w[1] - w[0]).normalized(), (w[2] - w[1]).normalized());
            d1.dot(d2).clamp(-1.0, 1.0).acos().to_degrees()
        })
        .fold(0.0, f32::max)
}

#[test]
fn a_curved_line_stays_a_smooth_curve_through_the_bends_you_add() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::Curved);
    let page = app.cur().clone();
    let plain = page.connector_path(page.connector(id).unwrap());
    assert!(max_turn_degrees(&plain) < 20.0, "the starting curve is smooth");
    let (a, b) = ends_of(&page, id);
    // Add two points through the handle on the curve.
    let handle = page.reshape_handles(id).into_iter().find(|(_, h)| matches!(h, Handle::Insert(0))).expect("a handle on the curve");
    assert!(plain.iter().any(|p| p.distance(handle.0) < 2.0), "the handle sits on the curve: {:?}", handle.0);
    let (orig, vertex) = page.reshape_begin(id, handle.1, handle.0).unwrap();
    let bent = reshape(Routing::Curved, (a, b), &orig, vertex, vec2(30.0, -90.0), false, 6.0);
    let mut p2 = page.clone();
    p2.connectors[0].waypoints = bent.clone();
    let one = p2.connector_path(&p2.connectors[0]);
    assert!(max_turn_degrees(&one) < 25.0, "still smooth with a point added: {}", max_turn_degrees(&one));
    assert!(bent.iter().all(|w| one.iter().any(|p| p.distance(*w) < 0.5)), "it passes through the point");
    // A second and third point, placed to make an S: still a curve, not a zig-zag of straight lines.
    let mut more = bent;
    more.push(pos2(395.0, 235.0));
    more.push(pos2(425.0, 190.0));
    p2.connectors[0].waypoints = more.clone();
    let many = p2.connector_path(&p2.connectors[0]);
    assert_eq!(many.len(), (more.len() + 1) * CURVE_STEPS + 1);
    let mut corners = vec![a];
    corners.extend(more.iter().copied());
    corners.push(b);
    assert!(max_turn_degrees(&many) < 0.6 * max_turn_degrees(&corners), "curve {} vs straight stretches {}", max_turn_degrees(&many), max_turn_degrees(&corners));
    assert!(more.iter().all(|w| many.iter().any(|p| p.distance(*w) < 0.5)));
    // It still leaves and enters the devices the right way.
    assert!(many[0].distance(a) < 0.01 && many.last().unwrap().distance(b) < 0.01);
    let lead = (many[1] - many[0]).normalized();
    assert!(lead.dot(page.connector_ends(page.connector(id).unwrap()).0.1) > 0.8, "leaves along the device's side: {lead:?}");
    // A straight-line routing with bends still draws straight stretches, as before.
    let mut straight = page;
    straight.connectors[0].routing = Routing::Straight;
    straight.connectors[0].waypoints = more.clone();
    assert_eq!(straight.connector_path(&straight.connectors[0]).len(), more.len() + 2);
}

#[test]
fn grabbing_a_curve_anywhere_adds_a_point_there_and_odd_input_is_safe() {
    let mut app = app();
    let (_, _, id) = two_switches(&mut app, Routing::Curved);
    let page = app.cur().clone();
    let path = page.connector_path(page.connector(id).unwrap());
    let on = path[path.len() / 4];
    let h = page.reshape_body_handle(id, on, 6.0).expect("on the curve");
    assert!(matches!(h, Handle::Insert(0)));
    assert!(page.reshape_body_handle(id, pos2(10.0, 600.0), 6.0).is_none());
    let (orig, v) = page.reshape_begin(id, h, on).unwrap();
    assert!(orig.len() == 1 && orig[0].distance(on) < 0.01 && matches!(v, Handle::Vertex(0)));
    // With a point already there, a grab on the second half belongs to the second stretch.
    let mut p2 = page;
    p2.connectors[0].waypoints = vec![pos2(380.0, 150.0)];
    let path2 = p2.connector_path(&p2.connectors[0]);
    let late = path2[path2.len() - 4];
    assert!(matches!(p2.reshape_body_handle(id, late, 6.0), Some(Handle::Insert(1))));
    // Nothing breaks on NaN, duplicates or a huge number of points.
    let ((a, da), (b, db)) = p2.connector_ends(p2.connector(id).unwrap());
    for pts in [vec![], vec![pos2(f32::NAN, 1.0)], vec![a; 3], vec![pos2(1e9, -1e9); 2], (0..500).map(|i| pos2(i as f32, (i % 9) as f32)).collect()] {
        let r = custom_route(Routing::Curved, a, da, b, db, &pts);
        assert!(r.len() >= 2 && r.iter().all(|q| q.x.is_finite() && q.y.is_finite()));
        assert!(r.len() <= (crate::limits::MAX_BENDS + 1) * CURVE_STEPS + 1);
    }
}

#[test]
fn a_horizontal_line_hops_over_a_vertical_one_whichever_of_the_two_was_drawn_first() {
    let mut first = app();
    let free = |app: &mut App, from: Pos2, to: Pos2| {
        let id = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(id, End::Free(from), End::Free(to), Routing::Straight));
        id
    };
        // The long horizontal line first, then the vertical one across it.
    let h = free(&mut first, pos2(100.0, 300.0), pos2(500.0, 300.0));
    let v = free(&mut first, pos2(300.0, 200.0), pos2(300.0, 400.0));
    let paths = first.cur().connector_paths();
    let find = |id: u64| paths.iter().find(|p| p.0 == id).unwrap().1.clone();
    assert!(find(h).len() > 2 && find(h).iter().any(|p| p.y < 299.0), "the horizontal line hops although it was drawn first: {:?}", find(h));
    assert_eq!(find(v).len(), 2, "the vertical line stays straight");
    // Drawn the other way round it is the same.
    let mut app2 = app();
    let v2 = free(&mut app2, pos2(300.0, 200.0), pos2(300.0, 400.0));
    let h2 = free(&mut app2, pos2(100.0, 300.0), pos2(500.0, 300.0));
    let paths = app2.cur().connector_paths();
    assert!(paths.iter().find(|p| p.0 == h2).unwrap().1.iter().any(|p| p.y < 299.0));
    assert_eq!(paths.iter().find(|p| p.0 == v2).unwrap().1.len(), 2);
    // And with line jumps off nothing hops.
    app2.cur_mut().no_line_jumps = true;
    assert_eq!(app2.cur().connector_paths().iter().find(|p| p.0 == h2).unwrap().1.len(), 2);
}

#[test]
fn every_handle_of_every_layout_of_two_devices_can_be_dragged_any_way_without_folding_back() {
    // Devices side by side, stacked, diagonal in all four directions; each handle dragged in many directions.
    let spots = [(500.0, 300.0), (500.0, 100.0), (100.0, 400.0), (100.0, 40.0), (-300.0, 300.0), (-300.0, -200.0), (-300.0, 100.0), (130.0, 300.0)];
    let drags = [vec2(0.0, -50.0), vec2(0.0, 70.0), vec2(-40.0, 0.0), vec2(60.0, 0.0), vec2(300.0, 0.0), vec2(-300.0, 0.0), vec2(0.0, 300.0), vec2(0.0, -300.0), vec2(40.0, 40.0), vec2(-90.0, 70.0)];
    let mut bad = Vec::new();
    for (bx, by) in spots {
        let mut app = app();
        let mk = |app: &mut App, x: f32, y: f32| {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
            s.size = vec2(80.0, 40.0);
            app.cur_mut().shapes.push(s);
            id
        };
        let (p, q) = (mk(&mut app, 100.0, 100.0), mk(&mut app, bx, by));
        let id = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: p }, End::Shape { shape: q }, Routing::RightAngle));
        let page = app.cur().clone();
        let (a, b) = ends_of(&page, id);
        let bends = page.bend_points(page.connector(id).unwrap());
        for (_, h) in page.reshape_handles(id) {
            for d in drags {
                let moved = reshape(Routing::RightAngle, (a, b), &bends, h, d, false, 0.0);
                let path = with_bends(&page, moved.clone());
                if !orthogonal(&path) || !no_backtrack(&path) {
                    bad.push(format!("to ({bx},{by}) {h:?} {d:?}: auto {bends:?} -> {path:?}"));
                    continue;
                }
                // A second drag on the result (any stretch or corner of the new route) must stay sound too.
                let mut page2 = page.clone();
                page2.connectors[0].waypoints = moved.clone();
                for (_, h2) in page2.reshape_handles(id) {
                    for d2 in [vec2(0.0, -40.0), vec2(55.0, 0.0), vec2(-70.0, 0.0), vec2(0.0, 90.0)] {
                        let again = reshape(Routing::RightAngle, (a, b), &moved, h2, d2, false, 0.0);
                        let path2 = with_bends(&page, again);
                        if !orthogonal(&path2) || !no_backtrack(&path2) {
                            bad.push(format!("to ({bx},{by}) {h:?} {d:?} then {h2:?} {d2:?}: {moved:?} -> {path2:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} bad drags, first: {}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn devices_facing_each_other_across_a_small_gap_get_a_straight_line_not_a_fold() {
    for (bx, by) in [(100.0, 40.0), (100.0, 160.0), (200.0, 100.0), (0.0, 100.0)] {
        let mut app = app();
        let mk = |app: &mut App, x: f32, y: f32| {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
            s.size = vec2(80.0, 40.0);
            app.cur_mut().shapes.push(s);
            id
        };
        let (p, q) = (mk(&mut app, 100.0, 100.0), mk(&mut app, bx, by));
        let id = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: p }, End::Shape { shape: q }, Routing::RightAngle));
        let page = app.cur().clone();
        let path = page.connector_path(page.connector(id).unwrap());
        assert!(orthogonal(&path) && no_backtrack(&path), "({bx},{by}): {path:?}");
    }
}
