// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon: tab strip plus grouped command buttons with painted icons.

use crate::app::*;
use crate::model::*;
use crate::render::{self, darken, lighten};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, epaint::PathShape, pos2,
    vec2,
};

fn big_button(ui: &mut Ui, icon: Icon, label: &str, active: bool, tip: &str) -> Response {
    let (label, tip) = (&*crate::locale::t(label), &*crate::locale::t(tip));
    // The label wraps at 64 points, but never inside a word: a word longer than that (a long word in another language) widens the button instead of
    // leaving a stray letter on the next row.
    let font = FontId::proportional(11.5);
    let longest_word = label.split_whitespace().map(|w| ui.painter().layout_no_wrap(w.to_string(), font.clone(), gray(40)).size().x).fold(0.0f32, f32::max);
    // Only two rows of words fit under the picture: a label that would need a third row (and be cut off by the bottom of the button) gets a wider button instead.
    let mut galley = ui.painter().layout(label.to_string(), font.clone(), gray(40), 64.0f32.max(longest_word + 1.0));
    for wrap in [80.0f32, 96.0, 112.0, 128.0] {
        if galley.rows.len() <= 2 {
            break;
        }
        galley = ui.painter().layout(label.to_string(), font.clone(), gray(40), wrap.max(longest_word + 1.0));
    }
    let w = galley.size().x.max(32.0) + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 68.0), Sense::click());
    a11y_button(ui, &resp, label, Some(active));
    let p = ui.painter();
    if active {
        p.rect(rect, 3.0, if is_dark() { Color32::from_rgb(0x4A, 0x5C, 0x80) } else { Color32::from_rgb(0xC9, 0xDA, 0xF2) }, Stroke::new(1.0, Color32::from_rgb(0x9A, 0xB8, 0xE3)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect(rect, 3.0, accent_wash(), Stroke::new(1.0, Color32::from_rgb(0xB9, 0xCE, 0xEC)), egui::StrokeKind::Inside);
    }
    let ir = Rect::from_center_size(pos2(rect.center().x, rect.min.y + 20.0), vec2(28.0, 28.0));
    draw_icon(p, ir, icon);
    let gpos = pos2(rect.center().x, rect.min.y + 38.0);
    let gw = galley.size().x;
    p.galley(pos2(gpos.x - gw / 2.0, gpos.y), galley, gray(40));
    resp.on_hover_text(tip)
}

fn small_button(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
    small_button_drawn(ui, label, active, |p, r| draw_icon(p, r, icon))
}

/// A small ribbon button whose 16-pixel picture is painted by `draw`.
fn small_button_drawn(ui: &mut Ui, label: &str, active: bool, draw: impl FnOnce(&Painter, Rect)) -> Response {
    let label = &*crate::locale::t(label);
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.5), gray(40));
    let w = galley.size().x + 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 21.0), Sense::click());
    a11y_button(ui, &resp, label, Some(active));
    let p = ui.painter();
    if active {
        p.rect(rect, 3.0, if is_dark() { Color32::from_rgb(0x4A, 0x5C, 0x80) } else { Color32::from_rgb(0xC9, 0xDA, 0xF2) }, Stroke::new(1.0, Color32::from_rgb(0x9A, 0xB8, 0xE3)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 3.0, accent_wash());
    }
    draw(p, Rect::from_min_size(rect.min + vec2(4.0, 2.5), vec2(16.0, 16.0)));
    p.galley(pos2(rect.min.x + 24.0, rect.center().y - galley.size().y / 2.0), galley, gray(40));
    resp
}

/// The height of the tallest group drawn this frame (as f32 bits), so a test can check that no tab runs out of the ribbon's card.
static TALLEST_GROUP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A labeled ribbon group with a separator on its right.
fn group(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    let label = &*crate::locale::t(label);
    let mut row_h = 0.0;
    let resp = ui
        .vertical(|ui| {
            let inner = ui.horizontal(|ui| {
                ui.set_min_height(92.0);
                ui.spacing_mut().item_spacing.x = 2.0;
                add(ui);
            });
            row_h = inner.response.rect.height();
            let w = inner.response.rect.width().max(40.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, 14.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.5), gray(110));
        })
        .response;
    let h = row_h + 14.0;
    if h > f32::from_bits(TALLEST_GROUP.load(std::sync::atomic::Ordering::Relaxed)) {
        TALLEST_GROUP.store(h.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
    let x = resp.rect.max.x + 5.0;
    ui.add_space(10.0);
    ui.painter().line_segment([pos2(x, resp.rect.min.y + 6.0), pos2(x, resp.rect.max.y - 4.0)], Stroke::new(1.0, gray(226)));
}

fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui);
    });
}

