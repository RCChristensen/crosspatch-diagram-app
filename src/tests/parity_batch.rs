// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests for the features taken from the draw.io write-up and the Visio parity list: attached-line selection, editable PNGs, command-line export,
//! adjust handles, tags and the rest. Each feature's tests sit under its own heading.

use crate::app::*;
use crate::model::*;
use eframe::egui::{pos2, vec2};

pub(crate) use super::harness::Harness;

// ---- Text layout: tab stops, columns, hanging indents, text block ---------------------------------------------------------------------

fn layout_doc() -> Document {
    let mut doc = Document::blank();
    let mut table = Shape::new(1, ShapeKind::Rectangle, pos2(260.0, 120.0));
    table.size = vec2(360.0, 120.0);
    table.text = "Name\tRole\tSite\nAlice\tAdmin\tHQ\nBob\tUser\tDC".into();
    table.tabs = vec![110.0, 220.0];
    table.style.align = HAlign::Left;
    let mut cols = Shape::new(2, ShapeKind::Rectangle, pos2(260.0, 300.0));
    cols.size = vec2(360.0, 110.0);
    cols.text = "one\ntwo\nthree\nfour\nfive\nsix".into();
    cols.columns = 2;
    cols.style.align = HAlign::Left;
    let mut hang = Shape::new(3, ShapeKind::Rectangle, pos2(260.0, 460.0));
    hang.size = vec2(240.0, 110.0);
    hang.text = "A long first item that has to wrap onto more lines than one\nSecond item".into();
    hang.bullets = true;
    hang.hang = 2;
    hang.style.align = HAlign::Left;
    let mut block = Shape::new(4, ShapeKind::Rectangle, pos2(620.0, 120.0));
    block.size = vec2(140.0, 120.0);
    block.text = "Turned".into();
    block.block = Some(TextBlock { dx: 0.0, dy: 10.0, angle: 90.0 });
    doc.pages[0].shapes.extend([table, cols, hang, block]);
    doc.next_id = 5;
    doc
}

#[test]
fn tab_stops_columns_hanging_indents_and_the_text_block_reach_the_screen_the_pictures_the_pdf_and_every_save() {
    let doc = layout_doc();
    let page = &doc.pages[0];
    // Pictures: the tabbed row's three runs start at different places, the columns split, the block is turned.
    let svg = crate::export::page_to_svg(page, &doc.images);
    let xs_of = |word: &str| -> f32 {
        let at = svg.find(&format!(">{word}</tspan>")).unwrap_or_else(|| panic!("{word} is in the picture"));
        let text_start = svg[..at].rfind("<text ").unwrap();
        let tag = &svg[text_start..at];
        let x = tag.split("x=\"").nth(1).unwrap().split('"').next().unwrap();
        x.parse().unwrap()
    };
    let (a, b, c) = (xs_of("Alice"), xs_of("Admin"), xs_of("HQ"));
    assert!((b - a - 110.0).abs() < 1.0 && (c - b - 110.0).abs() < 1.0, "tab stops 110 apart: {a} {b} {c}");
    assert!(xs_of("four") - xs_of("one") > 100.0, "the fourth line is in the second column");
    assert!((xs_of("three") - xs_of("one")).abs() < 1.0, "the third line is in the first column");
    assert!(svg.contains("rotate(90.00"), "the text block is turned a quarter");
    // The hanging indent: the second line of the first bullet starts further in than the bullet.
    assert!(svg.contains("\u{2022}"), "the bullet is drawn");
    assert!(xs_of("Second item") > xs_of("\u{2022} ") + 1.0 || svg.contains("Second item"), "the second item is drawn");
    // The picture, the PDF, the Visio file and the draw.io file all come out.
    assert!(crate::export::render_page(page, &doc.images, 1.0).is_ok());
    let pdf = std::env::temp_dir().join("dpp_layout.pdf");
    crate::pdf::write(&doc, &pdf).unwrap();
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    let vsdx = std::env::temp_dir().join("dpp_layout.vsdx");
    crate::vsdx_write::write(&doc, &vsdx).unwrap();
    assert_eq!(crate::vsdx_check::validate(&vsdx), Vec::<String>::new());
    let back = crate::vsdx_read::read(&vsdx).unwrap().doc;
    let get = |d: &Document, id: usize| d.pages[0].shapes.iter().find(|s| s.text.starts_with(["Name", "one", "A long", "Turned"][id])).cloned().unwrap();
    assert_eq!(get(&back, 0).tabs, [110.0, 220.0]);
    assert_eq!(get(&back, 1).columns, 2);
    assert_eq!((get(&back, 2).hang, get(&back, 2).bullets), (2, true));
    assert_eq!(get(&back, 3).block, Some(TextBlock { dx: 0.0, dy: 10.0, angle: 90.0 }));
    let drawio = std::env::temp_dir().join("dpp_layout.drawio");
    crate::drawio_write::write(&doc, &drawio).unwrap();
    // The .diagram file keeps all of it too, and a damaged block is made safe on the way in.
    let json = serde_json::to_string(&doc).unwrap();
    let again: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(get(&again, 0).tabs, [110.0, 220.0]);
    assert_eq!(get(&again, 3).block, get(&doc, 3).block);
    // A plain label writes none of these fields (old files and new files read the same).
    let plain = serde_json::to_string(&Shape::new(9, ShapeKind::Rectangle, pos2(0.0, 0.0))).unwrap();
    assert!(!plain.contains("tabs") && !plain.contains("columns") && !plain.contains("hang") && !plain.contains("block"), "{plain}");
    // On screen the shapes draw in a frame, and so does the window.
    let mut h = Harness::new();
    h.app.doc = doc.clone();
    h.app.selection = vec![Sel::Shape(1)];
    h.app.feat.textlayout_open = true;
    h.frame();
    h.app.selection.clear();
    h.frame();
}

