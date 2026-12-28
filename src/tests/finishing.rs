// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The extra line ends (circle with a plus, half circle, double arrow, cross, half arrow) and Fit Page Width.

use super::harness::Harness;
use crate::model::*;
use eframe::egui::pos2;

const NEW_ENDS: [ArrowHead; 5] = [ArrowHead::CirclePlus, ArrowHead::HalfCircle, ArrowHead::DoubleArrow, ArrowHead::Cross, ArrowHead::HalfArrow];

fn doc_with_ends() -> Document {
    let mut doc = Document::blank();
    let mut next = 1u64;
    for (i, head) in NEW_ENDS.iter().enumerate() {
        let y = 100.0 + 90.0 * i as f32;
        let (a, b) = (next, next + 1);
        next += 2;
        for (id, x) in [(a, 100.0), (b, 400.0)] {
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, y));
            s.size = eframe::egui::vec2(80.0, 40.0);
            doc.pages[0].shapes.push(s);
        }
        let mut c = Connector::new(next, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        next += 1;
        c.end_arrow = *head;
        c.start_arrow = *head;
        doc.pages[0].connectors.push(c);
    }
    doc.next_id = next;
    doc
}

#[test]
fn the_new_line_ends_are_listed_drawn_exported_and_saved_in_every_format() {
    assert_eq!(ArrowHead::ALL.len(), 17);
    for h in NEW_ENDS {
        assert!(ArrowHead::ALL.contains(&h) && !h.label().is_empty());
    }
    let doc = doc_with_ends();
    // Pictures: each end draws its own marker (not the plain triangle the unknown ends fall back to).
    let svg = crate::export::page_to_svg(&doc.pages[0], &doc.images);
    assert!(svg.contains("<circle") && svg.contains("A3.6,3.6") && svg.contains("M2.5,0.8 L7.5,7.2"), "circle, half circle and cross markers are in the picture");
    assert!(crate::export::render_page(&doc.pages[0], &doc.images, 1.0).is_ok());
    // PDF, Visio (with the exact ends kept), draw.io and the .diagram file.
    let pdf = std::env::temp_dir().join("dpp_ends.pdf");
    crate::pdf::write(&doc, &pdf).unwrap();
    let vsdx = std::env::temp_dir().join("dpp_ends.vsdx");
    crate::vsdx_write::write(&doc, &vsdx).unwrap();
    assert_eq!(crate::vsdx_check::validate(&vsdx), Vec::<String>::new());
    let back = crate::vsdx_read::read(&vsdx).unwrap().doc;
    let ends: Vec<ArrowHead> = back.pages[0].connectors.iter().map(|c| c.end_arrow).collect();
    assert_eq!(ends, NEW_ENDS, "each end comes back as it was");
    let starts: Vec<ArrowHead> = back.pages[0].connectors.iter().map(|c| c.start_arrow).collect();
    assert_eq!(starts, NEW_ENDS);
    let drawio = std::env::temp_dir().join("dpp_ends.drawio");
    crate::drawio_write::write(&doc, &drawio).unwrap();
    assert_eq!(crate::drawio_check::validate(&drawio), Vec::<String>::new());
    let xml = std::fs::read_to_string(&drawio).unwrap();
    for name in ["circlePlus", "halfCircle", "doubleBlock", "cross", "async"] {
        assert!(xml.contains(name), "{name}");
    }
    let again: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!(again.pages[0].connectors.iter().map(|c| c.end_arrow).collect::<Vec<_>>(), NEW_ENDS);
    // And on screen.
    let mut h = Harness::new();
    h.app.doc = doc;
    h.frame();
}

#[test]
fn fit_page_width_fills_the_window_width_and_starts_at_the_top_and_fit_to_window_still_shows_the_whole_page() {
    let mut h = Harness::new();
    h.frame();
    let page = h.app.cur().size();
    h.app.fit_width = true;
    h.app.need_fit = true;
    h.frame();
    let width = h.app.canvas_rect.width();
    let expect = ((width - 48.0) / page.x).clamp(0.05, 4.0);
    assert!((h.app.zoom - expect).abs() < 0.001, "{} vs {expect}", h.app.zoom);
    assert!((h.app.pan.y - 24.0).abs() < 0.01, "the top of the page is at the top: {:?}", h.app.pan);
    assert!(!h.app.fit_width && !h.app.need_fit, "one fit, then it is done");
    // A plain fit afterwards shows the whole page, so the width fit did not stick.
    h.app.need_fit = true;
    h.frame();
    assert!(h.app.zoom * page.y <= h.app.canvas_rect.height(), "the whole page fits");
    // The shortcut and the command both ask for the width fit.
    assert!(crate::commands::COMMANDS.iter().any(|c| c.name == "Fit Page Width"));
}
