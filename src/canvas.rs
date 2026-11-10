//! The drawing canvas: painting the page and handling mouse interaction.

use crate::app::*;
use crate::model::*;
use crate::render::{self, View};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Id, Painter, PointerButton, Pos2, Rect, Response, Sense, Stroke, Ui,
    Vec2, pos2, vec2,
};

pub(crate) mod draw;
mod menu;

use draw::{draw_drag_preview, draw_grid, draw_hover, draw_rulers, draw_selection};
use menu::context_menu;

const HANDLE: f32 = 4.0;
const AUTO_GAP: f32 = 24.0;
/// A dragged line snaps straight when a step in it is smaller than this many screen pixels (a very small window).
const UNIFY_SCREEN_PX: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
enum Hit {
    Rotate(u64),
    Resize(u64, usize),
    ConnEnd(u64, bool),
    Auto(u64, usize),
    ConnPoint(u64, usize),
    Conn(u64),
    Reshape(u64, crate::reshape::Handle),
    Shape(u64),
    Empty,
}

fn handle_dirs() -> [(f32, f32); 8] {
    [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0)]
}

fn handle_positions(s: &Shape) -> Vec<Pos2> {
    let h = s.size / 2.0;
    handle_dirs().iter().map(|(x, y)| s.to_page(pos2(x * h.x, y * h.y))).collect()
}

/// The rotate handle sits diagonally outside the top-right corner, clear of the
/// top-centre connection point and the upward AutoConnect arrow.
fn rotate_handle(s: &Shape, zoom: f32) -> Pos2 {
    let off = 16.0 / zoom;
    let sx = if s.flip_x { -1.0 } else { 1.0 };
    let sy = if s.flip_y { -1.0 } else { 1.0 };
    s.to_page(pos2(s.size.x / 2.0 + off * sx, -s.size.y / 2.0 - off * sy))
}

fn rotate_handle_anchor(s: &Shape) -> Pos2 {
    s.to_page(pos2(s.size.x / 2.0, -s.size.y / 2.0))
}

/// AutoConnect arrow positions (page space) around a shape: up, right, down, left.
fn auto_arrows(s: &Shape, zoom: f32) -> [Pos2; 4] {
    let b = s.bounds();
    let g = AUTO_GAP / zoom;
    [
        pos2(b.center().x, b.min.y - g),
        pos2(b.max.x + g, b.center().y),
        pos2(b.center().x, b.max.y + g),
        pos2(b.min.x - g, b.center().y),
    ]
}

fn hover_id() -> Id {
    Id::unique("canvas_hover_shape")
}