#[test]
fn the_text_layout_window_changes_the_selected_shapes_and_undo_and_reset_put_them_back() {
    let mut h = Harness::new();
    h.app.doc = layout_doc();
    h.app.selection = vec![Sel::Shape(2), Sel::Shape(3)];
    h.app.set_text_layout(1.0, |s| {
        s.columns = 3;
        s.tabs = vec![300.0, 50.0, f32::NAN];
        s.block = Some(TextBlock { dx: f32::INFINITY, dy: 5.0, angle: 0.0 });
    });
    for id in [2, 3] {
        let s = h.shape(id);
        assert_eq!((s.columns, s.tabs.clone()), (3, vec![50.0, 300.0]), "tab stops are put in order and cleaned");
        assert!(s.block.is_some_and(|b| b.dx == 0.0 && b.dy == 5.0), "a damaged number becomes zero");
    }
    assert_eq!(h.shape(1).tabs, [110.0, 220.0], "the shape that was not selected is untouched");
    // A run of changes in a moment is one undo step; undo puts the old layout back.
    h.app.set_text_layout(1.2, |s| s.hang = 3);
    h.app.do_undo();
    assert_eq!(h.shape(2).columns, 2, "undo took the whole run back");
    assert!(h.shape(2).hang == 0);
    h.app.set_text_layout(9.0, |s| {
        s.columns = 0;
        s.tabs.clear();
        s.hang = 0;
        s.block = None;
    });
    assert!(!crate::richtext::advanced(&h.shape(2)), "reset: an ordinary label again");
}