/// Palette like the Office color picker: a row of theme colors with tints/shades.
fn color_palette(ui: &mut Ui, mut on_pick: impl FnMut(Color32)) {
    let base = [
        Color32::WHITE,
        Color32::BLACK,
        Color32::from_rgb(0xE7, 0xE6, 0xE6),
        Color32::from_rgb(0x44, 0x54, 0x6A),
        Color32::from_rgb(0x44, 0x72, 0xC4),
        Color32::from_rgb(0xED, 0x7D, 0x31),
        Color32::from_rgb(0xA5, 0xA5, 0xA5),
        Color32::from_rgb(0xFF, 0xC0, 0x00),
        Color32::from_rgb(0x5B, 0x9B, 0xD5),
        Color32::from_rgb(0x70, 0xAD, 0x47),
    ];
    ui.label(RichText::new(&*crate::locale::t("Theme Colors")).size(11.0).color(gray(90)));
    for row in 0..6 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            for b in base {
                let c = match row {
                    0 => b,
                    1 => lighten(b, 0.8),
                    2 => lighten(b, 0.6),
                    3 => lighten(b, 0.4),
                    4 => darken(b, 0.25),
                    _ => darken(b, 0.5),
                };
                let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                ui.painter().rect(r, 0.0, c, Stroke::new(1.0, if resp.hovered() { Color32::from_rgb(0xF0, 0x8C, 0x00) } else { gray(200) }), egui::StrokeKind::Inside);
                if resp.clicked() {
                    on_pick(c);
                    ui.close();
                }
            }
        });
        if row == 0 {
            ui.add_space(4.0);
        }
    }
    ui.add_space(4.0);
    ui.label(RichText::new(&*crate::locale::t("Standard Colors")).size(11.0).color(gray(90)));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
        for c in [
            (0xC0, 0x00, 0x00),
            (0xFF, 0x00, 0x00),
            (0xFF, 0xC0, 0x00),
            (0xFF, 0xFF, 0x00),
            (0x92, 0xD0, 0x50),
            (0x00, 0xB0, 0x50),
            (0x00, 0xB0, 0xF0),
            (0x00, 0x70, 0xC0),
            (0x00, 0x20, 0x60),
            (0x70, 0x30, 0xA0),
        ] {
            let c = Color32::from_rgb(c.0, c.1, c.2);
            let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
            ui.painter().rect(r, 0.0, c, Stroke::new(1.0, if resp.hovered() { Color32::from_rgb(0xF0, 0x8C, 0x00) } else { gray(200) }), egui::StrokeKind::Inside);
            if resp.clicked() {
                on_pick(c);
                ui.close();
            }
        }
    });
}

fn menu_small(ui: &mut Ui, icon: Icon, label: &str, add: impl FnOnce(&mut Ui)) {
    let resp = small_button(ui, icon, &format!("{label} {SYM_OPEN}"), false);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(170.0);
        add(ui);
    });
}

/// The shapes the Shapes drop-down offers to draw, in groups.
const DRAWABLE_SHAPES: &[(&str, &[ShapeKind])] = &[
    (
        "Basic",
        &[
            ShapeKind::Rectangle,
            ShapeKind::RoundedRect,
            ShapeKind::Square,
            ShapeKind::Ellipse,
            ShapeKind::Circle,
            ShapeKind::Triangle,
            ShapeKind::RightTriangle,
            ShapeKind::Diamond,
            ShapeKind::Pentagon,
            ShapeKind::Hexagon,
            ShapeKind::Octagon,
            ShapeKind::Star,
            ShapeKind::Cross,
            ShapeKind::Parallelogram,
            ShapeKind::Trapezoid,
        ],
    ),
    (
        "Arrows",
        &[ShapeKind::ArrowRight, ShapeKind::ArrowLeft, ShapeKind::ArrowUp, ShapeKind::ArrowDown, ShapeKind::ArrowLeftRight, ShapeKind::Chevron, ShapeKind::Pentagon5Arrow],
    ),
    (
        "Flowchart",
        &[
            ShapeKind::Process,
            ShapeKind::Decision,
            ShapeKind::Terminator,
            ShapeKind::Data,
            ShapeKind::Document,
            ShapeKind::MultiDocument,
            ShapeKind::PredefinedProcess,
            ShapeKind::ManualInput,
            ShapeKind::Preparation,
            ShapeKind::Database,
            ShapeKind::OnPageRef,
            ShapeKind::OffPageRef,
            ShapeKind::Delay,
            ShapeKind::Display,
        ],
    ),
    ("Callouts and notes", &[ShapeKind::Note, ShapeKind::Callout, ShapeKind::Cloud, ShapeKind::Container]),
];

