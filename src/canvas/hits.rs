// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! What is under the pointer: handles, connection points, glue spots and the hit test.

use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Hit {
    Rotate(u64),
    /// The yellow adjust handle of the selected shape.
    Adjust(u64),
    Resize(u64, usize),
    /// A handle of the box around several selected shapes (0 to 7), and its turn handle.
    BlockResize(usize),
    BlockRotate,
    ConnEnd(u64, bool),
    Auto(u64, usize),
    ConnPoint(u64, usize),
    Conn(u64),
    Reshape(u64, crate::reshape::Handle),
    Shape(u64),
    Empty,
}

pub(super) fn handle_dirs() -> [(f32, f32); 8] {
    [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)]
}

pub(super) fn handle_positions(s: &Shape) -> Vec<Pos2> {
    let h = s.size / 2.0;
    handle_dirs().iter().map(|(x, y)| s.to_page(pos2(x * h.x, y * h.y))).collect()
}

/// The rotate handle sits diagonally outside the top-right corner, clear of the
/// top-center connection point and the upward AutoConnect arrow.
pub(super) fn rotate_handle(s: &Shape, zoom: f32) -> Pos2 {
    let off = 16.0 / zoom;
    let sx = if s.flip_x { -1.0 } else { 1.0 };
    let sy = if s.flip_y { -1.0 } else { 1.0 };
    s.to_page(pos2(s.size.x / 2.0 + off * sx, -s.size.y / 2.0 - off * sy))
}

pub(super) fn rotate_handle_anchor(s: &Shape) -> Pos2 {
    s.to_page(pos2(s.size.x / 2.0, -s.size.y / 2.0))
}

/// AutoConnect arrow positions (page space) around a shape: up, right, down, left.
pub(super) fn auto_arrows(s: &Shape, zoom: f32) -> [Pos2; 4] {
    let b = s.bounds();
    let g = AUTO_GAP / zoom;
    [
        pos2(b.center().x, b.min.y - g),
        pos2(b.max.x + g, b.center().y),
        pos2(b.center().x, b.max.y + g),
        pos2(b.min.x - g, b.center().y),
    ]
}

pub(super) fn hover_id() -> Id {
    Id::unique("canvas_hover_shape")
}

pub(super) fn hit_test(app: &App, view: &View, p: Pos2, hover: Option<u64>) -> Hit {
    let page = app.cur();
    let tol = 6.0 / view.zoom;
    let sel_shapes = app.selected_shapes();
    if sel_shapes.len() == 1 && app.tool == Tool::Pointer
        && let Some(s) = page.shape(sel_shapes[0]) {
            if s.is_adjustable() && !s.lock.size && s.adjust_handle_pos().distance(p) <= tol + 2.0 / view.zoom {
                return Hit::Adjust(s.id);
            }
            if rotate_handle(s, view.zoom).distance(p) <= tol + 1.0 / view.zoom {
                return Hit::Rotate(s.id);
            }
            for (i, h) in handle_positions(s).iter().enumerate() {
                if h.distance(p) <= tol {
                    return Hit::Resize(s.id, i);
                }
            }
        }
    if sel_shapes.len() >= 2 && app.tool == Tool::Pointer
        && let Some(area) = crate::blockselect::area_of(page, &sel_shapes) {
            if crate::blockselect::rotate_point(area, view.zoom).distance(p) <= tol + 1.0 / view.zoom {
                return Hit::BlockRotate;
            }
            for (i, h) in crate::blockselect::handle_points(area).iter().enumerate() {
                if h.distance(p) <= tol {
                    return Hit::BlockResize(i);
                }
            }
        }
    for cid in app.selected_conns() {
        if let Some(c) = page.connector(cid) {
            let ((a, _), (b, _)) = page.connector_ends(c);
            if b.distance(p) <= tol {
                return Hit::ConnEnd(cid, true);
            }
            if a.distance(p) <= tol {
                return Hit::ConnEnd(cid, false);
            }
        }
    }
    if let ([cid], Tool::Pointer) = (&app.selected_conns()[..], app.tool)
        && let Some(lead) = page.reshape_lead(*cid) {
            for (pos, h) in page.reshape_handles(lead) {
                if pos.distance(p) <= tol + 1.0 / view.zoom {
                    return Hit::Reshape(lead, h);
                }
            }
        }
    if let Some(hid) = hover
        && let Some(s) = page.shape(hid) {
            if app.tool == Tool::Pointer {
                for (i, a) in auto_arrows(s, view.zoom).iter().enumerate() {
                    if a.distance(p) <= 9.0 / view.zoom {
                        return Hit::Auto(hid, i);
                    }
                }
            }
            for (i, cp) in s.connection_points().iter().enumerate() {
                if cp.distance(p) <= tol {
                    return Hit::ConnPoint(hid, i);
                }
            }
        }
    for c in page.connectors.iter().rev().filter(|c| !page.layer_blocked(c.layer)) {
        let path = page.connector_path(c);
        if dist_to_polyline(p, &path) <= 5.0 / view.zoom {
            return Hit::Conn(c.id);
        }
    }
    match page.hit_shape(p) {
        Some(id) => Hit::Shape(id),
        None => Hit::Empty,
    }
}