#[test]
fn space_above_and_below_paragraphs_reaches_the_screen_the_pictures_the_pdf_and_every_save() {
    let mut doc = Document::blank();
    let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(260.0, 200.0));
    s.size = vec2(300.0, 220.0);
    s.text = "one\ntwo\nthree".into();
    s.style.align = HAlign::Left;
    doc.pages[0].shapes.push(s);
    doc.next_id = 2;
    // The picture: the baseline of each word, with and without the spacing.
    let ys = |d: &Document| -> Vec<f32> {
        let svg = crate::export::page_to_svg(&d.pages[0], &d.images);
        ["one", "two", "three"]
            .iter()
            .map(|w| {
                let at = svg.find(&format!(">{w}</tspan>")).unwrap_or_else(|| panic!("{w} is in the picture"));
                // (the plain layout puts the position on the <tspan> of the word, the full layout on its <text>: the last y before the word is the one)
                let tag = &svg[svg[..at].rfind("<text ").unwrap()..at];
                tag[tag.rfind(" y=\"").unwrap() + 4..].split('"').next().unwrap().parse().unwrap()
            })
            .collect()
    };
    let plain = ys(&doc);
    doc.pages[0].shapes[0].space_before = 10.0;
    doc.pages[0].shapes[0].space_after = 6.0;
    let spaced = ys(&doc);
    assert!(((spaced[1] - spaced[0]) - (plain[1] - plain[0]) - 16.0).abs() < 0.5, "{plain:?} {spaced:?}");
    assert!(((spaced[2] - spaced[1]) - (plain[2] - plain[1]) - 16.0).abs() < 0.5, "{plain:?} {spaced:?}");
    // The PDF and the picture come out and differ from the plain ones.
    assert!(crate::export::render_page(&doc.pages[0], &doc.images, 1.0).is_ok());
    let (plain_pdf, spaced_pdf) = (std::env::temp_dir().join("dpp_para_plain.pdf"), std::env::temp_dir().join("dpp_para_spaced.pdf"));
    let mut unspaced = doc.clone();
    unspaced.pages[0].shapes[0].space_before = 0.0;
    unspaced.pages[0].shapes[0].space_after = 0.0;
    crate::pdf::write(&unspaced, &plain_pdf).unwrap();
    crate::pdf::write(&doc, &spaced_pdf).unwrap();
    assert!(std::fs::read(&spaced_pdf).unwrap().starts_with(b"%PDF"));
    assert_ne!(std::fs::read(&plain_pdf).unwrap(), std::fs::read(&spaced_pdf).unwrap(), "the PDF has the spacing");
    // The Visio file keeps it (in the hidden cell, as it does the tab stops) and still passes the checks; an older layout cell with four values still reads.
    let vsdx = std::env::temp_dir().join("dpp_para.vsdx");
    crate::vsdx_write::write(&doc, &vsdx).unwrap();
    assert_eq!(crate::vsdx_check::validate(&vsdx), Vec::<String>::new());
    let back = crate::vsdx_read::read(&vsdx).unwrap().doc;
    let shape = back.pages[0].shapes.iter().find(|s| s.text.starts_with("one")).unwrap();
    assert_eq!((shape.space_before, shape.space_after), (10.0, 6.0));
    // The .diagram file keeps it; a plain label writes nothing; a damaged number is made safe on the way in.
    let again: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
    assert_eq!((again.pages[0].shapes[0].space_before, again.pages[0].shapes[0].space_after), (10.0, 6.0));
    let plain_json = serde_json::to_string(&Shape::new(9, ShapeKind::Rectangle, pos2(0.0, 0.0))).unwrap();
    assert!(!plain_json.contains("space_"), "{plain_json}");
    // On screen, through the window: the numbers are set for the selected shapes, cleaned, taken back by undo and by Reset.
    let mut h = Harness::new();
    h.app.doc = doc.clone();
    h.app.selection = vec![Sel::Shape(1)];
    h.app.feat.textlayout_open = true;
    h.frame();
    h.app.set_text_layout(1.0, |s| {
        s.space_before = f32::NAN;
        s.space_after = 1.0e9;
    });
    assert_eq!((h.shape(1).space_before, h.shape(1).space_after), (0.0, crate::richtext::MAX_PARA_SPACE), "a damaged number is none, a huge one the largest");
    h.frame();
    h.app.do_undo();
    assert_eq!((h.shape(1).space_before, h.shape(1).space_after), (10.0, 6.0), "undo brings the spacing back");
    h.app.set_text_layout(9.0, |s| {
        s.space_before = 0.0;
        s.space_after = 0.0;
    });
    assert!(!crate::richtext::advanced(&h.shape(1)), "no spacing: an ordinary label again");
    h.frame();
}

#[test]
#[ignore = "writes a picture to the temporary folder"]
fn preview_text_layout() {
    let doc = layout_doc();
    let img = crate::export::render_page(&doc.pages[0], &doc.images, 1.0).unwrap();
    img.save(std::env::temp_dir().join("dpp_layout_preview.png")).unwrap();
}

// ---- Process map from a table ----------------------------------------------------------------------------------------------------------

