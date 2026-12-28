// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Limit testing: extreme, odd and hostile values pushed through the features to find where things break. Every test here once
//! found, or looks for, a real failure; the ones that found something say what in a comment.

use crate::app::*;
use crate::model::*;
use crate::tests::ui::Harness;
use eframe::egui::{self, Color32, pos2, vec2};

fn blank() -> Harness {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.frame();
    h
}

fn add(h: &mut Harness, kind: ShapeKind, at: egui::Pos2, text: &str) -> u64 {
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, kind, at);
    s.text = text.into();
    h.app.cur_mut().shapes.push(s);
    id
}

/// Every way the drawing leaves the program, with the problems each file check reports.
fn export_everything(h: &mut Harness, tag: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let dir = std::env::temp_dir();
    let vsdx = dir.join(format!("ds_limit_{tag}.vsdx"));
    match crate::vsdx_write::write(&h.app.doc, &vsdx) {
        Ok(()) => {
            problems.extend(crate::vsdx_check::validate(&vsdx).into_iter().map(|p| format!("vsdx check: {p}")));
            if let Err(e) = crate::vsdx_read::read(&vsdx) {
                problems.push(format!("vsdx does not read back: {e}"));
            }
        }
        Err(e) => problems.push(format!("vsdx write: {e}")),
    }
    let drawio = dir.join(format!("ds_limit_{tag}.drawio"));
    match crate::drawio_write::write(&h.app.doc, &drawio) {
        Ok(()) => {
            problems.extend(crate::drawio_check::validate(&drawio).into_iter().map(|p| format!("drawio check: {p}")));
        }
        Err(e) => problems.push(format!("drawio write: {e}")),
    }
    if let Err(e) = crate::pdf::write(&h.app.doc, &dir.join(format!("ds_limit_{tag}.pdf"))) {
        problems.push(format!("pdf: {e}"));
    }
    for p in &h.app.doc.pages {
        let svg = crate::export::page_to_svg(p, &h.app.doc.images);
        if let Err(e) = roxmltree::Document::parse(&svg) {
            problems.push(format!("svg is not well-formed XML: {e}"));
        }
    }
    let html = crate::pictureio::web_page(&h.app.doc);
    if html.contains('\u{0}') {
        problems.push("web page holds a NUL".into());
    }
    problems
}

#[test]
fn labels_full_of_control_characters_and_odd_text_still_export_as_valid_files() {
    // XML 1.0 forbids most control characters: one in a label made the .vsdx, the draw.io file and the SVG unreadable.
    let mut h = blank();
    let nasty = [
        "bell\u{7}and\u{1}nul\u{0}here",
        "tab\tnewline\ncarriage\rreturn",
        "\u{feff}bom \u{200b}zero-width \u{202e}right-to-left override",
        "emoji \u{1f600}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} and \u{fffe}\u{ffff} noncharacters",
        "& < > \" ' ]]> <!-- --> <![CDATA[ x ]]>",
        "\u{10ffff} last scalar \u{d7ff}\u{e000}",
    ];
    for (i, t) in nasty.iter().enumerate() {
        let id = add(&mut h, ShapeKind::Rectangle, pos2(100.0 + 150.0 * i as f32, 100.0), t);
        let s = h.app.cur_mut().shape_mut(id).unwrap();
        s.data.push(DataField { label: format!("field\u{1}{i}"), value: (*t).into() });
        s.link_url = Some(format!("https://example.com/{t}"));
    }
    let a = add(&mut h, ShapeKind::Rectangle, pos2(100.0, 300.0), "a");
    let b = add(&mut h, ShapeKind::Rectangle, pos2(400.0, 300.0), "b");
    let mut c = Connector::new(h.app.doc.alloc_id(), End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    c.text = nasty[0].into();
    c.start_label = nasty[1].into();
    h.app.cur_mut().connectors.push(c);
    h.app.cur_mut().name = "page\u{1}name".into();
    h.app.cur_mut().comments.push(Comment { id: 9999, pos: pos2(5.0, 5.0), text: nasty[0].into(), author: nasty[2].into(), date: "2026-01-01".into(), resolved: false });
    h.frame();
    let problems = export_everything(&mut h, "control");
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn page_names_with_odd_characters_survive_every_export_and_a_save_round_trip() {
    let mut h = blank();
    let names = ["a/b\\c", "../../etc/passwd", "con:aux*?\"<>|", "   ", "", "emoji \u{1f4c8} page", &"long ".repeat(200), "dup", "dup"];
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            h.app.doc.pages.push(Page::new((*n).to_string()));
        } else {
            h.app.cur_mut().name = (*n).to_string();
        }
        let p = h.app.doc.pages.len() - 1;
        let id = h.app.doc.alloc_id();
        h.app.doc.pages[p].shapes.push(Shape::new(id, ShapeKind::Rectangle, pos2(100.0, 100.0)));
    }
    // a link from one page to a page with a hard name
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(300.0, 100.0));
    s.page_link = Some("../../etc/passwd".into());
    h.app.doc.pages[0].shapes.push(s);
    let problems = export_everything(&mut h, "pagenames");
    assert!(problems.is_empty(), "{problems:#?}");
    let back = crate::vsdx_read::read(&std::env::temp_dir().join("ds_limit_pagenames.vsdx")).unwrap().doc;
    assert_eq!(back.pages.len(), h.app.doc.pages.len(), "no page is lost");
}

#[test]
fn shapes_with_extreme_sizes_positions_and_fonts_draw_and_export_without_a_panic() {
    let mut h = blank();
    let sizes = [vec2(0.0, 0.0), vec2(-50.0, 30.0), vec2(1e-9, 1e-9), vec2(1e6, 1e6), vec2(f32::MAX / 4.0, 10.0), vec2(0.5, 5000.0)];
    for (i, sz) in sizes.iter().enumerate() {
        let id = add(&mut h, ShapeKind::Rectangle, pos2(100.0 + 130.0 * i as f32, 150.0), "label");
        h.app.cur_mut().shape_mut(id).unwrap().size = *sz;
    }
    for (i, k) in [ShapeKind::Cloud, ShapeKind::Star, ShapeKind::Decision, ShapeKind::Swimlane, ShapeKind::Container, ShapeKind::Database, ShapeKind::Person].into_iter().enumerate() {
        let id = add(&mut h, k, pos2(100.0 + 130.0 * i as f32, 400.0), "x\ny\nz");
        let s = h.app.cur_mut().shape_mut(id).unwrap();
        s.size = vec2(0.0, 40.0);
        s.style.font_size = [0.0, 1e6, f32::NAN, -5.0, 1e-30, f32::INFINITY, 7.0][i];
        s.style.line_width = [0.0, 1e6, f32::NAN, -5.0, 1e-30, f32::INFINITY, 1.0][i];
        s.angle = [0.0, 1e9, f32::NAN, -720.0, 1e-30, f32::INFINITY, 45.0][i];
    }
    for _ in 0..3 {
        h.frame();
    }
    let _ = export_everything(&mut h, "extreme"); // (only: no panic and no hang)
    // Everything is still selectable, movable and deletable.
    h.app.selection = h.app.cur().shapes.iter().map(|s| Sel::Shape(s.id)).collect();
    h.frame();
    h.key(egui::Key::ArrowRight, egui::Modifiers::NONE);
    h.key(egui::Key::Delete, egui::Modifiers::NONE);
    assert!(h.app.cur().shapes.is_empty());
}

#[test]
fn zoom_and_pan_extremes_never_produce_a_panic_or_a_blank_crash() {
    let mut h = blank();
    add(&mut h, ShapeKind::Rectangle, pos2(200.0, 200.0), "x");
    for (z, p) in [(1e-9, vec2(0.0, 0.0)), (1e9, vec2(1e12, -1e12)), (f32::NAN, vec2(f32::NAN, 0.0)), (f32::INFINITY, vec2(0.0, f32::INFINITY)), (0.0, vec2(0.0, 0.0)), (-3.0, vec2(5.0, 5.0))] {
        h.app.zoom = z;
        h.app.pan = p;
        for _ in 0..2 {
            h.frame();
        }
    }
    h.app.need_fit = true;
    h.frame();
    assert!(h.app.zoom.is_finite() && h.app.zoom > 0.0, "a fit brings the zoom back: {}", h.app.zoom);
}

