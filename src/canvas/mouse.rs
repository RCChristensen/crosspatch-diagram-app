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
        // While a shape's corners are being edited, a corner under the pointer is dragged before anything else.
        if let Some(d) = crate::editpoints::begin_drag(app, view, start) {
            app.drag = d;
            return;
        }
        let hit = hit_test(app, view, start, hover);
        let own_point = hover.and_then(|id| app.cur().shape(id).filter(|s| !s.lock.pos).and_then(|s| s.custom_point_near(start, 6.0 / view.zoom)).map(|i| (id, i)));
        app.drag = match app.tool {
            Tool::Shape => Drag::Draw { kind: Some(app.draw_kind), start },
            Tool::Line => Drag::Draw { kind: None, start },
            Tool::Freehand => Drag::Freehand { points: vec![start] },
            Tool::Arc => Drag::Arc { start },
            Tool::Wall => Drag::Wall { start },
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
            // Option-drag on one of a shape's own connection points moves it (a plain drag starts a line from it).
            // (A point sitting right on a side's middle is found by its own search, since the side's point is hit first.)
            _ if mods.alt && own_point.is_some() => {
                let (id, idx) = own_point.unwrap();
                app.checkpoint();
                app.selection = vec![Sel::Shape(id)];
                Drag::MovePoint { id, idx }
            }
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
            update_drag(app, p, view, mods.shift, mods.alt);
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

pub(super) fn update_drag(app: &mut App, p: Pos2, view: &View, shift: bool, _alt: bool) {
    let snap = app.snap;
    let snap_step = app.snap_step();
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
            let center = orig.to_page(center_local);
            let id = *id;
            if let Some(s) = app.cur_mut().shape_mut(id) {
                s.size = size;
                s.center = center;
            }
            // A rack's height is a whole number of units, and its equipment stays on its own U.
            app.refit_rack(id, hy);
        }
        Drag::Vertex { id, path, idx } => {
            let (id, path, idx) = (*id, *path, *idx);
            crate::editpoints::move_vertex(app, id, path, idx, p);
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

pub(super) fn finish_drag(app: &mut App, p: Pos2, view: &View, additive: bool) {
    let drag = std::mem::replace(&mut app.drag, Drag::None);
    match drag {
        Drag::Move { moved, .. } => {
            if !moved {
                app.undo.pop();
            } else {
                app.fit_containers();
                // Equipment dropped in a rack drops into whole rack units; doors and windows snap into walls.
                app.snap_to_racks();
                app.snap_selected_openings();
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