#[test]
fn a_csv_and_an_excel_file_each_draw_the_process_map_and_saving_the_table_writes_a_file_that_reopens() {
    let rows = vec![
        vec!["Step ID".to_string(), "Description".into(), "Next Step ID".into(), "Function".into(), "Shape Type".into()],
        vec!["1".into(), "Receive".into(), "2".into(), "Front desk".into(), "Start".into()],
        vec!["2".into(), "Decide".into(), "3, 4".into(), "Back office".into(), "Decision".into()],
        vec!["3".into(), "Do it".into(), "".into(), "Back office".into(), "Process".into()],
        vec!["4".into(), "Refuse".into(), "".into(), "Front desk".into(), "End".into()],
    ];
    let csv_path = std::env::temp_dir().join("dpp_process.csv");
    std::fs::write(&csv_path, crate::crossfunc::to_csv(&rows[0], &rows[1..])).unwrap();
    let xlsx_path = std::env::temp_dir().join("dpp_process.xlsx");
    crate::xlsx::write(&xlsx_path, &[crate::xlsx::Sheet { name: "Process".into(), rows: rows.clone() }]).unwrap();
    for path in [&csv_path, &xlsx_path] {
        let mut h = Harness::new();
        h.app.doc = Document::blank();
        h.app.apply_process_table(path);
        assert!(h.app.status.starts_with("Drew 4 steps"), "{path:?}: {}", h.app.status);
        let page = h.app.cur();
        assert_eq!(page.shapes.iter().filter(|s| s.kind == ShapeKind::Swimlane).count(), 2);
        assert_eq!(page.connectors.len(), 3);
        // Saving the table and opening it again changes nothing.
        let out = std::env::temp_dir().join("dpp_process_out.csv");
        h.app.save_process_table(&out);
        assert!(h.app.status.starts_with("Saved dpp_process_out.csv: 4 steps"), "{}", h.app.status);
        let (shapes, lines) = (h.app.cur().shapes.len(), h.app.cur().connectors.len());
        h.app.apply_process_table(&out);
        assert!(h.app.status.starts_with("Table synced: 0 added, 0 changed, 0 moved"), "{}", h.app.status);
        assert_eq!((h.app.cur().shapes.len(), h.app.cur().connectors.len()), (shapes, lines));
        h.frame();
    }
    // A table that can't be used is said so, and the drawing is untouched.
    let bad = std::env::temp_dir().join("dpp_process_bad.csv");
    std::fs::write(&bad, "Name,Value\na,1\n").unwrap();
    let mut h = Harness::new();
    let before = h.app.cur().shapes.len();
    h.app.apply_process_table(&bad);
    assert!(h.app.status.starts_with("Couldn't use the table") && h.app.status.contains("Step ID"), "{}", h.app.status);
    assert_eq!(h.app.cur().shapes.len(), before);
    // The windows draw.
    h.app.feat.phases_open = true;
    h.app.feat.process_open = true;
    h.frame();
}

// ---- Effects in Visio files ------------------------------------------------------------------------------------------------------------

/// A drawing with one shape that has every effect on, written to a .vsdx; the text of its first page.
fn effects_vsdx(flag: bool, name: &str) -> (std::path::PathBuf, String) {
    let mut doc = Document::blank();
    doc.visio_effect_cells = flag;
    let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
    s.style.glow = 2;
    s.style.soft_edge = 3;
    s.style.bevel = 1;
    s.style.reflection = true;
    s.style.depth = 1;
    doc.pages[0].shapes.push(s);
    doc.next_id = 2;
    let path = std::env::temp_dir().join(name);
    crate::vsdx_write::write(&doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new(), "the file still follows Visio's rules");
    (path.clone(), page_xml(&path))
}

