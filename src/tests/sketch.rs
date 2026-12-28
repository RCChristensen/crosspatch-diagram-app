// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The hand-drawn (sketch) look: a view setting that only changes how shapes and lines are drawn on screen.

use super::harness::Harness;
use crate::model::*;
use crate::render::wobble;
use eframe::egui::{Pos2, pos2};

#[test]
fn a_wobbled_line_keeps_its_ends_is_the_same_every_time_and_stays_near_the_original() {
    let line = [pos2(0.0, 0.0), pos2(200.0, 0.0), pos2(200.0, 120.0)];
    let w = wobble(&line, false, 7, 1.5);
    assert_eq!(w.first(), Some(&line[0]));
    assert_eq!(w.last(), Some(&line[2]), "both ends stay where they were, so the line still meets its shapes");
    assert!(w.len() > line.len() * 3, "long sides are broken into pieces: {}", w.len());
    assert_eq!(w, wobble(&line, false, 7, 1.5), "the same every frame");
    assert_ne!(w, wobble(&line, false, 8, 1.5), "another shape wobbles another way");
    // Nothing strays more than the amplitude (plus a corner's share) from the straight run.
    for p in &w {
        // Its distance from the nearest of the two straight runs.
        let near_first = if p.x < 0.0 { p.distance(pos2(0.0, 0.0)) } else if p.x > 200.0 { p.distance(pos2(200.0, 0.0)) } else { p.y.abs() };
        let near_second = if p.y < 0.0 { p.distance(pos2(200.0, 0.0)) } else if p.y > 120.0 { p.distance(pos2(200.0, 120.0)) } else { (p.x - 200.0).abs() };
        assert!(near_first.min(near_second) <= 3.5, "{p:?}");
    }
    // A closed outline moves all its points, and a degenerate one or a zero amplitude comes back as it was.
    let sq = [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 100.0), pos2(0.0, 100.0)];
    let c = wobble(&sq, true, 3, 1.5);
    assert!(c.len() > 8 && !c.contains(&sq[0]));
    assert_eq!(wobble(&sq, true, 3, 0.0), sq);
    assert_eq!(wobble(&sq[..1], true, 3, 1.5), sq[..1]);
    assert_eq!(wobble(&sq, true, 3, f32::NAN), sq);
    let huge = [pos2(0.0, 0.0), pos2(1.0e7, 0.0)];
    assert!(wobble(&huge, false, 1, 1.5).len() <= 42, "a very long line is not cut into millions of pieces");
}

#[test]
fn the_sketch_look_draws_in_a_frame_is_remembered_and_leaves_the_exports_alone() {
    let mut h = Harness::new();
    let plain_svg = crate::export::page_to_svg(h.app.cur(), &h.app.doc.images);
    h.app.privacy.sketch_look = true;
    for _ in 0..3 {
        h.frame();
    }
    let sketch_svg = crate::export::page_to_svg(h.app.cur(), &h.app.doc.images);
    assert_eq!(plain_svg, sketch_svg, "the drawing and its exports are not changed by a view setting");
    let back: crate::privacy::Privacy = serde_json::from_str(&serde_json::to_string(&h.app.privacy).unwrap()).unwrap();
    assert!(back.sketch_look, "kept with the other settings");
    let old: crate::privacy::Privacy = serde_json::from_str("{}").unwrap();
    assert!(!old.sketch_look, "settings from before have it off");
    // Shapes of every look and lines draw without trouble, and the aids are not wobbled (the flag is off after the drawing).
    for kind in [ShapeKind::Ellipse, ShapeKind::Diamond, ShapeKind::Cloud, ShapeKind::Database] {
        h.app.add_shape(kind, pos2(300.0, 300.0));
    }
    h.frame();
    assert!(!crate::render::sketching(), "set back to plain once the shapes and lines are drawn");
    let _: Pos2 = pos2(0.0, 0.0);
}