/// One drop-down of every shape that can be drawn on the page. The button shows the shape last picked; choosing a shape
/// makes the Shapes tool draw it, by dragging out its size, until the Pointer tool or Esc.
fn shapes_menu(app: &mut App, ui: &mut Ui) {
    let kind = app.draw_kind;
    let label = format!("{} {SYM_OPEN}", kind.label());
    let resp = small_button_drawn(ui, &label, app.tool == Tool::Shape, |p, r| render::draw_stencil_icon(p, r, kind, Color32::from_rgb(0xDD, 0xE8, 0xF7), gray(70)))
        .on_hover_text(&*crate::locale::t("Pick a shape, then drag on the page to draw it. Esc or the Pointer tool stops."));
    egui::Popup::menu(&resp).show(|ui| {
        if let Some(k) = shape_grid(ui, Some(app.draw_kind)) {
            app.draw_kind = k;
            app.tool = Tool::Shape;
        }
    });
}

/// The grid of drawable shapes, in groups; the one clicked, if any. `current` is shown pressed.
fn shape_grid(ui: &mut Ui, current: Option<ShapeKind>) -> Option<ShapeKind> {
    ui.set_min_width(200.0);
    let mut picked = None;
    for (title, kinds) in DRAWABLE_SHAPES {
        ui.label(RichText::new(*title).size(11.0).strong().color(gray(90)));
        for row in kinds.chunks(6) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                for &k in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
                    a11y_button(ui, &resp, "Shape style", Some(current == Some(k)));
                    let p = ui.painter();
                    if current == Some(k) {
                        p.rect(r, 3.0, if is_dark() { Color32::from_rgb(0x4A, 0x5C, 0x80) } else { Color32::from_rgb(0xC9, 0xDA, 0xF2) }, Stroke::new(1.0, Color32::from_rgb(0x9A, 0xB8, 0xE3)), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(r, 3.0, accent_wash());
                    }
                    render::draw_stencil_icon(p, r.shrink(3.0), k, Color32::from_rgb(0xDD, 0xE8, 0xF7), gray(70));
                    if resp.on_hover_text(k.label()).clicked() {
                        picked = Some(k);
                    }
                }
            });
        }
        ui.add_space(2.0);
    }
    picked
}

/// Home > Shape Styles > Named Styles: apply, update and delete saved looks, and save a new one from the selected shape.
fn named_styles_menu(app: &mut App, ui: &mut Ui) {
    menu_small(ui, Icon::Fill, "Styles", |ui| {
        ui.set_min_width(230.0);
        let names: Vec<String> = app.doc.named_styles.iter().map(|n| n.name.clone()).collect();
        if names.is_empty() {
            ui.label(RichText::new(&*crate::locale::t("No named styles yet. Format a shape, then save its look below.")).size(11.0).color(gray(110)));
        }
        let mut action: Option<(&str, String)> = None;
        for name in &names {
            ui.horizontal(|ui| {
                if ui.button(name).on_hover_text(&*crate::locale::t("Give the selected shapes this look")).clicked() {
                    action = Some(("apply", name.clone()));
                }
                if ui.small_button(&*crate::locale::t("\u{21BB}")).on_hover_text(&*crate::locale::t("Update this style from the selected shape, and restyle everything that uses it")).clicked() {
                    action = Some(("update", name.clone()));
                }
                if ui.small_button(&*crate::locale::t("\u{2715}")).on_hover_text(&*crate::locale::t("Delete this style (shapes keep their look)")).clicked() {
                    action = Some(("delete", name.clone()));
                }
            });
        }
        ui.separator();
        let id = ui.scope_id().with("new_style_name");
        let mut text: String = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, String::new).clone());
        ui.add(egui::TextEdit::singleline(&mut text).hint_text(&*crate::locale::t("Name for the selected shape's look")).desired_width(180.0).char_limit(crate::namedstyles::MAX_NAME));
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
        if ui.button(&*crate::locale::t("Save the selected shape's look")).clicked() {
            action = Some(("save", text.clone()));
        }
        match action {
            Some(("apply", n)) => app.apply_named_style(&n),
            Some(("update", n)) => app.update_named_style(&n),
            Some(("delete", n)) => app.delete_named_style(&n),
            Some(("save", n)) => {
                app.save_named_style(&n);
                ui.data_mut(|d| d.insert_temp(id, String::new()));
            }
            _ => {}
        }
    });
}