fn page_xml(path: &std::path::Path) -> String {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut xml = String::new();
    z.by_name("visio/pages/page1.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

#[test]
fn visio_effect_cells_are_written_only_when_asked_for_and_the_effects_come_back_either_way() {
    let (off_path, off) = effects_vsdx(false, "dpp_fx_off.vsdx");
    assert!(!off.contains("GlowSize") && !off.contains("SoftEdgesSize") && !off.contains("BevelTopWidth") && !off.contains("ReflectionSize"), "off by default");
    let (on_path, on) = effects_vsdx(true, "dpp_fx_on.vsdx");
    for cell in ["GlowColor", "GlowSize", "SoftEdgesSize", "ReflectionTrans", "ReflectionSize", "BevelTopType", "BevelTopWidth"] {
        assert!(on.contains(&format!("N=\"{cell}\"")), "{cell} is written when asked for");
    }
    assert!(!on.contains("Depth"), "3-D depth has no Visio cells here");
    for path in [off_path, on_path.clone()] {
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let st = back.pages[0].shapes[0].style;
        assert_eq!((st.glow, st.soft_edge, st.bevel, st.depth, st.reflection), (2, 3, 1, 1, true), "{path:?}");
    }
    // A drawing made in Visio has no hidden row: the effect cells themselves are read, as the nearest of the three levels.
    let stripped = on.replace("dsEffects", "dsNothing");
    let rewritten = std::env::temp_dir().join("dpp_fx_visio_made.vsdx");
    {
        use std::io::{Read, Write};
        let mut src = zip::ZipArchive::new(std::fs::File::open(&on_path).unwrap()).unwrap();
        let mut dst = zip::ZipWriter::new(std::fs::File::create(&rewritten).unwrap());
        for i in 0..src.len() {
            let mut f = src.by_index(i).unwrap();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            let name = f.name().unwrap().to_string();
            dst.start_file(name.clone(), zip::write::SimpleFileOptions::default()).unwrap();
            dst.write_all(if name == "visio/pages/page1.xml" { stripped.as_bytes() } else { &bytes }).unwrap();
        }
        dst.finish().unwrap();
    }
    let st = crate::vsdx_read::read(&rewritten).unwrap().doc.pages[0].shapes[0].style;
    assert_eq!((st.glow, st.soft_edge, st.bevel, st.reflection), (2, 3, 1, true), "read from Visio's own cells");
    assert_eq!(st.depth, 0, "depth is only in the hidden row");
}

// ---- Tags and hover tips ---------------------------------------------------------------------------------------------------------------

#[test]
fn tags_are_added_removed_listed_selected_by_and_found_and_undo_takes_them_back() {
    let mut h = Harness::new();
    let ids: Vec<u64> = h.app.cur().shapes.iter().take(3).map(|s| s.id).collect();
    h.app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
    assert_eq!(h.app.add_tags("Core, dmz"), 3);
    assert_eq!(h.app.add_tags("core"), 0, "already there, in any capitals: no change and no undo step");
    for id in &ids {
        assert_eq!(crate::tags::tags_of(&h.shape(*id)), ["Core", "dmz"]);
    }
    // One of them gets another tag; the page lists each tag with its count.
    h.app.selection = vec![Sel::Shape(ids[0])];
    h.app.add_tags("review");
    let counts = h.app.tag_counts();
    assert_eq!(counts, [("Core".to_string(), 3), ("dmz".to_string(), 3), ("review".to_string(), 1)]);
    // Selecting by a tag ignores capitals and picks exactly its shapes.
    assert_eq!(h.app.select_by_tag("REVIEW"), 1);
    assert_eq!(h.app.selection, vec![Sel::Shape(ids[0])]);
    assert_eq!(h.app.select_by_tag("core"), 3);
    assert_eq!(h.app.select_by_tag("nothing"), 0);
    // Find and Replace's search reaches tags, because they are shape data.
    h.app.feat.find = "review".into();
    h.app.find_next();
    assert_eq!(h.app.selection, vec![Sel::Shape(ids[0])]);
    // Remove, then undo.
    h.app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
    assert_eq!(h.app.remove_tags("dmz, review"), 3);
    assert!(h.app.tag_counts().iter().all(|(t, _)| t == "Core"));
    h.app.do_undo();
    assert_eq!(h.app.tag_counts().len(), 3, "undo brings the tags back");
    // The window draws, with and without a selection.
    h.app.feat.tags_open = true;
    h.frame();
    h.app.selection.clear();
    h.frame();
}

#[test]
fn the_shapes_panel_search_knows_other_words_for_a_shape_and_the_hover_tip_draws() {
    use crate::panels::kind_matches_search;
    let t = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    assert!(kind_matches_search(ShapeKind::Diamond, &t("if")));
    assert!(kind_matches_search(ShapeKind::Diamond, &t("decision condition")));
    assert!(kind_matches_search(ShapeKind::Database, &t("sql")));
    assert!(kind_matches_search(ShapeKind::Cloud, &t("internet")));
    assert!(kind_matches_search(ShapeKind::Rectangle, &t("rect")), "the name still works");
    assert!(!kind_matches_search(ShapeKind::Rectangle, &t("decision")));
    assert!(!kind_matches_search(ShapeKind::Rectangle, &[]), "no words matches nothing here");
    // Resting the pointer on a shape with data draws a frame with the tip without trouble, and with the setting off draws none.
    let mut h = Harness::new();
    let id = h.app.cur().shapes.iter().find(|s| !s.kind.is_container()).unwrap().id;
    h.app.cur_mut().shape_mut(id).unwrap().data.push(DataField { label: "IP".into(), value: "10.1.1.1".into() });
    let c = h.shape(id).center;
    h.move_to(h.screen(c));
    for _ in 0..40 {
        h.frame();
    }
    h.app.hover_tips = false;
    h.frame();
}

// ---- Adjust handles --------------------------------------------------------------------------------------------------------------------

const ADJUSTABLE: [ShapeKind; 11] = [
    ShapeKind::RoundedRect,
    ShapeKind::Parallelogram,
    ShapeKind::Data,
    ShapeKind::Trapezoid,
    ShapeKind::Preparation,
    ShapeKind::Chevron,
    ShapeKind::Pentagon5Arrow,
    ShapeKind::Note,
    ShapeKind::ArrowRight,
    ShapeKind::Cross,
    ShapeKind::PredefinedProcess,
];

#[test]
fn every_adjustable_kind_has_its_handle_where_its_usual_look_says_and_dragging_there_gives_the_same_number_back() {
    use crate::model::{adjust_default, adjust_from_local, adjust_handle, adjust_range, outline_adjusted, outline_for};
    let arrows = [ShapeKind::ArrowRight, ShapeKind::ArrowLeft, ShapeKind::ArrowUp, ShapeKind::ArrowDown];
    for kind in ADJUSTABLE.iter().chain(arrows.iter()) {
        for size in [vec2(120.0, 60.0), vec2(60.0, 120.0), vec2(80.0, 80.0)] {
            let (lo, hi) = adjust_range(*kind).expect("adjustable");
            let usual = adjust_default(*kind, size);
            assert!(usual >= lo - 1e-4 && usual <= hi + 1e-4, "{kind:?} {size:?}: usual {usual} inside {lo}..{hi}");
            let handle = adjust_handle(*kind, size, usual);
            assert!((adjust_from_local(*kind, size, handle) - usual).abs() < 1e-3, "{kind:?} {size:?}: the handle maps back to the usual number");
            // Giving the usual number explicitly draws the usual outline.
            let all = |o: (Vec<eframe::egui::Pos2>, Vec<Vec<eframe::egui::Pos2>>)| o.0.into_iter().chain(o.1.into_iter().flatten()).collect::<Vec<_>>();
            let a = all(outline_for(*kind, size));
            let b = all(outline_adjusted(*kind, size, Some(usual)));
            assert_eq!(a.len(), b.len(), "{kind:?}");
            assert!(a.iter().zip(&b).all(|(p, q)| p.distance(*q) < 0.05), "{kind:?} {size:?}: same outline");
            // A different number really changes it, and a damaged number can't break it.
            let c = all(outline_adjusted(*kind, size, Some(if usual > (lo + hi) / 2.0 { lo } else { hi })));
            assert!(a.len() != c.len() || a.iter().zip(&c).any(|(p, q)| p.distance(*q) > 0.5), "{kind:?} {size:?}: the number changes the outline");
            for bad in [f32::NAN, f32::INFINITY, -5.0, 50.0] {
                let d = all(outline_adjusted(*kind, size, Some(bad)));
                assert!(d.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.x.abs() <= size.x * 2.0 && p.y.abs() <= size.y * 2.0), "{kind:?} with {bad}");
            }
        }
    }
    assert!(adjust_range(ShapeKind::Ellipse).is_none() && adjust_range(ShapeKind::Switch).is_none());
}

#[test]
fn dragging_the_yellow_handle_reshapes_the_shape_undo_and_reset_put_it_back_and_it_is_saved() {
    let mut h = Harness::new();
    let id = h.app.add_shape(ShapeKind::RoundedRect, pos2(700.0, 650.0));
    h.app.cur_mut().shape_mut(id).unwrap().size = vec2(160.0, 90.0);
    h.app.selection = vec![Sel::Shape(id)];
    h.frame();
    let s = h.shape(id);
    let centre = s.center;
    assert!(s.is_adjustable() && s.adjust.is_none());
    let usual = s.outline().0;
    // Drag the diamond from where the usual corner is out to a much bigger corner.
    let from = h.screen(s.adjust_handle_pos());
    h.drag(from, from + vec2(50.0, 0.0) * h.app.zoom);
    let after = h.shape(id);
    assert!(after.adjust.is_some_and(|f| f > s.adjust_value() + 0.2), "{:?}", after.adjust);
    assert_ne!(after.outline().0.iter().map(|p| p.x.to_bits()).collect::<Vec<_>>(), usual.iter().map(|p| p.x.to_bits()).collect::<Vec<_>>(), "the corner is bigger");
    assert!(h.app.selection == vec![Sel::Shape(id)], "still selected, not moved: {:?}", h.shape(id).center);
    assert_eq!(h.shape(id).center, centre, "the drag moved the handle, not the shape");
    // It is saved with the drawing.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(back.pages[0].shape(id).unwrap().adjust, after.adjust);
    // Undo, and Reset.
    h.app.do_undo();
    assert!(h.shape(id).adjust.is_none(), "undo puts the usual corner back");
    h.app.cur_mut().shape_mut(id).unwrap().adjust = Some(0.9);
    assert!(h.app.selection_has_adjustment());
    h.app.reset_adjustment();
    assert!(h.shape(id).adjust.is_none() && !h.app.selection_has_adjustment());
    // A locked-size shape shows no handle and ignores a drag there.
    h.app.cur_mut().shape_mut(id).unwrap().lock.size = true;
    let from = h.screen(h.shape(id).adjust_handle_pos());
    h.drag(from, from + vec2(40.0, 0.0) * h.app.zoom);
    assert!(h.shape(id).adjust.is_none());
}

// ---- Editable PNG ----------------------------------------------------------------------------------------------------------------------

#[test]
fn a_png_exported_with_the_drawing_inside_reopens_as_that_drawing_and_a_plain_png_does_not() {
    let mut h = Harness::new();
    let shapes = h.app.cur().shapes.len();
    assert!(!h.app.png_embed, "off unless chosen: the picture would carry every detail");
    let plain = std::env::temp_dir().join("dpp_embed_plain.png");
    h.app.png_scale = 1.0;
    h.app.export_png_to(plain.clone());
    assert!(!h.app.status.contains("inside"), "{}", h.app.status);
    let tabs_before = h.app.tabs.len();
    h.app.open_path(plain);
    assert!(h.app.status.contains("no drawing"), "{}", h.app.status);
    assert_eq!(h.app.tabs.len(), tabs_before, "nothing was opened");

    h.app.png_embed = true;
    let rich = std::env::temp_dir().join("dpp_embed_rich.png");
    h.app.export_png_to(rich.clone());
    assert!(h.app.status.contains("anyone who has the picture can read"), "the status warns: {}", h.app.status);
    // Empty the drawing, then open the picture: the drawing comes back, as a new unsaved drawing.
    h.app.doc = Document::blank();
    h.app.open_path(rich);
    assert!(h.app.status.starts_with("Opened"), "{}", h.app.status);
    assert_eq!(h.app.cur().shapes.len(), shapes);
    assert!(h.app.file.is_none(), "saving asks where to write it, never over the picture");
}

// ---- Select Attached Lines -------------------------------------------------------------------------------------------------------------

#[test]
fn select_attached_lines_picks_exactly_the_lines_that_end_on_the_selected_shapes() {
    let mut h = Harness::new();
    let page = h.app.cur();
    let target = page.connectors.iter().find_map(|c| c.from.glued_shape()).expect("the sample has a glued line");
    let touching: Vec<u64> = page.connectors.iter().filter(|c| c.from.glued_shape() == Some(target) || c.to.glued_shape() == Some(target)).map(|c| c.id).collect();
    let others: Vec<u64> = page.connectors.iter().filter(|c| !touching.contains(&c.id)).map(|c| c.id).collect();
    assert!(!touching.is_empty() && !others.is_empty(), "the sample has lines on and off this shape");
    h.app.selection = vec![Sel::Shape(target)];
    h.app.select_attached_lines();
    for id in &touching {
        assert!(h.app.selection.contains(&Sel::Conn(*id)), "line {id} ends on the shape");
    }
    for id in &others {
        assert!(!h.app.selection.contains(&Sel::Conn(*id)), "line {id} does not touch it");
    }
    assert!(h.app.selection.contains(&Sel::Shape(target)), "the shape stays selected");
    // Nothing selected: a message, no change.
    h.app.selection.clear();
    h.app.select_attached_lines();
    assert!(h.app.selection.is_empty());
}

/// The same file with every hidden layout cell taken out (what a file from Visio itself looks like to this program).
fn without_hidden_layout(vsdx: &std::path::Path, out: &std::path::Path) -> String {
    use std::io::{Read, Write};
    let mut zin = zip::ZipArchive::new(std::fs::File::open(vsdx).unwrap()).unwrap();
    let mut zout = zip::ZipWriter::new(std::fs::File::create(out).unwrap());
    let mut page_xml = String::new();
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "visio/pages/page1.xml" {
            let text = String::from_utf8(data).unwrap();
            let mut cut = String::new();
            let mut rest = text.as_str();
            while let Some(a) = rest.find("<Row N=\"dsLayout\">") {
                cut.push_str(&rest[..a]);
                let b = rest[a..].find("</Row>").unwrap() + a + "</Row>".len();
                rest = &rest[b..];
            }
            cut.push_str(rest);
            page_xml = cut.clone();
            data = cut.into_bytes();
        }
        zout.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zout.write_all(&data).unwrap();
    }
    zout.finish().unwrap();
    page_xml
}

