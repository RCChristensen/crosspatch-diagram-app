// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Page size beyond the paper presets: a size typed in inches, and "Fit Page to Drawing", which shrinks or grows the page to hug
//! everything on it with an even margin.

use crate::app::App;
use crate::model::*;
use eframe::egui::{Rect, vec2};

/// Smallest and largest page, in inches, a person can ask for.
pub const MIN_INCHES: f32 = 1.0;
pub const MAX_INCHES: f32 = 200.0;
/// The margin left around the drawing by Fit Page to Drawing, in inches.
const MARGIN_INCHES: f32 = 0.5;

impl App {
    /// Make this page exactly `w` by `h` inches (each held between 1 and 200).
    pub fn set_custom_page_size(&mut self, w: f32, h: f32) {
        if !(w.is_finite() && h.is_finite()) {
            return;
        }
        let (w, h) = (w.clamp(MIN_INCHES, MAX_INCHES), h.clamp(MIN_INCHES, MAX_INCHES));
        self.checkpoint();
        let page = self.cur_mut();
        page.custom_size = Some(vec2(w, h) * PX_PER_INCH);
        page.landscape = w > h;
        self.need_fit = true;
        self.status = format!("Page size is now {w:.2} by {h:.2} inches");
    }

    /// Move everything so it sits half an inch from the top-left corner and make the page just big enough for it.
    pub fn fit_page_to_drawing(&mut self) {
        if drawing_bounds(self.cur()).is_none() {
            self.status = "Nothing on this page to fit to".into();
            return;
        }
        self.checkpoint();
        if let Some(size) = fit_page(self.cur_mut(), MARGIN_INCHES) {
            self.need_fit = true;
            self.status = format!("Page fitted to the drawing: {:.2} by {:.2} inches", size.x / PX_PER_INCH, size.y / PX_PER_INCH);
        }
    }
}

/// Move everything on the page so it sits `margin_in` inches from the top-left corner and size the page to hug it. Returns the new
/// size, or None for an empty page.
pub fn fit_page(page: &mut Page, margin_in: f32) -> Option<eframe::egui::Vec2> {
    let bounds = drawing_bounds(page)?;
    let margin = margin_in * PX_PER_INCH;
    let shift = vec2(margin, margin) - bounds.min.to_vec2();
    let size = (bounds.size() + vec2(margin, margin) * 2.0).clamp(vec2(MIN_INCHES, MIN_INCHES) * PX_PER_INCH, vec2(MAX_INCHES, MAX_INCHES) * PX_PER_INCH);
    for s in &mut page.shapes {
        s.center += shift;
    }
    for c in &mut page.connectors {
        for w in &mut c.waypoints {
            *w += shift;
        }
        for e in [&mut c.from, &mut c.to] {
            if let End::Free(p) = e {
                *p += shift;
            }
        }
        c.snap_undo = None;
    }
    for c in &mut page.comments {
        c.pos += shift;
    }
    page.custom_size = Some(size);
    page.landscape = size.x > size.y;
    Some(size)
}

/// The smallest rectangle holding every shape, line and comment on the page, or None for an empty page.
pub fn drawing_bounds(page: &Page) -> Option<Rect> {
    let mut r: Option<Rect> = None;
    let mut add = |b: Rect| r = Some(r.map_or(b, |a| a.union(b)));
    for s in &page.shapes {
        add(s.bounds());
    }
    for c in &page.connectors {
        let path = page.connector_path(c);
        if let Some(first) = path.first() {
            add(Rect::from_points(&path).union(Rect::from_min_max(*first, *first)));
        }
    }
    for c in &page.comments {
        add(Rect::from_center_size(c.pos, vec2(24.0, 24.0)));
    }
    r.filter(|b| b.min.x.is_finite() && b.min.y.is_finite() && b.max.x.is_finite() && b.max.y.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, pos2};

    fn app() -> App {
        App::with_ctx(&egui::Context::default(), None, vec![], false)
    }

    #[test]
    fn a_typed_size_is_kept_in_range_and_sets_the_orientation() {
        let mut a = app();
        a.set_custom_page_size(17.0, 11.0);
        assert_eq!(a.cur().size(), vec2(17.0, 11.0) * PX_PER_INCH);
        assert!(a.cur().landscape);
        a.set_custom_page_size(0.0, 5000.0);
        assert_eq!(a.cur().size(), vec2(MIN_INCHES, MAX_INCHES) * PX_PER_INCH);
        a.set_custom_page_size(f32::NAN, 5.0);
        assert_eq!(a.cur().size(), vec2(MIN_INCHES, MAX_INCHES) * PX_PER_INCH, "not-a-number is ignored");
        a.do_undo();
        assert_eq!(a.cur().size(), vec2(17.0, 11.0) * PX_PER_INCH, "one Undo");
    }

    #[test]
    fn fit_page_to_drawing_moves_everything_in_and_leaves_an_even_margin() {
        let mut a = app();
        a.doc = Document::blank();
        let (x, y) = (a.doc.alloc_id(), a.doc.alloc_id());
        a.cur_mut().shapes.push(Shape::new(x, ShapeKind::Rectangle, pos2(300.0, 500.0)));
        a.cur_mut().shapes.push(Shape::new(y, ShapeKind::Rectangle, pos2(700.0, 650.0)));
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Point { shape: x, idx: 1 }, End::Point { shape: y, idx: 0 }, Routing::RightAngle));
        let before = a.cur().shape(y).unwrap().center - a.cur().shape(x).unwrap().center;
        a.fit_page_to_drawing();
        let b = drawing_bounds(a.cur()).unwrap();
        let margin = MARGIN_INCHES * PX_PER_INCH;
        assert!((b.min.x - margin).abs() < 0.01 && (b.min.y - margin).abs() < 0.01, "top-left margin: {b:?}");
        let size = a.cur().size();
        assert!((size.x - b.max.x - margin).abs() < 0.01 && (size.y - b.max.y - margin).abs() < 0.01, "bottom-right margin: {b:?} in {size:?}");
        assert_eq!(a.cur().shape(y).unwrap().center - a.cur().shape(x).unwrap().center, before, "shapes keep their places relative to each other");
        a.do_undo();
        assert_eq!(a.cur().shape(x).unwrap().center, pos2(300.0, 500.0), "one Undo puts it all back");
        // An empty page has nothing to fit to.
        a.doc = Document::blank();
        a.fit_page_to_drawing();
        assert!(a.status.contains("Nothing"));
    }
}
