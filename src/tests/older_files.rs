// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Visio drawings saved by the earlier versions of this program (it was called Diagram++, and DiagramCraft before that) still read the same: the hidden notes
//! it left in them under its old names are still understood, while the files it writes now carry the new name.

use crate::app::App;
use crate::model::*;
use eframe::egui::pos2;
use std::io::{Read, Write};

/// A copy of a zip file in which every occurrence of `from` in the part `entry` is replaced by `to`.
fn with_text_replaced(zip_path: &std::path::Path, entry: &str, from: &str, to: &str) -> std::path::PathBuf {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
    let out_path = zip_path.with_extension("older.vsdx");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&out_path).unwrap());
    for i in 0..z.len() {
        let mut part = z.by_index(i).unwrap();
        let name = part.name().unwrap().to_string();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        if name == entry {
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.contains(from), "{entry} holds {from:?}");
            bytes = text.replace(from, to).into_bytes();
        }
        w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(&bytes).unwrap();
    }
    w.finish().unwrap();
    out_path
}

fn drawing_with_a_spot_on_a_side() -> Document {
    let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    let (a, b) = (app.doc.alloc_id(), app.doc.alloc_id());
    let sa = Shape::new(a, ShapeKind::Rectangle, pos2(150.0, 150.0));
    let sb = Shape::new(b, ShapeKind::Rectangle, pos2(450.0, 150.0));
    app.cur_mut().shapes.extend([sa, sb]);
    let mut edge = Connector::new(app.doc.alloc_id(), End::Edge { shape: a, fx: 0.25, fy: -0.5 }, End::Point { shape: b, idx: 3 }, Routing::Straight);
    edge.id = app.doc.alloc_id();
    app.cur_mut().connectors.push(edge);
    app.doc.info.author = String::new();
    app.doc.clone()
}

#[test]
fn a_visio_file_saved_by_an_older_version_still_reads_its_edge_spots_and_its_maker_as_before() {
    let doc = drawing_with_a_spot_on_a_side();
    let path = std::env::temp_dir().join("dpp_older_names.vsdx");
    crate::vsdx_write::write(&doc, &path).unwrap();
    // A file made now names the new program, in the spot's prompt and as the creator.
    let page = |p: &std::path::Path| {
        let mut z = zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap();
        let mut s = String::new();
        z.by_name("visio/pages/page1.xml").unwrap().read_to_string(&mut s).unwrap();
        s
    };
    assert!(page(&path).contains("Crosspatch edge spot") && !page(&path).contains("Diagram++"));
    let spot_and_points = |p: &std::path::Path| {
        let back = crate::vsdx_read::read(p).unwrap().doc;
        let pg = &back.pages[0];
        let spot = pg.connectors.iter().find_map(|c| if let End::Edge { fx, fy, .. } = c.from { Some((fx, fy)) } else { None }).expect("the spot comes back as a spot on the side");
        let anchors: usize = pg.shapes.iter().map(|s| s.custom_points.len()).sum();
        (spot, anchors, back.info.author)
    };
    let now = spot_and_points(&path);
    assert!((now.0.0 - 0.25).abs() < 0.01 && (now.0.1 + 0.5).abs() < 0.01);
    // The same file as the older program wrote it: the prompt and the creator carry the old names. It reads exactly the same (the spot is not
    // mistaken for one of the shape's own anchor points, and the old creator name is not shown as the author).
    for old in ["Diagram++", "DiagramCraft"] {
        let older = with_text_replaced(&path, "visio/pages/page1.xml", "Crosspatch edge spot", &format!("{old} edge spot"));
        let older = with_text_replaced(&older, "docProps/core.xml", "<dc:creator>Crosspatch</dc:creator>", &format!("<dc:creator>{old}</dc:creator>"));
        assert_eq!(spot_and_points(&older), now, "an older file ({old}) reads the same");
        assert_eq!(now.2, "", "no author is shown for a file only the program itself made");
    }
}