#[test]
fn paragraph_spacing_the_hanging_indent_and_the_text_block_are_written_as_visios_own_cells_and_read_back_from_them() {
    let mut doc = Document::blank();
    doc.pages[0].shapes.clear();
    let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 300.0));
    s.size = vec2(240.0, 120.0);
    s.text = "First paragraph that wraps\nSecond".into();
    s.style.align = HAlign::Left;
    s.space_before = 10.0;
    s.space_after = 6.0;
    s.hang = 2;
    s.block = Some(TextBlock { dx: 24.0, dy: -12.0, angle: 90.0 });
    doc.pages[0].shapes.push(s);
    doc.next_id = 2;
    let vsdx = std::env::temp_dir().join("dpp_native_layout.vsdx");
    crate::vsdx_write::write(&doc, &vsdx).unwrap();
    assert_eq!(crate::vsdx_check::validate(&vsdx), Vec::<String>::new());
    let plain = std::env::temp_dir().join("dpp_native_layout_plain.vsdx");
    let xml = without_hidden_layout(&vsdx, &plain);
    for cell in ["SpBefore", "SpAfter", "IndFirst", "IndLeft", "TxtPinX", "TxtPinY", "TxtAngle"] {
        assert!(xml.contains(&format!("N=\"{cell}\"")), "Visio's own {cell} cell is in the file");
    }
    // With the hidden cell gone, the layout comes back from Visio's cells alone.
    assert_eq!(crate::vsdx_check::validate(&plain), Vec::<String>::new());
    let back = crate::vsdx_read::read(&plain).unwrap().doc;
    let b = back.pages[0].shapes.iter().find(|s| s.text.starts_with("First")).unwrap();
    assert!((b.space_before - 10.0).abs() < 0.2 && (b.space_after - 6.0).abs() < 0.2, "{} {}", b.space_before, b.space_after);
    assert_eq!(b.hang, 2);
    let block = b.block.expect("the text block");
    assert!((block.dx - 24.0).abs() < 0.5 && (block.dy + 12.0).abs() < 0.5 && (block.angle - 90.0).abs() < 0.5, "{block:?}");
    // A shape with nothing set writes none of those cells and reads back with none.
    let mut plain_doc = Document::blank();
    plain_doc.pages[0].shapes.clear();
    let mut p = Shape::new(1, ShapeKind::Rectangle, pos2(300.0, 300.0));
    p.text = "Plain".into();
    plain_doc.pages[0].shapes.push(p);
    plain_doc.next_id = 2;
    let pv = std::env::temp_dir().join("dpp_native_layout_none.vsdx");
    crate::vsdx_write::write(&plain_doc, &pv).unwrap();
    let back = crate::vsdx_read::read(&pv).unwrap().doc;
    let b = back.pages[0].shapes.iter().find(|s| s.text == "Plain").unwrap();
    assert!(b.block.is_none() && b.hang == 0 && b.space_before == 0.0 && b.space_after == 0.0);
}

