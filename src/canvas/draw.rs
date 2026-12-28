// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Painting on the canvas: the grid, selection handles, hover hints, the drag preview and the rulers.

use super::*;
use eframe::egui::epaint::PathShape;

/// Grid line colors (minor, major) for a page background: faint gray on a light page, and only a shade lighter than
/// the page on a dark one (the light-page grays would show up as bright white lines on a dark theme).
pub fn grid_colors(background: Color32) -> (Color32, Color32) {
    let luma = (0.299 * background.r() as f32 + 0.587 * background.g() as f32 + 0.114 * background.b() as f32) / 255.0;
    if luma < 0.45 {
        let toward_white = |t: f32| {
            let m = |c: u8| (c as f32 + (255.0 - c as f32) * t).round() as u8;
            Color32::from_rgb(m(background.r()), m(background.g()), m(background.b()))
        };
        (toward_white(0.05), toward_white(0.10))
    } else {
        (Color32::from_rgb(0xEC, 0xEF, 0xF3), Color32::from_rgb(0xD9, 0xDF, 0xE7))
    }
}

pub(super) fn draw_grid(painter: &Painter, view: &View, page_rect: Rect, page_size: Vec2, background: Color32, minor: f32) {
    let step_px = minor * view.zoom;
    let (minor_col, major_col) = grid_colors(background);
    let skip = if step_px < 5.0 { 4 } else { 1 };
    let nx = (page_size.x / minor) as i32;
    let ny = (page_size.y / minor) as i32;
    for i in (1..nx).filter(|i| i % skip == 0) {
        let x = page_rect.min.x + i as f32 * step_px;
        let col = if i % 4 == 0 { major_col } else { minor_col };
        painter.line_segment([pos2(x, page_rect.min.y), pos2(x, page_rect.max.y)], Stroke::new(1.0, col));
    }
    for i in (1..ny).filter(|i| i % skip == 0) {
        let y = page_rect.min.y + i as f32 * step_px;
        let col = if i % 4 == 0 { major_col } else { minor_col };
        painter.line_segment([pos2(page_rect.min.x, y), pos2(page_rect.max.x, y)], Stroke::new(1.0, col));
    }
}

pub(super) fn dashed_closed(painter: &Painter, pts: &[Pos2], stroke: Stroke) {
    let mut v = pts.to_vec();
    v.push(pts[0]);
    if crate::render::too_many_dashes(&v, 7.0) {
        painter.add(egui::epaint::PathShape::line(v, stroke));
        return;
    }
    painter.extend(egui::Shape::dashed_line(&v, stroke, 4.0, 3.0));
}

