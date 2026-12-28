// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Rounded corners for any straight-sided shape, and galleries of looks for containers and callouts.

use crate::app::*;
use crate::model::*;
use eframe::egui::Color32;

/// The corner sizes the menu offers, in page pixels.
pub const CORNER_SIZES: [(&str, f32); 4] = [("Sharp", 0.0), ("Small", 6.0), ("Medium", 14.0), ("Large", 28.0)];

/// A look: fill, line and text colors.
pub struct Look {
    pub name: &'static str,
    pub fill: [u8; 3],
    pub line: [u8; 3],
    pub text: [u8; 3],
}

const fn look(name: &'static str, fill: [u8; 3], line: [u8; 3], text: [u8; 3]) -> Look {
    Look { name, fill, line, text }
}

/// Looks for containers and lanes (a pale body, a stronger edge and title).
pub const CONTAINER_LOOKS: [Look; 6] = [
    look("Blue", [0xF3, 0xF6, 0xFA], [0x8E, 0xA9, 0xC9], [0x2F, 0x4F, 0x75]),
    look("Green", [0xF1, 0xF8, 0xF1], [0x7F, 0xB0, 0x7F], [0x2E, 0x5E, 0x2E]),
    look("Amber", [0xFF, 0xF8, 0xE6], [0xD9, 0xA4, 0x41], [0x7A, 0x52, 0x00]),
    look("Red", [0xFD, 0xF0, 0xEF], [0xD9, 0x7B, 0x74], [0x8A, 0x2A, 0x24]),
    look("Grey", [0xF5, 0xF5, 0xF5], [0xA0, 0xA0, 0xA0], [0x40, 0x40, 0x40]),
    look("Dark", [0x37, 0x47, 0x4F], [0x26, 0x32, 0x38], [0xFF, 0xFF, 0xFF]),
];

/// Looks for callouts and notes.
pub const CALLOUT_LOOKS: [Look; 6] = [
    look("Note", [0xFF, 0xF2, 0x9E], [0xC9, 0xB0, 0x3A], [0x28, 0x28, 0x28]),
    look("Information", [0xE3, 0xF0, 0xFC], [0x4A, 0x90, 0xD9], [0x1B, 0x3F, 0x66]),
    look("Warning", [0xFF, 0xE9, 0xB8], [0xE0, 0x9A, 0x1A], [0x6B, 0x45, 0x00]),
    look("Alert", [0xFC, 0xDD, 0xDA], [0xD9, 0x4A, 0x40], [0x7A, 0x1F, 0x19]),
    look("Success", [0xDD, 0xF1, 0xDD], [0x4C, 0xAF, 0x50], [0x1F, 0x5C, 0x22]),
    look("Plain", [0xFF, 0xFF, 0xFF], [0x80, 0x80, 0x80], [0x28, 0x28, 0x28]),
];

fn is_container_like(s: &Shape) -> bool {
    matches!(s.kind, ShapeKind::Container | ShapeKind::Swimlane)
}