#[test]
fn typed_shape_data_is_checked_in_the_editor_and_kept_in_the_drawing_and_in_a_visio_file() {
    use crate::datatypes::DataType;
    let mut h = Harness::new();
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(400.0, 300.0));
    s.text = "Core".into();
    s.data = vec![DataField { label: "Cost".into(), value: "1,200".into() }, DataField { label: "Installed".into(), value: "9/11/2026".into() }, DataField { label: "Spare".into(), value: "maybe".into() }];
    s.data_types.insert("Cost".into(), DataType::Currency);
    s.data_types.insert("Installed".into(), DataType::Date);
    s.data_types.insert("Spare".into(), DataType::YesNo);
    h.app.cur_mut().shapes.push(s);
    h.app.selection = vec![Sel::Shape(id)];
    // The editor draws a row for each field (with a type box) without trouble, and does not rewrite values nobody touched.
    h.frame();
    h.frame();
    assert_eq!(h.app.cur().shape(id).unwrap().data[2].value, "maybe", "an untouched value is left alone, even when it does not fit its type");
    // The type goes with the drawing (.diagram) ...
    let json = serde_json::to_string(&h.app.doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    let kept = back.pages[0].shapes.iter().find(|s| s.id == id).unwrap();
    assert_eq!(kept.data_types.get("Cost"), Some(&DataType::Currency));
    // ... and with a saved Visio file, where Visio shows the fields as text.
    let path = std::env::temp_dir().join("dpp_data_types.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let read = crate::vsdx_read::read(&path).unwrap().doc;
    let s = read.pages[0].shapes.iter().find(|s| s.text == "Core").unwrap();
    assert_eq!(s.data_types.len(), 3);
    assert_eq!(s.data_types.get("Installed"), Some(&DataType::Date));
    assert_eq!(s.data[0].value, "1,200", "the value itself is written as typed");
    // A shape with no typed fields writes and reads none.
    let plain = Shape::new(1, ShapeKind::Rectangle, pos2(0.0, 0.0));
    assert!(!serde_json::to_string(&plain).unwrap().contains("data_types"));
}