pub(super) fn draw_selection(app: &App, painter: &Painter, view: &View) {
    let page = app.cur();
    let ids = app.selected_shapes();
    let stroke = Stroke::new(1.0, SELECT);
    for id in &ids {
        if let Some(s) = page.shape(*id) {
            let r = s.local_rect();
            let pts: Vec<Pos2> = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].iter().map(|q| view.to_screen(s.to_page(*q))).collect();
            dashed_closed(painter, &pts, stroke);
        }
    }
    if ids.len() == 1 && app.selection.len() == 1 && app.tool == Tool::Pointer {
        if let Some(s) = page.shape(ids[0]) {
            let top = view.to_screen(rotate_handle_anchor(s));
            let rh = view.to_screen(rotate_handle(s, view.zoom));
            painter.line_segment([top, rh], Stroke::new(1.0, SELECT));
            painter.circle(rh, 5.0, Color32::WHITE, Stroke::new(1.5, SELECT));
            // The yellow diamond: drag it to change the shape's own shape (corner size, slant, depth of a point).
            if s.is_adjustable() && !s.lock.size {
                let c = view.to_screen(s.adjust_handle_pos());
                painter.add(PathShape::convex_polygon(vec![c + vec2(0.0, -6.0), c + vec2(6.0, 0.0), c + vec2(0.0, 6.0), c + vec2(-6.0, 0.0)], Color32::from_rgb(0xFF, 0xD5, 0x2E), Stroke::new(1.2, Color32::from_rgb(0x8A, 0x6D, 0x00))));
            }
            // Connection points of your own, as small green diamonds.
            for (i, cp) in s.connection_points().iter().enumerate().skip(4) {
                let c = view.to_screen(*cp);
                painter.add(PathShape::convex_polygon(vec![c + vec2(0.0, -5.0), c + vec2(5.0, 0.0), c + vec2(0.0, 5.0), c + vec2(-5.0, 0.0)], Color32::from_rgb(0x4C, 0xAF, 0x50), Stroke::new(1.0, Color32::WHITE)));
                // A named port shows its name just inside the shape, once there is room to read it.
                if let (Some(name), true) = (s.point_name(i), view.zoom >= 0.5) {
                    let inward = (s.center - *cp).normalized();
                    let at = c + vec2(inward.x, inward.y) * 12.0;
                    painter.text(at, egui::Align2::CENTER_CENTER, name, FontId::proportional(9.0), Color32::from_rgb(0x1B, 0x5E, 0x20));
                }
            }
            for h in handle_positions(s) {
                let c = view.to_screen(h);
                painter.rect(Rect::from_center_size(c, vec2(HANDLE * 2.0, HANDLE * 2.0)), 1.0, Color32::WHITE, Stroke::new(1.0, SELECT), egui::StrokeKind::Middle);
            }
        }
    } else if ids.len() > 1 {
        let mut b = Rect::NOTHING;
        for id in &ids {
            if let Some(s) = page.shape(*id) {
                b = b.union(s.bounds());
            }
        }
        let sb = view.rect_to_screen(b).expand(4.0);
        dashed_closed(painter, &[sb.left_top(), sb.right_top(), sb.right_bottom(), sb.left_bottom()], Stroke::new(1.0, Color32::from_rgb(0x88, 0x99, 0xAA)));
        // Handles on the box around the whole selection: drag one to scale everything together, the round one to turn it.
        if app.tool == Tool::Pointer && !matches!(app.drag, Drag::Move { .. }) {
            for h in crate::blockselect::handle_points(b) {
                let c = view.to_screen(h);
                painter.rect(Rect::from_center_size(c, vec2(HANDLE * 2.0, HANDLE * 2.0)), 1.0, Color32::WHITE, Stroke::new(1.0, SELECT), egui::StrokeKind::Middle);
            }
            let rh = view.to_screen(crate::blockselect::rotate_point(b, view.zoom));
            painter.line_segment([view.to_screen(pos2(b.max.x, b.min.y)), rh], Stroke::new(1.0, SELECT));
            painter.circle(rh, 5.0, Color32::WHITE, Stroke::new(1.5, SELECT));
        }
    }
    if let ([cid], Tool::Pointer) = (&app.selected_conns()[..], app.tool)
        && let Some(lead) = page.reshape_lead(*cid) {
            let blue = Color32::from_rgb(0x2B, 0x7C, 0xE0);
            for (pos, h) in page.reshape_handles(lead) {
                let at = view.to_screen(pos);
                match h {
                    crate::reshape::Handle::Vertex(_) => {
                        painter.rect(Rect::from_center_size(at, vec2(8.0, 8.0)), 1.0, Color32::WHITE, Stroke::new(1.5, blue), egui::StrokeKind::Middle);
                    }
                    _ => {
                        painter.circle(at, 4.0, Color32::from_rgba_unmultiplied(0x2B, 0x7C, 0xE0, 110), Stroke::new(1.0, blue));
                    }
                }
            }
        }
    for cid in app.selected_conns() {
        if let Some(c) = page.connector(cid) {
            let ((a, _), (b, _)) = page.connector_ends(c);
            for (pt, end) in [(a, c.from), (b, c.to)] {
                let glued = !matches!(end, End::Free(_));
                let fill = if glued { Color32::from_rgb(0x4C, 0xAF, 0x50) } else { Color32::WHITE };
                painter.rect(Rect::from_center_size(view.to_screen(pt), vec2(9.0, 9.0)), 1.0, fill, Stroke::new(1.0, Color32::from_gray(60)), egui::StrokeKind::Middle);
            }
        }
    }
    // Equal gaps found while dragging: a short bar across each gap, with a small tick at both ends.
    for (a, c) in &app.gap_marks {
        let (a, c) = (view.to_screen(*a), view.to_screen(*c));
        let stroke = Stroke::new(1.5, Color32::from_rgb(0xE0, 0x40, 0x80));
        painter.line_segment([a, c], stroke);
        let tick = if (c.x - a.x).abs() >= (c.y - a.y).abs() { vec2(0.0, 4.0) } else { vec2(4.0, 0.0) };
        for e in [a, c] {
            painter.line_segment([e - tick, e + tick], stroke);
        }
    }
    for (vertical, v) in &app.guides {
        let r = painter.clip_rect();
        if *vertical {
            let x = view.to_screen(pos2(*v, 0.0)).x;
            painter.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(1.0, Color32::from_rgb(0xE0, 0x40, 0x80)));
        } else {
            let y = view.to_screen(pos2(0.0, *v)).y;
            painter.line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(1.0, Color32::from_rgb(0xE0, 0x40, 0x80)));
        }
    }
}