fn is_callout_like(s: &Shape) -> bool {
    matches!(s.kind, ShapeKind::Callout | ShapeKind::Note)
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl App {
    pub fn selection_has(&self, f: fn(&Shape) -> bool) -> bool {
        self.selected_shapes().iter().any(|id| self.cur().shape(*id).is_some_and(f))
    }

    pub fn selection_has_containers(&self) -> bool {
        self.selection_has(is_container_like)
    }

    pub fn selection_has_callouts(&self) -> bool {
        self.selection_has(is_callout_like)
    }

    pub fn selection_can_round(&self) -> bool {
        self.selection_has(Shape::rounds_corners)
    }

    /// Round the corners of the selected straight-sided shapes (0 makes them sharp again). Returns how many changed.
    pub fn set_corner_radius(&mut self, radius: f32) -> usize {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| s.rounds_corners() && !s.lock.size)).collect();
        if ids.is_empty() {
            self.status = "Round Corners: select a shape with straight sides first".into();
            return 0;
        }
        self.checkpoint();
        let r = if radius.is_finite() { radius.clamp(0.0, 200.0) } else { 0.0 };
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.round = r;
        }
        self.status = if r == 0.0 { "Corners made sharp".into() } else { "Corners rounded".into() };
        ids.len()
    }

    /// Give the selected containers (or callouts, when `callouts`) one of the gallery looks. Returns how many changed.
    pub fn apply_gallery_look(&mut self, callouts: bool, index: usize) -> usize {
        let looks = if callouts { &CALLOUT_LOOKS } else { &CONTAINER_LOOKS };
        let Some(l) = looks.get(index) else { return 0 };
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| if callouts { is_callout_like(s) } else { is_container_like(s) })).collect();
        if ids.is_empty() {
            return 0;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.style.fill = rgb(l.fill);
            s.style.no_fill = false;
            s.style.line = rgb(l.line);
            s.style.text_color = rgb(l.text);
            s.style_name = None;
        }
        self.status = format!("{} look applied", l.name);
        ids.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    #[test]
    fn rounding_a_polygon_keeps_it_inside_its_box_adds_corner_points_and_leaves_curves_alone() {
        let sq = [pos2(-50.0, -30.0), pos2(50.0, -30.0), pos2(50.0, 30.0), pos2(-50.0, 30.0)];
        let r = round_polygon(&sq, 12.0);
        assert!(r.len() > 8, "each corner became an arc: {}", r.len());
        assert!(r.iter().all(|p| p.x.abs() <= 50.0 + 1e-3 && p.y.abs() <= 30.0 + 1e-3), "never outside the box");
        assert!(!r.iter().any(|p| p.distance(sq[0]) < 1.0), "the sharp corner is gone");
        // A radius bigger than the sides allow is held to half a side.
        let big = round_polygon(&sq, 500.0);
        assert!(big.iter().all(|p| p.x.is_finite() && p.x.abs() <= 50.0 + 1e-3 && p.y.abs() <= 30.0 + 1e-3));
        // Nothing to round: unchanged.
        assert_eq!(round_polygon(&sq, 0.0), sq);
        assert_eq!(round_polygon(&sq[..2], 5.0).len(), 2);
        assert_eq!(round_polygon(&sq, f32::NAN), sq);
        // A diamond's corners are rounded too, and a straight run of points stays straight.
        let d = round_polygon(&[pos2(0.0, -40.0), pos2(40.0, 0.0), pos2(0.0, 40.0), pos2(-40.0, 0.0)], 10.0);
        assert!(d.len() > 8 && d.iter().all(|p| p.x.abs() <= 40.0 + 1e-3));
    }

    #[test]
    fn rounded_corners_reach_the_screen_exports_and_saves_and_undo_makes_them_sharp() {
        let mut a = app();
        let id = a.add_shape(ShapeKind::Rectangle, pos2(200.0, 200.0));
        let ell = a.add_shape(ShapeKind::Ellipse, pos2(400.0, 200.0));
        a.selection = vec![Sel::Shape(id), Sel::Shape(ell)];
        assert!(a.selection_can_round());
        assert_eq!(a.set_corner_radius(14.0), 1, "the ellipse has no corners");
        let s = a.cur().shape(id).unwrap().clone();
        let sharp = Shape::new(0, ShapeKind::Rectangle, pos2(0.0, 0.0));
        assert!(s.outline().0.len() > sharp.outline().0.len());
        assert_eq!(a.cur().shape(ell).unwrap().round, 0.0);
        let svg = crate::export::page_to_svg(a.cur(), &a.doc.images);
        assert!(svg.contains("<polygon") || svg.contains("<path"), "drawn");
        let back: Document = serde_json::from_str(&serde_json::to_string(&a.doc).unwrap()).unwrap();
        assert_eq!(back.pages[0].shape(id).unwrap().round, 14.0);
        // Sharp again, then undo.
        a.set_corner_radius(0.0);
        assert_eq!(a.cur().shape(id).unwrap().round, 0.0);
        a.do_undo();
        assert_eq!(a.cur().shape(id).unwrap().round, 14.0);
        // A damaged number can't break the outline.
        a.cur_mut().shape_mut(id).unwrap().round = f32::NAN;
        assert!(a.cur().shape(id).unwrap().outline().0.iter().all(|p| p.x.is_finite()));
        a.cur_mut().shape_mut(id).unwrap().round = 1.0e9;
        assert!(a.cur().shape(id).unwrap().outline().0.iter().all(|p| p.x.is_finite() && p.x.abs() < 1.0e4));
        // And nothing to round is a message.
        a.selection = vec![Sel::Shape(ell)];
        assert_eq!(a.set_corner_radius(10.0), 0);
        assert!(a.status.contains("straight sides"));
    }

    #[test]
    fn the_galleries_restyle_containers_and_callouts_only_and_undo_puts_them_back() {
        let mut a = app();
        let c = a.add_shape(ShapeKind::Container, pos2(300.0, 300.0));
        let n = a.add_shape(ShapeKind::Note, pos2(600.0, 300.0));
        let r = a.add_shape(ShapeKind::Rectangle, pos2(900.0, 300.0));
        a.selection = vec![Sel::Shape(c), Sel::Shape(n), Sel::Shape(r)];
        assert!(a.selection_has_containers() && a.selection_has_callouts());
        let before = a.cur().shape(r).unwrap().style;
        assert_eq!(a.apply_gallery_look(false, 5), 1, "only the container");
        assert_eq!(a.cur().shape(c).unwrap().style.fill, rgb(CONTAINER_LOOKS[5].fill));
        assert_eq!(a.apply_gallery_look(true, 3), 1, "only the note");
        assert_eq!(a.cur().shape(n).unwrap().style.line, rgb(CALLOUT_LOOKS[3].line));
        assert_eq!(a.cur().shape(r).unwrap().style, before, "the rectangle is untouched");
        assert_eq!(a.apply_gallery_look(true, 99), 0);
        a.do_undo();
        assert_ne!(a.cur().shape(n).unwrap().style.fill, rgb(CALLOUT_LOOKS[3].fill));
        let _ = vec2(0.0, 0.0);
    }
}