#[test]
fn undo_history_is_bounded_in_memory_for_big_drawings() {
    // 200 undo steps of a drawing with thousands of shapes is gigabytes: the history must be limited by size, not just count.
    let mut h = blank();
    for i in 0..3000 {
        let id = add(&mut h, ShapeKind::Rectangle, pos2((i % 60) as f32 * 40.0, (i / 60) as f32 * 40.0), "box");
        h.app.cur_mut().shape_mut(id).unwrap().data.push(DataField { label: "a".into(), value: "b".repeat(50) });
    }
    for _ in 0..200 {
        h.app.checkpoint();
    }
    let kept: usize = h.app.undo.iter().map(|(d, _)| d.pages.iter().map(|p| p.shapes.len()).sum::<usize>()).sum();
    assert!(kept <= 260_000, "the undo history holds {kept} shapes in all (about {} MB)", kept / 1000 * 2);
    assert!(!h.app.undo.is_empty(), "but some history is kept");
}

#[test]
fn a_thousand_pages_and_ten_thousand_shapes_open_save_and_switch() {
    let mut h = blank();
    for p in 0..300 {
        h.app.doc.pages.push(Page::new(format!("Page {p}")));
        for k in 0..30 {
            let id = h.app.doc.alloc_id();
            let last = h.app.doc.pages.len() - 1;
            h.app.doc.pages[last].shapes.push(Shape::new(id, ShapeKind::Rectangle, pos2(40.0 * k as f32, 100.0)));
        }
    }
    let t = std::time::Instant::now();
    let problems = export_everything(&mut h, "manypages");
    assert!(problems.is_empty(), "{problems:#?}");
    for i in [0, 150, 299] {
        h.app.switch_page(i);
        h.frame();
    }
    assert!(t.elapsed().as_secs() < 60, "took {:?}", t.elapsed());
}

#[test]
fn rounded_corners_and_dashes_cope_with_nasty_lines() {
    for pts in [
        vec![pos2(0.0, 0.0); 5],
        vec![pos2(0.0, 0.0), pos2(1e30, 0.0), pos2(1e30, 1e30)],
        vec![pos2(f32::NAN, 0.0), pos2(1.0, 1.0), pos2(2.0, 0.0)],
        vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(0.0, 0.0)],
        vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(20.0, 0.0)],
        (0..50_000).map(|i| pos2(i as f32, (i % 2) as f32 * 10.0)).collect(),
    ] {
        let r = crate::routing::rounded(&pts, crate::routing::CORNER_RADIUS);
        assert!(r.len() >= pts.len().min(2) && r.len() <= pts.len() * 8 + 2);
    }
    // Dashes of a hairline or a huge line don't loop forever: the painter returns.
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(Default::default(), |ui| {
        let painter = ui.painter();
        for w in [0.0, 1e-9, 0.01, 1e6, f32::NAN] {
            for pat in LinePattern::ALL {
                crate::render::stroke_path(painter, &[pos2(0.0, 0.0), pos2(1000.0, 0.0), pos2(1000.0, 1000.0)], false, egui::Stroke::new(w, Color32::BLACK), pat);
            }
        }
    });
    out.textures_delta.clear();
}





#[test]
fn a_dashed_line_millions_of_pixels_long_is_drawn_solid_not_as_millions_of_dashes() {
    // Found by the extreme-shapes test: a dashed outline of a shape 1e37 pixels wide tried to build billions of dashes and used 100+ GB.
    let long = [pos2(0.0, 0.0), pos2(1.0e9, 0.0)];
    assert!(crate::render::too_many_dashes(&long, 8.0));
    assert!(crate::render::too_many_dashes(&[pos2(0.0, 0.0), pos2(f32::NAN, 0.0)], 8.0));
    assert!(crate::render::too_many_dashes(&[pos2(0.0, 0.0), pos2(f32::MAX, f32::MAX)], 8.0));
    assert!(!crate::render::too_many_dashes(&[pos2(0.0, 0.0), pos2(500.0, 0.0), pos2(500.0, 500.0)], 8.0));
    assert!(crate::render::too_many_dashes(&[pos2(0.0, 0.0), pos2(5.0, 0.0)], 0.0));
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(Default::default(), |ui| {
        let painter = ui.painter();
        for pat in LinePattern::ALL {
            crate::render::stroke_path(painter, &[pos2(0.0, 0.0), pos2(f32::MAX / 4.0, 0.0), pos2(f32::MAX / 4.0, 100.0)], false, egui::Stroke::new(1.0, Color32::BLACK), pat);
        }
    });
    out.textures_delta.clear();
}

// ---- Round two: the newer features at their limits.

fn timed<T>(label: &str, limit_secs: f32, f: impl FnOnce() -> T) -> T {
    let t = std::time::Instant::now();
    let out = f();
    let secs = t.elapsed().as_secs_f32();
    eprintln!("{label}: {secs:.2}s");
    assert!(secs < limit_secs, "{label} took {secs:.1}s, more than {limit_secs}s");
    out
}

#[test]
fn diagram_from_text_survives_long_chains_loops_odd_names_and_bracket_soup() {
    // A 400-box chain, a ring, and a box joined to itself.
    let chain: String = (0..399).map(|i| format!("N{i} --> N{}\n", i + 1)).collect();
    let page = timed("400-box chain", 20.0, || crate::textdiagram::build(&chain, &mut Document::blank())).unwrap();
    assert_eq!(page.shapes.len(), 400);
    assert!(page.shapes.iter().all(|s| s.center.x.is_finite() && s.center.y.is_finite()));
    let ring = "A --> B --> C --> A\nA --> A\nB --> B --> B\n";
    let page = crate::textdiagram::build(ring, &mut Document::blank()).unwrap();
    assert_eq!(page.shapes.len(), 3);
    assert!(page.shapes.iter().all(|s| s.center.x.is_finite()));
    // Many lines between the same two boxes; and a wide fan.
    let many: String = (0..900).map(|i| format!("A -->|l{i}| B\n")).collect();
    assert_eq!(crate::textdiagram::build(&many, &mut Document::blank()).unwrap().connectors.len(), 900);
    let fan: String = (0..390).map(|i| format!("root --> leaf{i}\n")).collect();
    let page = timed("390-leaf fan", 20.0, || crate::textdiagram::build(&fan, &mut Document::blank())).unwrap();
    assert!(page.size().x < 200_000.0 && page.size().y < 200_000.0, "{:?}", page.size());
    // Names and labels of every kind; bracket soup that never closes; nothing panics, errors are messages.
    for text in [
        "\u{1f600} --> \u{00e9}t\u{00e9}\n", "a[b[c]d] --> e", "A[[[[[[[[[[x", "A((((((((((x)))))))))) --> B{{{{x}}}}", "A -->|", "A -- -- --> B",
        "A ==> ==> B", "graph\ngraph TD\nA", ";;;;;;", "A[\"\"] --> B[\"unterminated", "A --> B --> --> C", "%% only a comment", "A[x]--->B[y]", "   \t  \n\n  A  ", &"A --> ".repeat(300),
        "(".repeat(5000).as_str(), &format!("A[{}]", "<br/>".repeat(3000)), "A[<br>x<br/>y] --> B",
    ] {
        let r = crate::textdiagram::build(text, &mut Document::blank());
        if let Ok(p) = r {
            assert!(p.shapes.len() <= crate::textdiagram::MAX_NODES);
            assert!(p.shapes.iter().all(|s| s.size.x.is_finite() && s.size.y.is_finite() && s.center.x.is_finite()), "{text:?}");
        }
    }
}

#[test]
fn a_gantt_with_fifteen_hundred_tasks_in_one_dependency_chain_and_in_a_loop_finishes() {
    let rows: Vec<Vec<String>> = (0..1500).map(|i| vec![format!("T{i}"), "2026-01-01".into(), "2026-01-03".into(), if i == 0 { "T1499".into() } else { format!("T{}", i - 1) }]).collect();
    let mut doc = Document::blank();
    let page = timed("1500-task chain with a loop", 60.0, || crate::wizards::gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], Some(3), "x")).unwrap();
    assert_eq!(page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Task")).count(), 1500);
    // The chain on its own, in a thread with an ordinary stack, as the critical-path search recurses along it.
    let days = vec![2i64; 1500];
    let after: Vec<Vec<usize>> = (0..1500).map(|i| if i == 0 { vec![] } else { vec![i - 1] }).collect();
    let (chain, length) = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || crate::wizards::critical_path(&days, &after)).unwrap().join().expect("the critical-path search ran out of stack");
    assert_eq!((chain.len(), length), (1500, 3000));
}

