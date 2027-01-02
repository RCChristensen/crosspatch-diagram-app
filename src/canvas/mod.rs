// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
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

mod hits;
mod mouse;
mod editor;

use editor::*;
use hits::*;
use mouse::*;

#[cfg(test)]
mod mouse_tests;

pub fn canvas(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    let ruler = if app.show_rulers { 20.0 } else { 0.0 };
    let rect = Rect::from_min_max(full.min + vec2(ruler, ruler), full.max);
    app.canvas_rect = rect;
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let painter = ui.painter_at(full);

    let page_size = app.cur().size();
    // A zoom or pan that is not a sane number (from a damaged setting or a runaway scroll) is put right before anything is drawn.
    if !app.zoom.is_finite() || app.zoom <= 0.0 {
        app.zoom = 1.0;
        app.need_fit = true;
    }
    app.zoom = app.zoom.clamp(0.02, 16.0);
    if !app.pan.x.is_finite() || !app.pan.y.is_finite() {
        app.pan = Vec2::ZERO;
        app.need_fit = true;
    }
    app.pan = app.pan.clamp(vec2(-1.0e7, -1.0e7), vec2(1.0e7, 1.0e7));
    if app.need_fit && rect.width() > 50.0 {
        let whole = ((rect.width() - 48.0) / page_size.x).min((rect.height() - 48.0) / page_size.y);
        let z = if app.fit_width { (rect.width() - 48.0) / page_size.x } else { whole };
        let z = if z.is_finite() { z.clamp(0.05, 4.0) } else { 1.0 };
        app.zoom = z;
        // Fit to width starts at the top of the page; the whole page is centred.
        app.pan = if app.fit_width { vec2((rect.width() - page_size.x * z) / 2.0, 24.0) } else { (rect.size() - page_size * z) / 2.0 };
        app.need_fit = false;
        app.fit_width = false;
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
    painter.rect_filled(rect, 0.0, canvas_bg());
    let page_rect = view.rect_to_screen(Rect::from_min_size(Pos2::ZERO, page_size));
    painter.rect_filled(page_rect.translate(vec2(3.0, 3.0)), 0.0, Color32::from_black_alpha(40));
    painter.rect_filled(page_rect, 0.0, app.cur().background);
    if app.show_grid && !app.hide_chrome_for_export && !app.presenting {
        draw_grid(&painter, &view, page_rect, page_size, app.cur().background, app.grid_step());
    }
    painter.rect_stroke(page_rect, 0.0, Stroke::new(1.0, Color32::from_gray(190)), egui::StrokeKind::Outside);
    if app.show_page_breaks && !app.hide_chrome_for_export && !app.presenting {
        crate::printing::draw_page_breaks(&painter, &view, page_rect, page_size, &app.print_setup);
    }

    // --- Shapes and connectors ---------------------------------------------------------
    let page_painter = painter.with_clip_rect(rect);
    // (The hand-drawn view is for the shapes and lines only, not for the handles and other aids drawn over them.)
    render::set_sketch(app.privacy.sketch_look && !app.hide_chrome_for_export);
    // The background page, underneath and not selectable.
    if let Some(bi) = app.background_index(app.page) {
        crate::background::draw_background(&page_painter, &view, &app.doc.pages[bi], &field_ctx);
    }
    crate::watermark::draw(&page_painter.with_clip_rect(page_rect.intersect(rect)), &view, app.cur());
    {
        let page = app.cur();
        // What is not near the drawing area is neither styled nor drawn (a shadow, glow or label can reach a little way outside a shape's box).
        let near = rect.expand(80.0);
        let on_screen = |b: Rect| {
            let sb = view.rect_to_screen(b);
            near.intersects(sb.expand(sb.width().max(sb.height()) * 0.5 + 40.0))
        };
        // Shapes are drawn behind the lines, except the ones set to sit in front of them (drawn after the lines, below).
        let editing_now = app.editing;
        let draw_shapes = |over: bool| {
            for s in page.shapes.iter().filter(|s| s.over_lines == over && !page.layer_hidden(s.layer) && (on_screen(s.bounds()) || editing_now == Some(Sel::Shape(s.id)))) {
            // Color-by-data rules recolor shapes (pictures get a colored outline).
            let ruled = crate::netdocs::styled_for_rules(page, s);
            if let Some((t, Some(c))) = &ruled {
                crate::netdocs::draw_halo(&page_painter, &view, t, *c);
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
            if editing_now == Some(Sel::Shape(s.id)) {
                let mut t = s.clone();
                t.text.clear();
                render::draw_shape(&page_painter, &view, &t, false);
            } else {
                render::draw_shape(&page_painter, &view, s, false);
            }
                    }
        };
        draw_shapes(false);
        let paths = page.connector_paths_in(Rect::from_min_max(view.to_page(near.min), view.to_page(near.max)));
        let port_spots = crate::netdocs::port_label_layout_with(page, &paths);
        // The lines of a selected shape glow red, so it is easy to follow where its links go among the crossings.
        let touching = if app.privacy.link_glow && !app.hide_chrome_for_export { connectors_of_selected_shapes(page, &app.selection) } else { Default::default() };
        for (id, path) in &paths {
            let Some(c) = page.connector(*id) else { continue };
            let sel = app.selection.contains(&Sel::Conn(c.id));
            if touching.contains(&c.id) {
                render::draw_link_glow(&page_painter, &view, path, c, &paths);
            }
            if app.editing == Some(Sel::Conn(c.id)) {
                let mut t = c.clone();
                t.text.clear();
                render::draw_connector_path(&page_painter, &view, path, &t, sel);
            } else {
                render::draw_connector_path(&page_painter, &view, path, c, sel);
            }
        }
        draw_shapes(true);
        render::set_sketch(false);
        // Port names are a top layer: no line is ever drawn over one. A device's pairs sit in a tinted box.
        crate::netdocs::draw_label_groups(&page_painter, &view, &crate::netdocs::port_label_groups(page, &port_spots));
        let pairs = crate::netdocs::pair_ends(page, &port_spots);
        for (id, path) in &paths {
            let Some(c) = page.connector(*id) else { continue };
            crate::netdocs::draw_port_labels(&page_painter, &view, path, c, port_spots.get(&c.id).copied(), pairs.get(&c.id).copied());
        }
        crate::netdocs::draw_legend(&page_painter, &view, page);
        crate::netdocs::draw_title_block(&page_painter, &view, page);
    }

    // --- Hover tracking (kept while the pointer is near the shape so arrows are reachable)
    let prev_hover: Option<u64> = ui.data(|d| d.get_temp(hover_id())).flatten();
    let dragging = !matches!(app.drag, Drag::None);
    let mut hover: Option<u64> = None;
    if let (Some(pp), false) = (pointer_page, dragging)
        && resp.contains_pointer() {
            let under = app.cur().hit_shape(pp).filter(|id| app.cur().shape(*id).is_some_and(|s| !s.kind.is_container()));
            hover = under.or_else(|| {
                prev_hover.filter(|id| app.cur().shape(*id).is_some_and(|s| s.bounds().expand((AUTO_GAP + 12.0) / view.zoom).contains(pp)))
            });
        }
    if dragging {
        hover = prev_hover;
    }
    ui.data_mut(|d| d.insert_temp(hover_id(), hover));

    // --- Interaction -------------------------------------------------------------------
    if !app.presenting {
        handle_drop(app, &resp, &view, &page_painter);
        handle_mouse(app, ui, &resp, &view, hover);
    }

    // --- Overlays ------------------------------------------------------------------------
    if !app.hide_chrome_for_export && !app.presenting {
        crate::rulerguides::draw(app, &page_painter, &view, rect);
        draw_selection(app, &page_painter, &view);
        crate::editpoints::overlay(app, ui, &resp, &view, &page_painter);
        crate::planning::draw_overlay(app, &page_painter, &view);
        crate::datalink::draw_data_graphics(app, &page_painter, &view);
        crate::datavisuals::draw_data_visuals(app, &page_painter, &view);
        app.draw_rule_problems(&page_painter, &view);
        app.draw_compare_marks(&page_painter, &view);
        app.draw_netcheck_marks(&page_painter, &view);
        app.draw_resilience_marks(&page_painter, &view);
        crate::fields::draw_header_footer(&page_painter, &view, app.cur(), &field_ctx);
        crate::pagelinks::draw_badges(app, &page_painter, &view);
        crate::shapetools::draw_lock_marks(&page_painter, &view, app.cur());
        crate::rack::draw_rulers(&page_painter, &view, app.cur());
        crate::findlayers::draw_comment_markers(app, &page_painter, &view);
        if !dragging || matches!(app.drag, Drag::NewConnector { .. } | Drag::ConnEnd { .. }) {
            draw_hover(app, &page_painter, &view, hover, pointer_page);
        }
        draw_drag_preview(app, &page_painter, &view, pointer_page, ui.input(|i| i.modifiers.shift));
    }
    if app.show_rulers {
        draw_rulers(app, &painter, full, rect, &view, pointer);
        if !app.presenting {
            crate::rulerguides::ruler_strips(app, ui, full, rect, &view);
        }
    }

    text_editor(app, ui, &view);
    crate::tags::show_hover_tip(app, &resp, pointer_page);
    context_menu(app, &resp);
    set_cursor(app, ui, &resp, &view, hover);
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
        Drag::ZoomBox { .. } => Some(CursorIcon::Crosshair),
        Drag::None if app.zoom_area_armed => Some(CursorIcon::ZoomIn),
        Drag::Rotate { .. } => Some(CursorIcon::Alias),
        Drag::Adjust { .. } => Some(CursorIcon::Grabbing),
        Drag::NewConnector { .. } | Drag::ConnEnd { .. } | Drag::Draw { .. } | Drag::Freehand { .. } | Drag::Arc { .. } | Drag::Wall { .. } => Some(CursorIcon::Crosshair),
        Drag::MovePoint { .. } | Drag::Vertex { .. } => Some(CursorIcon::Grabbing),
        _ => None,
    };
    let icon = icon.or_else(|| {
        let p = ui.input(|i| i.pointer.hover_pos())?;
        let pp = view.to_page(p);
        Some(match app.tool {
            Tool::Connector | Tool::Shape | Tool::Line | Tool::Freehand | Tool::Arc | Tool::Curve | Tool::Wall => CursorIcon::Crosshair,
            Tool::Text => CursorIcon::Text,
            Tool::Pan => CursorIcon::Grab,
            Tool::Pointer => match hit_test(app, view, pp, hover) {
                Hit::Resize(_, h) | Hit::BlockResize(h) => match h {
                    0 | 4 => CursorIcon::ResizeNwSe,
                    2 | 6 => CursorIcon::ResizeNeSw,
                    1 | 5 => CursorIcon::ResizeVertical,
                    _ => CursorIcon::ResizeHorizontal,
                },
                Hit::Rotate(_) | Hit::BlockRotate => CursorIcon::Alias,
                Hit::Adjust(_) => CursorIcon::Grab,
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

/// The lines that end on a selected shape (each once).
pub(crate) fn connectors_of_selected_shapes(page: &Page, selection: &[Sel]) -> std::collections::HashSet<u64> {
    let shapes: Vec<u64> = selection.iter().filter_map(|s| if let Sel::Shape(id) = s { Some(*id) } else { None }).collect();
    if shapes.is_empty() {
        return Default::default();
    }
    page.connectors.iter().filter(|c| [&c.from, &c.to].iter().any(|e| e.glued_shape().is_some_and(|id| shapes.contains(&id)))).map(|c| c.id).collect()
}