pub(super) fn draw_cross(painter: &Painter, c: Pos2, color: Color32) {
    let d = 3.5;
    painter.line_segment([c + vec2(-d, -d), c + vec2(d, d)], Stroke::new(1.5, color));
    painter.line_segment([c + vec2(-d, d), c + vec2(d, -d)], Stroke::new(1.5, color));
}

pub(super) fn draw_hover(app: &App, painter: &Painter, view: &View, hover: Option<u64>, pointer: Option<Pos2>) {
    let page = app.cur();
    // While dragging a connector end, highlight the shape it would glue to.
    let target = match (&app.drag, pointer) {
        (Drag::NewConnector { .. } | Drag::ConnEnd { .. }, Some(p)) => page.shapes.iter().rev().find(|s| !s.kind.is_container() && s.bounds().expand(12.0 / view.zoom).contains(p)).map(|s| s.id),
        _ => hover,
    };
    let Some(id) = target else { return };
    let Some(s) = page.shape(id) else { return };
    let connecting = matches!(app.drag, Drag::NewConnector { .. } | Drag::ConnEnd { .. });
    if connecting {
        let b = view.rect_to_screen(s.bounds()).expand(3.0);
        painter.rect_stroke(b, 2.0, Stroke::new(2.0, Color32::from_rgb(0x4C, 0xAF, 0x50)), egui::StrokeKind::Middle);
    }
    for (i, cp) in s.connection_points().iter().enumerate() {
        let near = pointer.is_some_and(|p| p.distance(*cp) * view.zoom < 12.0);
        let c = view.to_screen(*cp);
        if near && connecting {
            painter.circle_filled(c, 6.0, Color32::from_rgba_unmultiplied(0x4C, 0xAF, 0x50, 120));
        }
        let _ = i;
        draw_cross(painter, c, SELECT);
    }
    // Show where along the side the end would stick.
    if let (true, Some(p)) = (connecting, pointer) {
        let exclude = match &app.drag {
            Drag::NewConnector { from, .. } => from.glued_shape(),
            _ => None,
        };
        if let End::Edge { shape, fx, fy } = glue_at(page, p, view.zoom, exclude)
            && shape == id {
                painter.circle(view.to_screen(s.edge_point(fx, fy)), 5.0, Color32::from_rgba_unmultiplied(0x4C, 0xAF, 0x50, 200), Stroke::new(1.5, Color32::WHITE));
            }
    }
    if app.tool == Tool::Pointer && !connecting && !s.kind.is_container() {
        for (i, a) in auto_arrows(s, view.zoom).iter().enumerate() {
            let c = view.to_screen(*a);
            let hot = pointer.is_some_and(|p| p.distance(*a) * view.zoom < 9.0);
            let dir = match i {
                0 => vec2(0.0, -1.0),
                1 => vec2(1.0, 0.0),
                2 => vec2(0.0, 1.0),
                _ => vec2(-1.0, 0.0),
            };
            let n = vec2(-dir.y, dir.x);
            let sz = if hot { 8.0 } else { 6.5 };
            let tip = c + dir * sz;
            let pts = vec![tip, c - dir * sz * 0.6 + n * sz, c - dir * sz * 0.6 - n * sz];
            let col = if hot { Color32::from_rgb(0x1E, 0x6F, 0xD9) } else { Color32::from_rgba_unmultiplied(0x2B, 0x7C, 0xE0, 170) };
            painter.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
    }
}

pub(super) fn draw_drag_preview(app: &App, painter: &Painter, view: &View, pointer: Option<Pos2>, _shift: bool) {
    let Some(p) = pointer else { return };
    if app.tool == Tool::Curve && !app.curve_pts.is_empty() {
        // The curve so far, with the pointer as its next point; a ring marks the first point once it can close the loop.
        let mut pts = app.curve_pts.clone();
        let near_first = pts.len() >= 3 && pts[0].distance(p) * view.zoom <= crate::curves::CLOSE_PX;
        if !near_first {
            pts.push(p);
        }
        let v: Vec<Pos2> = crate::curves::curve_points(&pts, near_first).iter().map(|q| view.to_screen(*q)).collect();
        painter.add(PathShape::line(v, Stroke::new(2.0, Color32::from_gray(40))));
        for q in &app.curve_pts {
            painter.circle(view.to_screen(*q), 3.5, Color32::WHITE, Stroke::new(1.5, SELECT));
        }
        if near_first {
            painter.circle_stroke(view.to_screen(app.curve_pts[0]), 7.0, Stroke::new(1.5, SELECT));
        }
    }
    match &app.drag {
        Drag::Marquee { start } => {
            let r = Rect::from_two_pos(view.to_screen(*start), view.to_screen(p));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0x2B, 0x7C, 0xE0, 25));
            dashed_closed(painter, &[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], Stroke::new(1.0, SELECT));
        }
        Drag::ZoomBox { start } => {
            let r = Rect::from_two_pos(view.to_screen(*start), view.to_screen(p));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0x4C, 0xAF, 0x50, 25));
            dashed_closed(painter, &[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], Stroke::new(1.0, Color32::from_rgb(0x2E, 0x7D, 0x32)));
        }
        Drag::NewConnector { from, bends, auto, .. } => {
            let page = app.cur();
            let from_shape = from.glued_shape();
            let to = glue_at(page, p, view.zoom, from_shape);
            // Shift held from a hover arrow over open page: an outline shows where the connected copy would land.
            if *auto && _shift && matches!(to, End::Free(_))
                && let Some(s) = from_shape.and_then(|id| page.shape(id))
            {
                let ghost = view.rect_to_screen(Rect::from_center_size(p, s.size));
                dashed_closed(painter, &[ghost.left_top(), ghost.right_top(), ghost.right_bottom(), ghost.left_bottom()], Stroke::new(1.5, SELECT));
            }
            let mut c = Connector::new(0, *from, to, app.default_routing);
            if !bends.is_empty() && c.routing == Routing::RightAngle {
                c.routing = Routing::Straight;
            }
            c.waypoints = bends.clone();
            render::draw_connector(painter, view, page, &c, false);
        }
        Drag::Freehand { points } => {
            let mut v: Vec<Pos2> = points.iter().map(|q| view.to_screen(*q)).collect();
            v.push(view.to_screen(p));
            painter.add(PathShape::line(v, Stroke::new(2.0, Color32::from_gray(40))));
        }
        Drag::Wall { start } => {
            let (a, b) = (view.to_screen(*start), view.to_screen(p));
            painter.line_segment([a, b], Stroke::new((crate::floorplan::WALL_THICKNESS * view.zoom).max(2.0), Color32::from_rgba_unmultiplied(0x4A, 0x4A, 0x4A, 170)));
        }
        Drag::Arc { start } => {
            let flip = _shift;
            let v: Vec<Pos2> = crate::curves::arc_points(*start, p, flip).iter().map(|q| view.to_screen(*q)).collect();
            painter.add(PathShape::line(v, Stroke::new(2.0, Color32::from_gray(40))));
        }
        Drag::Draw { kind, start } => {
            let r = Rect::from_two_pos(*start, p);
            match kind {
                Some(k) => {
                    let mut s = Shape::new(0, *k, r.center());
                    s.size = r.size().max(vec2(1.0, 1.0));
                    s.text.clear();
                    if *k == ShapeKind::Text {
                        // A text box has no outline of its own, so the box being drawn shows as a thin frame.
                        let screen = Rect::from_two_pos(view.to_screen(r.min), view.to_screen(r.max));
                        painter.rect_stroke(screen, 0.0, Stroke::new(1.0, Color32::from_rgb(0x2B, 0x7C, 0xE0)), egui::StrokeKind::Inside);
                    } else {
                        render::draw_shape(painter, view, &s, true);
                    }
                }
                None => {
                    painter.line_segment([view.to_screen(*start), view.to_screen(p)], Stroke::new(1.5, Color32::from_gray(60)));
                }
            }
        }
        _ => {}
    }
}