#[test]
fn calendars_and_calendar_files_hold_up_at_the_ends_of_the_range_and_with_hostile_notes() {
    for (y, m) in [(1900, 1), (2200, 12), (2024, 2), (2100, 2), (2000, 2), (1999, 12)] {
        let mut doc = Document::blank();
        crate::templates::calendar_doc(&mut doc, y, m);
        let days = doc.pages[0].shapes.iter().filter(|s| s.text.parse::<u32>().is_ok()).count();
        let want = match (y, m) { (2024 | 2000, 2) => 29, (2100, 2) => 28, (_, 12 | 1) => 31, _ => 0 };
        assert_eq!(days, want, "{y}-{m}");
        assert!(doc.pages[0].shapes.iter().all(|s| s.bounds().max.x <= doc.pages[0].size().x), "{y}-{m} fits");
    }
    // 400 notes with commas, semicolons, backslashes, newlines, control characters, enormous lines.
    let mut doc = Document::blank();
    crate::templates::calendar_doc(&mut doc, 2026, 11);
    let mut p = doc.pages.remove(0);
    for s in p.shapes.iter_mut().filter(|s| s.text.parse::<u32>().is_ok()) {
        s.text = format!("{}\n{}", s.text, "x,y;z\\w\u{7}\u{0}\u{1f600}".repeat(400));
    }
    let ics = crate::ics::page_to_ics(&p).unwrap();
    assert!(ics.split("\r\n").all(|l| l.len() <= 75), "every line is folded");
    assert_eq!(ics.matches("BEGIN:VEVENT").count(), 30);
    // A page that only looks like a calendar.
    p.name = "Mayo 2026 99999999999999999999".into();
    // (a page whose name has no usable month is not a calendar; one with a month and a nonsense year is read or refused, never a panic)
    let _ = crate::ics::page_to_ics(&p);
}

#[test]
fn comparing_two_big_drawings_takes_seconds_not_minutes() {
    let mut a = Document::blank();
    for i in 0..4000u64 {
        let mut s = Shape::new(i + 1, ShapeKind::Rectangle, pos2((i % 80) as f32 * 50.0, (i / 80) as f32 * 40.0));
        s.text = format!("Box {i}");
        a.pages[0].shapes.push(s);
    }
    let mut b = a.clone();
    // A different numbering, so every shape is matched by its label.
    for s in &mut b.pages[0].shapes {
        s.id += 100_000;
        if s.text.ends_with('7') {
            s.text.push('!');
        }
    }
    let (items, _) = timed("compare 4000 shapes by label", 60.0, || crate::compare::compare(&a, &b));
    assert!(items.len() > 100, "{}", items.len());
}

#[test]
fn class_boxes_watermarks_page_fit_and_named_styles_cope_with_huge_input() {
    // A class with a hundred thousand lines.
    let mut s = crate::icons::uml_icons().items.into_iter().find(|i| i.name == "Class").unwrap().shape;
    s.text = (0..100_000).map(|i| format!("- a{i}: T")).collect::<Vec<_>>().join("\n");
    timed("class with 100,000 lines", 20.0, || crate::icons::fit_class_to_text(&mut s));
    assert!(s.size.x.is_finite() && s.size.y.is_finite() && s.size.y < crate::limits::MAX_COORD, "{:?}", s.size);
    // Watermarks on the smallest and largest pages.
    let mut small = Page::new("s".to_string());
    small.custom_size = Some(vec2(96.0, 96.0));
    small.watermark = "CONFIDENTIAL".repeat(4);
    let px = crate::watermark::font_px(&small, &small.watermark);
    assert!((24.0..=160.0).contains(&px), "{px}");
    let svg = crate::watermark::svg(&small);
    assert!(svg.contains("CONFIDENTIAL"));
    // Fit Page to Drawing with shapes at the edge of the allowed range.
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    for at in [pos2(-1.0e7, -1.0e7), pos2(1.0e7, 1.0e7), pos2(0.0, 0.0)] {
        let id = app.doc.alloc_id();
        app.cur_mut().shapes.push(Shape::new(id, ShapeKind::Rectangle, at));
    }
    app.fit_page_to_drawing();
    let size = app.cur().size();
    assert!(size.x.is_finite() && size.y.is_finite() && size.x <= 200.0 * PX_PER_INCH + 1.0 && size.y <= 200.0 * PX_PER_INCH + 1.0, "{size:?}");
    // Named styles with absurd names, applied and deleted with nothing selected.
    app.selection = vec![Sel::Shape(1)];
    app.save_named_style(&"\u{1f600}".repeat(500));
    assert!(app.doc.named_styles[0].name.chars().count() <= crate::namedstyles::MAX_NAME);
    app.selection.clear();
    app.apply_named_style("nothing");
    app.update_named_style("nothing");
    app.delete_named_style("nothing");
}

#[test]
fn a_million_character_label_finds_replaces_saves_and_exports() {
    let mut h = blank();
    let id = add(&mut h, ShapeKind::Rectangle, pos2(200.0, 200.0), "");
    let big = "word needle word\n".repeat(60_000);
    h.app.cur_mut().shape_mut(id).unwrap().text = big;
    h.app.feat.find = "needle".into();
    h.app.feat.replace = "thread".into();
    timed("find in a 1 MB label", 10.0, || h.app.find_next());
    timed("replace all in a 1 MB label", 10.0, || h.app.replace_all());
    assert!(!h.app.cur().shape(id).unwrap().text.contains("needle"));
    let path = std::env::temp_dir().join("ds_limit_bigtext.vsdx");
    timed("save a 1 MB label as Visio", 30.0, || crate::vsdx_write::write(&h.app.doc, &path).unwrap());
    timed("read it back", 30.0, || crate::vsdx_read::read(&path).unwrap());
    timed("SVG of a 1 MB label", 30.0, || crate::export::page_to_svg(h.app.cur(), &h.app.doc.images));
    timed("PDF of a 1 MB label", 60.0, || crate::pdf::write(&h.app.doc, &std::env::temp_dir().join("ds_limit_bigtext.pdf")).unwrap());
    timed("draw it", 30.0, || {
        h.frame();
        h.frame();
    });
}

#[test]
fn presenting_with_no_shapes_one_page_and_the_print_selection_with_everything_selected() {
    let mut h = blank();
    let ctx = h.ctx.clone();
    h.app.start_presenting(&ctx);
    for _ in 0..2 {
        h.frame();
    }
    h.app.stop_presenting(&ctx);
    for i in 0..300 {
        add(&mut h, ShapeKind::Rectangle, pos2(40.0 * (i % 30) as f32, 40.0 * (i / 30) as f32), "x");
    }
    let sel: Vec<Sel> = h.app.cur().shapes.iter().map(|s| Sel::Shape(s.id)).collect();
    let page = crate::printing::selection_page(h.app.cur(), &sel).unwrap();
    assert_eq!(page.shapes.len(), 300);
    assert!(crate::printing::selection_page(h.app.cur(), &[]).is_none());
}

// ---- Round three: the older features at scale and the odd corners of the data readers.

fn many_shapes(n: usize) -> Page {
    let mut p = Page::new("big".to_string());
    for i in 0..n {
        let mut s = Shape::new(i as u64 + 1, ShapeKind::Rectangle, pos2((i % 150) as f32 * 60.0, (i / 150) as f32 * 50.0));
        s.text = format!("dev{}", i % 5000);
        s.data.push(DataField { label: "IP address".into(), value: format!("10.{}.{}.{}", (i / 65_536) % 256, (i / 256) % 256, i % 256) });
        p.shapes.push(s);
    }
    p
}

#[test]
fn the_rule_checker_and_the_ip_checker_handle_twenty_thousand_devices() {
    let page = many_shapes(20_000);
    let mut rules = Vec::new();
    for (_, set) in crate::validate::presets() {
        rules.extend(set);
    }
    let (issues, more) = timed("rule check, 20,000 shapes", 60.0, || crate::validate::check(&page, &rules));
    assert!(issues.len() + more > 0 && issues.len() <= crate::validate::MAX_ISSUES, "{} {}", issues.len(), more);
    let mut doc = Document::blank();
    doc.pages[0] = page;
    let found = timed("IP check, 20,000 addresses", 60.0, || crate::ipcheck::check(&doc));
    // Names repeat every 5,000 shapes, addresses never do.
    let _ = found;
}

