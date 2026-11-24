//! The ribbon: tab strip plus grouped command buttons with painted icons.

use crate::app::*;
use crate::model::*;
use crate::render::{self, darken, lighten};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, Ui, epaint::PathShape, pos2,
    vec2,
};

#[derive(Clone, Copy)]
pub enum Icon {
    Pointer,
    Connector,
    Text,
    Rect,
    Ellipse,
    Line,
    Pencil,
    Arc,
    Curve,
    Paste,
    Cut,
    Copy,
    Duplicate,
    Front,
    Back,
    Group,
    Align,
    Position,
    NewPage,
    DeletePage,
    Container,
    Callout,
    Fill,
    LineColor,
    Shadow,
    New,
    Open,
    Save,
    Export,
    Layout,
    Fit,
    ZoomIn,
    ZoomOut,
    Orientation,
    Size,
    Background,
    SelectAll,
    Delete,
    RotateR,
    Undo,
    Redo,
}

const IC: Color32 = Color32::from_rgb(0x44, 0x4C, 0x58);
const IB: Color32 = Color32::from_rgb(0x3A, 0x78, 0xC8);

fn draw_icon(p: &Painter, r: Rect, icon: Icon) {
    let c = r.center();
    let s = r.width().min(r.height());
    let u = s / 16.0;
    let at = |x: f32, y: f32| pos2(c.x + (x - 8.0) * u, c.y + (y - 8.0) * u);
    let st = Stroke::new(1.3 * u.max(0.8), IC);
    let blue = Stroke::new(1.3 * u.max(0.8), IB);
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let k = egui::StrokeKind::Middle;
    match icon {
        Icon::Pointer => {
            let pts = vec![at(4.0, 1.5), at(4.0, 13.0), at(7.0, 10.5), at(9.2, 14.5), at(10.8, 13.7), at(8.7, 9.8), at(12.5, 9.5)];
            render::fill_polygon(p, &pts, Color32::WHITE);
            p.add(PathShape::closed_line(pts, st));
        }
        Icon::Connector => {
            p.rect(rect(1.0, 1.0, 6.0, 5.0), 1.0, lighten(IB, 0.6), blue, k);
            p.rect(rect(10.0, 11.0, 15.0, 15.0), 1.0, lighten(IB, 0.6), blue, k);
            p.add(PathShape::line(vec![at(6.0, 3.0), at(8.5, 3.0), at(8.5, 13.0), at(10.0, 13.0)], st));
        }
        Icon::Text => {
            p.text(c, Align2::CENTER_CENTER, "A", FontId::proportional(14.0 * u), IC);
            p.line_segment([at(3.0, 15.0), at(13.0, 15.0)], blue);
        }
        Icon::Rect => {
            p.rect(rect(2.0, 4.0, 14.0, 12.0), 0.0, lighten(IB, 0.7), blue, k);
        }
        Icon::Ellipse => {
            p.add(egui::epaint::EllipseShape { center: c, radius: vec2(6.0 * u, 4.5 * u), fill: lighten(IB, 0.7), stroke: blue, angle: 0.0 });
        }
        Icon::Line => {
            p.line_segment([at(2.0, 14.0), at(14.0, 2.0)], blue);
        }
        Icon::Pencil => {
            // A wavy hand-drawn line.
            let wave: Vec<Pos2> = (0..=16).map(|i| at(1.5 + i as f32 * 0.8, 8.0 + (i as f32 * 0.55).sin() * 4.0)).collect();
            p.add(PathShape::line(wave, blue));
        }
        Icon::Arc => {
            let q: Vec<Pos2> = crate::curves::arc_points(at(2.0, 3.0), at(14.0, 13.0), false);
            p.add(PathShape::line(q, blue));
        }
        Icon::Curve => {
            let k: Vec<Pos2> = crate::curves::curve_points(&[at(1.5, 12.0), at(5.5, 4.0), at(10.0, 12.0), at(14.5, 4.0)], false);
            p.add(PathShape::line(k, blue));
            for q in [at(1.5, 12.0), at(5.5, 4.0), at(10.0, 12.0), at(14.5, 4.0)] {
                p.circle_filled(q, 1.2 * u.max(0.8), IB);
            }
        }
        Icon::Paste => {
            p.rect(rect(2.5, 3.0, 11.5, 15.0), 1.0, Color32::from_rgb(0xC8, 0x9B, 0x5A), st, k);
            p.rect(rect(5.0, 1.5, 9.0, 4.5), 1.0, Color32::from_gray(200), st, k);
            p.rect(rect(7.0, 7.0, 14.5, 15.5), 0.0, Color32::WHITE, st, k);
            for y in [9.5, 11.5, 13.5] {
                p.line_segment([at(8.5, y), at(13.0, y)], Stroke::new(0.8 * u, IC));
            }
        }
        Icon::Cut => {
            p.circle_stroke(at(5.0, 12.0), 2.2 * u, st);
            p.circle_stroke(at(11.0, 12.0), 2.2 * u, st);
            p.line_segment([at(6.3, 10.3), at(11.0, 2.0)], st);
            p.line_segment([at(9.7, 10.3), at(5.0, 2.0)], st);
        }
        Icon::Copy | Icon::Duplicate => {
            p.rect(rect(2.0, 2.0, 10.0, 11.0), 0.0, Color32::WHITE, st, k);
            p.rect(rect(6.0, 5.0, 14.0, 14.0), 0.0, Color32::WHITE, st, k);
            if let Icon::Duplicate = icon {
                p.line_segment([at(10.0, 7.5), at(10.0, 11.5)], blue);
                p.line_segment([at(8.0, 9.5), at(12.0, 9.5)], blue);
            }
        }
        Icon::Front | Icon::Back => {
            let front = matches!(icon, Icon::Front);
            let (a, b) = (rect(1.5, 1.5, 9.5, 9.5), rect(6.5, 6.5, 14.5, 14.5));
            let (lo, hi) = if front { (a, b) } else { (b, a) };
            p.rect(lo, 0.0, Color32::from_gray(225), st, k);
            p.rect(hi, 0.0, lighten(IB, 0.4), blue, k);
            if !front {
                p.rect(lo, 0.0, Color32::from_gray(225), st, k);
            }
        }
        Icon::Group => {
            p.rect(rect(2.0, 2.0, 8.0, 7.0), 0.0, lighten(IB, 0.6), blue, k);
            p.rect(rect(8.0, 9.0, 14.0, 14.0), 0.0, lighten(IB, 0.6), blue, k);
            let dash = if let Icon::Group = icon { 1.5 } else { 0.0 };
            if dash > 0.0 {
                let r = rect(0.5, 0.5, 15.5, 15.5);
                let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                p.extend(egui::Shape::dashed_line(&pts, Stroke::new(0.8 * u, IC), 2.0 * u, 1.5 * u));
            }
        }
        Icon::Align => {
            p.line_segment([at(2.0, 1.0), at(2.0, 15.0)], st);
            p.rect_filled(rect(3.0, 3.0, 13.0, 6.5), 0.0, IB);
            p.rect_filled(rect(3.0, 9.5, 9.0, 13.0), 0.0, IB);
        }
        Icon::Position => {
            for (x0, x1) in [(1.0, 4.0), (6.5, 9.5), (12.0, 15.0)] {
                p.rect_filled(rect(x0, 4.0, x1, 12.0), 0.0, IB);
            }
        }
        Icon::NewPage | Icon::New => {
            let pts = vec![at(3.0, 1.0), at(10.0, 1.0), at(13.0, 4.0), at(13.0, 15.0), at(3.0, 15.0)];
            render::fill_polygon(p, &pts, Color32::WHITE);
            p.add(PathShape::closed_line(pts, st));
            if let Icon::NewPage = icon {
                p.line_segment([at(8.0, 6.0), at(8.0, 12.0)], blue);
                p.line_segment([at(5.0, 9.0), at(11.0, 9.0)], blue);
            }
        }
        Icon::DeletePage | Icon::Delete => {
            p.line_segment([at(3.0, 3.0), at(13.0, 13.0)], Stroke::new(2.0 * u, Color32::from_rgb(0xC0, 0x39, 0x2B)));
            p.line_segment([at(13.0, 3.0), at(3.0, 13.0)], Stroke::new(2.0 * u, Color32::from_rgb(0xC0, 0x39, 0x2B)));
        }
        Icon::Container => {
            p.rect(rect(1.0, 2.0, 15.0, 14.0), 1.0, Color32::from_rgb(0xF3, 0xF6, 0xFA), blue, k);
            p.rect_filled(rect(1.0, 2.0, 15.0, 5.0), 0.0, lighten(IB, 0.5));
        }
        Icon::Callout => {
            let pts = vec![at(1.0, 2.0), at(15.0, 2.0), at(15.0, 10.0), at(7.0, 10.0), at(4.0, 14.0), at(4.5, 10.0), at(1.0, 10.0)];
            render::fill_polygon(p, &pts, Color32::WHITE);
            p.add(PathShape::closed_line(pts, blue));
        }
        Icon::Fill => {
            let pts = vec![at(3.0, 7.0), at(8.0, 2.0), at(13.0, 7.0), at(8.0, 12.0)];
            render::fill_polygon(p, &pts, Color32::WHITE);
            p.add(PathShape::closed_line(pts, st));
            p.rect_filled(rect(1.0, 13.5, 15.0, 15.5), 0.0, Color32::from_rgb(0xF2, 0xC2, 0x3A));
        }
        Icon::LineColor => {
            p.line_segment([at(3.0, 11.0), at(12.0, 2.0)], st);
            p.rect_filled(rect(1.0, 13.5, 15.0, 15.5), 0.0, IB);
        }
        Icon::Shadow => {
            p.rect_filled(rect(5.0, 5.0, 15.0, 14.0), 1.0, Color32::from_gray(170));
            p.rect(rect(2.0, 2.0, 12.0, 11.0), 1.0, Color32::WHITE, st, k);
        }
        Icon::Open => {
            let pts = vec![at(1.0, 4.0), at(6.0, 4.0), at(7.5, 5.5), at(15.0, 5.5), at(15.0, 14.0), at(1.0, 14.0)];
            render::fill_polygon(p, &pts, Color32::from_rgb(0xF2, 0xC2, 0x5A));
            p.add(PathShape::closed_line(pts, st));
        }
        Icon::Save => {
            p.rect(rect(2.0, 2.0, 14.0, 14.0), 1.0, IB, st, k);
            p.rect_filled(rect(4.5, 2.5, 11.5, 6.5), 0.0, Color32::WHITE);
            p.rect_filled(rect(4.5, 9.0, 11.5, 14.0), 0.0, Color32::from_gray(235));
        }
        Icon::Export => {
            p.rect(rect(2.0, 5.0, 12.0, 15.0), 0.0, Color32::WHITE, st, k);
            p.add(PathShape::line(vec![at(8.0, 9.0), at(14.0, 3.0)], blue));
            p.add(PathShape::line(vec![at(10.0, 2.5), at(14.5, 2.5), at(14.5, 7.0)], blue));
        }
        Icon::Layout => {
            p.rect_filled(rect(6.0, 1.0, 10.0, 4.0), 0.0, IB);
            p.rect_filled(rect(1.0, 11.0, 5.0, 14.0), 0.0, IB);
            p.rect_filled(rect(11.0, 11.0, 15.0, 14.0), 0.0, IB);
            p.add(PathShape::line(vec![at(8.0, 4.0), at(8.0, 7.5), at(3.0, 7.5), at(3.0, 11.0)], st));
            p.add(PathShape::line(vec![at(8.0, 7.5), at(13.0, 7.5), at(13.0, 11.0)], st));
        }
        Icon::Fit | Icon::Size => {
            p.rect(rect(2.0, 3.0, 14.0, 13.0), 0.0, Color32::WHITE, st, k);
            for (a, b) in [((4.0, 5.0), (6.5, 5.0)), ((4.0, 5.0), (4.0, 7.0)), ((12.0, 11.0), (9.5, 11.0)), ((12.0, 11.0), (12.0, 9.0))] {
                p.line_segment([at(a.0, a.1), at(b.0, b.1)], blue);
            }
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            p.circle_stroke(at(7.0, 7.0), 4.5 * u, st);
            p.line_segment([at(10.2, 10.2), at(14.5, 14.5)], Stroke::new(2.0 * u, IC));
            p.line_segment([at(5.0, 7.0), at(9.0, 7.0)], blue);
            if let Icon::ZoomIn = icon {
                p.line_segment([at(7.0, 5.0), at(7.0, 9.0)], blue);
            }
        }
        Icon::Orientation => {
            p.rect(rect(1.0, 4.0, 11.0, 12.0), 0.0, Color32::WHITE, st, k);
            p.rect(rect(9.0, 1.0, 15.0, 15.0), 0.0, lighten(IB, 0.7), blue, k);
        }
        Icon::Background => {
            p.rect(rect(2.0, 2.0, 14.0, 14.0), 0.0, lighten(IB, 0.55), st, k);
            p.rect_filled(rect(4.0, 4.0, 12.0, 12.0), 0.0, Color32::WHITE);
        }
        Icon::SelectAll => {
            let r = rect(1.5, 1.5, 14.5, 14.5);
            let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            p.extend(egui::Shape::dashed_line(&pts, st, 2.0 * u, 1.5 * u));
            p.rect_filled(rect(4.5, 4.5, 11.5, 11.5), 0.0, lighten(IB, 0.4));
        }
        Icon::RotateR => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let t = -2.6 + 4.2 * i as f32 / 20.0;
                    pos2(c.x + 5.5 * u * t.cos(), c.y + 5.5 * u * t.sin())
                })
                .collect();
            let end = *pts.last().unwrap();
            p.add(PathShape::line(pts, st));
            p.add(egui::Shape::convex_polygon(vec![end + vec2(-3.0, -2.0) * u, end + vec2(3.0, -1.0) * u, end + vec2(0.0, 3.0) * u], IC, Stroke::NONE));
        }
        Icon::Undo | Icon::Redo => {
            let undo = matches!(icon, Icon::Undo);
            let txt = if undo { SYM_UNDO } else { SYM_REDO };
            p.text(c, Align2::CENTER_CENTER, txt, FontId::proportional(14.0 * u), IC);
        }
    }
}