/// The Replace Shape menu (a grid of shapes to swap the selected ones for).
fn replace_shape_menu(app: &mut App, ui: &mut Ui) {
    menu_small(ui, Icon::Rect, "Replace Shape", |ui| {
        ui.label(RichText::new(&*crate::locale::t("Swap the selected shapes for:")).size(11.0).color(gray(110)));
        if let Some(k) = shape_grid(ui, None) {
            app.replace_shapes(k);
            ui.close();
        }
    });
}

fn menu_big(ui: &mut Ui, icon: Icon, label: &str, tip: &str, add: impl FnOnce(&mut Ui)) {
    let resp = big_button(ui, icon, &format!("{label} {SYM_OPEN}"), false, tip);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(190.0);
        add(ui);
    });
}

/// How wide the Home tab's buttons are, not counting the style swatches: the swatches get what is left of the window.
const HOME_BASE_W: f32 = 1260.0;

/// The ribbon's look. `true` is the flat band of desktop Visio (the tab row and the buttons on one white surface, a thin line under it, no card or
/// shadow); `false` is the rounded white card on a pale window color that Visio for the web has. Change this one word to switch back.
const FLAT_RIBBON: bool = true;

pub fn ribbon(app: &mut App, ui: &mut Ui) {
    egui::Panel::top("ribbon_tabs")
        .exact_size(30.0)
        .frame(egui::Frame::new().fill(if FLAT_RIBBON { surface() } else { Color32::from_rgb(0xF3, 0xF3, 0xF3) }).inner_margin(egui::Margin { left: 6, right: 6, top: 2, bottom: 0 }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (tab, name) in [(Tab::File, "File"), (Tab::Home, "Home"), (Tab::Insert, "Insert"), (Tab::Design, "Design"), (Tab::View, "View"), (Tab::Review, "Review"), (Tab::Network, "Network"), (Tab::Servers, "Servers"), (Tab::Data, "Data")] {
                    let name = &*crate::locale::t(name);
                    let galley = ui.painter().layout_no_wrap(name.to_string(), FontId::proportional(13.0), Color32::BLACK);
                    let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 28.0), Sense::click());
                    let active = app.tab == tab;
                    a11y_button(ui, &resp, &format!("{name} tab"), Some(active));
                    let p = ui.painter();
                    // Plain text tabs, the active one in the accent color with a rounded underline (File included: it opens the File tab like the others).
                    if resp.hovered() && !active {
                        p.rect_filled(r.shrink2(vec2(2.0, 3.0)), 4.0, gray(231));
                    }
                    let color = if active { accent_ink() } else { gray(45) };
                    p.text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(13.5), color);
                    if active {
                        let w = galley.size().x;
                        let y = r.max.y - 2.0;
                        p.rect_filled(egui::Rect::from_min_max(pos2(r.center().x - w / 2.0 - 2.0, y - 1.5), pos2(r.center().x + w / 2.0 + 2.0, y + 1.5)), 1.5, ACCENT);
                    }
                    if resp.clicked() {
                        app.tab = tab;
                        app.ribbon_scroll = 0.0;
                    }
                }
            });
        });

    // The ribbon is a white rounded card with a soft shadow, floating on the pale window color (as in Visio for the web); every button keeps
    // its words and its picture.
    egui::Panel::top("ribbon")
        .exact_size(126.0)
        .frame(egui::Frame::new().fill(if FLAT_RIBBON { surface() } else { Color32::from_rgb(0xF3, 0xF3, 0xF3) }).inner_margin(egui::Margin { left: 8, right: 8, top: 3, bottom: 6 }))
        .show(ui, |ui| {
            // Desktop Visio: the buttons sit directly on the white band, which ends in a thin line. Visio for the web: a white rounded card with a shadow.
            if FLAT_RIBBON {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range().expand(8.0), r.bottom() + 5.5, Stroke::new(1.0, gray(214)));
            }
            let card = if FLAT_RIBBON {
                egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 4, top: 2, bottom: 2 })
            } else {
                egui::Frame::new()
                    .fill(surface())
                    .corner_radius(egui::CornerRadius::same(8))
                    .stroke(Stroke::new(1.0, gray(233)))
                    .shadow(egui::Shadow { offset: [0, 1], blur: 6, spread: 0, color: Color32::from_black_alpha(26) })
                    .inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 2 })
            };
            card
                .show(ui, |ui| {
                    TALLEST_GROUP.store(0, std::sync::atomic::Ordering::Relaxed);
                    // How much room the ribbon has (measured before its buttons are placed: inside the scroll area a width is as wide as the buttons).
                    app.ribbon_room_w = ui.available_width();
                    let scrolled = egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).scroll_offset(vec2(app.ribbon_scroll, 0.0)).show(ui, |ui| {
                        ui.horizontal_top(|ui| match app.tab {
                            Tab::File => file_tab(app, ui),
                            Tab::Home => home_tab(app, ui),
                            Tab::Insert => insert_tab(app, ui),
                            Tab::Design => design_tab(app, ui),
                            Tab::View => view_tab(app, ui),
                            Tab::Review => review_tab(app, ui),
                            Tab::Network => network_tab(app, ui),
                            Tab::Servers => servers_tab(app, ui),
                            Tab::Data => data_tab(app, ui),
                        });
                        app.ribbon_content_h = f32::from_bits(TALLEST_GROUP.load(std::sync::atomic::Ordering::Relaxed));
                        app.ribbon_content_w = ui.min_rect().width();
                    });
                    app.ribbon_content_w = scrolled.content_size.x;
                    app.ribbon_scroll = scrolled.state.clamped_offset().x;
                    // When the buttons are wider than the window the ribbon scrolls sideways: arrows at its ends say so and move it (the trackpad or
                    // mouse wheel works too).
                    let most = (scrolled.content_size.x - scrolled.inner_rect.width()).max(0.0);
                    if most > 1.0 {
                        let area = scrolled.inner_rect;
                        let step = (area.width() * 0.6).max(200.0);
                        for (left, enabled) in [(true, app.ribbon_scroll > 1.0), (false, app.ribbon_scroll < most - 1.0)] {
                            if !enabled {
                                continue;
                            }
                            let rect = if left { egui::Rect::from_min_size(area.min, vec2(20.0, area.height())) } else { egui::Rect::from_min_size(pos2(area.max.x - 20.0, area.min.y), vec2(20.0, area.height())) };
                            let resp = ui.interact(rect, ui.scope_id().with(("ribbon-arrow", left)), Sense::click()).on_hover_text(if left { "Scroll the ribbon left" } else { "Scroll the ribbon right" });
                            let p = ui.painter();
                            p.rect_filled(rect, 0.0, Color32::from_white_alpha(if resp.hovered() { 245 } else { 215 }));
                            let c = rect.center();
                            let d = if left { -1.0 } else { 1.0 };
                            p.add(egui::Shape::convex_polygon(vec![pos2(c.x - d * 3.0, c.y - 6.0), pos2(c.x - d * 3.0, c.y + 6.0), pos2(c.x + d * 4.0, c.y)], ACCENT_DARK, Stroke::NONE));
                            if resp.clicked() {
                                app.ribbon_scroll = if left { (app.ribbon_scroll - step).max(0.0) } else { (app.ribbon_scroll + step).min(most) };
                            }
                        }
                    }
                });
        });
}

mod pictures;
mod file;
mod home;
mod insert;
mod design;
mod network;
mod servers;
mod data;
mod review;
mod view;
pub use pictures::Icon;
use pictures::draw_icon;
use file::file_tab;
use home::home_tab;
use insert::insert_tab;
use design::design_tab;
use network::network_tab;
use servers::servers_tab;
use data::data_tab;
use review::review_tab;
use view::view_tab;