pub(super) fn draw_rulers(app: &App, painter: &Painter, full: Rect, rect: Rect, view: &View, pointer: Option<Pos2>) {
    let bg = if is_dark() { Color32::from_rgb(0x2B, 0x2B, 0x2F) } else { Color32::from_rgb(0xF5, 0xF5, 0xF5) };
    let tick = Color32::from_gray(140);
    let top = Rect::from_min_max(pos2(rect.min.x, full.min.y), pos2(full.max.x, rect.min.y));
    let left = Rect::from_min_max(pos2(full.min.x, rect.min.y), pos2(rect.min.x, full.max.y));
    painter.rect_filled(top, 0.0, bg);
    painter.rect_filled(left, 0.0, bg);
    painter.rect_filled(Rect::from_min_max(full.min, rect.min), 0.0, gray(230));
    painter.line_segment([top.left_bottom(), top.right_bottom()], Stroke::new(1.0, border()));
    painter.line_segment([left.right_top(), left.right_bottom()], Stroke::new(1.0, border()));

    // Highlight the selection extent on the rulers.
    let mut b = Rect::NOTHING;
    for id in app.selected_shapes() {
        if let Some(s) = app.cur().shape(id) {
            b = b.union(s.bounds());
        }
    }
    if b.is_positive() {
        let sb = view.rect_to_screen(b);
        painter.rect_filled(Rect::from_min_max(pos2(sb.min.x.max(top.min.x), top.min.y), pos2(sb.max.x, top.max.y)), 0.0, Color32::from_rgb(0xD5, 0xE4, 0xF7));
        painter.rect_filled(Rect::from_min_max(pos2(left.min.x, sb.min.y.max(left.min.y)), pos2(left.max.x, sb.max.y)), 0.0, Color32::from_rgb(0xD5, 0xE4, 0xF7));
    }

    // One ruler unit is an inch, or a centimeter (View > Visual Aids > Centimeters on the ruler).
    let metric = app.privacy.metric_rulers;
    let inch = if metric { PX_PER_INCH / 2.54 } else { PX_PER_INCH } * view.zoom;
    let sub = if metric {
        if inch > 120.0 { 10 } else if inch > 50.0 { 5 } else if inch > 20.0 { 2 } else { 1 }
    } else if inch > 120.0 { 8 } else if inch > 50.0 { 4 } else if inch > 20.0 { 2 } else { 1 };
    let label_every = if inch < 18.0 { 4 } else if inch < 36.0 { 2 } else { 1 };
    let font = FontId::proportional(9.5);
    let top_painter = painter.with_clip_rect(top);
    // Tick numbers are whole inches; a page so tiny on screen that thousands would fit draws no ticks at all.
    let span = |lo: f32, hi: f32| -> Option<std::ops::RangeInclusive<i32>> {
        let (a, b) = ((lo - 0.0) / inch, hi / inch);
        if !(a.is_finite() && b.is_finite()) || (b - a) > 4000.0 || a.abs() > 1.0e9 || b.abs() > 1.0e9 {
            return None;
        }
        Some((a.floor() as i32 - 1)..=(b.ceil() as i32 + 1))
    };
    for i in span(top.min.x - view.origin.x, top.max.x - view.origin.x).into_iter().flatten() {
        for k in 0..sub {
            let x = view.origin.x + (i as f32 + k as f32 / sub as f32) * inch;
            let h = if k == 0 { 10.0 } else if sub % 2 == 0 && sub >= 4 && k == sub / 2 { 6.0 } else { 3.5 };
            top_painter.line_segment([pos2(x, top.max.y - h), pos2(x, top.max.y)], Stroke::new(1.0, tick));
        }
        if i % label_every == 0 {
            let x = view.origin.x + i as f32 * inch;
            top_painter.text(pos2(x + 2.0, top.min.y + 1.0), Align2::LEFT_TOP, i.to_string(), font.clone(), Color32::from_gray(90));
        }
    }
    let left_painter = painter.with_clip_rect(left);
    for j in span(left.min.y - view.origin.y, left.max.y - view.origin.y).into_iter().flatten() {
        for k in 0..sub {
            let y = view.origin.y + (j as f32 + k as f32 / sub as f32) * inch;
            let w = if k == 0 { 10.0 } else if sub % 2 == 0 && sub >= 4 && k == sub / 2 { 6.0 } else { 3.5 };
            left_painter.line_segment([pos2(left.max.x - w, y), pos2(left.max.x, y)], Stroke::new(1.0, tick));
        }
        if j % label_every == 0 {
            let y = view.origin.y + j as f32 * inch;
            left_painter.text(pos2(left.min.x + 2.0, y + 2.0), Align2::LEFT_TOP, j.to_string(), font.clone(), Color32::from_gray(90));
        }
    }
    if let Some(p) = pointer
        && rect.contains(p) {
            top_painter.line_segment([pos2(p.x, top.min.y), pos2(p.x, top.max.y)], Stroke::new(1.0, Color32::from_rgb(0xD0, 0x30, 0x30)));
            left_painter.line_segment([pos2(left.min.x, p.y), pos2(left.max.x, p.y)], Stroke::new(1.0, Color32::from_rgb(0xD0, 0x30, 0x30)));
        }
}