fn hit_test(app: &App, view: &View, p: Pos2, hover: Option<u64>) -> Hit {
    let page = app.cur();
    let tol = 6.0 / view.zoom;
    let sel_shapes = app.selected_shapes();
    if sel_shapes.len() == 1 && app.tool == Tool::Pointer {
        if let Some(s) = page.shape(sel_shapes[0]) {
            if rotate_handle(s, view.zoom).distance(p) <= tol + 1.0 / view.zoom {
                return Hit::Rotate(s.id);
            }
            for (i, h) in handle_positions(s).iter().enumerate() {
                if h.distance(p) <= tol {
                    return Hit::Resize(s.id, i);
                }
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
    if let ([cid], Tool::Pointer) = (&app.selected_conns()[..], app.tool) {
        if let Some(lead) = page.reshape_lead(*cid) {
            for (pos, h) in page.reshape_handles(lead) {
                if pos.distance(p) <= tol + 1.0 / view.zoom {
                    return Hit::Reshape(lead, h);
                }
            }
        }
    }
    if let Some(hid) = hover {
        if let Some(s) = page.shape(hid) {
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
fn glue_at(page: &Page, p: Pos2, zoom: f32, exclude: Option<u64>) -> End {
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
    // (the side centres above win first, so coming close to a middle snaps into it).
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

pub fn canvas(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    let ruler = if app.show_rulers { 20.0 } else { 0.0 };
    let rect = Rect::from_min_max(full.min + vec2(ruler, ruler), full.max);
    app.canvas_rect = rect;
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let painter = ui.painter_at(full);

    let page_size = app.cur().size();
    if app.need_fit && rect.width() > 50.0 {
        let z = ((rect.width() - 48.0) / page_size.x).min((rect.height() - 48.0) / page_size.y).clamp(0.05, 4.0);
        app.zoom = z;
        app.pan = (rect.size() - page_size * z) / 2.0;
        app.need_fit = false;
    }

    // Scroll to pan, pinch or cmd+scroll to zoom around the pointer.
    if resp.contains_pointer() {
        let (scroll, zoom_delta, hover) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
        if (zoom_delta - 1.0).abs() > 1e-4 {
            if let Some(hp) = hover {
                let new = (app.zoom * zoom_delta).clamp(0.1, 8.0);
                let page_pt = (hp - rect.min - app.pan) / app.zoom;
                app.pan = hp - rect.min - page_pt * new;
                app.zoom = new;
            }
        } else if scroll != Vec2::ZERO {
            app.pan += scroll;
        }
    }
    let view = View { origin: rect.min + app.pan, zoom: app.zoom };
    let field_ctx = app.field_ctx(app.page);
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let pointer_page = pointer.map(|p| view.to_page(p));

    // --- Paint background, page, grid -------------------------------------------------
    painter.rect_filled(rect, 0.0, CANVAS_BG);
    let page_rect = view.rect_to_screen(Rect::from_min_size(Pos2::ZERO, page_size));
    painter.rect_filled(page_rect.translate(vec2(3.0, 3.0)), 0.0, Color32::from_black_alpha(40));
    painter.rect_filled(page_rect, 0.0, app.cur().background);
    if app.show_grid && !app.hide_chrome_for_export {
        draw_grid(&painter, &view, page_rect, page_size, app.cur().background);
    }
    painter.rect_stroke(page_rect, 0.0, Stroke::new(1.0, Color32::from_gray(190)), egui::StrokeKind::Outside);

    // --- Shapes and connectors ---------------------------------------------------------
    let page_painter = painter.with_clip_rect(rect);
    // The background page, underneath and not selectable.
    if let Some(bi) = app.background_index(app.page) {
        crate::background::draw_background(&page_painter, &view, &app.doc.pages[bi], &field_ctx);
    }
    {
        let page = app.cur();
        for s in page.shapes.iter().filter(|s| !page.layer_hidden(s.layer)) {
            // Colour-by-data rules recolour shapes (pictures get a coloured outline).
            let ruled = crate::features3::styled_for_rules(page, s);
            if let Some((t, Some(c))) = &ruled {
                crate::features3::draw_halo(&page_painter, &view, t, *c);
            }
            let s = ruled.as_ref().map(|r| &r.0).unwrap_or(s);
            // Fields in a label ({page}, {date}...) show their value.
            let with_fields;
            let s = if crate::fields::has_fields(&s.text) {
                let mut t = s.clone();
                t.text = crate::fields::resolve(&t.text, &field_ctx);
                with_fields = t;
                &with_fields
            } else {
                s
            };
            if app.editing == Some(Sel::Shape(s.id)) {
                let mut t = s.clone();
                t.text.clear();
                render::draw_shape(&page_painter, &view, &t, false);
            } else {
                render::draw_shape(&page_painter, &view, s, false);
            }
        }
        let port_spots = crate::features3::port_label_layout(page);
        let paths = page.connector_paths();
        for (id, path) in &paths {
            let Some(c) = page.connector(*id) else { continue };
            let sel = app.selection.contains(&Sel::Conn(c.id));
            if app.editing == Some(Sel::Conn(c.id)) {
                let mut t = c.clone();
                t.text.clear();
                render::draw_connector_path(&page_painter, &view, path, &t, sel);
            } else {
                render::draw_connector_path(&page_painter, &view, path, c, sel);
            }
        }
        // Port names are a top layer: no line is ever drawn over one.
        for (id, path) in &paths {
            let Some(c) = page.connector(*id) else { continue };
            crate::features3::draw_port_labels(&page_painter, &view, path, c, port_spots.get(&c.id).copied());
        }
        crate::features3::draw_legend(&page_painter, &view, page);
        crate::features3::draw_title_block(&page_painter, &view, page);
    }

    // --- Hover tracking (kept while the pointer is near the shape so arrows are reachable)
    let prev_hover: Option<u64> = ui.data(|d| d.get_temp(hover_id())).flatten();
    let dragging = !matches!(app.drag, Drag::None);
    let mut hover: Option<u64> = None;
    if let (Some(pp), false) = (pointer_page, dragging) {
        if resp.contains_pointer() {
            let under = app.cur().hit_shape(pp).filter(|id| app.cur().shape(*id).is_some_and(|s| !s.kind.is_container()));
            hover = under.or_else(|| {
                prev_hover.filter(|id| app.cur().shape(*id).is_some_and(|s| s.bounds().expand((AUTO_GAP + 12.0) / view.zoom).contains(pp)))
            });
        }
    }
    if dragging {
        hover = prev_hover;
    }
    ui.data_mut(|d| d.insert_temp(hover_id(), hover));

    // --- Interaction -------------------------------------------------------------------
    handle_drop(app, &resp, &view, &page_painter);
    handle_mouse(app, ui, &resp, &view, hover);

    // --- Overlays ------------------------------------------------------------------------
    if !app.hide_chrome_for_export {
        draw_selection(app, &page_painter, &view);
        crate::features2::draw_data_graphics(app, &page_painter, &view);
        crate::fields::draw_header_footer(&page_painter, &view, app.cur(), &field_ctx);
        crate::pagelinks::draw_badges(app, &page_painter, &view);
        crate::shapetools::draw_lock_marks(&page_painter, &view, app.cur());
        crate::rack::draw_rulers(&page_painter, &view, app.cur());
        crate::features::draw_comment_markers(app, &page_painter, &view);
        if !dragging || matches!(app.drag, Drag::NewConnector { .. } | Drag::ConnEnd { .. }) {
            draw_hover(app, &page_painter, &view, hover, pointer_page);
        }
        draw_drag_preview(app, &page_painter, &view, pointer_page, ui.input(|i| i.modifiers.shift));
    }
    if app.show_rulers {
        draw_rulers(app, &painter, full, rect, &view, pointer);
    }

    text_editor(app, ui, &view);
    context_menu(app, &resp);
    set_cursor(app, ui, &resp, &view, hover);
}

fn handle_drop(app: &mut App, resp: &Response, view: &View, painter: &Painter) {
    use crate::stencils::StencilDrop;
    if let Some(drop) = resp.dnd_hover_payload::<StencilDrop>() {
        if let Some(p) = resp.ctx.input(|i| i.pointer.hover_pos()) {
            let ghost = match *drop {
                StencilDrop::Builtin(k) => Some(Shape::new(0, k, view.to_page(p))),
                StencilDrop::Custom(si, ii) => app.custom_stencils.get(si).and_then(|s| s.items.get(ii)).map(|it| {
                    let mut s = it.shape.clone();
                    s.center = view.to_page(p);
                    s.size = crate::stencils::dropped_size(s.size);
                    s
                }),
            };
            if let Some(g) = ghost {
                render::draw_shape(painter, view, &g, true);
            }
        }
    }
    if let Some(drop) = resp.dnd_release_payload::<StencilDrop>() {
        if let Some(p) = resp.ctx.input(|i| i.pointer.hover_pos()) {
            app.commit_edit();
            match *drop {
                StencilDrop::Builtin(k) => {
                    app.add_shape(k, view.to_page(p));
                }
                StencilDrop::Custom(si, ii) => {
                    app.add_custom_item(si, ii, view.to_page(p));
                }
            }
            app.tool = Tool::Pointer;
        }
    }
}

fn handle_mouse(app: &mut App, ui: &Ui, resp: &Response, view: &View, hover: Option<u64>) {
    let (mods, press_origin, cur) = ui.input(|i| (i.modifiers, i.pointer.press_origin(), i.pointer.interact_pos()));
    let additive = mods.shift || mods.command;

    // Middle-button or pan-tool drag pans the view.
    if resp.dragged_by(PointerButton::Middle) || (app.tool == Tool::Pan && resp.dragged_by(PointerButton::Primary)) {
        app.pan += resp.drag_delta();
        return;
    }

    if resp.drag_started_by(PointerButton::Primary) {
        app.commit_edit();
        let start = view.to_page(press_origin.unwrap_or_default());
        let hit = hit_test(app, view, start, hover);
        app.drag = match app.tool {
            Tool::Rectangle => Drag::Draw { kind: Some(ShapeKind::Rectangle), start },
            Tool::Ellipse => Drag::Draw { kind: Some(ShapeKind::Ellipse), start },
            Tool::Line => Drag::Draw { kind: None, start },
            Tool::Freehand => Drag::Freehand { points: vec![start] },
            Tool::Connector => match hit {
                Hit::ConnPoint(id, i) => Drag::NewConnector { from: End::Point { shape: id, idx: i }, start, bends: Vec::new() },
                Hit::Shape(id) if app.cur().shape(id).is_some_and(|s| !s.kind.is_container()) => {
                    // Starting near a side sticks to that spot; in the middle of the shape it picks a side itself.
                    let from = match glue_at(app.cur(), start, view.zoom, None) {
                        End::Free(_) => End::Shape { shape: id },
                        e => e,
                    };
                    Drag::NewConnector { from, start, bends: Vec::new() }
                }
                Hit::ConnEnd(id, to) => Drag::ConnEnd { id, end_is_to: to },
                _ => Drag::NewConnector { from: End::Free(start), start, bends: Vec::new() },
            },
            _ => match hit {
                Hit::Rotate(id) => {
                    app.checkpoint();
                    Drag::Rotate { id }
                }
                Hit::Resize(id, _) if app.cur().shape(id).is_some_and(|s| s.lock.size) => {
                    app.status = "This shape's size is locked (right-click > Lock to change that)".into();
                    Drag::None
                }
                Hit::Resize(id, h) => {
                    app.checkpoint();
                    Drag::Resize { id, handle: h, orig: app.cur().shape(id).unwrap().clone() }
                }
                Hit::ConnEnd(id, to) => {
                    app.checkpoint();
                    Drag::ConnEnd { id, end_is_to: to }
                }
                Hit::Auto(id, i) => {
                    let idx = i;
                    Drag::NewConnector { from: End::Point { shape: id, idx }, start, bends: Vec::new() }
                }
                Hit::ConnPoint(id, i) => Drag::NewConnector { from: End::Point { shape: id, idx: i }, start, bends: Vec::new() },
                Hit::Reshape(lead, h) => begin_reshape(app, lead, h, start),
                Hit::Conn(id) => {
                    if !app.selection.contains(&Sel::Conn(id)) {
                        app.selection = vec![Sel::Conn(id)];
                    }
                    // Dragging a line that is attached to a device (or already has its own route) reshapes it;
                    // a line with both ends loose still moves as a whole.
                    let reshapable = app.cur().connector(id).is_some_and(|c| !c.waypoints.is_empty() || c.from.glued_shape().is_some() || c.to.glued_shape().is_some());
                    let body = if reshapable && app.selection.len() == 1 { app.cur().reshape_lead(id).and_then(|lead| app.cur().reshape_body_handle(lead, start, 6.0 / view.zoom).map(|h| (lead, h))) } else { None };
                    match body {
                        Some((lead, h)) => begin_reshape(app, lead, h, start),
                        None => begin_move(app, start, None),
                    }
                }
                Hit::Shape(id) => {
                    if !app.selection.contains(&Sel::Shape(id)) {
                        app.select_shape(id, additive);
                    }
                    begin_move(app, start, Some(id))
                }
                Hit::Empty => {
                    if !additive {
                        app.selection.clear();
                    }
                    Drag::Marquee { start }
                }
            },
        };
    }

    if resp.dragged_by(PointerButton::Primary) {
        if let Some(cp) = cur {
            let p = view.to_page(cp);
            // Space while dragging a new line puts a bend where the pointer is.
            if let Drag::NewConnector { start, bends, .. } = &mut app.drag {
                if start.distance(p) * view.zoom >= 8.0 {
                    if bends.len() < crate::limits::MAX_BENDS && ui.input(|i| i.key_pressed(egui::Key::Space)) {
                        bends.push(if app.snap { pos2((p.x / 6.0).round() * 6.0, (p.y / 6.0).round() * 6.0) } else { p });
                    }
                    app.status = "Press Space to add a bend while you drag; let go on the device to finish".into();
                }
            }
            update_drag(app, p, view, mods.shift, mods.alt);
        }
    }

    if resp.drag_stopped() {
        if let Some(cp) = cur.or(press_origin) {
            let p = view.to_page(cp);
            finish_drag(app, p, view, additive);
            // A line that ended on a named port takes its name.
            app.name_ports_on_lines();
        }
        app.drag = Drag::None;
        app.guides.clear();
    }

    if resp.clicked() {
        // The arrow badge on a shape opens the page it links to.
        if let Some((id, url)) = cur.and_then(|c| crate::pagelinks::badge_at(app, view, c)) {
            if url {
                app.open_link_of(id);
            } else {
                app.go_to_page_of(id);
            }
            return;
        }
        if let Some(id) = cur.and_then(|c| crate::features::comment_at(app, view, c)) {
            app.feat.comments_open = true;
            app.feat.active_comment = Some(id);
            return;
        }
        let p = view.to_page(cur.unwrap_or_default());
        let hit = hit_test(app, view, p, hover);
        app.commit_edit();
        // Format Painter: the next shape or line clicked gets the carried look.
        if app.brush.is_some() {
            match hit {
                Hit::Shape(id) => {
                    app.apply_brush(Sel::Shape(id));
                    return;
                }
                Hit::Conn(id) => {
                    app.apply_brush(Sel::Conn(id));
                    return;
                }
                _ => {}
            }
        }
        match (app.tool, hit) {
            (Tool::Text, Hit::Shape(id)) => {
                app.selection = vec![Sel::Shape(id)];
                app.start_edit(Sel::Shape(id), None);
                app.tool = Tool::Pointer;
            }
            (Tool::Text, _) => {
                let id = app.add_shape(ShapeKind::Text, p);
                app.start_edit(Sel::Shape(id), None);
                // One text box per click: then it's the pointer again.
                app.tool = Tool::Pointer;
            }
            (Tool::Pointer, Hit::Auto(id, dir)) => auto_connect(app, id, dir),
            // Command-click follows a page link.
            (_, Hit::Shape(id)) if mods.command && app.cur().shape(app.link_owner(id)).is_some_and(|s| s.page_link.is_some()) => {
                let owner = app.link_owner(id);
                app.go_to_page_of(owner);
            }
            (_, Hit::Shape(id)) if mods.command && app.cur().shape(app.link_owner(id)).is_some_and(|s| s.link_url.is_some()) => {
                let owner = app.link_owner(id);
                app.open_link_of(owner);
            }
            (_, Hit::Shape(id)) => app.select_shape(id, additive),
            (_, Hit::Reshape(..)) => {}
            (_, Hit::Conn(id)) => {
                if additive {
                    if app.selection.contains(&Sel::Conn(id)) {
                        app.selection.retain(|s| *s != Sel::Conn(id));
                    } else {
                        app.selection.push(Sel::Conn(id));
                    }
                } else {
                    app.selection = vec![Sel::Conn(id)];
                    // Say how a line is reshaped, since nothing on screen says so.
                    app.status = "Line selected: drag it anywhere to pull out a new bend; drag its round handle to move a whole stretch; right-click > Reset line path to start over".into();
                }
            }
            (_, Hit::Empty) => {
                if !additive {
                    app.selection.clear();
                }
            }
            _ => {}
        }
    }

    if resp.double_clicked() {
        let p = view.to_page(cur.unwrap_or_default());
        // Double-clicking a line of shape data under a device (its IP address...) edits that value.
        let data_hit = crate::features2::data_graphic_at(app.cur(), p);
        if let Some((id, label)) = &data_hit {
            app.start_data_edit(*id, label);
        }
        match if data_hit.is_some() { Hit::Empty } else { hit_test(app, view, p, None) } {
            // Double-clicking a shape that links to a page opens the page (Edit Text or F2 still edits its label).
            Hit::Shape(id) if app.cur().shape(app.link_owner(id)).is_some_and(|s| s.page_link.is_some()) => {
                let id = app.link_owner(id);
                if !app.go_to_page_of(id) {
                    app.selection = vec![Sel::Shape(id)];
                    app.start_edit(Sel::Shape(id), None);
                }
            }
            Hit::Shape(id) => {
                app.selection = vec![Sel::Shape(id)];
                app.start_edit(Sel::Shape(id), None);
            }
            Hit::Conn(id) => {
                app.selection = vec![Sel::Conn(id)];
                app.start_edit(Sel::Conn(id), None);
            }
            _ => {}
        }
    }

    if resp.secondary_clicked() {
        let p = view.to_page(cur.unwrap_or_default());
        // Remember where the right-click was: "Add connection point here" needs it.
        app.context_at = p;
        app.context_point = page_point_at(app, p, view.zoom);
        match hit_test(app, view, p, None) {
            Hit::Shape(id) if !app.selection.contains(&Sel::Shape(id)) => app.select_shape(id, false),
            Hit::Conn(id) if !app.selection.contains(&Sel::Conn(id)) => app.selection = vec![Sel::Conn(id)],
            Hit::Empty => app.selection.clear(),
            _ => {}
        }
    }
}

/// The point of your own (shape, index) under a page position, if any.
fn page_point_at(app: &App, p: Pos2, zoom: f32) -> Option<(u64, usize)> {
    app.cur().shapes.iter().rev().find_map(|s| s.custom_point_near(p, 9.0 / zoom).map(|i| (s.id, i)))
}

fn begin_move(app: &mut App, start: Pos2, primary: Option<u64>) -> Drag {
    app.checkpoint();
    let mut ids = app.selected_shapes();
    // Containers carry the shapes that sit inside them.
    let page = app.cur();
    let containers: Vec<Rect> = ids
        .iter()
        .filter_map(|id| page.shape(*id))
        .filter(|s| s.kind.is_container())
        .map(|s| s.bounds())
        .collect();
    for c in containers {
        for s in &page.shapes {
            if !ids.contains(&s.id) && c.contains_rect(s.bounds()) {
                ids.push(s.id);
            }
        }
    }
    // Shapes with a locked position stay where they are.
    let locked = ids.iter().filter(|id| page.shape(**id).is_some_and(|s| s.lock.pos)).count();
    ids.retain(|id| !page.shape(*id).is_some_and(|s| s.lock.pos));
    let orig: Vec<(u64, Pos2)> = ids.iter().filter_map(|id| page.shape(*id).map(|s| (*id, s.center))).collect();
    let conn_orig: Vec<(u64, End, End)> = page
        .connectors
        .iter()
        .filter(|c| app.selection.contains(&Sel::Conn(c.id)))
        .map(|c| (c.id, c.from, c.to))
        .collect();
    // A line with its own bends keeps its shape when everything it joins moves together.
    let moving: Vec<u64> = orig.iter().map(|o| o.0).collect();
    let wp_orig: Vec<(u64, Vec<Pos2>)> = page
        .connectors
        .iter()
        .filter(|c| !c.waypoints.is_empty())
        .filter(|c| {
            let selected = app.selection.contains(&Sel::Conn(c.id));
            let travels = |e: &End| match e.glued_shape() {
                Some(s) => moving.contains(&s),
                None => selected,
            };
            travels(&c.from) && travels(&c.to)
        })
        .map(|c| (c.id, c.waypoints.clone()))
        .collect();
    if locked > 0 {
        app.status = format!("{locked} shape(s) can't move: their position is locked");
    }
    Drag::Move { start, orig, conn_orig, wp_orig, moved: false, primary: primary.unwrap_or(0) }
}

/// Start dragging a bend or stretch of a line (its lead, if it is one of several links side by side).
fn begin_reshape(app: &mut App, lead: u64, handle: crate::reshape::Handle, start: Pos2) -> Drag {
    app.selection = vec![Sel::Conn(lead)];
    let adds_bend = matches!(handle, crate::reshape::Handle::Pull(_));
    let Some((orig, handle)) = app.cur().reshape_begin(lead, handle, start) else { return Drag::None };
    app.checkpoint();
    if adds_bend {
        // Adding a bend to a right-angle line turns it into a Straight line through its bends.
        if let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == lead) {
            c.routing = Routing::Straight;
            c.waypoints = orig.clone();
        }
        app.status = "Bend added: the line is now Straight, through its bends. Set it back to Right angle to start over.".into();
    }
    Drag::Reshape { lead, handle, orig, start }
}

fn update_drag(app: &mut App, p: Pos2, view: &View, shift: bool, _alt: bool) {
    let snap = app.snap;
    let guides_on = app.show_guides;
    let zoom = view.zoom;
    match &mut app.drag {
        Drag::Move { start, orig, conn_orig, wp_orig, moved, primary } => {
            let mut delta = p - *start;
            if shift {
                // Constrain to horizontal or vertical.
                if delta.x.abs() > delta.y.abs() {
                    delta.y = 0.0;
                } else {
                    delta.x = 0.0;
                }
            }
            *moved = true;
            let orig = orig.clone();
            let conn_orig = conn_orig.clone();
            let wp_orig = wp_orig.clone();
            let primary = *primary;
            let moving: Vec<u64> = orig.iter().map(|o| o.0).collect();
            app.guides.clear();
            if let Some(ps) = app.cur().shape(primary).cloned() {
                let o = orig.iter().find(|o| o.0 == primary).map(|o| o.1).unwrap_or(ps.center);
                let b = Rect::from_center_size(o + delta, ps.bounds().size());
                let mut snapped = (false, false);
                if guides_on {
                    let thr = 6.0 / zoom;
                    let mut best_x: Option<(f32, f32)> = None;
                    let mut best_y: Option<(f32, f32)> = None;
                    for other in app.cur().shapes.iter().filter(|s| !moving.contains(&s.id)) {
                        let ob = other.bounds();
                        for (mine, theirs) in [(b.center().x, ob.center().x), (b.min.x, ob.min.x), (b.max.x, ob.max.x)] {
                            let d = theirs - mine;
                            if d.abs() < thr && best_x.is_none_or(|(bd, _)| d.abs() < bd.abs()) {
                                best_x = Some((d, theirs));
                            }
                        }
                        for (mine, theirs) in [(b.center().y, ob.center().y), (b.min.y, ob.min.y), (b.max.y, ob.max.y)] {
                            let d = theirs - mine;
                            if d.abs() < thr && best_y.is_none_or(|(bd, _)| d.abs() < bd.abs()) {
                                best_y = Some((d, theirs));
                            }
                        }
                    }
                    if let Some((d, line)) = best_x {
                        delta.x += d;
                        app.guides.push((true, line));
                        snapped.0 = true;
                    }
                    if let Some((d, line)) = best_y {
                        delta.y += d;
                        app.guides.push((false, line));
                        snapped.1 = true;
                    }
                }
                if snap {
                    let g = 12.0;
                    let b = Rect::from_center_size(o + delta, ps.bounds().size());
                    if !snapped.0 {
                        delta.x += (b.min.x / g).round() * g - b.min.x;
                    }
                    if !snapped.1 {
                        delta.y += (b.min.y / g).round() * g - b.min.y;
                    }
                }
            }
            let page = app.cur_mut();
            for (id, c) in &orig {
                if let Some(s) = page.shape_mut(*id) {
                    s.center = *c + delta;
                }
            }
            for (id, from, to) in &conn_orig {
                if let Some(c) = page.connectors.iter_mut().find(|c| c.id == *id) {
                    if let End::Free(f) = from {
                        c.from = End::Free(*f + delta);
                    }
                    if let End::Free(t) = to {
                        c.to = End::Free(*t + delta);
                    }
                }
            }
            for (id, w) in &wp_orig {
                if let Some(c) = page.connectors.iter_mut().find(|c| c.id == *id) {
                    c.waypoints = w.iter().map(|q| *q + delta).collect();
                }
            }
        }
        Drag::Resize { id, handle, orig } => {
            let (hx, hy) = handle_dirs()[*handle];
            let l = orig.to_local(p);
            let half = orig.size / 2.0;
            let anchor = pos2(-hx * half.x, -hy * half.y);
            let mut size = orig.size;
            let mut center_local = Pos2::ZERO;
            if hx != 0.0 {
                let mut w = (l.x - anchor.x) * hx;
                if snap {
                    w = (w / 6.0).round() * 6.0;
                }
                size.x = w.max(6.0);
                center_local.x = anchor.x + hx * size.x / 2.0;
            }
            if hy != 0.0 {
                let mut h = (l.y - anchor.y) * hy;
                if snap {
                    h = (h / 6.0).round() * 6.0;
                }
                size.y = h.max(6.0);
                center_local.y = anchor.y + hy * size.y / 2.0;
            }
            if shift && hx != 0.0 && hy != 0.0 {
                // Keep proportions on corner handles.
                let ratio = orig.size.x / orig.size.y;
                if size.x / size.y > ratio {
                    size.y = size.x / ratio;
                } else {
                    size.x = size.y * ratio;
                }
                center_local = pos2(anchor.x + hx * size.x / 2.0, anchor.y + hy * size.y / 2.0);
            }
            let center = orig.to_page(center_local);
            let id = *id;
            if let Some(s) = app.cur_mut().shape_mut(id) {
                s.size = size;
                s.center = center;
            }
            // A rack's height is a whole number of units, and its equipment stays on its own U.
            app.refit_rack(id, hy);
        }
        Drag::Rotate { id } => {
            let id = *id;
            if let Some(s) = app.cur_mut().shape_mut(id) {
                let d = p - s.center;
                let mut a = d.y.atan2(d.x).to_degrees() + 90.0;
                let step = if shift { 1.0 } else { 15.0 };
                a = (a / step).round() * step;
                s.angle = a.rem_euclid(360.0);
            }
        }
        Drag::Reshape { lead, handle, orig, start } => {
            let delta = p - *start;
            if delta.length() * zoom >= 3.0 {
                let (lead, handle, orig) = (*lead, *handle, orig.clone());
                let routing = app.cur().connector(lead).map(|c| c.routing).unwrap_or(Routing::RightAngle);
                let ends = app.cur().connector(lead).map(|c| { let ((a, _), (b, _)) = app.cur().connector_ends(c); (a, b) }).unwrap_or((Pos2::ZERO, Pos2::ZERO));
                let bends = crate::reshape::reshape(routing, ends, &orig, handle, delta, snap, (UNIFY_SCREEN_PX / zoom).clamp(2.0, 10.0));
                // What it would be with no snapping, so a snap that wasn't wanted can be undone from the right-click menu.
                let dragged = crate::reshape::reshape(routing, ends, &orig, handle, delta, snap, 0.0);
                if let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == lead) {
                    c.snap_undo = (dragged != bends).then(|| (bends.clone(), dragged));
                    c.waypoints = bends;
                }
            }
        }
        Drag::Freehand { points } => {
            if points.len() < crate::limits::MAX_FREEHAND_POINTS && points.last().is_none_or(|l| l.distance(p) * zoom >= 2.0) {
                points.push(p);
            }
        }
        Drag::ConnEnd { id, end_is_to } => {
            let (id, to) = (*id, *end_is_to);
            if let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                if to {
                    c.to = End::Free(p);
                } else {
                    c.from = End::Free(p);
                }
            }
        }
        _ => {}
    }
}

fn finish_drag(app: &mut App, p: Pos2, view: &View, additive: bool) {
    let drag = std::mem::replace(&mut app.drag, Drag::None);
    match drag {
        Drag::Move { moved, .. } => {
            if !moved {
                app.undo.pop();
            } else {
                app.fit_containers();
                // Equipment dropped in a rack drops into whole rack units.
                app.snap_to_racks();
            }
        }
        Drag::Resize { id, .. } => {
            // A rack dragged taller than its page makes the page bigger.
            if let Some(said) = app.fit_page_to_rack(id) {
                app.status = said;
            }
        }
        Drag::Marquee { start } => {
            let r = Rect::from_two_pos(start, p);
            let page = app.cur();
            let mut ids: Vec<Sel> = page.shapes.iter().filter(|s| !page.layer_blocked(s.layer) && r.contains_rect(s.bounds())).map(|s| Sel::Shape(s.id)).collect();
            for c in page.connectors.iter().filter(|c| !page.layer_blocked(c.layer)) {
                let path = page.connector_path(c);
                if path.iter().all(|q| r.contains(*q)) {
                    ids.push(Sel::Conn(c.id));
                }
            }
            if additive {
                for s in ids {
                    if !app.selection.contains(&s) {
                        app.selection.push(s);
                    }
                }
            } else {
                app.selection = ids;
            }
            let shape_ids = app.selected_shapes();
            for id in app.expand_groups(&shape_ids) {
                if !app.selection.contains(&Sel::Shape(id)) {
                    app.selection.push(Sel::Shape(id));
                }
            }
        }
        Drag::NewConnector { from, start, bends } => {
            if start.distance(p) * view.zoom < 8.0 {
                return;
            }
            let from_shape = from.glued_shape();
            let to = glue_at(app.cur(), p, view.zoom, from_shape);
            app.checkpoint();
            let id = app.doc.alloc_id();
            let mut c = Connector::new(id, from, to, app.default_routing);
            // A line with bends of its own is a Straight line through them.
            if !bends.is_empty() && c.routing == Routing::RightAngle {
                c.routing = Routing::Straight;
            }
            c.waypoints = bends;
            app.cur_mut().connectors.push(c);
            app.selection = vec![Sel::Conn(id)];
            app.status = "Connected".into();
        }
        Drag::ConnEnd { id, end_is_to } => {
            let other = app.cur().connector(id).map(|c| if end_is_to { c.from } else { c.to });
            let exclude = other.and_then(|e| e.glued_shape());
            let end = glue_at(app.cur(), p, view.zoom, exclude);
            if let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                if end_is_to {
                    c.to = end;
                } else {
                    c.from = end;
                }
            }
        }
        Drag::Freehand { mut points } => {
            points.push(p);
            app.finish_freehand(&points);
        }
        Drag::Draw { kind, start } => {
            let r = Rect::from_two_pos(start, p);
            if r.width() * view.zoom < 4.0 && r.height() * view.zoom < 4.0 {
                return;
            }
            match kind {
                Some(k) => {
                    let id = app.add_shape(k, r.center());
                    if let Some(s) = app.cur_mut().shape_mut(id) {
                        s.center = r.center();
                        s.size = r.size().max(vec2(6.0, 6.0));
                        s.text.clear();
                    }
                }
                None => {
                    let from = glue_at(app.cur(), start, view.zoom, None);
                    let to = glue_at(app.cur(), p, view.zoom, None);
                    app.checkpoint();
                    let id = app.doc.alloc_id();
                    let mut c = Connector::new(id, from, to, Routing::Straight);
                    c.end_arrow = ArrowHead::None;
                    c.style.line = Color32::from_gray(40);
                    app.cur_mut().connectors.push(c);
                    app.selection = vec![Sel::Conn(id)];
                }
            }
        }
        _ => {}
    }
}

/// Click on an AutoConnect arrow: add a copy of the shape in that direction and connect it.
fn auto_connect(app: &mut App, id: u64, dir: usize) {
    let Some(src) = app.cur().shape(id).cloned() else { return };
    let b = src.bounds();
    let gap = 72.0;
    let offset = match dir {
        0 => vec2(0.0, -(b.height() + gap)),
        1 => vec2(b.width() + gap, 0.0),
        2 => vec2(0.0, b.height() + gap),
        _ => vec2(-(b.width() + gap), 0.0),
    };
    app.checkpoint();
    let target_c = src.center + offset;
    // Reuse a shape already sitting there instead of stacking a new one.
    let existing = app.cur().shapes.iter().find(|s| s.id != id && s.bounds().contains(target_c)).map(|s| s.id);
    let new_id = match existing {
        Some(e) => e,
        None => {
            let nid = app.doc.alloc_id();
            let mut s = src.clone();
            s.id = nid;
            s.center = target_c;
            s.text = src.kind.default_text();
            s.group = None;
            app.cur_mut().shapes.push(s);
            nid
        }
    };
    let cid = app.doc.alloc_id();
    let c = Connector::new(cid, End::Point { shape: id, idx: dir }, End::Point { shape: new_id, idx: (dir + 2) % 4 }, app.default_routing);
    app.cur_mut().connectors.push(c);
    app.selection = vec![Sel::Shape(new_id)];
    app.status = "AutoConnect: added and connected a shape".into();
}

fn text_editor(app: &mut App, ui: &mut Ui, view: &View) {
    let Some(sel) = app.editing else { return };
    let page = app.cur();
    let (rect, style) = match sel {
        Sel::Shape(id) => match page.shape(id) {
            Some(s) => {
                let tr = render::text_rect_local(s);
                let c = view.to_screen(s.to_page(tr.center()));
                let size = (tr.size() * view.zoom).max(vec2(80.0, 26.0));
                (Rect::from_center_size(c, size), s.style)
            }
            None => {
                app.editing = None;
                return;
            }
        },
        Sel::Conn(id) => match page.connector(id) {
            Some(c) => {
                let mid = view.to_screen(polyline_mid(&page.connector_path(c)));
                (Rect::from_center_size(mid, vec2(140.0, 30.0)), c.style)
            }
            None => {
                app.editing = None;
                return;
            }
        },
    };
    let align = match style.align {
        HAlign::Left => egui::Align::LEFT,
        HAlign::Center => egui::Align::Center,
        HAlign::Right => egui::Align::RIGHT,
    };
    let font = FontId::proportional((style.font_size * view.zoom * 1.05).max(8.0));
    let frame = egui::Frame::new().fill(Color32::from_rgba_unmultiplied(255, 255, 255, 235)).stroke(Stroke::new(1.0, SELECT)).inner_margin(2);
    let resp = ui.put(
        rect,
        egui::TextEdit::multiline(&mut app.edit_text)
            .font(font)
            .text_color(Color32::from_gray(20))
            .align(egui::Align2([align, egui::Align::TOP]))
            .frame(frame)
            .desired_rows(1)
            .desired_width(rect.width()),
    );
    if app.edit_focus {
        resp.request_focus();
        app.edit_focus = false;
    } else if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.commit_edit();
    }
}

fn set_cursor(app: &App, ui: &Ui, resp: &Response, view: &View, hover: Option<u64>) {
    if !resp.contains_pointer() || app.editing.is_some() {
        return;
    }
    if app.brush.is_some() && matches!(app.drag, Drag::None) {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        return;
    }
    let icon = match &app.drag {
        Drag::Move { .. } => Some(CursorIcon::Grabbing),
        Drag::Rotate { .. } => Some(CursorIcon::Alias),
        Drag::NewConnector { .. } | Drag::ConnEnd { .. } | Drag::Draw { .. } | Drag::Freehand { .. } => Some(CursorIcon::Crosshair),
        _ => None,
    };
    let icon = icon.or_else(|| {
        let p = ui.input(|i| i.pointer.hover_pos())?;
        let pp = view.to_page(p);
        Some(match app.tool {
            Tool::Connector | Tool::Rectangle | Tool::Ellipse | Tool::Line | Tool::Freehand => CursorIcon::Crosshair,
            Tool::Text => CursorIcon::Text,
            Tool::Pan => CursorIcon::Grab,
            Tool::Pointer => match hit_test(app, view, pp, hover) {
                Hit::Resize(_, h) => match h {
                    0 | 4 => CursorIcon::ResizeNwSe,
                    2 | 6 => CursorIcon::ResizeNeSw,
                    1 | 5 => CursorIcon::ResizeVertical,
                    _ => CursorIcon::ResizeHorizontal,
                },
                Hit::Rotate(_) => CursorIcon::Alias,
                Hit::Auto(..) => CursorIcon::PointingHand,
                Hit::ConnPoint(..) | Hit::ConnEnd(..) => CursorIcon::Crosshair,
                Hit::Reshape(..) => CursorIcon::Grab,
                Hit::Shape(_) | Hit::Conn(_) => CursorIcon::Move,
                Hit::Empty => CursorIcon::Default,
            },
        })
    });
    if let Some(i) = icon {
        ui.ctx().set_cursor_icon(i);
    }
}