fn big_button(ui: &mut Ui, icon: Icon, label: &str, active: bool, tip: &str) -> Response {
    let galley = ui.painter().layout(label.to_string(), FontId::proportional(11.5), Color32::from_gray(40), 64.0);
    let w = galley.size().x.max(32.0) + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 68.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect(rect, 3.0, Color32::from_rgb(0xC9, 0xDA, 0xF2), Stroke::new(1.0, Color32::from_rgb(0x9A, 0xB8, 0xE3)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect(rect, 3.0, ACCENT_LIGHT, Stroke::new(1.0, Color32::from_rgb(0xB9, 0xCE, 0xEC)), egui::StrokeKind::Inside);
    }
    let ir = Rect::from_center_size(pos2(rect.center().x, rect.min.y + 20.0), vec2(28.0, 28.0));
    draw_icon(p, ir, icon);
    let gpos = pos2(rect.center().x, rect.min.y + 38.0);
    let gw = galley.size().x;
    p.galley(pos2(gpos.x - gw / 2.0, gpos.y), galley, Color32::from_gray(40));
    resp.on_hover_text(tip)
}

fn small_button(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
    small_button_drawn(ui, label, active, |p, r| draw_icon(p, r, icon))
}

/// A small ribbon button whose 16-pixel picture is painted by `draw`.
fn small_button_drawn(ui: &mut Ui, label: &str, active: bool, draw: impl FnOnce(&Painter, Rect)) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.5), Color32::from_gray(40));
    let w = galley.size().x + 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 21.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect(rect, 3.0, Color32::from_rgb(0xC9, 0xDA, 0xF2), Stroke::new(1.0, Color32::from_rgb(0x9A, 0xB8, 0xE3)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 3.0, ACCENT_LIGHT);
    }
    draw(p, Rect::from_min_size(rect.min + vec2(4.0, 2.5), vec2(16.0, 16.0)));
    p.galley(pos2(rect.min.x + 24.0, rect.center().y - galley.size().y / 2.0), galley, Color32::from_gray(40));
    resp
}

/// The height of the tallest group drawn this frame (as f32 bits), so a test can check that no tab runs out of the ribbon's card.
static TALLEST_GROUP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A labelled ribbon group with a separator on its right.
fn group(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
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
            ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.5), Color32::from_gray(110));
        })
        .response;
    let h = row_h + 14.0;
    if h > f32::from_bits(TALLEST_GROUP.load(std::sync::atomic::Ordering::Relaxed)) {
        TALLEST_GROUP.store(h.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
    let x = resp.rect.max.x + 5.0;
    ui.add_space(10.0);
    ui.painter().line_segment([pos2(x, resp.rect.min.y + 6.0), pos2(x, resp.rect.max.y - 4.0)], Stroke::new(1.0, Color32::from_gray(226)));
}

fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui);
    });
}

