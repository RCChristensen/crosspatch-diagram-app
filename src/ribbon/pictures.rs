// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The small pictures on the ribbon's buttons: the names of the pictures and the drawing of each.

use super::*;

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

pub(super) const IC: Color32 = Color32::from_rgb(0x44, 0x4C, 0x58);
pub(super) const IB: Color32 = Color32::from_rgb(0x3A, 0x78, 0xC8);

pub(super) fn draw_icon(p: &Painter, r: Rect, icon: Icon) {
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