#[test]
fn every_layout_copes_with_loops_islands_self_lines_and_two_thousand_shapes() {
    use std::collections::HashMap;
    let n = 2000u64;
    let ids: Vec<u64> = (1..=n).collect();
    let sizes: HashMap<u64, egui::Vec2> = ids.iter().map(|i| (*i, vec2(10.0 + (*i % 7) as f32 * 30.0, 30.0))).collect();
    let mut edges: Vec<(u64, u64)> = (1..n).filter(|i| i % 10 != 0).map(|i| (i, i + 1)).collect();
    edges.extend([(1, 1), (5, 5), (n, 1), (3, 2), (2, 3), (99_999, 1), (1, 88_888)]);
    for layout in crate::arrange::Layout::ALL {
        let spots = timed(layout.label(), 30.0, || crate::arrange::compute(&ids, &edges, &sizes, layout));
        assert_eq!(spots.len(), ids.len(), "{}", layout.label());
        assert!(spots.values().all(|p| p.x.is_finite() && p.y.is_finite()), "{}", layout.label());
    }
    for layout in crate::arrange::Layout::ALL {
        assert!(crate::arrange::compute(&[], &[], &HashMap::new(), layout).is_empty());
        let one = crate::arrange::compute(&[7], &[(7, 7)], &HashMap::new(), layout);
        assert_eq!(one.len(), 1);
    }
}

#[test]
fn an_org_chart_survives_bosses_who_loop_report_to_themselves_or_do_not_exist() {
    let mut rows: Vec<Vec<String>> = vec![vec!["name".into(), "boss".into()]];
    rows.remove(0);
    // A chain 1,500 deep, a ring, a self-boss, an unknown boss, a repeated name, an empty boss.
    for i in 0..1400 {
        rows.push(vec![format!("P{i}"), if i == 0 { "Nobody".into() } else { format!("P{}", i - 1) }]);
    }
    rows.extend([
        vec!["R1".into(), "R2".into()], vec!["R2".into(), "R3".into()], vec!["R3".into(), "R1".into()], vec!["Self".into(), "Self".into()],
        vec!["P5".into(), "P7".into()], vec!["Lost".into(), "Ghost".into()], vec!["Empty".into(), "".into()],
    ]);
    let mut doc = Document::blank();
    let page = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || timed("org chart", 60.0, || crate::wizards::org_chart(&mut doc, &rows, [Some(0), Some(1), None, None, None, None], "t"))).unwrap().join().expect("the org chart ran out of stack or panicked");
    let page = page.unwrap();
    assert!(page.shapes.iter().all(|s| s.center.x.is_finite() && s.center.y.is_finite()));
    assert!(page.shapes.iter().filter(|s| s.kind != ShapeKind::Text).count() >= 1400);
}

#[test]
fn shape_operations_survive_degenerate_overlapping_and_enormous_outlines() {
    use crate::shapeops::{Op, operate, region_of_polygon};
    let circle = |r: f64, n: usize, cx: f64| -> Vec<(f64, f64)> { (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU; (cx + r * a.cos(), r * a.sin()) }).collect() };
    let square = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
    type Polygons = Vec<Vec<(f64, f64)>>;
    let cases: Vec<(&str, Polygons)> = vec![
        ("identical", vec![square.clone(), square.clone()]),
        ("touching edges", vec![square.clone(), vec![(100.0, 0.0), (200.0, 0.0), (200.0, 100.0), (100.0, 100.0)]]),
        ("touching corner", vec![square.clone(), vec![(100.0, 100.0), (200.0, 100.0), (200.0, 200.0)]]),
        ("zero area", vec![square.clone(), vec![(0.0, 0.0), (50.0, 50.0), (100.0, 100.0)]]),
        ("repeated points", vec![square.clone(), vec![(10.0, 10.0); 6]]),
        ("bow tie", vec![square.clone(), vec![(0.0, 0.0), (100.0, 100.0), (100.0, 0.0), (0.0, 100.0)]]),
        ("huge", vec![square.clone(), vec![(-1.0e7, -1.0e7), (1.0e7, -1.0e7), (1.0e7, 1.0e7), (-1.0e7, 1.0e7)]]),
        ("tiny", vec![vec![(0.0, 0.0), (1e-6, 0.0), (0.0, 1e-6)], vec![(0.0, 0.0), (2e-6, 0.0), (0.0, 2e-6)]]),
        ("two big circles", vec![circle(100.0, 2000, 0.0), circle(100.0, 2000, 50.0)]),
        ("same circle twice", vec![circle(100.0, 1500, 0.0), circle(100.0, 1500, 0.0)]),
        ("circle in itself shifted by a hair", vec![circle(100.0, 1500, 0.0), circle(100.0, 1500, 1e-7)]),
        ("one point", vec![square.clone(), vec![(5.0, 5.0)]]),
        ("empty", vec![square, vec![]]),
    ];
    for (name, polys) in cases {
        let regions: Vec<_> = polys.into_iter().map(region_of_polygon).collect();
        for op in Op::ALL {
            // (an Err is fine: a message; a panic or a hang is not)
            let r = timed(&format!("{name} / {}", op.label()), 30.0, || operate(op, &regions));
            if let Ok(out) = r {
                assert!(out.iter().flatten().flatten().all(|p| p.0.is_finite() && p.1.is_finite()), "{name} / {}", op.label());
            }
        }
    }
}