/// Palette like the Office colour picker: a row of theme colours with tints/shades.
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
    ui.label(RichText::new("Theme Colors").size(11.0).color(Color32::from_gray(90)));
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
                ui.painter().rect(r, 0.0, c, Stroke::new(1.0, if resp.hovered() { Color32::from_rgb(0xF0, 0x8C, 0x00) } else { Color32::from_gray(200) }), egui::StrokeKind::Inside);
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
    ui.label(RichText::new("Standard Colors").size(11.0).color(Color32::from_gray(90)));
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
            ui.painter().rect(r, 0.0, c, Stroke::new(1.0, if resp.hovered() { Color32::from_rgb(0xF0, 0x8C, 0x00) } else { Color32::from_gray(200) }), egui::StrokeKind::Inside);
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
    let resp = small_button_drawn(ui, &label, app.tool == Tool::Shape, |p, r| render::draw_stencil_icon(p, r, kind, Color32::from_rgb(0xDD, 0xE8, 0xF7), Color32::from_gray(70)))
        .on_hover_text("Pick a shape, then drag on the page to draw it. Esc or the Pointer tool stops.");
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
        ui.label(RichText::new(*title).size(11.0).strong().color(Color32::from_gray(90)));
        for row in kinds.chunks(6) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                for &k in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
                    let p = ui.painter();
                    if current == Some(k) {
                        p.rect(r, 3.0, Color32::from_rgb(0xC9, 0xDA, 0xF2), Stroke::new(1.0, Color32::from_rgb(0x9A, 0xB8, 0xE3)), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(r, 3.0, ACCENT_LIGHT);
                    }
                    render::draw_stencil_icon(p, r.shrink(3.0), k, Color32::from_rgb(0xDD, 0xE8, 0xF7), Color32::from_gray(70));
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
            ui.label(RichText::new("No named styles yet. Format a shape, then save its look below.").size(11.0).color(Color32::from_gray(110)));
        }
        let mut action: Option<(&str, String)> = None;
        for name in &names {
            ui.horizontal(|ui| {
                if ui.button(name).on_hover_text("Give the selected shapes this look").clicked() {
                    action = Some(("apply", name.clone()));
                }
                if ui.small_button("\u{21BB}").on_hover_text("Update this style from the selected shape, and restyle everything that uses it").clicked() {
                    action = Some(("update", name.clone()));
                }
                if ui.small_button("\u{2715}").on_hover_text("Delete this style (shapes keep their look)").clicked() {
                    action = Some(("delete", name.clone()));
                }
            });
        }
        ui.separator();
        let id = ui.scope_id().with("new_style_name");
        let mut text: String = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, String::new).clone());
        ui.add(egui::TextEdit::singleline(&mut text).hint_text("Name for the selected shape's look").desired_width(180.0).char_limit(crate::namedstyles::MAX_NAME));
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
        if ui.button("Save the selected shape's look").clicked() {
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
        ui.label(RichText::new("Swap the selected shapes for:").size(11.0).color(Color32::from_gray(110)));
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
/// shadow); `false` is the rounded white card on a pale window colour that Visio for the web has. Change this one word to switch back.
const FLAT_RIBBON: bool = true;

pub fn ribbon(app: &mut App, ui: &mut Ui) {
    egui::Panel::top("ribbon_tabs")
        .exact_size(30.0)
        .frame(egui::Frame::new().fill(if FLAT_RIBBON { Color32::WHITE } else { Color32::from_rgb(0xF3, 0xF3, 0xF3) }).inner_margin(egui::Margin { left: 6, right: 6, top: 2, bottom: 0 }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (tab, name) in [(Tab::File, "File"), (Tab::Home, "Home"), (Tab::Insert, "Insert"), (Tab::Design, "Design"), (Tab::View, "View"), (Tab::Review, "Review"), (Tab::Network, "Network"), (Tab::Data, "Data")] {
                    let galley = ui.painter().layout_no_wrap(name.to_string(), FontId::proportional(13.0), Color32::BLACK);
                    let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 28.0), Sense::click());
                    let active = app.tab == tab;
                    let p = ui.painter();
                    // Plain text tabs, the active one in the accent colour with a rounded underline (File included: it opens the File tab like the others).
                    if resp.hovered() && !active {
                        p.rect_filled(r.shrink2(vec2(2.0, 3.0)), 4.0, Color32::from_gray(231));
                    }
                    let color = if active { ACCENT_DARK } else { Color32::from_gray(45) };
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

    // The ribbon is a white rounded card with a soft shadow, floating on the pale window colour (as in Visio for the web); every button keeps
    // its words and its picture.
    egui::Panel::top("ribbon")
        .exact_size(126.0)
        .frame(egui::Frame::new().fill(if FLAT_RIBBON { Color32::WHITE } else { Color32::from_rgb(0xF3, 0xF3, 0xF3) }).inner_margin(egui::Margin { left: 8, right: 8, top: 3, bottom: 6 }))
        .show(ui, |ui| {
            // Desktop Visio: the buttons sit directly on the white band, which ends in a thin line. Visio for the web: a white rounded card with a shadow.
            if FLAT_RIBBON {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range().expand(8.0), r.bottom() + 5.5, Stroke::new(1.0, Color32::from_gray(214)));
            }
            let card = if FLAT_RIBBON {
                egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 4, top: 2, bottom: 2 })
            } else {
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .corner_radius(egui::CornerRadius::same(8))
                    .stroke(Stroke::new(1.0, Color32::from_gray(233)))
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

fn file_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Drawing", |ui| {
        if big_button(ui, Icon::New, "New", false, &format!("Start a blank drawing ({SYM_CMD}N)")).clicked() {
            app.new_document();
        }
        if big_button(ui, Icon::Layout, "From Template", app.templates_open, "Start from a network diagram, rack layout, floor plan or flowchart").clicked() {
            app.open_templates();
        }
        if big_button(ui, Icon::Open, "Open", false, &format!("Open a saved drawing: Visio, draw.io and the other drawing files ({SYM_CMD}O)")).clicked() {
            app.open_dialog();
        }
        if big_button(ui, Icon::Save, "Save", false, &format!("Save ({SYM_CMD}S)")).clicked() {
            app.save(false);
        }
        if big_button(ui, Icon::Save, "Save As", false, "Save a copy under a new name").clicked() {
            app.save(true);
        }
    });
    // One Export button for every file format (Open already reads Visio, draw.io and the other drawing files, so there is no import button
    // for them). Calendar and stencils keep their own groups.
    group(ui, "Export", |ui| {
        menu_big(ui, Icon::Export, "Export", "Save this drawing as a Visio, draw.io or AutoCAD file, a picture, a PDF or a web page", |ui| {
            ui.label(egui::RichText::new("Drawing files").size(11.0).color(Color32::from_gray(110)));
            if ui.button("Visio copy (.vsdx)").on_hover_text("Save a copy of this drawing as a Visio file").clicked() {
                app.export_vsdx();
                ui.close();
            }
            if ui.button("draw.io (.drawio)").on_hover_text("Save a copy for draw.io / diagrams.net: shapes, lines with their bends, port names, device data and icons; checked when saved").clicked() {
                app.export_drawio();
                ui.close();
            }
            if ui.button("AutoCAD (.dxf)").on_hover_text("Save this page for AutoCAD and other CAD programs: outlines, lines and text, in real units if the page has a scale (DWG itself is Autodesk's closed format)").clicked() {
                app.export_dxf();
                ui.close();
            }
            ui.separator();
            ui.label(egui::RichText::new("Pictures").size(11.0).color(Color32::from_gray(110)));
            if ui.button("PNG picture (.png)").on_hover_text("Export this page as a PNG image at the chosen quality").clicked() {
                app.export_png();
                ui.close();
            }
            ui.menu_button("PNG quality", |ui| {
                for (label, scale) in crate::features4::PNG_SCALES {
                    if ui.selectable_label((app.png_scale - scale).abs() < 0.01, label).clicked() {
                        app.png_scale = scale;
                        ui.close();
                    }
                }
            });
            for (idx, label) in [(5usize, "JPEG picture (.jpg)"), (6, "GIF picture (.gif)"), (7, "TIFF picture (.tiff)")] {
                if ui.button(label).clicked() {
                    app.export_format(idx);
                    ui.close();
                }
            }
            if ui.button("SVG vector (.svg)").on_hover_text("Export this page as an SVG drawing").clicked() {
                app.export_svg();
                ui.close();
            }
            ui.separator();
            ui.label(egui::RichText::new("Documents").size(11.0).color(Color32::from_gray(110)));
            if ui.button("PDF, every page (.pdf)").clicked() {
                app.export_pdf();
                ui.close();
            }
            if ui.button("PDF, this page only").clicked() {
                app.export_pdf_page();
                ui.close();
            }
            if ui.button("Web page, all pages (.html)").clicked() {
                app.export_format(8);
                ui.close();
            }
        });
        if big_button(ui, Icon::Paste, "Print", false, &format!("Print every page ({SYM_CMD}P)")).clicked() {
            app.print();
        }
    });
    group(ui, "History", |ui| {
        if big_button(ui, Icon::RotateR, "Version History", app.history.is_some(), "See the copies kept each time you saved, what changed, and bring one back").clicked() {
            app.open_history();
        }
        if big_button(ui, Icon::Save, "Save a Version", false, "Keep a copy of the drawing as it is now, even before saving").clicked() {
            app.save_version("");
        }
    });
    group(ui, "Undo", |ui| {
        if big_button(ui, Icon::Undo, "Undo", false, &format!("Undo ({SYM_CMD}Z)")).clicked() {
            app.do_undo();
        }
        if big_button(ui, Icon::Redo, "Redo", false, &format!("Redo ({SYM_SHIFT}{SYM_CMD}Z)")).clicked() {
            app.do_redo();
        }
    });
    group(ui, "Stencils", |ui| {
        if big_button(ui, Icon::Container, "Import Stencil", false, "Add Visio stencils (.vssx) or icon pictures to My Shapes").clicked() {
            app.import_stencil_dialog(false);
        }
        if big_button(ui, Icon::Open, "Import Folder", false, "Add every stencil and icon in a folder").clicked() {
            app.import_stencil_dialog(true);
        }
    });
    group(ui, "Calendar", |ui| {
        if big_button(ui, Icon::Export, "Export Calendar", false, "Save the notes typed into the day boxes of a calendar page (File > From Template > Calendar) as events in a .ics file. Open that file in Calendar: it asks which calendar to add them to").clicked() {
            app.export_calendar();
        }
        if big_button(ui, Icon::Export, "Add to Calendar", false, "Open this calendar page's notes in the Calendar app, which shows the events and asks which calendar to add them to; nothing is added unless you confirm there").clicked() {
            app.add_to_calendar();
        }
    });
    group(ui, "Privacy", |ui| {
        if big_button(ui, Icon::Save, "Saved Copies", app.privacy_open, "See what the app keeps on this Mac (recovery copies, saved versions), turn it off, or delete it").clicked() {
            app.privacy_open = !app.privacy_open;
        }
    });
    group(ui, "Help", |ui| {
        if big_button(ui, Icon::SelectAll, "Help & Privacy", app.help_tab.is_some(), "Getting started, the keyboard shortcuts, and what the app does with your files (it never uses the network)").clicked() {
            app.help_tab = Some(crate::help::HelpTab::Start);
        }
    });
    group(ui, "About", |ui| {
        column(ui, |ui| {
            // (Never wrapped: near the right edge a wrapped label became hundreds of points tall and ran out of the ribbon.)
            let line = |ui: &mut Ui, t: egui::RichText| {
                ui.add(egui::Label::new(t).wrap_mode(egui::TextWrapMode::Extend));
            };
            line(ui, egui::RichText::new("DiagramCraft").strong().size(13.0));
            line(ui, egui::RichText::new(format!("Version {}", crate::app::VERSION)).size(11.5).color(Color32::from_gray(90)));
            line(ui, egui::RichText::new("No data leaves this Mac").size(11.0).color(Color32::from_gray(110)));
        });
    });
}