/// Glue target for a connector end dropped at p.
pub(super) fn glue_at(page: &Page, p: Pos2, zoom: f32, exclude: Option<u64>) -> End {
    let tol = 12.0 / zoom;
    // Prefer an exact connection point on any nearby shape.
    for s in page.shapes.iter().rev() {
        if Some(s.id) == exclude || s.kind.is_container() {
            continue;
        }
        if !s.bounds().expand(tol).contains(p) {
            continue;
        }
        for (i, cp) in s.connection_points().iter().enumerate() {
            if cp.distance(p) <= tol {
                return End::Point { shape: s.id, idx: i };
            }
        }
    }
    // Anywhere along a side works too: near the outline the end sticks to that exact spot
    // (the side centers above win first, so coming close to a middle snaps into it).
    let edge_tol = 9.0 / zoom;
    for s in page.shapes.iter().rev() {
        if Some(s.id) == exclude || s.kind.is_container() || !s.bounds().expand(edge_tol).contains(p) {
            continue;
        }
        let (_, dist, fx, fy) = s.nearest_edge(p);
        if dist <= edge_tol {
            return End::Edge { shape: s.id, fx, fy };
        }
    }
    match page.shapes.iter().rev().find(|s| Some(s.id) != exclude && !s.kind.is_container() && s.contains(p)) {
        Some(s) => End::Shape { shape: s.id },
        None => End::Free(p),
    }
}

/// Where a line end dropped at p goes: as `glue_at`, and where that finds nothing (open page) but another line is within reach, a junction on that line.
/// `exclude_conn` is the line being dragged (it cannot join itself, nor a line that already joins it).
pub(super) fn glue_end_at(page: &Page, p: Pos2, zoom: f32, exclude_shape: Option<u64>, exclude_conn: Option<u64>) -> End {
    let end = glue_at(page, p, zoom, exclude_shape);
    if !matches!(end, End::Free(_)) {
        return end;
    }
    let reach = 7.0 / zoom;
    let mut best: Option<(f32, u64, f32)> = None;
    for c in page.connectors.iter().filter(|c| Some(c.id) != exclude_conn && !page.layer_blocked(c.layer) && !c.dimension) {
        // A line that is itself joined to the dragged line would make a ring.
        if exclude_conn.is_some_and(|x| c.from.glued_line() == Some(x) || c.to.glued_line() == Some(x)) {
            continue;
        }
        let path = page.connector_path_alone(c);
        let d = dist_to_polyline(p, &path);
        if d <= reach && best.is_none_or(|(bd, _, _)| d < bd) {
            best = Some((d, c.id, polyline_fraction(&path, p)));
        }
    }
    match best {
        Some((_, conn, t)) => End::Line { conn, t },
        None => end,
    }
}

/// The point of your own (shape, index) under a page position, if any.
pub(super) fn page_point_at(app: &App, p: Pos2, zoom: f32) -> Option<(u64, usize)> {
    app.cur().shapes.iter().rev().find_map(|s| s.custom_point_near(p, 9.0 / zoom).map(|i| (s.id, i)))
}