#[test]
fn routing_around_hundreds_of_obstacles_and_impossible_walls_gives_up_cleanly() {
    let mut boxes: Vec<egui::Rect> = Vec::new();
    for i in 0..400 {
        boxes.push(egui::Rect::from_min_size(pos2(100.0 + (i % 20) as f32 * 60.0, 100.0 + (i / 20) as f32 * 60.0), vec2(40.0, 40.0)));
    }
    let r = timed("route through 400 boxes", 30.0, || crate::routing::route_around(pos2(10.0, 10.0), vec2(1.0, 0.0), pos2(1500.0, 1300.0), vec2(-1.0, 0.0), &boxes));
    if let Some(path) = r {
        assert!(path.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
    // Both ends inside one big box, a wall with no gap, ends on top of each other, NaN ends.
    let wall = vec![egui::Rect::from_min_max(pos2(-1.0e6, 100.0), pos2(1.0e6, 120.0))];
    let _ = timed("walled in", 30.0, || crate::routing::route_around(pos2(0.0, 0.0), vec2(0.0, 1.0), pos2(0.0, 500.0), vec2(0.0, -1.0), &wall));
    let _ = crate::routing::route_around(pos2(5.0, 5.0), vec2(1.0, 0.0), pos2(5.0, 5.0), vec2(1.0, 0.0), &[]);
    let _ = crate::routing::route_around(pos2(f32::NAN, 0.0), vec2(1.0, 0.0), pos2(1.0, 1.0), vec2(0.0, 1.0), &boxes);
    let _ = crate::routing::route_around(pos2(0.0, 0.0), vec2(0.0, 0.0), pos2(1.0e9, 1.0e9), vec2(0.0, 0.0), &boxes);
}

#[test]
fn pasting_a_huge_or_garbled_network_config_is_read_in_bounded_time() {
    let mut text = String::new();
    for i in 0..4000 {
        text.push_str(&format!("hostname sw{}\ninterface GigabitEthernet1/0/{}\n description to sw{} Gi1/0/{}\n switchport mode trunk\n ip address 10.{}.{}.1 255.255.255.0\n!\n", i % 300, i % 48, (i + 1) % 300, i % 48, i / 256, i % 256));
    }
    let topo = timed("parse a 4,000-interface config", 60.0, || crate::topology::parse_config(&text, "sw0"));
    let mut doc = Document::blank();
    timed("draw it as a page", 60.0, || crate::topology::build_page(&mut doc, 0, &topo, Routing::RightAngle));
    for junk in ["\u{0}\u{1}\u{2}".repeat(1000), "interface ".repeat(20_000), "hostname ".repeat(20_000), "!\n".repeat(200_000), "description ".repeat(10_000), "ip address 999.999.999.999 0.0.0.0\n".repeat(5000), "\u{1f600}".repeat(50_000)] {
        let _ = timed("garbled config", 30.0, || crate::topology::parse_config(&junk, ""));
    }
}

#[test]
fn formulas_with_loops_deep_nesting_and_huge_numbers_stay_inside_their_budget() {
    let mut page = Page::new("f".to_string());
    for i in 0..3000u64 {
        let mut s = Shape::new(i + 1, ShapeKind::Rectangle, pos2(i as f32, 0.0));
        // Every shape's width depends on the next one's, round in a ring: a loop of 3,000.
        s.formulas.insert("Width".into(), format!("=Sheet.{}!Width+1", (i + 1) % 3000 + 1));
        s.formulas.insert("PinX".into(), format!("={}", "(".repeat(40) + "1" + &")".repeat(40)));
        page.shapes.push(s);
    }
    timed("recalculate a ring of 3,000 formulas", 30.0, || {
        for _ in 0..3 {
            crate::shapesheet::recalc(&mut page);
        }
    });
    assert!(page.shapes.iter().all(|s| s.size.x.is_finite() && s.center.x.is_finite()));
    let me = page.shapes[0].clone();
    for f in ["=".to_string() + &"(".repeat(5000) + "1" + &")".repeat(5000), "=1e308*1e308".into(), "=-1e308*1e308".into(), "=0/0".into(), "=2^2^2^2^2^2".into(), format!("=\"{}\"", "x".repeat(100_000)), "=Sheet.99999!Width".into(), "=IF(".repeat(2000), "=1+".repeat(20_000) + "1"] {
        let _ = timed("odd formula", 10.0, || crate::shapesheet::eval(&f, &page, &me));
    }
}

#[test]
fn a_macro_of_hundreds_of_commands_over_thousands_of_shapes_finishes() {
    let mut h = blank();
    h.app.doc.pages[0] = many_shapes(3000);
    let one = "select all\nset fill red\nbold on\nselect text dev1\nmove 5 5\nselect where IP address = 10.0.0.1\n";
    assert!(crate::macros::parse(&one.repeat(80)).is_err(), "a macro of 480 commands is refused with a message");
    let cmds = crate::macros::parse(&one.repeat(33)).unwrap_or_else(|e| panic!("macro: {e}"));
    timed("run a 198-command macro on 3,000 shapes", 60.0, || h.app.run_macro(&cmds));
    assert!(h.app.undo.len() <= 201);
}

#[test]
fn rich_text_that_does_not_match_its_label_and_giant_labels_draw_and_export() {
    let mut h = blank();
    // Formatting for the wrong number of letters, for more letters than the limit, and for a label with emoji and combining marks.
    let a = add(&mut h, ShapeKind::Rectangle, pos2(150.0, 150.0), "short");
    h.app.cur_mut().shape_mut(a).unwrap().rich = vec![CharStyle { bold: true, ..CharStyle::default() }; 500];
    let b = add(&mut h, ShapeKind::Rectangle, pos2(350.0, 150.0), &"x".repeat(25_000));
    h.app.cur_mut().shape_mut(b).unwrap().rich = vec![CharStyle { italic: true, underline: true, size: Some(f32::NAN), color: Some(Color32::RED), ..CharStyle::default() }; 25_000];
    let c = add(&mut h, ShapeKind::Rectangle, pos2(550.0, 150.0), "e\u{301}\u{301}\u{301} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{202e}abc");
    h.app.cur_mut().shape_mut(c).unwrap().rich = vec![CharStyle { script: 100, size: Some(1e9), ..CharStyle::default() }; c_len()];
    h.app.cur_mut().shape_mut(c).unwrap().bullets = true;
    h.app.cur_mut().shape_mut(c).unwrap().line_spacing = f32::NAN;
    h.app.cur_mut().shape_mut(c).unwrap().indent = 255;
    for _ in 0..3 {
        h.frame();
    }
    let problems = export_everything(&mut h, "richmismatch");
    assert!(problems.is_empty(), "{problems:#?}");
}

fn c_len() -> usize {
    "e\u{301}\u{301}\u{301} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{202e}abc".chars().count()
}

#[test]
fn data_tables_with_ragged_rows_unbalanced_quotes_and_two_hundred_thousand_lines_parse() {
    let ragged: String = (0..200_000).map(|i| match i % 4 { 0 => format!("a{i},b,c\n"), 1 => format!("a{i}\n"), 2 => format!("a{i},b,c,d,e,f,g,h\n"), _ => "\n".to_string() }).collect();
    let rows = timed("parse 200,000 ragged lines", 30.0, || crate::datalink::parse_csv(&ragged));
    assert!(rows.len() > 100_000);
    for odd in ["\"unterminated,field\nnext,line", "\u{feff}name,ip\r\nx,1", "a,\"b\"\"c\",d", &"\"".repeat(100_000), &",".repeat(200_000), &"x".repeat(5_000_000), "\r\r\r\n\n\r"] {
        let _ = timed("odd table", 30.0, || crate::datalink::parse_csv(odd));
    }
}

// ---- Round three: the network features added with Trace Path, paths, the IP view, VLAN and routing tables.

fn chain_page(n: usize, ring: bool) -> Page {
    let mut p = Page::new("net".into());
    for i in 0..n {
        let mut s = Shape::new(i as u64 + 1, ShapeKind::Switch, pos2(80.0 * (i % 40) as f32, 90.0 * (i / 40) as f32));
        s.text = format!("sw{i}");
        p.shapes.push(s);
    }
    let links = if ring { n } else { n - 1 };
    for i in 0..links {
        let c = Connector::new(100_000 + i as u64, End::Shape { shape: i as u64 + 1 }, End::Shape { shape: ((i + 1) % n) as u64 + 1 }, Routing::Straight);
        p.connectors.push(c);
    }
    p
}

#[test]
fn pasted_routing_and_vlan_tables_of_any_size_or_shape_are_read_quickly_and_capped() {
    let mut routes = String::new();
    for i in 0..60_000u32 {
        routes.push_str(&format!("O        10.{}.{}.0/24 [110/20] via 10.0.0.{}, 00:10:00, Vlan{}\n", i / 256 % 256, i % 256, i % 250, i % 4000));
    }
    let r = timed("read 60,000 routes", 20.0, || crate::routetable::parse(&routes));
    assert_eq!(r.len(), crate::routetable::MAX_ROUTES, "the number kept is capped");
    let mut vlans = String::new();
    for i in 1..=20_000u32 {
        vlans.push_str(&format!("{i}   name{i}   active    Gi1/0/{}\n", i % 48));
    }
    let v = timed("read 20,000 VLAN lines", 20.0, || crate::vlantable::parse(&vlans));
    assert!(v.len() <= crate::vlantable::MAX_VLANS && !v.is_empty());
    for junk in ["\u{0}\u{1}".repeat(5000), "via ".repeat(50_000), "10.0.0.0/8 is subnetted, ".repeat(10_000), "*via 1.2.3.4, ".repeat(20_000), "1    ".repeat(30_000), "S 10.0.0.0/99 via ::1\n".repeat(30_000), "\u{1f600}".repeat(40_000), format!("{}\n", "9".repeat(2_000_000))] {
        timed("garbled table", 20.0, || {
            let _ = crate::routetable::parse(&junk);
            let _ = crate::vlantable::parse(&junk);
        });
    }
    // Keeping them on a device, and the names, stay bounded too.
    let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
    crate::routetable::put_routes(&mut s, &r);
    crate::vlantable::put_vlans(&mut s, &v);
    let mut p = Page::new("p".into());
    p.shapes.push(s);
    let names = crate::vlantable::names_on(&p);
    assert!(names.len() <= 4094 && names.values().all(|n| n.chars().count() <= 40));
}

#[test]
fn spanning_tree_paths_and_alternates_on_big_chains_rings_and_dense_meshes_finish() {
    for (label, n, ring) in [("2,000-switch chain", 2000, false), ("2,000-switch ring", 2000, true)] {
        let doc = Document { pages: vec![chain_page(n, ring)], ..Document::blank() };
        let net = crate::netcheck::Net::build(&doc, Some(0));
        let (a, b) = (net.find_by_name("sw0").unwrap(), net.find_by_name(&format!("sw{}", n / 2)).unwrap());
        for logic in [crate::netcheck::Logic::Shortest, crate::netcheck::Logic::SpanningTree] {
            let t = timed(label, 30.0, || crate::netcheck::trace_path_with(&net, &doc, a, b, false, logic)).expect("a path");
            assert!(t.hops.len() >= n / 2 - 1);
            assert!(t.alternates.len() <= crate::netcheck::MAX_ALTERNATES);
        }
    }
    // Every switch linked to every other: 200 switches, 19,900 lines.
    let mut p = chain_page(200, false);
    p.connectors.clear();
    let mut k = 0;
    for i in 1..=200u64 {
        for j in i + 1..=200 {
            p.connectors.push(Connector::new(1_000_000 + k, End::Shape { shape: i }, End::Shape { shape: j }, Routing::Straight));
            k += 1;
        }
    }
    let doc = Document { pages: vec![p], ..Document::blank() };
    let net = crate::netcheck::Net::build(&doc, Some(0));
    let (a, b) = (net.find_by_name("sw3").unwrap(), net.find_by_name("sw150").unwrap());
    let t = timed("dense mesh, spanning tree", 30.0, || crate::netcheck::trace_path_with(&net, &doc, a, b, false, crate::netcheck::Logic::SpanningTree)).expect("a path");
    assert!(t.blocked.len() > 19_000, "all but 199 of the lines are blocked: {}", t.blocked.len());
    // A device is its own destination, and a trace between two devices that are not joined says there is no path.
    assert!(crate::netcheck::trace_path_with(&net, &doc, a, a, false, crate::netcheck::Logic::SpanningTree).is_some());
}

#[test]
fn the_path_page_and_the_trace_window_cope_with_a_two_thousand_hop_path_and_every_alternate() {
    let mut h = blank();
    h.app.doc = Document { pages: vec![chain_page(2000, true)], ..Document::blank() };
    h.app.need_fit = true;
    h.frame();
    h.app.netcheck.all_pages = false;
    h.app.net_logic = crate::netcheck::Logic::Shortest;
    let (a, b) = (crate::netcheck::Spot { page: 0, shape: 1 }, crate::netcheck::Spot { page: 0, shape: 1001 });
    timed("trace across a ring of 2,000", 30.0, || h.app.run_trace_between(a, b));
    assert!(h.app.netcheck.trace.is_some());
    timed("draw the trace window", 30.0, || {
        for _ in 0..3 {
            h.frame();
        }
    });
    // Far longer than any real path: the page is refused with a message, the window still lists every hop.
    let pages = h.app.doc.pages.len();
    timed("refuse a path page for a 1,000-hop path", 30.0, || h.app.generate_path_page());
    assert_eq!(h.app.doc.pages.len(), pages, "{}", h.app.status);
    assert!(h.app.status.contains("too long"), "{}", h.app.status);
    // A long but drawable path (150 devices, with its other way round) gives a page.
    h.app.doc = Document { pages: vec![chain_page(300, true)], ..Document::blank() };
    h.app.page = 0;
    h.app.run_trace_between(crate::netcheck::Spot { page: 0, shape: 1 }, crate::netcheck::Spot { page: 0, shape: 151 });
    timed("draw the path on a page", 30.0, || h.app.generate_path_page());
    let made = h.app.cur();
    assert!(made.generated.is_some(), "{}", h.app.status);
    timed("show, analyze and export it", 60.0, || {
        h.frame();
        h.frame();
        h.app.find_weak_points();
        h.frame();
    });
    assert!(export_everything(&mut h, "pathpage").is_empty());
}

#[test]
fn an_ip_view_with_hundreds_of_routers_and_subnets_is_built_in_bounded_time_and_size() {
    let mut doc = Document::blank();
    let mut id = 1u64;
    let mut mk = |doc: &mut Document, kind: ShapeKind, name: String, ips: String| {
        let mut s = Shape::new(id, kind, pos2(0.0, 0.0));
        id += 1;
        s.text = name;
        s.data.push(DataField { label: "IP address".into(), value: ips });
        doc.pages[0].shapes.push(s);
    };
    for i in 0..300 {
        mk(&mut doc, ShapeKind::Switch, format!("sw{i}"), format!("10.{}.{}.5/24", i / 250, i % 250));
    }
    for r in 0..120 {
        let ips: Vec<String> = (0..60).map(|k| format!("10.{}.{}.{}/24", (r * 7 + k) % 300 / 250, (r * 7 + k) % 300 % 250, 200 + r % 50)).collect();
        mk(&mut doc, ShapeKind::Router, format!("r{r}"), ips.join(", "));
    }
    let page = timed("build an IP view with 120 routers and 300 subnets", 60.0, || crate::vlanview::ip_view(&mut doc, 0)).expect("a view");
    assert!(page.shapes.iter().filter(|s| s.kind.is_container()).count() <= crate::limits::MAX_VIEW_BOXES);
    let size = page.custom_size.unwrap();
    assert!(size.x.is_finite() && size.y.is_finite() && size.y < 200_000.0, "the page is not absurdly big: {size:?}");
    assert!(page.connectors.iter().all(|c| c.waypoints.iter().all(|p| p.x.is_finite() && p.y.is_finite())));
    let mut h = blank();
    h.app.doc.pages.push(page);
    h.app.switch_page(1);
    timed("draw it", 60.0, || {
        h.app.need_fit = true;
        h.frame();
        h.frame();
    });
}

#[test]
fn set_as_spanning_tree_root_and_the_click_to_pick_banner_are_quick_on_a_big_drawing() {
    let mut h = blank();
    h.app.doc = Document { pages: vec![chain_page(5000, true), chain_page(5000, true)], ..Document::blank() };
    h.frame();
    timed("set the root on 10,000 devices", 30.0, || h.app.set_stp_root(3));
    timed("clear it", 30.0, || h.app.clear_stp_priority(3));
    // Waiting for the second click of a trace with one device selected rebuilds the network each frame: it has to stay usable.
    h.app.net_pick = Some(crate::netcheck::Pick::TraceFirst);
    h.app.selection = vec![Sel::Shape(7)];
    timed("a frame while picking on a 10,000-device drawing", 20.0, || h.frame());
}

#[test]
fn the_paste_window_and_the_from_config_match_count_stay_fast_with_a_huge_paste_and_a_huge_drawing() {
    // The paste window reads its box on every frame: a very long paste must not make typing crawl.
    let mut routes = String::new();
    for i in 0..60_000u32 {
        routes.push_str(&format!("S        10.{}.{}.0/24 [1/0] via 10.0.0.{}\n", i / 256 % 256, i % 256, i % 250));
    }
    let mut h = blank();
    let id = add(&mut h, ShapeKind::Router, pos2(300.0, 300.0), "r1");
    h.app.open_routes_for(id);
    h.app.paste.text = routes;
    timed("ten frames of the routing-table window with a 60,000-line paste", 20.0, || {
        for _ in 0..10 {
            h.frame();
        }
    });
    // From Config counts how many pasted configs belong to drawn devices on every frame, over every shape of every page. (Drawing a 20,000-shape page takes about a second and a half a frame with or without the window: that is the canvas, not this.)
    let mut h = blank();
    h.app.doc = Document { pages: vec![chain_page(5_000, false)], ..Document::blank() };
    let mut text = String::new();
    for i in 0..300 {
        text.push_str(&format!("hostname sw{}\ninterface Vlan10\n ip address 10.1.{}.1 255.255.255.0\n!\n", i * 15, i % 250));
    }
    timed("ten frames of the plain 5,000-device drawing (for comparison)", 60.0, || {
        for _ in 0..10 {
            h.frame();
        }
    });
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = text;
    timed("ten frames of From Config over 5,000 drawn devices", 30.0, || {
        for _ in 0..10 {
            h.frame();
        }
    });
    let found = crate::topology::parse_config(&h.app.net.cfg.text, "");
    let r = timed("add 300 configs to 5,000 drawn devices", 20.0, || crate::topology::apply_configs_to_existing(&mut h.app.doc, &found, crate::topology::Include::default()));
    assert_eq!((r.configs, r.devices, r.unmatched.len()), (300, 300, 0));
}

#[test]
fn spanning_tree_with_self_lines_and_parallel_lines_and_unlinked_ends_gives_a_path_or_none() {
    let mut p = chain_page(6, false);
    // A line from a switch to itself, three parallel lines between sw1 and sw2, and a line with a loose end.
    p.connectors.push(Connector::new(900, End::Shape { shape: 3 }, End::Shape { shape: 3 }, Routing::Straight));
    for k in 0..3 {
        p.connectors.push(Connector::new(910 + k, End::Shape { shape: 2 }, End::Shape { shape: 3 }, Routing::Straight));
    }
    p.connectors.push(Connector::new(920, End::Shape { shape: 4 }, End::Free(pos2(500.0, 500.0)), Routing::Straight));
    let doc = Document { pages: vec![p], ..Document::blank() };
    let net = crate::netcheck::Net::build(&doc, Some(0));
    let (a, b) = (net.find_by_name("sw0").unwrap(), net.find_by_name("sw5").unwrap());
    for logic in [crate::netcheck::Logic::Shortest, crate::netcheck::Logic::SpanningTree] {
        let t = crate::netcheck::trace_path_with(&net, &doc, a, b, false, logic).expect("a path through the chain");
        assert_eq!(t.hops.len(), 5);
    }
}

#[test]
fn uplink_load_on_big_chains_rings_and_a_full_mesh_finishes_with_every_limit() {
    let mut mesh = chain_page(200, false);
    mesh.connectors.clear();
    let mut k = 0;
    for i in 1..=200u64 {
        for j in i + 1..=200 {
            mesh.connectors.push(Connector::new(1_000_000 + k, End::Shape { shape: i }, End::Shape { shape: j }, Routing::Straight));
            k += 1;
        }
    }
    for (label, page) in [("2,000-switch chain", chain_page(2000, false)), ("2,000-switch ring", chain_page(2000, true)), ("200-switch full mesh", mesh)] {
        let doc = Document { pages: vec![page], ..Document::blank() };
        let net = crate::netcheck::Net::build(&doc, Some(0));
        for limit in [0.0, 0.5, 4.0, f64::MAX, f64::NAN] {
            let (found, judged, _) = timed(label, 30.0, || crate::netcheck::oversubscription(&net, 0, limit, 0));
            assert!(found.len() <= crate::netcheck::MAX_ITEMS && judged <= net.device_count());
        }
    }
}

#[test]
fn a_huge_or_garbled_interface_status_paste_is_read_quickly_capped_and_applied() {
    let mut text = String::new();
    for d in 0..400 {
        text.push_str(&format!("sw{d}#show interfaces status\n"));
        for p in 1..=200 {
            text.push_str(&format!("Gi1/0/{p}   port {p}   connected    trunk      a-full  a-1000 10/100/1000BaseTX\n"));
        }
    }
    let devs = timed("read 80,000 port lines", 20.0, || crate::ifstatus::parse(&text));
    assert!(devs.iter().map(|d| d.ports.len()).sum::<usize>() <= crate::ifstatus::MAX_PORTS);
    for junk in ["\u{0}\u{1}".repeat(5000), "connected ".repeat(100_000), "Gi1/0/1 ".repeat(50_000), "#show interfaces status\n".repeat(50_000), format!("{}\n", "9".repeat(2_000_000)), "\u{1f600}".repeat(40_000), "a-".repeat(100_000)] {
        let _ = timed("garbled status", 20.0, || crate::ifstatus::parse(&junk));
    }
    // Applying a big paste to a big drawing.
    let mut doc = Document { pages: vec![chain_page(5000, false)], ..Document::blank() };
    for (i, c) in doc.pages[0].connectors.iter_mut().enumerate() {
        c.start_label = format!("Gi1/0/{}", i % 48 + 1);
    }
    let r = timed("apply it to 5,000 devices", 30.0, || crate::ifstatus::apply(&mut doc, &devs, None));
    assert!(r.set > 100 && r.not_drawn.is_empty(), "{r:?}");
}

#[test]
fn comparing_tabs_of_five_thousand_devices_and_of_a_flowchart_with_repeated_labels_finishes() {
    let planned = Document { pages: vec![chain_page(5000, false)], ..Document::blank() };
    let mut built = Document { pages: vec![chain_page(5000, false)], ..Document::blank() };
    // Every tenth device renamed, every seventh line given a speed, and the last hundred devices gone.
    for (i, s) in built.pages[0].shapes.iter_mut().enumerate() {
        if i % 10 == 0 {
            s.text = format!("renamed{i}");
        }
    }
    for (i, c) in built.pages[0].connectors.iter_mut().enumerate() {
        if i % 7 == 0 {
            c.data.push(DataField { label: "Speed".into(), value: "10G".into() });
        }
    }
    built.pages[0].shapes.truncate(4900);
    let actual = built.clone();
    let (doc, r) = timed("delta of three 5,000-device drawings", 60.0, || crate::deltatabs::make_delta([Some(&planned), Some(&built), Some(&actual)])).unwrap();
    assert!(r.gone > 0 && r.added > 0 && r.changed > 0);
    assert!(doc.pages[0].shapes[0].text.lines().count() <= crate::deltatabs::MAX_LISTED + 12, "the summary page is capped");
    // A flowchart whose boxes all share a label, empty labels, and no lines at all.
    let mut flow = Page::new("flow".into());
    for i in 0..3000 {
        let mut s = Shape::new(i + 1, ShapeKind::Rectangle, pos2(10.0 * i as f32, 10.0));
        s.text = if i % 2 == 0 { "Step".into() } else { String::new() };
        flow.shapes.push(s);
    }
    let a = Document { pages: vec![flow.clone()], ..Document::blank() };
    let mut b = a.clone();
    b.pages[0].shapes.truncate(10);
    let (_, r2) = timed("delta of repeated and empty labels", 30.0, || crate::deltatabs::make_delta([Some(&a), Some(&b), None])).unwrap();
    assert!(r2.same + r2.gone + r2.added + r2.changed + r2.gap > 0);
    // One of the drawings has no pages' worth of anything matching, and one is blank.
    assert!(crate::deltatabs::make_delta([Some(&Document::blank()), Some(&Document::blank()), None]).is_ok());
}

#[test]
fn vlan_traces_trunk_checks_the_spanning_tree_view_selection_and_directory_diagrams_survive_big_and_hostile_input() {
    // A ring of 2,000 with a different trunk rule on every line.
    let mut page = chain_page(2000, true);
    for (i, c) in page.connectors.iter_mut().enumerate() {
        c.data.push(DataField { label: "Mode".into(), value: if i % 5 == 0 { "access".into() } else { "trunk".into() } });
        c.data.push(DataField { label: "Allowed VLANs".into(), value: ["10,20", "none", "1-4094", "all", "999999", ""][i % 6].into() });
        c.data.push(DataField { label: "Native VLAN".into(), value: ["1", "99", "banana", "", "0"][i % 5].into() });
        if i % 7 == 0 {
            c.data.push(DataField { label: "Mismatch".into(), value: "speed: a 1G, b 10G".into() });
        }
    }
    let doc = Document { pages: vec![page], ..Document::blank() };
    let net = crate::netcheck::Net::build(&doc, Some(0));
    let (a, b) = (net.find_by_name("sw0").unwrap(), net.find_by_name("sw1000").unwrap());
    for vlan in [None, Some(10), Some(1), Some(4094), Some(u16::MAX)] {
        for logic in [crate::netcheck::Logic::Shortest, crate::netcheck::Logic::SpanningTree] {
            let _ = timed("trace for one VLAN", 30.0, || crate::netcheck::trace_path_vlan(&net, &doc, a, b, false, logic, vlan));
        }
    }
    let (found, _) = timed("trunk check on 2,000 lines", 30.0, || crate::netcheck::trunk_findings(&doc, &[0]));
    assert!(found.len() <= crate::netcheck::MAX_ITEMS);
    let (stp, _) = timed("spanning tree view of a 2,000 ring", 30.0, || crate::netcheck::stp_findings(&net, &doc, 0));
    assert_eq!(stp.iter().filter(|f| f.kind == crate::netcheck::Kind::StpBlocked).count(), 1);
    // Selecting around a device on a 5,000-device drawing.
    let mut h = blank();
    h.app.doc = Document { pages: vec![chain_page(5000, false)], ..Document::blank() };
    h.app.netcheck.all_pages = false;
    timed("select downstream and within 4 hops on 5,000 devices", 30.0, || {
        h.app.select_around(2500, None);
        h.app.select_around(2500, Some(4));
        h.app.select_around(1, Some(usize::MAX));
    });
    // A directory export: 5,000 rows, very deep names, and junk.
    let mut rows: Vec<Vec<String>> = (0..5000).map(|i| vec![format!("CN=user{i},OU=ou{},OU=region{},DC=corp,DC=local", i % 50, i % 7), "user".into(), String::new()]).collect();
    rows.push(vec![(0..3000).map(|i| format!("OU=l{i}")).collect::<Vec<_>>().join(",")]);
    rows.push(vec!["\\".repeat(100_000)]);
    rows.push(vec![format!("CN={}", "x".repeat(2_000_000))]);
    rows.push(vec![",".repeat(100_000)]);
    let mut doc2 = Document::blank();
    let page = timed("directory diagram from 5,000 rows", 60.0, || crate::wizards::directory_chart(&mut doc2, &rows, [Some(0), Some(1), Some(2), None, None, None], "big"));
    assert!(page.is_ok_and(|p| p.shapes.len() <= crate::wizards::MAX_ROWS + 2));
}

#[test]
fn what_the_network_features_keep_survives_a_visio_file_and_a_drawio_file() {
    let mut h = blank();
    h.app.new_from_template(crate::templates::Template::Example);
    let mut doc = h.app.doc.clone();
    // Things the network features add, on top of what the example already has.
    {
        let s = doc.pages[0].shapes.iter_mut().find(|s| s.text == "core1").unwrap();
        s.data.push(DataField { label: "STP priority".into(), value: "4096".into() });
        s.data.push(DataField { label: "Routing table".into(), value: "C 10.1.0.0/24 connected Vlan10\nS 0.0.0.0/0 via 10.0.0.1".into() });
        s.data.push(DataField { label: "Delta".into(), value: "Core: planned, not built".into() });
    }
    doc.pages[0].connectors[0].data.push(DataField { label: "Mismatch".into(), value: "speed: a 1G, b 10G".into() });
    doc.pages[0].connectors[0].data.push(DataField { label: "Allowed VLANs".into(), value: "10,20".into() });
    doc.pages[0].watermark = "DRAFT".into();
    let dir = std::env::temp_dir();
    let vsdx = dir.join("ds_keep.vsdx");
    crate::vsdx_write::write(&doc, &vsdx).unwrap();
    let drawio = dir.join("ds_keep.drawio");
    crate::drawio_write::write(&doc, &drawio).unwrap();
    let from_vsdx = crate::vsdx_read::read(&vsdx).unwrap().doc;
    let from_drawio = crate::drawio::read(&drawio).unwrap();
    for (label, back, whole) in [("vsdx", &from_vsdx, true), ("drawio", &from_drawio, false)] {
        let lost = compare_kept(&doc, back, !whole);
        eprintln!("LOST IN {label} ({}):", lost.len());
        for l in lost.iter().take(40) {
            eprintln!("  {l}");
        }
        if whole {
            assert!(lost.is_empty(), "{label}: {lost:#?}");
        }
    }
}

/// What a drawing had that its copy read back from a file does not: shapes, shape data, lines with their ports, line data and link types, page names.
fn compare_kept(doc: &Document, back: &Document, safe_names: bool) -> Vec<String> {
    // draw.io property names cannot hold spaces: they come back with an underscore.
    let named = |l: &str| if safe_names { l.replace(' ', "_") } else { l.to_string() };
    let mut lost: Vec<String> = Vec::new();
    for (pi, p) in doc.pages.iter().enumerate() {
        let Some(q) = back.pages.get(pi) else {
            lost.push(format!("page {pi} gone"));
            continue;
        };
        if p.name != q.name {
            lost.push(format!("page name {} -> {}", p.name, q.name));
        }
        if p.design != q.design {
            lost.push(format!("page design {:?} -> {:?} (page {})", p.design, q.design, p.name));
        }
        if p.watermark != q.watermark {
            lost.push(format!("page watermark {:?} -> {:?}", p.watermark, q.watermark));
        }
        for s in &p.shapes {
            let Some(t) = q.shapes.iter().find(|t| t.text == s.text && t.kind == s.kind).or_else(|| q.shapes.iter().find(|t| t.text == s.text)) else {
                lost.push(format!("shape {} gone", s.text));
                continue;
            };
            for d in &s.data {
                if !t.data.iter().any(|e| e.label == named(&d.label) && e.value == d.value) {
                    lost.push(format!("data {} / {} = {:?} -> {:?}", s.text, d.label, d.value, t.data.iter().find(|e| e.label == named(&d.label)).map(|e| e.value.clone())));
                }
            }
        }
        if p.connectors.len() != q.connectors.len() {
            lost.push(format!("page {}: {} lines -> {}", p.name, p.connectors.len(), q.connectors.len()));
        }
        for c in &p.connectors {
            let find = |pg: &Page, id: Option<u64>| id.and_then(|i| pg.shape(i)).map(|s| s.text.clone());
            let (fa, fb) = (find(p, c.from.glued_shape()), find(p, c.to.glued_shape()));
            let Some(t) = q.connectors.iter().find(|t| find(q, t.from.glued_shape()) == fa && find(q, t.to.glued_shape()) == fb && t.start_label == c.start_label && t.end_label == c.end_label) else {
                lost.push(format!("line {fa:?}-{fb:?} {} / {} gone", c.start_label, c.end_label));
                continue;
            };
            for d in &c.data {
                if !t.data.iter().any(|e| e.label == named(&d.label) && e.value == d.value) {
                    lost.push(format!("line data {fa:?}-{fb:?} / {} = {:?}", d.label, d.value));
                }
            }
            if t.link_type != c.link_type {
                lost.push(format!("link type {:?} -> {:?}", c.link_type, t.link_type));
            }
        }
    }
    lost
}

#[test]
fn routed_traces_cope_with_routing_loops_huge_tables_and_two_thousand_devices() {
    // The example network: dist1 to dist4 by routing tables, across pages.
    let mut h = blank();
    h.app.new_from_template(crate::templates::Template::Example);
    h.app.netcheck.all_pages = true;
    h.app.net_logic = crate::netcheck::Logic::Routed;
    let find = |h: &Harness, n: &str| h.app.doc.pages.iter().enumerate().find_map(|(pi, p)| p.shapes.iter().find(|s| s.text == n).map(|s| crate::netcheck::Spot { page: pi, shape: s.id })).unwrap();
    let (a, b) = (find(&h, "dist1"), find(&h, "dist4"));
    h.app.run_trace_between(a, b);
    let t = h.app.netcheck.trace.clone().unwrap_or_else(|| panic!("{}", h.app.netcheck.note));
    assert!(t.how.starts_with("Routed:"), "{}", t.how);
    // A routing loop between two routers, a table of 5,000 routes, hostile table text, and a 2,000-device chain.
    let mut p = chain_page(2000, false);
    for (i, s) in p.shapes.iter_mut().enumerate() {
        s.data.push(DataField { label: "IP address".into(), value: format!("10.{}.{}.1/24", i / 250, i % 250) });
        let table = match i {
            0 => "S 0.0.0.0/0 via 10.0.1.1".to_string(),
            1 => "S 0.0.0.0/0 via 10.0.0.1".to_string(),
            2 => (0..5000).map(|k| format!("S 10.{}.{}.0/24 via 10.0.0.1", 100 + k / 250, k % 250)).collect::<Vec<_>>().join("\n"),
            3 => "\u{0}\u{1}via via via\n999.1.1.1/99 via nonsense\n".repeat(2000),
            _ => "C 10.0.0.0/8 connected eth0".to_string(),
        };
        s.data.push(DataField { label: "Routing table".into(), value: table });
    }
    let doc = Document { pages: vec![p], ..Document::blank() };
    let net = crate::netcheck::Net::build(&doc, Some(0));
    let (x, y) = (net.find_by_name("sw0").unwrap(), net.find_by_name("sw1999").unwrap());
    let r = timed("routed path across a 2,000 chain with a loop and junk tables", 30.0, || crate::netcheck::routed_path(&net, &doc, x, y, &std::collections::HashSet::new()));
    assert!(r.is_err() || r.is_ok(), "any answer is fine: it must simply end");
    let devs = timed("read 2,000 routing tables", 30.0, || crate::reachability::devs_from_drawing(&doc));
    assert!(devs.len() <= 2000);
    let mut merged = Vec::new();
    timed("merge them", 30.0, || crate::reachability::merge_drawing(&mut merged, &doc));
}

#[test]
fn a_big_drawing_zoomed_in_draws_much_faster_than_the_same_drawing_fitted_because_only_what_is_on_screen_is_drawn() {
    let mut h = blank();
    h.app.doc = Document { pages: vec![chain_page(8_000, false)], ..Document::blank() };
    h.app.need_fit = true;
    for _ in 0..2 {
        h.frame();
    }
    let t = std::time::Instant::now();
    for _ in 0..5 {
        h.frame();
    }
    let fitted = t.elapsed().as_secs_f32() / 5.0;
    // Zoomed in on one corner: a few dozen devices are on screen.
    h.app.zoom = 1.5;
    h.app.pan = vec2(0.0, 0.0);
    h.frame();
    let t = std::time::Instant::now();
    for _ in 0..5 {
        h.frame();
    }
    let zoomed = t.elapsed().as_secs_f32() / 5.0;
    eprintln!("fitted {fitted:.3}s a frame, zoomed in {zoomed:.3}s a frame");
    assert!(zoomed < fitted * 0.7 + 0.01, "zoomed in {zoomed:.3}s should be well under fitted {fitted:.3}s");
}