fn home_tab(app: &mut App, ui: &mut Ui) {
    let has_sel = !app.selection.is_empty();
    group(ui, "Clipboard", |ui| {
        if big_button(ui, Icon::Paste, "Paste", false, &format!("Paste shapes, or a picture from the clipboard ({SYM_CMD}V)")).clicked() {
            app.paste_from_clipboard();
        }
        column(ui, |ui| {
            if small_button(ui, Icon::Cut, "Cut", false).clicked() {
                app.copy_selection();
                app.delete_selection();
            }
            if small_button(ui, Icon::Copy, "Copy", false).clicked() {
                app.copy_selection();
            }
            if small_button(ui, Icon::Duplicate, "Duplicate", false).clicked() {
                app.duplicate();
            }
        });
        if big_button(ui, Icon::Fill, "Format Painter", app.brush.is_some(), "Copy the look of the selected shape or line, then click another to give it that look (Cmd-Option-C picks up, Cmd-Option-V applies to the selection)").clicked() {
            if app.brush.is_some() {
                app.brush = None;
                app.status = "Format Painter put down".into();
            } else {
                app.pick_up_format();
            }
        }
        if big_button(ui, Icon::Copy, "Copy as Picture", false, &format!("Copy the selection (or the page) as a picture to paste into Word or PowerPoint ({SYM_SHIFT}{SYM_CMD}C)")).clicked() {
            app.copy_as_picture();
        }
    });

    group(ui, "Font", |ui| {
        let first_style = app.selection.first().and_then(|s| match *s {
            Sel::Shape(id) => app.cur().shape(id).map(|s| s.style),
            Sel::Conn(id) => app.cur().connector(id).map(|c| c.style),
        });
        let st = first_style.unwrap_or_default();
        column(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                egui::ComboBox::from_id_salt("font").selected_text(crate::fonts::entry(st.font).name).width(104.0).show_ui(ui, |ui| {
                    for e in crate::fonts::offered() {
                        if ui.selectable_label(st.font == e.id && has_sel, e.name).on_hover_text(e.licence).clicked() {
                            let id = e.id;
                            app.style_selection(|s| s.font = id);
                        }
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("Fonts from your Mac are used as they are there;\nthey are not copied into drawings or exports.").size(10.0).color(Color32::from_gray(110)));
                });
                let mut size = st.font_size;
                egui::ComboBox::from_id_salt("fsize").selected_text(format!("{size:.0}pt")).width(48.0).show_ui(ui, |ui| {
                    for s in [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 24.0, 30.0, 36.0, 48.0] {
                        ui.selectable_value(&mut size, s, format!("{s:.0}pt"));
                    }
                });
                if (size - st.font_size).abs() > 0.01 {
                    app.style_selection(|s| s.font_size = size);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui.selectable_label(st.bold && has_sel, RichText::new(" B ").strong()).on_hover_text("Bold").clicked() {
                    let v = !st.bold;
                    app.style_selection(|s| s.bold = v);
                }
                if ui.selectable_label(st.italic && has_sel, RichText::new(" I ").italics()).on_hover_text("Italic").clicked() {
                    let v = !st.italic;
                    app.style_selection(|s| s.italic = v);
                }
                if ui.selectable_label(has_sel && app.label_marked(crate::richtext::LabelMark::Underline), RichText::new(" U ").underline()).on_hover_text("Underline the whole label (select text while editing to underline just a part)").clicked() {
                    app.toggle_label_mark(crate::richtext::LabelMark::Underline);
                }
                if ui.selectable_label(has_sel && app.label_marked(crate::richtext::LabelMark::Strike), RichText::new(" S ").strikethrough()).on_hover_text("Strike through the whole label").clicked() {
                    app.toggle_label_mark(crate::richtext::LabelMark::Strike);
                }
                if ui.button(RichText::new("A+").size(12.0)).on_hover_text("Grow font").clicked() {
                    app.style_selection(|s| s.font_size = (s.font_size + 2.0).min(96.0));
                }
                if ui.button(RichText::new("A-").size(12.0)).on_hover_text("Shrink font").clicked() {
                    app.style_selection(|s| s.font_size = (s.font_size - 2.0).max(6.0));
                }
                // A red "A" over a bar in the colour the text has now (white text would otherwise leave an invisible button).
                let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
                let hot = resp.hovered();
                ui.painter().rect(rect, 3.0, if hot { ACCENT_LIGHT } else { Color32::from_gray(236) }, Stroke::new(1.0, if hot { Color32::from_rgb(0xA8, 0xC0, 0xE6) } else { Color32::from_gray(210) }), egui::StrokeKind::Inside);
                ui.painter().text(pos2(rect.center().x, rect.min.y + 11.0), Align2::CENTER_CENTER, "A", FontId::proportional(14.0), Color32::from_rgb(0xC6, 0x28, 0x28));
                let bar = egui::Rect::from_min_size(pos2(rect.min.x + 5.0, rect.max.y - 6.0), vec2(rect.width() - 10.0, 3.5));
                ui.painter().rect(bar, 1.0, st.text_color, Stroke::new(1.0, Color32::from_gray(150)), egui::StrokeKind::Inside);
                let resp = resp.on_hover_text("Font color");
                egui::Popup::menu(&resp).show(|ui| color_palette(ui, |c| app.style_selection(|s| s.text_color = c)));
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (a, label) in [(HAlign::Left, "Left"), (HAlign::Center, "Center"), (HAlign::Right, "Right")] {
                    if ui.selectable_label(has_sel && st.align == a, label).clicked() {
                        app.style_selection(|s| s.align = a);
                    }
                }
            });
        });
    });

    group(ui, "Tools", |ui| {
        if big_button(ui, Icon::Pointer, "Pointer Tool", app.tool == Tool::Pointer, &format!("Select and move shapes ({SYM_CMD}1)")).clicked() {
            app.tool = Tool::Pointer;
        }
        if big_button(ui, Icon::Connector, "Connector", app.tool == Tool::Connector, &format!("Draw connectors between shapes ({SYM_CMD}3)")).clicked() {
            app.tool = Tool::Connector;
        }
        if big_button(ui, Icon::Text, "Text", app.tool == Tool::Text, &format!("Add text anywhere ({SYM_CMD}2)")).clicked() {
            app.tool = Tool::Text;
        }
        column(ui, |ui| {
            shapes_menu(app, ui);
            if small_button(ui, Icon::Line, "Line", app.tool == Tool::Line).clicked() {
                app.tool = Tool::Line;
            }
            // Freehand, arc and curve share one menu (three buttons took a column of their own).
            let drawing = matches!(app.tool, Tool::Freehand | Tool::Arc | Tool::Curve);
            let icon = match app.tool {
                Tool::Arc => Icon::Arc,
                Tool::Curve => Icon::Curve,
                _ => Icon::Pencil,
            };
            let draw = small_button(ui, icon, &format!("Draw {SYM_OPEN}"), drawing);
            egui::Popup::menu(&draw).show(|ui| {
                ui.set_min_width(170.0);
                if ui.button("Freehand").on_hover_text("Draw a line by hand: drag on the page (finish near the start to close a loop)").clicked() {
                    app.tool = Tool::Freehand;
                    ui.close();
                }
                if ui.button("Arc").on_hover_text("Drag corner to corner to draw a quarter-ellipse arc (Shift bulges it the other way). Esc cancels.").clicked() {
                    app.tool = Tool::Arc;
                    app.curve_pts.clear();
                    ui.close();
                }
                if ui.button("Curve").on_hover_text("Click points one by one for a smooth curve through them; double-click or Return finishes, click the first point to close it, Esc cancels.").clicked() {
                    app.tool = Tool::Curve;
                    app.curve_pts.clear();
                    ui.close();
                }
            });
        });
    });

    group(ui, "Shape Styles", |ui| {
        // Quick style gallery: one row of swatches and a button that opens the rest, as in desktop Visio.
        let styles = themes();
        let apply_style = |app: &mut App, t: &Theme| {
            let (f, l, tx) = (t.fill, t.line, t.text);
            app.style_selection(|s| {
                s.fill = f;
                s.line = l;
                s.text_color = tx;
                s.no_fill = false;
            });
        };
        // As many swatches as the window leaves room for (seven when it is wide); the drop-down beside them has them all.
        let in_row = (((app.ribbon_room_w - HOME_BASE_W) / 42.0).floor().max(0.0) as usize).clamp(3, 7);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for t in styles.iter().take(in_row) {
                let (r, resp) = ui.allocate_exact_size(vec2(38.0, 34.0), Sense::click());
                let p = ui.painter();
                let hot = resp.hovered();
                p.rect(r, 5.0, t.fill, Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { ACCENT } else { t.line }), egui::StrokeKind::Inside);
                p.text(r.center(), Align2::CENTER_CENTER, "Abc", FontId::proportional(11.5), t.text);
                if resp.on_hover_text(format!("{} style", t.name)).clicked() && has_sel {
                    apply_style(app, t);
                }
            }
            // The gallery's own drop-down: every style, as a grid.
            let (r, more) = ui.allocate_exact_size(vec2(16.0, 34.0), Sense::click());
            let hot = more.hovered();
            let p = ui.painter();
            if hot {
                p.rect_filled(r, 3.0, ACCENT_LIGHT);
            }
            let c = r.center();
            p.line_segment([pos2(c.x - 4.0, c.y - 3.0), pos2(c.x + 4.0, c.y - 3.0)], Stroke::new(1.2, Color32::from_gray(90)));
            p.add(egui::Shape::convex_polygon(vec![pos2(c.x - 4.0, c.y + 1.0), pos2(c.x + 4.0, c.y + 1.0), pos2(c.x, c.y + 5.5)], Color32::from_gray(90), Stroke::NONE));
            let more = more.on_hover_text("All styles");
            egui::Popup::menu(&more).show(|ui| {
                for row in styles.chunks(4) {
                    ui.horizontal(|ui| {
                        for t in row {
                            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 30.0), Sense::click());
                            ui.painter().rect(r, 5.0, t.fill, Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { ACCENT } else { t.line }), egui::StrokeKind::Inside);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, "Abc", FontId::proportional(11.5), t.text);
                            if resp.on_hover_text(format!("{} style", t.name)).clicked() && has_sel {
                                apply_style(app, t);
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
        column(ui, |ui| {
            menu_small(ui, Icon::Fill, "Fill", |ui| {
                if ui.button("No Fill").clicked() {
                    app.style_selection(|s| s.no_fill = true);
                    ui.close();
                }
                color_palette(ui, |c| {
                    app.style_selection(|s| {
                        s.fill = c;
                        s.no_fill = false;
                    });
                });
            });
            menu_small(ui, Icon::LineColor, "Line", |ui| {
                if ui.button("No Line").clicked() {
                    app.style_selection(|s| s.no_line = true);
                    ui.close();
                }
                ui.menu_button("Weight", |ui| {
                    for w in [0.5, 0.75, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0] {
                        if ui.button(format!("{w} pt")).clicked() {
                            app.style_selection(|s| s.line_width = w);
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Dashes", |ui| {
                    for pat in LinePattern::ALL {
                        if ui.button(pat.label()).clicked() {
                            app.style_selection(|s| s.pattern = pat);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                color_palette(ui, |c| {
                    app.style_selection(|s| {
                        s.line = c;
                        s.no_line = false;
                    });
                });
            });
            // Effects: shadow, glow, soft edges, bevel, 3-D depth and reflection in one menu, as in desktop Visio.
            let now = app.selection.first().and_then(|s| if let Sel::Shape(id) = s { app.cur().shape(*id) } else { None }).map(|s| s.style);
            menu_small(ui, Icon::Shadow, "Effects", |ui| {
                if !has_sel {
                    ui.label("Select a shape first.");
                }
                let shadow_on = now.is_some_and(|s| s.shadow);
                if ui.add_enabled(has_sel, egui::Button::new(format!("{} Shadow", if shadow_on { "\u{2713}" } else { "  " }))).clicked() {
                    app.style_selection(|s| s.shadow = !shadow_on);
                    ui.close();
                }
                let reflection_on = now.is_some_and(|s| s.reflection);
                if ui.add_enabled(has_sel, egui::Button::new(format!("{} Reflection", if reflection_on { "\u{2713}" } else { "  " }))).clicked() {
                    app.style_selection(|s| s.reflection = !reflection_on);
                    ui.close();
                }
                ui.separator();
                for (label, get) in [("Glow", 0u8), ("Soft edges", 1), ("Bevel", 2), ("3-D depth", 3)] {
                    let current = now.map(|s| match get { 0 => s.glow, 1 => s.soft_edge, 2 => s.bevel, _ => s.depth }).unwrap_or(0);
                    ui.add_enabled_ui(has_sel, |ui| {
                        ui.menu_button(label, |ui| {
                            for (i, n) in crate::effects::SIZES.iter().enumerate() {
                                if ui.selectable_label(current as usize == i, *n).clicked() {
                                    let v = i as u8;
                                    app.style_selection(|s| match get { 0 => s.glow = v, 1 => s.soft_edge = v, 2 => s.bevel = v, _ => s.depth = v });
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            });
            named_styles_menu(app, ui);
        });
    });

    group(ui, "Arrange", |ui| {
        column(ui, |ui| {
            menu_small(ui, Icon::Group, "Operations", |ui| {
                let enough = app.selected_shapes().len() >= 2;
                if !enough {
                    ui.label("Select two or more shapes first.");
                }
                for op in crate::shapeops::Op::ALL {
                    if ui.add_enabled(enough, egui::Button::new(op.label())).on_hover_text(op.help()).clicked() {
                        app.shape_operation(op);
                        ui.close();
                    }
                }
            });
            menu_small(ui, Icon::Align, "Align", |ui| {
                for (how, name) in [("left", "Align Left"), ("center", "Align Center"), ("right", "Align Right"), ("top", "Align Top"), ("middle", "Align Middle"), ("bottom", "Align Bottom")] {
                    if ui.button(name).clicked() {
                        app.align(how);
                        ui.close();
                    }
                }
            });
            menu_small(ui, Icon::Position, "Position", |ui| {
                if ui.button("Distribute Horizontally").clicked() {
                    app.distribute(true);
                    ui.close();
                }
                if ui.button("Distribute Vertically").clicked() {
                    app.distribute(false);
                    ui.close();
                }
                ui.separator();
                ui.menu_button("Make Same Size", |ui| {
                    for (name, w, h) in [("Same Width", true, false), ("Same Height", false, true), ("Same Width and Height", true, true)] {
                        if ui.button(name).on_hover_text("Every selected shape takes the size of the first one selected").clicked() {
                            app.make_same_size(w, h);
                            ui.close();
                        }
                    }
                });
                if ui.button("Fit to Text").on_hover_text("Resize the selected shapes to fit their labels").clicked() {
                    app.fit_to_text();
                    ui.close();
                }
                let (auto_on, ratio_on) = {
                    let sel: Vec<&Shape> = app.selected_shapes().iter().filter_map(|id| app.cur().shape(*id)).collect();
                    (!sel.is_empty() && sel.iter().all(|s| s.autosize), !sel.is_empty() && sel.iter().all(|s| s.keep_ratio))
                };
                if ui.checkbox(&mut { auto_on }, "Auto-size to Text").on_hover_text("The shape grows and shrinks with its label").clicked() {
                    app.set_shape_flags(Some(!auto_on), None);
                }
                if ui.checkbox(&mut { ratio_on }, "Lock Aspect Ratio").on_hover_text("Resizing keeps the shape's proportions").clicked() {
                    app.set_shape_flags(None, Some(!ratio_on));
                }
                ui.separator();
                ui.menu_button("Layout", |ui| {
                    ui.label(egui::RichText::new("Places the selected shapes (all if fewer than two) by how their lines connect them").size(11.0));
                    for l in crate::arrange::Layout::ALL {
                        if ui.button(l.label()).clicked() {
                            app.apply_layout(l);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button("Rotate Right 90\u{B0}").clicked() {
                    app.rotate_selection(90.0);
                    ui.close();
                }
                if ui.button("Rotate Left 90\u{B0}").clicked() {
                    app.rotate_selection(-90.0);
                    ui.close();
                }
                if ui.button("Flip Horizontal").clicked() {
                    app.flip_selection(true);
                    ui.close();
                }
                if ui.button("Flip Vertical").clicked() {
                    app.flip_selection(false);
                    ui.close();
                }
            });
            if small_button(ui, Icon::RotateR, "Rotate", false).clicked() {
                app.rotate_selection(90.0);
            }
        });
        if big_button(ui, Icon::Front, "Bring to Front", false, "Bring the selection in front of other shapes").clicked() {
            app.bring_to_front(true);
        }
        if big_button(ui, Icon::Back, "Send to Back", false, "Send the selection behind other shapes").clicked() {
            app.bring_to_front(false);
        }
        column(ui, |ui| {
            menu_small(ui, Icon::Group, "Lock", |ui| {
                crate::shapetools::lock_menu(app, ui);
            });
            menu_small(ui, Icon::Group, "Group", |ui| {
                if ui.button(format!("Group  ({SYM_CMD}G)")).clicked() {
                    app.group();
                    ui.close();
                }
                if ui.button(format!("Ungroup  ({SYM_SHIFT}{SYM_CMD}G)")).clicked() {
                    app.ungroup();
                    ui.close();
                }
            });
        });
    });

    group(ui, "Editing", |ui| {
        column(ui, |ui| {
            if small_button(ui, Icon::SelectAll, "Select All", false).clicked() {
                app.select_all();
            }
            if small_button(ui, Icon::Delete, "Delete", false).clicked() {
                app.delete_selection();
            }
            replace_shape_menu(app, ui);
        });
    });
}

fn insert_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Pages", |ui| {
        if big_button(ui, Icon::NewPage, "Blank Page", false, "Insert a new page").clicked() {
            app.new_page();
        }
        if big_button(ui, Icon::DeletePage, "Delete Page", false, "Delete the current page").clicked() {
            app.delete_page(app.page);
        }
    });
    let center = {
        let s = app.cur().size();
        pos2(s.x / 2.0, s.y / 2.0)
    };
    group(ui, "Floor Plan", |ui| {
        if big_button(ui, Icon::Line, "Wall", app.tool == Tool::Wall, "Drag along a wall: walls straighten and meet the ends of other walls. Doors and windows from Floor Plan Parts snap into them.").clicked() {
            app.tool = Tool::Wall;
        }
        if big_button(ui, Icon::Size, "Room Areas", false, "Write each selected room's area under its name (all rooms if none are selected), in the page's drawing scale").clicked() {
            app.label_room_areas();
        }
        if big_button(ui, Icon::Size, "Dimension Walls", false, "Add a self-measuring dimension line beside each selected wall (all walls if none are selected)").clicked() {
            app.dimension_walls();
        }
    });
    group(ui, "Diagram Parts", |ui| {
        if big_button(ui, Icon::Container, "Container", false, "Insert a container to group shapes visually").clicked() {
            app.add_shape(ShapeKind::Container, center);
        }
        if big_button(ui, Icon::Layout, "Swimlane", false, "Add a lane for a cross-functional flowchart (new lanes stack under the last one)").clicked() {
            app.add_shape(ShapeKind::Swimlane, center);
        }
        if big_button(ui, Icon::Callout, "Callout", false, "Insert a callout").clicked() {
            app.add_shape(ShapeKind::Callout, center);
        }
        if big_button(ui, Icon::Size, "Header & Footer", !app.cur().header_footer.is_empty(), "Text at the top and bottom of every page, with page numbers, date and file name").clicked() {
            app.open_header_footer();
        }
        let tb = app.cur().title_block.is_some();
        if big_button(ui, Icon::Size, "Title Block", tb, "Corner box with title, site, author, revision and date (date updates when you save)").clicked() {
            app.toggle_title_block();
        }
        if big_button(ui, Icon::Callout, "Note", false, "Insert a sticky note").clicked() {
            app.add_shape(ShapeKind::Note, center);
        }
    });
    group(ui, "Text", |ui| {
        if big_button(ui, Icon::Text, "Text Box", false, "Insert a text box").clicked() {
            let id = app.add_shape(ShapeKind::Text, center);
            app.start_edit(Sel::Shape(id), None);
        }
    });
    group(ui, "Illustrations", |ui| {
        if big_button(ui, Icon::Rect, "Rectangle", false, "Insert a rectangle").clicked() {
            app.add_shape(ShapeKind::Rectangle, center);
        }
        if big_button(ui, Icon::Ellipse, "Ellipse", false, "Insert an ellipse").clicked() {
            app.add_shape(ShapeKind::Ellipse, center);
        }
        if big_button(ui, Icon::Connector, "Connector", app.tool == Tool::Connector, "Draw connectors").clicked() {
            app.tool = Tool::Connector;
        }
    });
}

fn design_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Themes", |ui| {
        let current = app.cur().theme.clone();
        for (i, t) in crate::pagetheme::THEMES.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(54.0, 64.0), Sense::click());
            let p = ui.painter();
            let hov = resp.hovered();
            let on = current.as_ref().is_some_and(|c| c.name == t.name);
            p.rect(r.shrink(2.0), 3.0, t.background, Stroke::new(if hov || on { 2.0 } else { 1.0 }, if hov { Color32::from_rgb(0xF0, 0x8C, 0x00) } else if on { Color32::from_rgb(0x1E, 0x6F, 0xD9) } else { BORDER }), egui::StrokeKind::Inside);
            let v = current.as_ref().filter(|c| c.name == t.name).map(|c| c.variant as usize).unwrap_or(0);
            let b1 = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(22.0, 14.0));
            let b2 = Rect::from_min_size(r.min + vec2(24.0, 30.0), vec2(22.0, 14.0));
            p.line_segment([b1.center_bottom(), pos2(b1.center().x, b2.center().y)], Stroke::new(1.2, t.connector));
            p.line_segment([pos2(b1.center().x, b2.center().y), b2.left_center()], Stroke::new(1.2, t.connector));
            p.rect(b1, 2.0, t.accents[v], Stroke::new(1.0, crate::render::lerp_color(t.accents[v], Color32::BLACK, 0.3)), egui::StrokeKind::Inside);
            p.rect(b2, 2.0, t.accents[v], Stroke::new(1.0, crate::render::lerp_color(t.accents[v], Color32::BLACK, 0.3)), egui::StrokeKind::Inside);
            p.text(pos2(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, t.name, FontId::proportional(10.0), t.text_on_bg);
            if resp.on_hover_text(format!("Restyle the page with the {} theme (page colour, shapes, lines)", t.name)).clicked() {
                app.apply_page_theme(i, 0, app.theme_all_pages);
            }
        }
        column(ui, |ui| {
            ui.label(egui::RichText::new("Colour").size(11.0));
            let (ti, theme) = current.as_ref().and_then(|c| crate::pagetheme::find(&c.name)).unwrap_or((0, &crate::pagetheme::THEMES[0]));
            let vsel = current.as_ref().map(|c| c.variant as usize).unwrap_or(0);
            ui.horizontal(|ui| {
                for (k, col) in theme.accents.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    ui.painter().rect(r, 3.0, *col, Stroke::new(if k == vsel && current.is_some() { 2.5 } else { 1.0 }, if k == vsel && current.is_some() { Color32::from_rgb(0x1E, 0x6F, 0xD9) } else { BORDER }), egui::StrokeKind::Inside);
                    if resp.on_hover_text(format!("Colour {} of the {} theme", k + 1, theme.name)).clicked() {
                        app.apply_page_theme(ti, k, app.theme_all_pages);
                    }
                }
            });
            ui.checkbox(&mut app.theme_all_pages, "All pages");
        });
    });
    group(ui, "Drawing Scale", |ui| {
        let label = app.cur().scale.as_ref().map(|s| s.label()).unwrap_or_else(|| "No scale".into());
        if big_button(ui, Icon::Size, "Drawing Scale", app.cur().scale.is_some(), &format!("Set what one inch of the page stands for, for floor plans and dimension lines (now: {label})")).clicked() {
            app.scale_open = !app.scale_open;
        }
        if big_button(ui, Icon::Size, "Dimension Line", false, "Add a line that measures itself in the page's drawing scale").clicked() {
            app.add_dimension();
        }
    });
    group(ui, "Page Setup", |ui| {
        let landscape = app.cur().landscape;
        menu_big(ui, Icon::Orientation, "Orientation", "Portrait or landscape", |ui| {
            for (v, name) in [(false, "Portrait"), (true, "Landscape")] {
                if ui.selectable_label(landscape == v, name).clicked() {
                    app.checkpoint();
                    let pg = app.cur_mut();
                    if pg.landscape != v {
                        pg.custom_size = pg.custom_size.map(|s| vec2(s.y, s.x));
                    }
                    pg.landscape = v;
                    app.need_fit = true;
                    ui.close();
                }
            }
        });
        let paper = app.cur().paper;
        menu_big(ui, Icon::Size, "Size", "Paper size", |ui| {
            for ps in PaperSize::ALL {
                if ui.selectable_label(paper == ps, ps.label()).clicked() {
                    app.checkpoint();
                    app.cur_mut().paper = ps;
                    app.cur_mut().custom_size = None;
                    app.need_fit = true;
                    ui.close();
                }
            }
        });
        menu_big(ui, Icon::Size, "Custom Size", "Type a page size in inches, or fit the page to the drawing", |ui| {
            let id = ui.scope_id().with("custom_page_size");
            let (mut w, mut h) = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || (8.5_f32, 11.0_f32)));
            ui.horizontal(|ui| {
                ui.label("Width");
                ui.add(egui::DragValue::new(&mut w).range(crate::pagesetup::MIN_INCHES..=crate::pagesetup::MAX_INCHES).speed(0.1).suffix(" in"));
                ui.label("Height");
                ui.add(egui::DragValue::new(&mut h).range(crate::pagesetup::MIN_INCHES..=crate::pagesetup::MAX_INCHES).speed(0.1).suffix(" in"));
            });
            ui.data_mut(|d| d.insert_temp(id, (w, h)));
            if ui.button("Use this size").clicked() {
                app.set_custom_page_size(w, h);
                ui.close();
            }
            ui.separator();
            if ui.button("Fit Page to Drawing").on_hover_text("Move everything to the top-left and make the page just big enough, with a half-inch margin").clicked() {
                app.fit_page_to_drawing();
                ui.close();
            }
        });
        menu_big(ui, Icon::Background, "Watermark", "Big pale text slanting across this page, behind everything: DRAFT, CONFIDENTIAL...", |ui| {
            for word in crate::watermark::PRESETS {
                if ui.selectable_label(app.cur().watermark == word, word).clicked() {
                    app.set_watermark(word);
                    ui.close();
                }
            }
            ui.separator();
            let id = ui.scope_id().with("watermark_text");
            let mut text: String = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, String::new).clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut text).hint_text("Your own words").desired_width(150.0).char_limit(crate::watermark::MAX_CHARS));
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
            if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.button("Use these words").clicked() {
                app.set_watermark(&text);
                ui.close();
            }
            if ui.button("Remove watermark").clicked() {
                app.set_watermark("");
                ui.close();
            }
        });
        menu_big(ui, Icon::Background, "Background", "Page background colour", |ui| {
            color_palette(ui, |c| {
                app.checkpoint();
                app.cur_mut().background = c;
            });
        });
    });
    group(ui, "Layout", |ui| {
        menu_big(ui, Icon::Layout, "Re-Layout Page", "Arrange connected shapes automatically", |ui| {
            if ui.button("Flowchart: Top to Bottom").clicked() {
                app.relayout(true);
                ui.close();
            }
            if ui.button("Flowchart: Left to Right").clicked() {
                app.relayout(false);
                ui.close();
            }
        });
        // (Two columns: five rows in one were taller than the ribbon and ran out of its bottom edge.)
        column(ui, |ui| {
            let mut avoid = !app.cur().no_smart_routing;
            if ui.checkbox(&mut avoid, "Route around shapes").on_hover_text("Right-angle connectors find a way around shapes in the way").changed() {
                app.checkpoint();
                app.cur_mut().no_smart_routing = !avoid;
            }
            let mut jumps = !app.cur().no_line_jumps;
            if ui.checkbox(&mut jumps, "Line jumps").on_hover_text("Draw a small hop where connectors cross").changed() {
                app.checkpoint();
                app.cur_mut().no_line_jumps = !jumps;
            }
        });
        column(ui, |ui| {
            for (r, name) in [(Routing::RightAngle, "Right-Angle"), (Routing::Straight, "Straight"), (Routing::Curved, "Curved")] {
                if small_button(ui, Icon::Connector, name, app.default_routing == r).on_hover_text(format!("{name} connectors (selected, or all on the page)")).clicked() {
                    app.set_routing(r);
                }
            }
        });
    });
}

/// The Network tab: everything that reads the drawing as a network, apart from the general data tools (which stay in Data).
fn network_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Topology", |ui| {
        if big_button(ui, Icon::Container, "From Neighbors", app.net.topo.open, "Draw the network from pasted show cdp / lldp neighbors output or a CSV of device and port pairs (live data: best for switch-to-switch links)").clicked() {
            app.net.topo.open = !app.net.topo.open;
        }
        if big_button(ui, Icon::Open, "From Config", app.net.cfg.open, "Draw devices from pasted show running-config (IOS, IOS-XE, NX-OS, ASA): addresses, VLANs, trunk or access ports (best for edge devices)").clicked() {
            app.net.cfg.open = !app.net.cfg.open;
        }
        if big_button(ui, Icon::Size, "Link Speeds", app.ifstatus.open, "Set the speed of the drawn lines from pasted show interfaces status (one or several switches): the speed each connected port is really running at, optics included").clicked() {
            app.open_status_for_all();
        }
    });
    group(ui, "Analyse", |ui| {
        if big_button(ui, Icon::SelectAll, "Find Weak Points", app.netcheck.open && app.netcheck.trace.is_none(), "List the devices and links whose failure would cut part of the network off (single points of failure), devices that aren't connected, and a port name used by two links on one device").clicked() {
            app.find_weak_points();
        }
        if big_button(ui, Icon::Connector, "Trace Path", (app.netcheck.open && app.netcheck.trace.is_some()) || matches!(app.net_pick, Some(crate::netcheck::Pick::TraceFirst | crate::netcheck::Pick::TraceSecond(_))), "Click this, then click the two devices one after the other (or select two first). It traces the path between them (across all pages: a device drawn on two pages is the same device): each hop with its ports, link types and speeds, the slowest link, and whether a second path with no shared link exists").clicked() {
            app.trace_selected_path();
        }
        if big_button(ui, Icon::Delete, "Failure Test", matches!(app.netcheck.last, Some(crate::netcheck::Action::Fail { .. })) && app.netcheck.open, "Select one device or line (or click this and then click a device), then see everything that would lose its way to the internet or the core (you choose which) if it failed").clicked() {
            app.failure_test_selected();
        }
        // The rarer checks live in one menu, so the ribbon stays short: each one reads what is drawn or pasted and answers one question.
        menu_big(ui, Icon::Layout, "More Checks", "Spanning tree, trunk consistency, uplink load and the resilience map", |ui| {
            if ui.button("Spanning Tree").on_hover_text("Show the spanning tree of the whole drawing: the root bridge of each connected part (blue) and every line the tree blocks (grey), with a warning where there are loops and the root is only a guess").clicked() {
                app.run_stp();
                ui.close();
            }
            if ui.button("Trunk Check").on_hover_text("List the lines with something wrong written on them: the two ends disagree (mode, allowed or native VLANs, speed, duplex, from the configs pasted in From Config), a trunk allowed to carry no VLAN, a native VLAN left out of its own allowed list").clicked() {
                app.run_trunk_check();
                ui.close();
            }
            if ui.button("Uplink Load").on_hover_text("For every switch, add up the speed written on its drawn links toward the core (what each really runs at) against the links below it and flag the ones where the links below could carry far more than the uplinks; you choose the limit").clicked() {
                app.run_oversub(None);
                ui.close();
            }
            if ui.button("Resilience Map").on_hover_text("Colour every device by how well it is protected against a failure, judged for the kind of network you say this is (hub and spoke, spine and leaf, three tier, ring or mesh), with advice per device").clicked() {
                app.open_resilience();
                ui.close();
            }
        });
    });
    group(ui, "Plan and Compare", |ui| {
        if big_button(ui, Icon::Layout, "IP Planner", app.plan.open && app.plan.tab == crate::netplan::Tab::Ip, "Which subnets the drawing uses, and the next free block of a size you ask for inside a range").clicked() {
            app.open_planner(crate::netplan::Tab::Ip);
        }
        if big_button(ui, Icon::Export, "Config Lines", app.plan.open && app.plan.tab == crate::netplan::Tab::Config, "interface and description lines for a device, written from the port names on its lines, ready to paste").clicked() {
            app.open_planner(crate::netplan::Tab::Config);
        }
        if big_button(ui, Icon::Connector, "Reachability", app.plan.open && app.plan.tab == crate::netplan::Tab::Reach, "Can one IP address reach another, and through which routers? Uses the running configs pasted in From Config: it needs the config of every router and layer-3 switch on the way, and says so where one is missing instead of guessing").clicked() {
            app.open_planner(crate::netplan::Tab::Reach);
        }
        if big_button(ui, Icon::SelectAll, "Drift Check", app.plan.open && app.plan.tab == crate::netplan::Tab::Drift, "Compare the drawing with the show cdp / lldp neighbors output or running configs pasted in From Neighbors and From Config: devices and cables only in the drawing, and only on the network").clicked() {
            app.open_planner(crate::netplan::Tab::Drift);
        }
    });
    group(ui, "Network Views", |ui| {
        menu_big(ui, Icon::Layout, "Network Views", "Make a VLAN view or an IP / subnet view of this page as a new page, or split it into one page per site; generating again replaces it", |ui| {
            if ui.button("VLAN view").on_hover_text("One box per VLAN with the devices that carry it and the links between them").clicked() {
                app.generate_view("vlan");
                ui.close();
            }
            if ui.button("IP / subnet view").on_hover_text("One box per subnet with each device's address; routers sit where subnets meet; IP problems show in red").clicked() {
                app.generate_view("ip");
                ui.close();
            }
            ui.separator();
            // On a generated page the choice is still offered for the page it was made from.
            let from = app.cur().generated.as_ref().and_then(|g| app.page_index(&g.source)).filter(|i| app.doc.pages[*i].generated.is_none()).unwrap_or(app.page);
            let fields = crate::areaview::area_fields(&app.doc.pages[from]);
            ui.menu_button("Per-area views", |ui| {
                if fields.is_empty() {
                    ui.label("Give devices a data field such as Site or Area with two or more different values first.");
                }
                for f in &fields {
                    if ui.button(format!("Split by {f}")).on_hover_text("Makes NEW pages (an overview plus one page per area, linked both ways); this page is not changed").clicked() {
                        app.generate_area_views(f);
                        ui.close();
                    }
                }
            });
        });
    });
    group(ui, "Links and Colours", |ui| {
        let sel_links = !app.selected_conns().is_empty();
        menu_big(ui, Icon::Connector, "Link Type", "Style the selected connectors as fibre, copper, trunk, access, WAN or VPN", |ui| {
            if !sel_links {
                ui.label("Select one or more connectors first.");
            }
            for t in LinkType::ALL {
                let (c, w, _) = t.look();
                if ui.add_enabled(sel_links, egui::Button::new(RichText::new(format!("\u{2501}\u{2501}  {}", t.label())).color(c).strong())).on_hover_text(format!("{w} pt")).clicked() {
                    app.set_link_type(Some(t));
                    ui.close();
                }
            }
            ui.separator();
            if ui.add_enabled(sel_links, egui::Button::new("None")).clicked() {
                app.set_link_type(None);
                ui.close();
            }
        });
        if big_button(ui, Icon::Fill, "Colour by Data", app.net.rules_open, "Colour devices by a data field, e.g. Status = Down in red").clicked() {
            app.net.rules_open = !app.net.rules_open;
        }
        let legend = app.cur().show_legend;
        if big_button(ui, Icon::SelectAll, "Legend", legend, "Show a legend of the link types and colours used on this page").clicked() {
            app.checkpoint();
            app.cur_mut().show_legend = !legend;
        }
    });
    group(ui, "Network Reports", |ui| {
        if big_button(ui, Icon::SelectAll, "Check IPs", app.net.ip_issues.is_some(), "Find duplicate IP addresses, malformed addresses and addresses outside their zone's subnet").clicked() {
            app.run_ip_check();
        }
        if big_button(ui, Icon::Export, "Cable List", false, "Port-to-port list of every link, with link data").clicked() {
            app.export_cable_report();
        }
        if big_button(ui, Icon::Export, "Inventory", false, "Device counts by model on each page and in total").clicked() {
            app.export_inventory_report();
        }
        if big_button(ui, Icon::Export, "Rack Report", false, "What is in every rack unit of every rack, as a spreadsheet (right-click a container to make a rack)").clicked() {
            app.export_rack_report();
        }
        menu_big(ui, Icon::Container, "Rack Size", "Add or remove units on the selected rack (you can also drag its top or bottom edge)", |ui| {
            let selected = app.selected_shapes();
            match selected.iter().copied().find(|id| app.cur().shape(*id).is_some_and(|s| crate::rack::rack_units(s).is_some())) {
                Some(id) => crate::rack::rack_size_menu(app, ui, id),
                None => {
                    ui.label("Select a rack first (a container made into a rack).");
                }
            }
        });
    });
}

fn data_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Generate View", |ui| {
        menu_big(ui, Icon::Layout, "Generate View", "Make a new page from a table, from plain text or from the devices' data (an org chart, Gantt chart, timeline, flowchart or pivot tree)", |ui| {
            if ui.button("Org chart from a table...").on_hover_text("Name and boss columns (CSV, Excel or a database file) become an org chart").clicked() {
                app.open_wizard(crate::wizards::Kind::Org);
                ui.close();
            }
            if ui.button("Active Directory diagram from a table...").on_hover_text("An Active Directory export with a distinguished name per row becomes a tree of the domain, its OUs and what sits in them").clicked() {
                app.open_wizard(crate::wizards::Kind::Directory);
                ui.close();
            }
            if ui.button("Gantt chart from a table...").on_hover_text("Task, start and end columns become bars on a month scale, with milestones and a today line").clicked() {
                app.open_wizard(crate::wizards::Kind::Gantt);
                ui.close();
            }
            if ui.button("Diagram from text...").on_hover_text("Type lines like A[Start] --> B{Ready?} and get a flowchart (a small Mermaid-style language, read offline)").clicked() {
                app.open_text_diagram();
                ui.close();
            }
            if ui.button("Timeline from a table...").on_hover_text("Event and date columns become markers on one line in date order, with names on stems above and below").clicked() {
                app.open_wizard(crate::wizards::Kind::Timeline);
                ui.close();
            }
            if ui.button("Pivot diagram...").on_hover_text("Break the devices down by their data, level by level, as a tree with counts").clicked() {
                app.pivot.open = true;
                ui.close();
            }
        });
    });
    group(ui, "External Data", |ui| {
        if big_button(ui, Icon::Open, "Link Data", app.link.open, "Fill shape data from a spreadsheet (CSV or Excel), matched by hostname or label").clicked() {
            app.link_data_dialog();
        }
        let linked = app.doc.data_link.is_some();
        if big_button(ui, Icon::RotateR, "Refresh Data", false, "Re-read the linked spreadsheet").clicked() && linked {
            app.refresh_data();
        } else if !linked {
            // (Refresh is only useful once a spreadsheet is linked.)
        }
    });
    group(ui, "Display Data", |ui| {
        if big_button(ui, Icon::Layout, "Macros", app.macros.open, "Run or write a saved list of commands (select where Status = Down, set fill red...) on this page").clicked() {
            app.macros.open = !app.macros.open;
        }
        if big_button(ui, Icon::Callout, "Data Visuals", app.net.visuals_open, "Draw bars, icons and badges on shapes from their data (CPU load as a bar, Status as a tick or cross, a value in a badge)").clicked() {
            app.net.visuals_open = !app.net.visuals_open;
        }
        let labels = app.data_labels();
        menu_big(ui, Icon::Callout, "Data Graphics", "Show shape data fields under each shape", |ui| {
            if labels.is_empty() {
                ui.label("No shape data on this page yet.");
            }
            for l in &labels {
                let mut on = app.cur().data_graphics.contains(l);
                if ui.checkbox(&mut on, l).changed() {
                    app.checkpoint();
                    let dg = &mut app.cur_mut().data_graphics;
                    if on {
                        dg.push(l.clone());
                    } else {
                        dg.retain(|x| x != l);
                    }
                }
            }
            if !app.cur().data_graphics.is_empty() {
                ui.separator();
                if ui.button("Hide all").clicked() {
                    app.checkpoint();
                    app.cur_mut().data_graphics.clear();
                    ui.close();
                }
            }
        });
    });
    group(ui, "Reports", |ui| {
        if big_button(ui, Icon::Export, "Shape Data Report", false, "Export every shape's data to a spreadsheet").clicked() {
            app.export_shape_report();
        }
        if big_button(ui, Icon::Export, "Excel Workbook", false, "One Excel file with the cable list, inventory and shape data on separate sheets").clicked() {
            app.export_excel();
        }
    });
}

