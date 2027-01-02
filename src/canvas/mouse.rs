// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Mouse handling: starting, carrying out and finishing a drag, drops, and connecting.

use super::*;

pub(super) fn handle_drop(app: &mut App, resp: &Response, view: &View, painter: &Painter) {
    use crate::stencils::StencilDrop;
    if let Some(drop) = resp.dnd_hover_payload::<StencilDrop>()
        && let Some(p) = resp.ctx.input(|i| i.pointer.hover_pos()) {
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
    if let Some(drop) = resp.dnd_release_payload::<StencilDrop>()
        && let Some(p) = resp.ctx.input(|i| i.pointer.hover_pos()) {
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

pub(super) fn handle_mouse(app: &mut App, ui: &Ui, resp: &Response, view: &View, hover: Option<u64>) {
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
        // Zoom to Area: this drag draws the box to zoom into, whatever is under it.
        if app.zoom_area_armed {
            app.zoom_area_armed = false;
            app.drag = Drag::ZoomBox { start };
            return;
        }
        // While a shape's corners are being edited, a corner under the pointer is dragged before anything else.
        if let Some(d) = crate::editpoints::begin_drag(app, view, start) {
            app.drag = d;
            return;
        }
        let hit = hit_test(app, view, start, hover);
        let own_point = hover.and_then(|id| app.cur().shape(id).filter(|s| !s.lock.pos).and_then(|s| s.custom_point_near(start, 6.0 / view.zoom)).map(|i| (id, i)));
        app.drag = match app.tool {
            Tool::Shape => Drag::Draw { kind: Some(app.draw_kind), start },
            // The Text tool draws the text box where it is dragged (a plain click places one of the usual size).
            Tool::Text => Drag::Draw { kind: Some(ShapeKind::Text), start },
            Tool::Line => Drag::Draw { kind: None, start },
            Tool::Freehand => Drag::Freehand { points: vec![start] },
            Tool::Arc => Drag::Arc { start },
            Tool::Wall => Drag::Wall { start },
            Tool::Connector => match hit {
                Hit::ConnPoint(id, i) => Drag::NewConnector { from: End::Point { shape: id, idx: i }, start, bends: Vec::new(), auto: false },
                Hit::Shape(id) if app.cur().shape(id).is_some_and(|s| !s.kind.is_container()) => {
                    // Starting near a side sticks to that spot; in the middle of the shape it picks a side itself.
                    let from = match glue_at(app.cur(), start, view.zoom, None) {
                        End::Free(_) => End::Shape { shape: id },
                        e => e,
                    };
                    Drag::NewConnector { from, start, bends: Vec::new(), auto: false }
                }
                // Starting on an existing line begins a junction: the new line leaves that line at that spot.
                Hit::Conn(cid) => {
                    let from = glue_end_at(app.cur(), start, view.zoom, None, None);
                    let from = if from.glued_line().is_some() { from } else { End::Free(start) };
                    let _ = cid;
                    Drag::NewConnector { from, start, bends: Vec::new(), auto: false }
                }
                Hit::ConnEnd(id, to) => Drag::ConnEnd { id, end_is_to: to },
                _ => Drag::NewConnector { from: End::Free(start), start, bends: Vec::new(), auto: false },
            },
            // Option-drag on one of a shape's own connection points moves it (a plain drag starts a line from it).
            // (A point sitting right on a side's middle is found by its own search, since the side's point is hit first.)
            _ if mods.alt && own_point.is_some() => {
                let (id, idx) = own_point.unwrap();
                app.checkpoint();
                app.selection = vec![Sel::Shape(id)];
                Drag::MovePoint { id, idx }
            }
            _ => match hit {
                // The port name next to a connection point of the selected line is grabbed and slid along the line.
                _ if crate::linelabels::port_label_target(app, start, view.zoom).is_some() => {
                    let (id, at_start) = crate::linelabels::port_label_target(app, start, view.zoom).unwrap();
                    app.checkpoint();
                    Drag::PortLabel { id, start: at_start }
                }
                Hit::Rotate(id) => {
                    app.checkpoint();
                    Drag::Rotate { id }
                }
                Hit::Adjust(id) => {
                    app.checkpoint();
                    Drag::Adjust { id }
                }
                Hit::BlockResize(h) => app.begin_block(Some(h), start),
                Hit::BlockRotate => app.begin_block(None, start),
                Hit::Resize(id, _) if app.cur().shape(id).is_some_and(|s| s.lock.size) => {
                    app.status = "This shape's size is locked (right-click > Lock to change that)".into();
                    Drag::None
                }
                Hit::Resize(id, h) => {
                    app.checkpoint();
                    let orig = app.cur().shape(id).unwrap().clone();
                    // A lane's neighbors follow its edges; only upright lanes that are not locked take part.
                    let lanes = if orig.kind == ShapeKind::Swimlane && orig.angle == 0.0 { app.cur().shapes.iter().filter(|s| s.kind == ShapeKind::Swimlane && s.id != id && s.angle == 0.0 && !s.lock.size && !s.lock.pos).map(|s| (s.id, s.bounds())).collect() } else { Vec::new() };
                    Drag::Resize { id, handle: h, orig, lanes }
                }
                Hit::ConnEnd(id, to) => {
                    app.checkpoint();
                    Drag::ConnEnd { id, end_is_to: to }
                }
                Hit::Auto(id, i) => {
                    let idx = i;
                    Drag::NewConnector { from: End::Point { shape: id, idx }, start, bends: Vec::new(), auto: true }
                }
                Hit::ConnPoint(id, i) => Drag::NewConnector { from: End::Point { shape: id, idx: i }, start, bends: Vec::new(), auto: false },
                Hit::Reshape(lead, h) => begin_reshape(app, lead, h, start),
                // The text of a selected line is grabbed and slid along the line.
                Hit::Conn(id) if app.selection == vec![Sel::Conn(id)] && app.cur().connector(id).is_some_and(|c| crate::linelabels::label_hit(app.cur(), c, start, view.zoom)) => {
                    app.checkpoint();
                    Drag::Label { id }
                }
                Hit::Conn(id) => {
                    if !app.selection.contains(&Sel::Conn(id)) {
                        app.selection = vec![Sel::Conn(id)];
                        app.select_group_of_line(id);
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
                        app.click_select(id, additive);
                    }
                    let mut d = begin_move(app, start, Some(id));
                    // Holding Option while dragging a shape copies it.
                    if let Drag::Move { copy, .. } = &mut d {
                        *copy = mods.alt;
                    }
                    d
                }
                Hit::Empty => match crate::rulerguides::near(app.cur(), start, crate::rulerguides::GRAB_PX / view.zoom) {
                    // A guide line on empty page is picked up (shapes and lines on top of it are grabbed first).
                    Some(idx) => {
                        app.checkpoint();
                        Drag::Guide { idx }
                    }
                    None => {
                        if !additive {
                            app.selection.clear();
                        }
                        Drag::Marquee { start }
                    }
                },
            },
        };
    }

    if resp.dragged_by(PointerButton::Primary)
        && let Some(cp) = cur {
            let p = view.to_page(cp);
            // Space while dragging a new line puts a bend where the pointer is.
            if let Drag::NewConnector { start, bends, .. } = &mut app.drag
                && start.distance(p) * view.zoom >= 8.0 {
                    if bends.len() < crate::limits::MAX_BENDS && ui.input(|i| i.key_pressed(egui::Key::Space)) {
                        bends.push(if app.snap { pos2((p.x / 6.0).round() * 6.0, (p.y / 6.0).round() * 6.0) } else { p });
                    }
                    app.status = "Press Space to add a bend while you drag; let go on the device to finish".into();
                }
            app.free_move = mods.command;
            update_drag(app, p, view, mods.shift, mods.alt);
        }

    if resp.drag_stopped() {
        if let Some(cp) = cur.or(press_origin) {
            let p = view.to_page(cp);
            finish_drag(app, p, view, additive, mods.shift);
            // Activation bars follow the messages they are drawn from.
            app.refresh_activation_bars();
            // A line that ended on a named port takes its name.
            app.name_ports_on_lines();
        }
        app.drag = Drag::None;
        app.guides.clear();
        app.gap_marks.clear();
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
        if let Some(id) = cur.and_then(|c| crate::findlayers::comment_at(app, view, c)) {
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
            (Tool::Curve, _) => app.curve_click(p, view.zoom),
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
            // Option-click picks the shape underneath: again and again to go down through a pile of shapes.
            (_, Hit::Shape(_)) if mods.alt => app.select_underneath(p),
            (_, Hit::Shape(id)) => app.click_select(id, additive),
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
            (_, Hit::Empty)
                if !additive => {
                    app.selection.clear();
                }
            _ => {}
        }
    }

    if resp.double_clicked() && app.edit_pts.is_none() {
        if app.tool == Tool::Curve {
            app.finish_curve(false);
            return;
        }
        let p = view.to_page(cur.unwrap_or_default());
        // Double-clicking a line of shape data under a device (its IP address...) edits that value.
        let data_hit = crate::datalink::data_graphic_at(app.cur(), p);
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

pub(super) fn begin_move(app: &mut App, start: Pos2, primary: Option<u64>) -> Drag {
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
    // The lines that are joined to nothing and lie inside a container travel with it, like the shapes.
    let free_inside: Vec<u64> = page
        .connectors
        .iter()
        .filter(|c| matches!(c.from, End::Free(_)) && matches!(c.to, End::Free(_)))
        .filter(|c| containers.iter().any(|r| page.connector_path(c).iter().all(|q| r.contains(*q))))
        .map(|c| c.id)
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
        .filter(|c| app.selection.contains(&Sel::Conn(c.id)) || free_inside.contains(&c.id))
        .map(|c| (c.id, c.from, c.to))
        .collect();
    // A line with its own bends keeps its shape when everything it joins moves together.
    let moving: Vec<u64> = orig.iter().map(|o| o.0).collect();
    let wp_orig: Vec<(u64, Vec<Pos2>)> = page
        .connectors
        .iter()
        .filter(|c| !c.waypoints.is_empty())
        .filter(|c| {
            let selected = app.selection.contains(&Sel::Conn(c.id)) || free_inside.contains(&c.id);
            let travels = |e: &End| match e.glued_shape() {
                Some(s) => moving.contains(&s),
                None => selected,
            };
            // Lines with both ends traveling keep their shape; a right-angle line with only one end traveling has its last bends follow that end.
            (travels(&c.from) && travels(&c.to)) || (c.routing == Routing::RightAngle && c.waypoints.len() >= 2 && (travels(&c.from) || travels(&c.to)))
        })
        .map(|c| (c.id, c.waypoints.clone()))
        .collect();
    if locked > 0 {
        app.status = format!("{locked} shape(s) can't move: their position is locked");
    }
    Drag::Move { start, orig, conn_orig, wp_orig, moved: false, primary: primary.unwrap_or(0), copy: false }
}

/// Start dragging a bend or stretch of a line (its lead, if it is one of several links side by side).
pub(super) fn begin_reshape(app: &mut App, lead: u64, handle: crate::reshape::Handle, start: Pos2) -> Drag {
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

pub(super) fn update_drag(app: &mut App, p: Pos2, view: &View, shift: bool, alt: bool) {
    // Option-drag: the first movement leaves a copy behind and carries the copies away.
    if matches!(app.drag, Drag::Move { copy: true, moved: false, .. }) {
        app.start_copy_drag();
    }
    // ⌘ held: free movement, nothing snaps.
    let free = app.free_move;
    let snap = app.snap && !free;
    let snap_step = app.snap_step();
    let guides_on = app.show_guides && !free;
    let zoom = view.zoom;
    match &mut app.drag {
        Drag::Move { start, orig, conn_orig, wp_orig, moved, primary, .. } => {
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
            app.gap_marks.clear();
            if let Some(ps) = app.cur().shape(primary).cloned() {
                let o = orig.iter().find(|o| o.0 == primary).map(|o| o.1).unwrap_or(ps.center);
                let mut snapped = (false, false);
                if guides_on {
                    // The box around everything being moved (one shape, or the whole selection) snaps to the other shapes' edges and middles, and to equal gaps.
                    let page = app.cur();
                    let boxr = orig.iter().filter_map(|(id, c)| page.shape(*id).map(|s| Rect::from_center_size(*c + delta, s.bounds().size()))).fold(Rect::NOTHING, |a, b| a.union(b));
                    let others: Vec<Rect> = page.shapes.iter().filter(|s| !moving.contains(&s.id)).map(|s| s.bounds()).collect();
                    let (gx, gy) = (crate::rulerguides::positions(page, true), crate::rulerguides::positions(page, false));
                    let sn = crate::smartguides::snap_move_with(boxr, &others, &gx, &gy, 6.0 / zoom);
                    delta += vec2(sn.dx, sn.dy);
                    snapped = sn.held;
                    app.guides = sn.guides;
                    app.gap_marks = sn.gaps;
                }
                // A port of a moving shape joined to a port of a shape that stays put lines up with it exactly when it comes close, so the line between them can be dead straight.
                if !free {
                    let (ax, ay) = crate::connpoints::align_joined_ports(app.cur(), &orig, &moving, delta, 6.0 / zoom, snapped);
                    // The red alignment line is drawn through the ports, like the lines for edges and middles.
                    if let Some((dx, line)) = ax {
                        delta.x += dx;
                        snapped.0 = true;
                        app.guides.push((true, line));
                    }
                    if let Some((dy, line)) = ay {
                        delta.y += dy;
                        snapped.1 = true;
                        app.guides.push((false, line));
                    }
                }
                if snap {
                    let g = snap_step;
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
                    let moves = |e: &End| e.glued_shape().is_some_and(|s| moving.contains(&s));
                    let free_moves = |e: &End| e.glued_shape().is_none() && conn_orig.iter().any(|o| o.0 == *id);
                    let (start_moves, end_moves) = (moves(&c.from) || free_moves(&c.from), moves(&c.to) || free_moves(&c.to));
                    c.waypoints = if start_moves && end_moves { w.iter().map(|q| *q + delta).collect() } else { follow_moved_end(w, delta, start_moves) };
                }
            }
            // A port-channel oval can only slide along its line.
            let ovals: Vec<u64> = orig.iter().map(|o| o.0).filter(|id| app.cur().shape(*id).is_some_and(|s| s.bundle_of.is_some())).collect();
            for id in ovals {
                app.slide_bundle_oval(id);
            }
        }
        Drag::Resize { id, handle, orig, lanes } => {
            let (id, handle, orig, lanes) = (*id, *handle, orig.clone(), lanes.clone());
            let (hx, hy) = handle_dirs()[handle];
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
            if orig.keep_ratio && (hx == 0.0) != (hy == 0.0) && orig.size.y > 0.0 {
                // A side handle on a ratio-locked shape stretches the other way as well, about the middle.
                let ratio = orig.size.x / orig.size.y;
                if hx != 0.0 {
                    size.y = size.x / ratio;
                } else {
                    size.x = size.y * ratio;
                }
                center_local = pos2(if hx != 0.0 { anchor.x + hx * size.x / 2.0 } else { 0.0 }, if hy != 0.0 { anchor.y + hy * size.y / 2.0 } else { 0.0 });
            }
            if (shift || orig.keep_ratio) && hx != 0.0 && hy != 0.0 {
                // Keep proportions on corner handles.
                let ratio = orig.size.x / orig.size.y;
                if size.x / size.y > ratio {
                    size.y = size.x / ratio;
                } else {
                    size.x = size.y * ratio;
                }
                center_local = pos2(anchor.x + hx * size.x / 2.0, anchor.y + hy * size.y / 2.0);
            }
            let mut center = orig.to_page(center_local);
            app.guides.clear();
            app.gap_marks.clear();
            // An upright shape's dragged edge snaps to the edges and middles of the other shapes, and a lane's neighbors follow its edges.
            let mut followers: Vec<(u64, Rect)> = Vec::new();
            if orig.angle == 0.0 && !orig.keep_ratio && !shift {
                if guides_on {
                    let others: Vec<Rect> = app.cur().shapes.iter().filter(|s| s.id != id).map(|s| s.bounds()).collect();
                    let thr = 6.0 / zoom;
                    for (x, h) in [(true, hx), (false, hy)] {
                        if h == 0.0 {
                            continue;
                        }
                        let (c, sz) = if x { (center.x, size.x) } else { (center.y, size.y) };
                        let rg = crate::rulerguides::positions(app.cur(), x);
                        if let Some((d, line)) = crate::smartguides::snap_edge(c + h * sz / 2.0, &others, &rg, x, thr)
                            && sz + h * d >= 6.0
                        {
                            if x {
                                size.x += h * d;
                                center.x += d / 2.0;
                            } else {
                                size.y += h * d;
                                center.y += d / 2.0;
                            }
                            app.guides.push((x, line));
                        }
                    }
                }
                if !lanes.is_empty() && !alt {
                    let (old, mut new) = (orig.bounds(), Rect::from_center_size(center, size));
                    new = crate::lanes::clamp_to_neighbors(old, new, &lanes);
                    size = new.size();
                    center = new.center();
                    followers = crate::lanes::follow(old, new, &lanes);
                }
            }
            let page = app.cur_mut();
            if let Some(s) = page.shape_mut(id) {
                s.size = size;
                s.center = center;
            }
            for (lid, r) in followers {
                if let Some(s) = page.shape_mut(lid) {
                    s.size = r.size();
                    s.center = r.center();
                }
            }
            // A rack's height is a whole number of units, and its equipment stays on its own U.
            app.refit_rack(id, hy);
        }
        Drag::Vertex { id, path, idx } => {
            let (id, path, idx) = (*id, *path, *idx);
            crate::editpoints::move_vertex(app, id, path, idx, p);
        }
        Drag::Guide { idx } => {
            let idx = *idx;
            crate::rulerguides::move_guide(app, idx, p);
        }
        Drag::Block { handle, area, start, origin } => {
            let (handle, area, start) = (*handle, *area, *start);
            let origin = crate::blockselect::BlockStart { shapes: origin.shapes.clone(), conns: origin.conns.clone() };
            crate::blockselect::update(app, handle, area, start, &origin, p, shift);
        }
        Drag::Label { id } => {
            let id = *id;
            crate::linelabels::move_label(app, id, p);
        }
        Drag::PortLabel { id, start } => {
            let (id, start) = (*id, *start);
            crate::linelabels::move_port_label(app, id, start, p);
        }
        Drag::Adjust { id } => {
            let id = *id;
            if let Some(s) = app.cur_mut().shape_mut(id) {
                s.set_adjust_from_page(p);
            }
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
        Drag::MovePoint { id, idx } => {
            let (id, idx) = (*id, *idx);
            if let Some(s) = app.cur_mut().shape_mut(id) {
                // Fractions are kept inside the shape, and the pointer sticks to the nearest side when it is close to one.
                let mut f = s.point_fractions(p);
                for edge in [-0.5f32, 0.5] {
                    if (f.x - edge).abs() * s.size.x * zoom < 6.0 {
                        f.x = edge;
                    }
                    if (f.y - edge).abs() * s.size.y * zoom < 6.0 {
                        f.y = edge;
                    }
                }
                if let Some(slot) = idx.checked_sub(4).and_then(|i| s.custom_points.get_mut(i)) {
                    *slot = f;
                }
            }
            app.status = "Moving the connection point: let go where you want it".into();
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

pub(super) fn finish_drag(app: &mut App, p: Pos2, view: &View, additive: bool, shift: bool) {
    let drag = std::mem::replace(&mut app.drag, Drag::None);
    match drag {
        Drag::Move { moved, orig, .. } => {
            if !moved {
                app.undo.pop();
            } else {
                // On a generated Gantt chart a bar dropped on the page is turned into dates, and the tasks waiting for it follow.
                let ids: Vec<u64> = orig.iter().map(|(id, _)| *id).collect();
                if app.cur().generated.as_ref().is_some_and(|g| g.kind == "gantt") {
                    let mut page = app.cur().clone();
                    let said = crate::wizards::reschedule(&mut page, &ids, &mut || app.doc.alloc_id());
                    if let Some(said) = said {
                        *app.cur_mut() = page;
                        app.status = said;
                    }
                }
                app.fit_containers();
                // Equipment dropped in a rack drops into whole rack units; doors and windows snap into walls.
                app.snap_to_racks();
                app.snap_selected_openings();
                // A single shape dropped on a line splits the line so it runs through the shape.
                if let [(only, _)] = orig.as_slice() {
                    app.split_line_with_shape(*only);
                }
            }
        }
        Drag::Guide { idx } => crate::rulerguides::finish_guide(app, idx, view.to_screen(p)),
        Drag::ZoomBox { start } => {
            let r = Rect::from_two_pos(start, p);
            if r.width() * view.zoom < 6.0 || r.height() * view.zoom < 6.0 {
                app.status = "Zoom to Area: drag a box around what to zoom into".into();
            } else {
                app.zoom_to_rect(r);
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
            app.add_group_lines();
        }
        Drag::NewConnector { from, start, bends, auto } => {
            if start.distance(p) * view.zoom < 8.0 {
                return;
            }
            let from_shape = from.glued_shape();
            let to = glue_end_at(app.cur(), p, view.zoom, from_shape, None);
            // Shift-drag from a hover arrow onto open page: a connected copy of the shape lands where you let go.
            if auto && shift && matches!(to, End::Free(_))
                && let End::Point { shape, idx } = from
                && idx < 4
            {
                app.checkpoint();
                let new_id = add_connected_copy(app, shape, idx, p);
                app.selection = vec![Sel::Shape(new_id)];
                app.status = "AutoConnect: dropped a connected copy of the shape".into();
                return;
            }
            app.checkpoint();
            let id = app.doc.alloc_id();
            let mut c = Connector::new(id, from, to, app.default_routing);
            // A line with bends of its own is a Straight line through them.
            if !bends.is_empty() && c.routing == Routing::RightAngle {
                c.routing = Routing::Straight;
            }
            c.waypoints = bends;
            if c.waypoints.is_empty() && crate::ops::is_direct_pair(app.cur(), &c.from, &c.to) {
                crate::ops::apply_direct_look(&mut c);
            } else if crate::ops::is_port_link(app.cur(), &c.from, &c.to) {
                // Port to port, wherever the devices are: the same small dots, with the route as drawn.
                crate::ops::apply_port_link_look(&mut c);
            }
            // The Depends On pen: the line is a "needs" line (from what needs to what it needs).
            let pen = app.draw_role.filter(|_| app.tool == Tool::Connector);
            if let Some(role) = pen {
                role.apply(&mut c);
            }
            app.cur_mut().connectors.push(c);
            app.selection = vec![Sel::Conn(id)];
            app.status = if pen.is_some() { "Depends On line added (it points at what it needs). Keep drawing, or press Esc".into() } else { "Connected".into() };
        }
        Drag::ConnEnd { id, end_is_to } => {
            let other = app.cur().connector(id).map(|c| if end_is_to { c.from } else { c.to });
            let exclude = other.and_then(|e| e.glued_shape());
            let end = glue_end_at(app.cur(), p, view.zoom, exclude, Some(id));
            if let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                if end_is_to {
                    c.to = end;
                } else {
                    c.from = end;
                }
            }
            // A line that is plain (an arrowhead at its end, none at its start) and is now joined port to port takes the small dots.
            let plain_port_link = app.cur().connector(id).is_some_and(|c| c.start_arrow == ArrowHead::None && c.end_arrow == ArrowHead::Filled && crate::ops::is_port_link(app.cur(), &c.from, &c.to));
            if plain_port_link && let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                crate::ops::apply_port_link_look(c);
            }
        }
        Drag::Freehand { mut points } => {
            points.push(p);
            app.finish_freehand(&points);
        }
        Drag::Arc { start } => app.finish_arc(start, p, additive),
        Drag::Wall { start } => app.finish_wall(start, p),
        Drag::MovePoint { .. } => app.status = "Connection point moved".into(),
        Drag::Vertex { id, .. } => crate::editpoints::finish_vertex(app, id),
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
                    // A text box drawn with the Text tool is ready for typing, and then it's the pointer again.
                    if k == ShapeKind::Text && app.tool == Tool::Text {
                        app.start_edit(Sel::Shape(id), None);
                        app.tool = Tool::Pointer;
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

/// A copy of shape `id` centered at `at`, joined to it by a new line from its side `dir` (0 up, 1 right, 2 down, 3 left) to the copy's opposite side.
fn add_connected_copy(app: &mut App, id: u64, dir: usize, at: Pos2) -> u64 {
    let Some(src) = app.cur().shape(id).cloned() else { return id };
    let nid = app.doc.alloc_id();
    let mut s = src.clone();
    s.id = nid;
    s.center = at;
    s.text = src.kind.default_text();
    s.group = None;
    app.cur_mut().shapes.push(s);
    let cid = app.doc.alloc_id();
    let c = Connector::new(cid, End::Point { shape: id, idx: dir }, End::Point { shape: nid, idx: (dir + 2) % 4 }, app.default_routing);
    app.cur_mut().connectors.push(c);
    nid
}

/// Click on an AutoConnect arrow: add a copy of the shape in that direction and connect it.
pub(super) fn auto_connect(app: &mut App, id: u64, dir: usize) {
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

/// The bends of a right-angle line when only one of its ends moves by `delta`: the bend next to that end goes with it, and the bend before that one
/// slides along so the stretch between them stays straight (the lanes and bends farther away stay where they were).
pub(crate) fn follow_moved_end(bends: &[Pos2], delta: Vec2, at_start: bool) -> Vec<Pos2> {
    let mut out = bends.to_vec();
    let n = out.len();
    if n < 2 {
        return out;
    }
    let (near, next) = if at_start { (0, 1) } else { (n - 1, n - 2) };
    let (a, b) = (bends[near], bends[next]);
    out[near] = a + delta;
    if (a.y - b.y).abs() < 0.5 {
        out[next].y += delta.y;
    } else if (a.x - b.x).abs() < 0.5 {
        out[next].x += delta.x;
    }
    out
}
