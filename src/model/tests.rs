// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests that cross the pieces of the model.

use super::*;

mod arrow_size_tests {
    use super::*;

    #[test]
    fn arrowhead_sizes_scale_and_come_back_from_visio_and_drawio_files() {
        let mut c = Connector::new(1, End::Free(eframe::egui::pos2(0.0, 0.0)), End::Free(eframe::egui::pos2(100.0, 0.0)), Routing::Straight);
        assert_eq!((c.arrow_size, c.arrow_scale()), (1, 1.0));
        assert!(!serde_json::to_string(&c).unwrap().contains("arrow_size"), "the usual size is not written");
        c.arrow_size = 3;
        assert!(c.arrow_scale() > 2.0);
        c.arrow_size = 99;
        assert_eq!(c.arrow_scale(), 1.0, "a damaged size counts as medium");
        for (n, size) in [(0.0, 0), (1.0, 0), (2.0, 1), (3.0, 2), (4.0, 2), (5.0, 3), (6.0, 3)] {
            assert_eq!(Connector::arrow_size_from_visio(n), size, "{n}");
        }
        // Each size round-trips through the Visio numbers.
        for (i, v) in VISIO_ARROW_SIZES.iter().enumerate() {
            assert_eq!(Connector::arrow_size_from_visio(*v as f32), i as u8);
        }
    }

    #[test]
    fn a_big_arrowhead_reaches_every_output_and_comes_back() {
        let mut doc = Document::blank();
        let (a, b) = (doc.alloc_id(), doc.alloc_id());
        for (id, x) in [(a, 200.0), (b, 500.0)] {
            doc.pages[0].shapes.push(Shape::new(id, ShapeKind::Rectangle, eframe::egui::pos2(x, 300.0)));
        }
        let cid = doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        c.arrow_size = 3;
        doc.pages[0].connectors.push(c);
        // The picture export draws the head bigger (markers 2.1 times the usual 10 by 8).
        let svg = crate::export::page_to_svg(&doc.pages[0], &doc.images);
        assert!(svg.contains("markerWidth=\"21\""), "{svg}");
        // A Visio file carries Visio's own size (6 is its biggest) and reads back as extra large.
        let path = std::env::temp_dir().join("ds_arrow_size.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[0].connectors[0].arrow_size, 3);
        // draw.io carries it as a size in pixels.
        let xml = crate::drawio_write::to_xml(&doc);
        assert!(xml.contains("endSize=13"), "{xml}");
        let again = crate::drawio::read_text(&xml).unwrap();
        assert_eq!(again.pages[0].connectors[0].arrow_size, 3);
        // The PDF draws without trouble at this size.
        crate::pdf::write(&doc, &std::env::temp_dir().join("ds_arrow_size.pdf")).unwrap();
        // A medium arrow writes nothing extra to draw.io.
        doc.pages[0].connectors[0].arrow_size = 1;
        assert!(!crate::drawio_write::to_xml(&doc).contains("endSize"));
    }
}