fn review_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Proofing", |ui| {
        if big_button(ui, Icon::SelectAll, "Accessibility", app.access.is_some(), "Find pictures with no description, text that is hard to read, and very small text").clicked() {
            app.run_access_check();
        }
    });
    group(ui, "Compare", |ui| {
        if big_button(ui, Icon::Layout, "Compare Tabs", app.delta.open, "Keep the planned design, the as-built drawing and the current version each in its own tab, then make a new tab that shows what differs: shapes and lines planned and not built (red dashed), built or new without being planned (green), and written differently (amber). Works for any drawing, not only networks").clicked() {
            app.open_delta();
        }
        if big_button(ui, Icon::Layout, "Compare Drawings", app.compare.open, "Pick another drawing file and list what was added, taken out and changed compared with this one. Nothing in either drawing is changed.").clicked() {
            app.compare_dialog();
        }
    });
    group(ui, "Diagram Rules", |ui| {
        if big_button(ui, Icon::SelectAll, "Check Diagram", app.validate.results_open, "Test this page against your own rules (every decision has two exits, every switch has an IP address...) and list what breaks them").clicked() {
            app.check_diagram();
        }
        if big_button(ui, Icon::Layout, "Rules", app.validate.rules_open, "Write the rules this page is checked against").clicked() {
            app.validate.rules_open = !app.validate.rules_open;
        }
    });
    group(ui, "Comments", |ui| {
        if big_button(ui, Icon::Callout, "New Comment", false, "Add a comment next to the selected shape").clicked() {
            app.add_comment();
        }
        if big_button(ui, Icon::Callout, "Comments", app.feat.comments_open, "Show the comments on this page").clicked() {
            app.feat.comments_open = !app.feat.comments_open;
        }
        column(ui, |ui| {
            ui.checkbox(&mut app.feat.show_comments, "Show markers");
        });
    });
    group(ui, "Editing", |ui| {
        if big_button(ui, Icon::SelectAll, "Find & Replace", app.feat.find_open, &format!("Search text on every page ({SYM_CMD}F)")).clicked() {
            app.feat.find_open = !app.feat.find_open;
        }
        if big_button(ui, Icon::Text, "Spelling", false, "Check spelling of shape text").clicked() {
            app.start_spellcheck();
        }
    });
    group(ui, "Organize", |ui| {
        if big_button(ui, Icon::Group, "Layers", app.feat.layers_open, "Show, hide and lock groups of shapes").clicked() {
            app.feat.layers_open = !app.feat.layers_open;
        }
    });
    group(ui, "Reports", |ui| {
        if big_button(ui, Icon::Export, "Shape Data Report", false, "Export every shape's data (IP, hostname...) to a spreadsheet").clicked() {
            app.export_shape_report();
        }
    });
}

fn view_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Window", |ui| {
        let full = ui.ctx().input(|i| i.viewport().fullscreen).unwrap_or(false);
        if big_button(ui, Icon::Fit, "Full Screen", full, "Fill the whole screen, or go back to a normal window").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
    });
    group(ui, "Present", |ui| {
        if big_button(ui, Icon::Fit, "Present", false, "Show the drawing full screen, one page at a time: arrow keys or Space turn the pages, Esc ends. Nothing can be edited while presenting.").clicked() {
            let ctx = ui.ctx().clone();
            app.start_presenting(&ctx);
        }
    });
    group(ui, "Show", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.show_rulers, "Ruler");
            ui.checkbox(&mut app.show_grid, "Grid");
            ui.checkbox(&mut app.show_guides, "Alignment guides");
        });
    });
    group(ui, "Visual Aids", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.snap, "Snap to grid");
        });
    });
    group(ui, "Task Panes", |ui| {
        column(ui, |ui| {
            ui.checkbox(&mut app.show_shapes, "Shapes");
            ui.checkbox(&mut app.show_format, "Format Shape");
        });
    });
    group(ui, "Zoom", |ui| {
        if big_button(ui, Icon::Fit, "Fit to Window", false, &format!("Show the whole page ({SYM_CMD}0)")).clicked() {
            app.need_fit = true;
        }
        if big_button(ui, Icon::ZoomIn, "100%", false, "Actual size").clicked() {
            app.zoom_by(1.0 / app.zoom);
        }
        if big_button(ui, Icon::ZoomIn, "Zoom In", false, &format!("Zoom in ({SYM_CMD}+)")).clicked() {
            app.zoom_by(1.25);
        }
        if big_button(ui, Icon::ZoomOut, "Zoom Out", false, &format!("Zoom out ({SYM_CMD}-)")).clicked() {
            app.zoom_by(0.8);
        }
    });
}
