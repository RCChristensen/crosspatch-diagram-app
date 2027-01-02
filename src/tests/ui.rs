// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! End-to-end tests that drive the real app with simulated mouse and keyboard input
//! (no window needed): selecting, moving, resizing, rotating, connecting, text editing,
//! undo, delete, tabs and the close prompt, plus file features. (The harness is in `harness.rs`; the long hunts are in `ui_hunts.rs`;
//! reshaping lines is in `ui_lines.rs`; the network tools are in `ui_network.rs`, which uses the example network `network_demo` below.)

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Event, Key, Modifiers, Pos2, Rect, pos2, vec2};


pub(crate) use super::harness::Harness;

// Sample drawing ids (see Document::sample): 2 = "Receive request", 4 = "Fulfills order", 5 = "End".
const REQUEST: u64 = 2;
const FULFILLS: u64 = 4;
const END: u64 = 5;

#[test]
fn click_selects_and_drag_moves_then_undo_restores() {
    let mut h = Harness::new();
    let c = h.shape(REQUEST).center;
    h.click(h.screen(c));
    assert_eq!(h.app.selection, vec![Sel::Shape(REQUEST)], "click selects");
    let from = h.screen(c);
    h.drag(from, from + vec2(120.0, 0.0));
    let moved = h.shape(REQUEST).center;
    assert!((moved.x - c.x) > 100.0 / h.app.zoom, "dragged right: {c:?} -> {moved:?}");
    assert!((moved.y - c.y).abs() < 13.0, "stays level (grid snap only)");
    h.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.shape(REQUEST).center, c, "undo puts it back");
}

#[test]
fn resize_handle_makes_shape_wider() {
    let mut h = Harness::new();
    let s = h.shape(REQUEST);
    h.click(h.screen(s.center));
    let right_mid = h.screen(s.center + vec2(s.size.x / 2.0, 0.0));
    h.drag(right_mid, right_mid + vec2(60.0, 0.0));
    let after = h.shape(REQUEST);
    assert!(after.size.x > s.size.x + 30.0, "{} -> {}", s.size.x, after.size.x);
    assert!((after.size.y - s.size.y).abs() < 0.5, "height unchanged");
}

#[test]
fn rotate_handle_turns_the_shape() {
    let mut h = Harness::new();
    let s = h.shape(REQUEST);
    h.click(h.screen(s.center));
    // The rotate handle sits just outside the top-right corner.
    let corner = h.screen(s.center + vec2(s.size.x / 2.0, -s.size.y / 2.0)) + vec2(16.0, -16.0);
    let target = h.screen(s.center) + vec2(200.0, 10.0);
    h.drag(corner, target);
    let a = h.shape(REQUEST).angle;
    assert!(a > 30.0 && a < 150.0, "rotated to about 90 degrees, got {a}");
}

#[test]
fn connect_upward_from_bottom_shape_works() {
    // The reported bug: connecting from a lower shape up to the one above it.
    let mut h = Harness::new();
    let end = h.shape(END);
    let above = h.shape(FULFILLS);
    // Select the bottom shape first (so its rotate handle is showing, as when the bug happened).
    h.click(h.screen(end.center));
    let before = h.app.cur().connectors.len();
    h.move_to(h.screen(end.center));
    h.frame();
    // Drag from the upward AutoConnect arrow (24 px above the top edge) to the shape above.
    let arrow = h.screen(pos2(end.center.x, end.bounds().min.y)) - vec2(0.0, 24.0);
    h.drag(arrow, h.screen(above.center + vec2(30.0, 0.0)));
    let page = h.app.cur();
    assert_eq!(page.connectors.len(), before + 1, "a connector was created");
    let c = page.connectors.last().unwrap();
    let ends = |e: &End| e.glued_shape();
    assert_eq!(ends(&c.from), Some(END));
    assert_eq!(ends(&c.to), Some(FULFILLS));
    assert!((end.angle - h.shape(END).angle).abs() < 0.01, "didn't rotate the shape instead");
}

#[test]
fn autoconnect_click_adds_a_connected_shape() {
    let mut h = Harness::new();
    let n_shapes = h.app.cur().shapes.len();
    let n_conns = h.app.cur().connectors.len();
    let db = h.app.cur().shapes.iter().find(|s| s.kind == ShapeKind::Database).unwrap().clone();
    h.move_to(h.screen(db.center));
    h.frame();
    let right_arrow = h.screen(pos2(db.bounds().max.x, db.center.y)) + vec2(24.0, 0.0);
    h.click(right_arrow);
    assert_eq!(h.app.cur().shapes.len(), n_shapes + 1, "new shape added");
    assert_eq!(h.app.cur().connectors.len(), n_conns + 1, "and connected");
}

/// Drag from the right-hand hover arrow of the database to a spot on open page (nothing there), with or without Shift held.
fn drag_arrow_to_open_page(shift: bool) -> (Harness, u64, Pos2, usize) {
    let mut h = Harness::new();
    let shapes_before = h.app.cur().shapes.len();
    let db = h.app.cur().shapes.iter().find(|s| s.kind == ShapeKind::Database).unwrap().clone();
    h.move_to(h.screen(db.center));
    h.frame();
    let arrow = h.screen(pos2(db.bounds().max.x, db.center.y)) + vec2(24.0, 0.0);
    let target = pos2(db.center.x + 250.0, db.center.y + 120.0);
    assert!(h.app.cur().hit_shape(target).is_none(), "the drop spot is open page");
    let mods = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
    h.held = mods;
    h.events.push(Event::ModifiersChanged(mods));
    h.drag(arrow, h.screen(target));
    h.held = Modifiers::NONE;
    h.events.push(Event::ModifiersChanged(Modifiers::NONE));
    h.frame();
    (h, db.id, target, shapes_before)
}

#[test]
fn shift_dragging_a_hover_arrow_to_open_page_drops_a_connected_copy_there() {
    let (h, db_id, target, _) = drag_arrow_to_open_page(true);
    let page = h.app.cur();
    let copy = page.shapes.iter().find(|s| s.kind == ShapeKind::Database && s.id != db_id && s.center.distance(target) < 1.0).expect("a copy of the shape sits where the drag ended");
    let c = page.connectors.last().unwrap();
    assert_eq!(c.from.glued_shape(), Some(db_id));
    assert_eq!(c.to.glued_shape(), Some(copy.id), "the new line joins the two");
    assert_eq!(h.app.selection, vec![Sel::Shape(copy.id)]);
}

#[test]
fn dragging_a_hover_arrow_to_open_page_without_shift_still_leaves_a_loose_line_end() {
    let (h, _db_id, _, shapes_before) = drag_arrow_to_open_page(false);
    assert_eq!(h.app.cur().shapes.len(), shapes_before, "no shape was added");
    let c = h.app.cur().connectors.last().unwrap();
    assert!(matches!(c.to, End::Free(_)), "the line ends in open page: {:?} (shapes {})", c.to, h.app.cur().shapes.len());
}

#[test]
fn double_click_edits_text_and_typing_replaces_label() {
    let mut h = Harness::new();
    let c = h.shape(REQUEST).center;
    h.double_click(h.screen(c));
    assert_eq!(h.app.editing, Some(Sel::Shape(REQUEST)), "double-click starts editing");
    h.frame();
    h.key(Key::A, Modifiers::COMMAND); // select all text in the editor
    h.type_text("Take call");
    // Clicking empty page commits the edit.
    h.click(h.screen(pos2(700.0, 700.0)));
    assert_eq!(h.app.editing, None);
    assert!(h.shape(REQUEST).text.contains("Take call"), "text was {:?}", h.shape(REQUEST).text);
}

#[test]
fn delete_key_removes_shape_and_frees_connectors() {
    let mut h = Harness::new();
    h.click(h.screen(h.shape(REQUEST).center));
    h.key(Key::Backspace, Modifiers::NONE);
    assert!(h.app.cur().shape(REQUEST).is_none());
    assert!(h.app.cur().connectors.iter().all(|c| !matches!(c.to, End::Point { shape: REQUEST, .. } | End::Shape { shape: REQUEST })));
}

#[test]
fn copy_paste_and_marquee_select() {
    let mut h = Harness::new();
    h.click(h.screen(h.shape(REQUEST).center));
    h.app.copy_selection();
    h.app.paste();
    assert_eq!(h.app.cur().shapes.iter().filter(|s| s.text == "Receive request").count(), 2);
    // Marquee around the top-left flowchart area selects several shapes.
    h.drag(h.screen(pos2(60.0, 80.0)), h.screen(pos2(380.0, 330.0)));
    assert!(h.app.selected_shapes().len() >= 2, "marquee selected {:?}", h.app.selection);
}

#[test]
fn tabs_new_switch_and_close_prompt() {
    let mut h = Harness::new();
    h.key(Key::N, Modifiers::COMMAND);
    assert_eq!(h.app.tabs.len(), 2);
    assert_eq!(h.app.active_tab, 1);
    assert!(h.app.cur().shapes.is_empty(), "new drawing is blank");
    h.app.add_shape(ShapeKind::Rectangle, pos2(200.0, 200.0));
    h.app.switch_tab(0);
    assert!(h.app.cur().shapes.len() > 5, "back on the sample drawing");
    h.app.switch_tab(1);
    assert_eq!(h.app.cur().shapes.len(), 1, "second tab kept its own shape");
    // Closing a tab with unsaved work asks first; Escape cancels and keeps the tab.
    h.key(Key::W, Modifiers::COMMAND);
    assert!(h.app.closing_tab.is_some(), "save prompt shown");
    h.key(Key::Escape, Modifiers::NONE);
    h.frame();
    assert!(h.app.closing_tab.is_none());
    assert_eq!(h.app.tabs.len(), 2, "cancel keeps the tab");
    // A drawing without changes closes straight away.
    h.app.switch_tab(0);
    h.app.request_close_tab(0);
    assert_eq!(h.app.tabs.len(), 1);
}

#[test]
fn find_replace_layers_and_comments() {
    let mut h = Harness::new();
    h.app.feat.find = "order".into();
    h.app.feat.replace = "request".into();
    h.app.replace_all();
    assert!(h.app.cur().shapes.iter().any(|s| s.text == "Fulfills request"));
    // Layers: hidden layer shapes can't be clicked.
    h.app.cur_mut().layers.push(Layer { id: 1, name: "Flow".into(), visible: false, locked: false });
    h.app.cur_mut().shape_mut(REQUEST).unwrap().layer = Some(1);
    h.app.selection.clear();
    h.click(h.screen(h.shape(REQUEST).center));
    assert!(!h.app.selection.contains(&Sel::Shape(REQUEST)), "hidden shape not selectable");
    // Comments: add one and click its marker.
    h.app.selection = vec![Sel::Shape(FULFILLS)];
    h.app.add_comment();
    let c = h.app.cur().comments[0].clone();
    h.app.feat.comments_open = false;
    h.frame();
    h.click(h.screen(c.pos));
    assert!(h.app.feat.comments_open, "clicking a comment marker opens comments");
}

#[test]
fn a_comment_with_nothing_selected_belongs_to_the_page_and_does_not_sit_on_a_shape() {
    let mut h = Harness::new();
    h.app.selection.clear();
    let size = h.app.cur().size();
    h.app.add_comment();
    h.app.add_comment();
    let (a, b) = (h.app.cur().comments[0].pos, h.app.cur().comments[1].pos);
    assert!(a.x > size.x / 2.0 && a.y < 100.0, "the top-right corner, not the middle of the page: {a:?}");
    assert_eq!(a.x, b.x, "the next one is in the same column");
    assert!(b.y >= a.y + 50.0, "and a row lower, so the two markers do not overlap");
    assert!(a.x + 150.0 <= size.x, "the note it becomes in a saved Visio file stays on the page");
    // With a shape selected it still goes next to that shape.
    h.app.selection = vec![Sel::Shape(FULFILLS)];
    h.app.add_comment();
    let next_to = h.app.cur().comments[2].pos;
    assert!((next_to - h.shape(FULFILLS).bounds().right_top()).length() < 20.0);
}

#[test]
fn shape_data_survives_saving() {
    let mut h = Harness::new();
    h.app.cur_mut().shape_mut(REQUEST).unwrap().data.push(DataField { label: "IP Address".into(), value: "10.1.1.1".into() });
    let path = std::env::temp_dir().join("ds_ui_data.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    h.app.open_path(path);
    assert_eq!(h.app.tabs.len(), 1, "an untouched drawing is replaced rather than kept in a new tab");
    let s = h.app.cur().shapes.iter().find(|s| s.text == "Receive request").unwrap();
    assert_eq!(s.data[0].value, "10.1.1.1");
}

/// A real vendor download for the tests that read real files: looked for in the folder named by `CROSSPATCH_TEST_FILES`, or in `local-test-files/` of the
/// project (not part of it, never committed). The tests that need one simply do nothing when it is not there.
fn local_test_file(name: &str) -> Option<std::path::PathBuf> {
    let folders = [std::env::var_os("CROSSPATCH_TEST_FILES").map(std::path::PathBuf::from), Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("local-test-files"))];
    folders.into_iter().flatten().map(|d| d.join(name)).find(|p| p.exists())
}

fn from_zip(zip_path: &std::path::Path, entry: &str) -> Vec<u8> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
    let mut buf = Vec::new();
    z.by_name(entry).unwrap().read_to_end(&mut buf).unwrap();
    buf
}

#[test]
fn zip_download_imports_as_stencils() {
    let Some(zip) = local_test_file("Switches_Catalyst_3850_051013.zip") else { return };
    let (stencils, report) = crate::stencils::import(&[zip]);
    assert_eq!(stencils.len(), 1, "{report}");
    assert!(stencils[0].items.len() >= 10, "{report}");
    assert!(stencils[0].items.iter().all(|i| !i.shape.images.is_empty()), "every Cisco shape has its picture");
}

#[test]
fn old_vsd_drawings_open() {
    let Some(zip) = local_test_file("Stencils.zip") else { return };
    for name in ["CommScope Drawing Template.vsd", "visio-ng4access.vsd"] {
        let bytes = from_zip(&zip, name);
        let v = crate::vss_convert::convert(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let shapes: usize = v.doc.pages.iter().map(|p| p.shapes.len()).sum();
        assert!(shapes > 0, "{name}: no shapes on {} page(s)", v.doc.pages.len());
        // And it can be saved as a modern Visio file.
        let out = std::env::temp_dir().join("ds_from_vsd.vsdx");
        crate::vsdx_write::write(&v.doc, &out).unwrap();
        let back = crate::vsdx_read::read(&out).unwrap().doc;
        assert_eq!(back.pages.len(), v.doc.pages.len());
    }
}

fn write_xlsx(path: &std::path::Path, rows: &[&[&str]]) {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    let mut put = |n: &str, s: String| {
        z.start_file(n, o).unwrap();
        z.write_all(s.as_bytes()).unwrap();
    };
    put("[Content_Types].xml", r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#.into());
    put("_rels/.rels", r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into());
    put("xl/workbook.xml", r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Devices" sheetId="1" r:id="rId1"/></sheets></workbook>"#.into());
    put("xl/_rels/workbook.xml.rels", r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.into());
    let mut sheet = String::from(r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#);
    for (r, row) in rows.iter().enumerate() {
        sheet.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, v) in row.iter().enumerate() {
            let col = (b'A' + c as u8) as char;
            sheet.push_str(&format!("<c r=\"{col}{}\" t=\"inlineStr\"><is><t>{v}</t></is></c>", r + 1));
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    put("xl/worksheets/sheet1.xml", sheet);
    z.finish().unwrap();
}

#[test]
fn spreadsheet_link_fills_shape_data_and_shows_it() {
    let mut h = Harness::new();
    // CSV matched by shape text.
    let csv = std::env::temp_dir().join("ds_link.csv");
    std::fs::write(&csv, "Name,Owner,IP Address\nReceive request,Sales,10.0.0.5\nOrders,DBA team,10.0.0.9\n").unwrap();
    let (hd, rows) = crate::datalink::read_table(&csv).unwrap();
    let link = DataLink { path: csv.display().to_string(), key_column: "Name".into(), match_field: String::new(), table: String::new(), add_missing: false };
    assert_eq!(h.app.apply_data_link(&link, &hd, &rows), 2);
    let s = h.shape(REQUEST);
    assert!(s.data.iter().any(|d| d.label == "IP Address" && d.value == "10.0.0.5"));
    // Excel file, refreshed through the saved link (matched on the IP field this time).
    let xlsx = std::env::temp_dir().join("ds_link.xlsx");
    write_xlsx(&xlsx, &[&["IP Address", "Rack"], &["10.0.0.5", "A1"], &["10.0.0.9", "B7"]]);
    h.app.doc.data_link = Some(DataLink { path: xlsx.display().to_string(), key_column: "IP Address".into(), match_field: "IP Address".into(), table: String::new(), add_missing: false });
    h.app.refresh_data();
    assert!(h.shape(REQUEST).data.iter().any(|d| d.label == "Rack" && d.value == "A1"), "{}", h.app.status);
    // Data graphics draw without trouble and appear in the PDF.
    h.app.cur_mut().data_graphics = vec!["Rack".into()];
    h.frame();
    h.frame();
    let pdf = std::env::temp_dir().join("ds_dg.pdf");
    crate::pdf::write(&h.app.doc, &pdf).unwrap();
    // Page streams are compressed: inflate them and look for the text.
    let bytes = std::fs::read(&pdf).unwrap();
    let mut text = String::new();
    let mut i = 0;
    while let Some(k) = bytes[i..].windows(7).position(|w| w == b"stream\n") {
        let start = i + k + 7;
        let Some(end) = bytes[start..].windows(10).position(|w| w == b"\nendstream") else { break };
        if let Ok(d) = miniz_oxide::inflate::decompress_to_vec_zlib(&bytes[start..start + end]) {
            text.push_str(&String::from_utf8_lossy(&d));
        }
        i = start + end;
    }
    assert!(text.contains("(Rack: A1)"), "data graphic text in the PDF");
}

#[test]
fn moving_a_shape_into_a_container_grows_it() {
    let mut h = Harness::new();
    let cid = h.app.add_shape(ShapeKind::Container, pos2(700.0, 650.0));
    let cb = h.shape(cid).bounds();
    let s = h.shape(REQUEST);
    // Drop the shape so its center is just inside the container's right edge.
    let target = pos2(cb.max.x - 10.0, cb.center().y);
    h.app.selection.clear();
    h.drag(h.screen(s.center), h.screen(target));
    let grown = h.shape(cid).bounds();
    assert!(grown.contains_rect(h.shape(REQUEST).bounds()), "container {grown:?} should hold {:?}", h.shape(REQUEST).bounds());
}

#[test]
fn connector_routes_around_shape_in_the_way_demo() {
    let mut doc = Document::blank();
    let add = |doc: &mut Document, x: f32, y: f32, t: &str| {
        let id = doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Process, pos2(x, y));
        s.text = t.into();
        doc.pages[0].shapes.push(s);
        id
    };
    let a = add(&mut doc, 150.0, 300.0, "Router");
    add(&mut doc, 420.0, 300.0, "In the way");
    let b = add(&mut doc, 700.0, 300.0, "Switch");
    let id = doc.alloc_id();
    doc.pages[0].connectors.push(Connector::new(id, End::Point { shape: a, idx: 1 }, End::Point { shape: b, idx: 3 }, Routing::RightAngle));
    let page = &doc.pages[0];
    let path = page.connector_path(&page.connectors[0]);
    let wall = page.shapes[1].bounds();
    assert!(!crate::routing::blocked(&path, &[wall]), "route avoids the middle shape: {path:?}");
    std::fs::write(std::env::temp_dir().join("ds_route.diagram"), serde_json::to_string(&doc).unwrap()).unwrap();
    crate::pdf::write(&doc, &std::env::temp_dir().join("ds_route.pdf")).unwrap();
}

/// A small network drawing using port labels, link types, color rules, legend and title block.
pub(crate) fn network_demo() -> Document {
    let mut doc = Document::blank();
    let dev = |doc: &mut Document, kind, x: f32, y: f32, host: &str, model: &str, status: &str| {
        let id = doc.alloc_id();
        let mut s = Shape::new(id, kind, pos2(x, y));
        s.text = host.into();
        s.data = vec![
            DataField { label: "Hostname".into(), value: host.into() },
            DataField { label: "Model".into(), value: model.into() },
            DataField { label: "Status".into(), value: status.into() },
        ];
        doc.pages[0].shapes.push(s);
        id
    };
    let core = dev(&mut doc, ShapeKind::Switch, 520.0, 160.0, "core-sw1", "C9500-48Y4C", "Up");
    let fw = dev(&mut doc, ShapeKind::Firewall, 220.0, 160.0, "edge-fw1", "FG-200F", "Up");
    let acc1 = dev(&mut doc, ShapeKind::Switch, 380.0, 420.0, "acc-sw1", "C9300-48P", "Down");
    let acc2 = dev(&mut doc, ShapeKind::Switch, 680.0, 420.0, "acc-sw2", "C9300-48P", "Up");
    let link = |doc: &mut Document, a: u64, ai: usize, b: u64, bi: usize, pa: &str, pb: &str, t: LinkType| {
        let id = doc.alloc_id();
        let mut c = Connector::new(id, End::Point { shape: a, idx: ai }, End::Point { shape: b, idx: bi }, Routing::RightAngle);
        c.start_label = pa.into();
        c.end_label = pb.into();
        c.end_arrow = ArrowHead::None;
        let (col, w, pat) = t.look();
        c.style.line = col;
        c.style.line_width = w;
        c.style.pattern = pat;
        c.link_type = Some(t);
        c.data = vec![DataField { label: "Speed".into(), value: "10G".into() }];
        doc.pages[0].connectors.push(c);
    };
    link(&mut doc, fw, 1, core, 3, "port1", "Te1/0/1", LinkType::Fiber);
    link(&mut doc, core, 2, acc1, 0, "Te1/0/10", "Te1/1/1", LinkType::Trunk);
    link(&mut doc, core, 2, acc2, 0, "Te1/0/11", "Te1/1/1", LinkType::Trunk);
    let p = &mut doc.pages[0];
    p.color_rules = vec![
        ColorRule { field: "Status".into(), equals: "Down".into(), color: eframe::egui::Color32::from_rgb(0xD9, 0x3B, 0x3B) },
        ColorRule { field: "Status".into(), equals: "Up".into(), color: eframe::egui::Color32::from_rgb(0x3B, 0xA5, 0x5C) },
    ];
    p.show_legend = true;
    p.title_block = Some(TitleBlock { title: "Branch office LAN".into(), site: "Chicago".into(), author: "Network team".into(), revision: "3".into(), date: "2026-11-03".into() });
    doc
}

#[test]
fn png_export_is_sharp_at_the_chosen_resolution() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    let (w1, h1) = crate::export::png_size(h.app.cur(), 1.0);
    h.app.png_scale = 3.0;
    let path = std::env::temp_dir().join("ds_hires.png");
    h.app.export_png_to(path.clone());
    assert!(h.app.status.starts_with("Saved"), "{}", h.app.status);
    let img = image::open(&path).unwrap().to_rgba8();
    assert_eq!((img.width(), img.height()), (w1 * 3, h1 * 3));
    // Something is actually drawn (not a blank page), and the resolution tag says 288 dpi.
    let first = *img.get_pixel(0, 0);
    assert!(img.pixels().any(|p| *p != first), "the picture is blank");
    let bytes = std::fs::read(&path).unwrap();
    let dec = png::Decoder::new(std::io::Cursor::new(&bytes));
    let reader = dec.read_info().unwrap();
    let dims = reader.info().pixel_dims.unwrap();
    assert!((dims.xppu as f32 / 39.37 - 288.0).abs() < 1.0, "{}", dims.xppu);
}

#[test]
fn copy_as_picture_crops_to_the_selection_and_pasting_adds_a_picture() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    h.app.selection.clear();
    let page = h.app.cur().size();
    let whole = h.app.picture_of_selection(1.0).unwrap();
    assert_eq!((whole.width(), whole.height()), (page.x as u32, page.y as u32));
    let id = h.app.cur().shapes[0].id;
    h.app.selection = vec![Sel::Shape(id)];
    let part = h.app.picture_of_selection(2.0).unwrap();
    assert!(part.width() < whole.width() * 2 / 2 && part.width() > 40, "{}", part.width());
    assert!(part.pixels().any(|p| p.0[3] > 0 && p.0 != [255, 255, 255, 255]), "selection picture is blank");

    // A pasted PNG becomes a picture shape sized to fit, selected, and undoable.
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(1200, 600, image::Rgba([200, 30, 30, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let before = h.app.cur().shapes.len();
    let new = h.app.insert_picture("screenshot.png", png.into_inner(), Some(pos2(300.0, 300.0))).expect("picture added");
    assert_eq!(h.app.cur().shapes.len(), before + 1);
    let s = h.app.cur().shape(new).unwrap();
    assert!((s.size.x / s.size.y - 2.0).abs() < 0.05, "keeps proportions: {:?}", s.size);
    assert!(s.size.x <= 480.5, "{:?}", s.size);
    assert_eq!(h.app.selection, vec![Sel::Shape(new)]);
    h.frame();
    h.app.do_undo();
    assert_eq!(h.app.cur().shapes.len(), before);
    assert!(h.app.insert_picture("broken.png", vec![1, 2, 3], None).is_none());
}

#[test]
fn excel_workbook_has_cable_list_inventory_and_shape_data() {
    let doc = network_demo();
    let path = std::env::temp_dir().join("ds_reports.xlsx");
    crate::xlsx::write(&path, &crate::pictureio::workbook_sheets(&doc)).unwrap();
    use calamine::Reader;
    let mut wb = calamine::open_workbook_auto(&path).unwrap();
    assert_eq!(wb.sheet_names(), vec!["Cable list", "Expected neighbors", "Inventory", "Shape data"]);
    let cable = wb.worksheet_range("Cable list").unwrap();
    let rows: Vec<Vec<String>> = cable.rows().map(|r| r.iter().map(|c| c.to_string()).collect()).collect();
    assert_eq!(rows.len(), 4, "header and three links");
    assert!(rows.iter().any(|r| r.contains(&"Te1/0/10".to_string()) && r.contains(&"Trunk".to_string())));
    let inv = wb.worksheet_range("Inventory").unwrap();
    assert!(inv.rows().any(|r| r.iter().any(|c| c == "C9300-48P")));
    let data = wb.worksheet_range("Shape data").unwrap();
    assert!(data.rows().count() >= 5, "a row per device");
}

#[test]
fn stencil_folders_show_in_the_panel_and_can_be_renamed_and_reordered() {
    let mut h = Harness::new();
    h.app.folders = crate::folders::Folders::at(std::env::temp_dir().join("ds_ui_folders.json"));
    // No folder is made for the person: the app starts with none. They make the vendor folders themselves, and stencils named by vendor are then filed into them.
    assert!(h.app.folders.folders.is_empty());
    for vendor in ["Cisco", "Palo Alto", "Fortinet", "Dell"] {
        h.app.folders.add(vendor);
    }
    h.app.custom_stencils = ["Cisco: Switches", "Cisco: Routers", "Palo Alto: Firewalls", "Palo Alto: Icons", "My icons"]
        .iter()
        .map(|n| crate::stencils::CustomStencil { name: n.to_string(), items: vec![], bundled: false })
        .collect();
    h.app.custom_open = vec![false; 5];
    h.app.show_shapes = true;
    for _ in 0..3 {
        h.frame();
    }
    // Stencils named by vendor were filed into the folders of those vendors; the stencil that is the person's own stays loose.
    let f = &h.app.folders;
    assert_eq!(f.folders.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Cisco", "Palo Alto", "Fortinet", "Dell"]);
    assert_eq!(f.folders[1].members.len(), 2);
    assert_eq!(f.folder_of("My icons"), None);

    // Make a folder, name it, and drop the loose stencil into it.
    let n = h.app.folders.add("New folder");
    h.app.folder_rename = Some((n, "Mine".into(), false));
    for _ in 0..4 {
        h.frame();
    }
    // (the rename box takes focus, then commits when it loses focus; commit directly here)
    h.app.folders.rename(n, "Mine");
    h.app.folder_rename = None;
    h.app.folders.assign("My icons", Some(n));
    // Reorder: the new folder goes to the top, and the order is kept when reloaded.
    for pos in (1..=4).rev() {
        h.app.folders.move_by(pos, -1);
    }
    h.app.folders.save();
    for _ in 0..3 {
        h.frame();
    }
    let names: Vec<&str> = h.app.folders.folders.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Mine", "Cisco", "Palo Alto", "Fortinet", "Dell"]);
    let back: crate::folders::Folders = serde_json::from_str(&std::fs::read_to_string(std::env::temp_dir().join("ds_ui_folders.json")).unwrap()).unwrap();
    assert_eq!(back.folders[0].name, "Mine");
    assert_eq!(back.folders[0].members, ["My icons"]);
}

#[test]
fn connectors_attach_anywhere_along_a_side_and_snap_to_its_middle() {
    let mut h = Harness::new();
    let end = h.shape(END);
    let target = h.shape(FULFILLS);
    let top = target.bounds().min.y;
    // With the connector tool, dragging out of the middle of a shape starts a link from it.
    h.app.tool = Tool::Connector;
    let arrow = h.screen(end.center);
    h.move_to(arrow);
    h.frame();

    // Dropped 25 px right of the top-center: sticks to exactly that spot on the side.
    let before = h.app.cur().connectors.len();
    let spot = pos2(target.center.x + 25.0, top);
    h.drag(arrow, h.screen(spot));
    let c = h.app.cur().connectors.last().unwrap().clone();
    assert_eq!(h.app.cur().connectors.len(), before + 1);
    let End::Edge { shape, fx, fy } = c.to else { panic!("expected an edge spot, got {:?}", c.to) };
    assert_eq!(shape, FULFILLS);
    assert!((fy + 0.5).abs() < 0.02, "on the top side: {fy}");
    assert!((fx * target.size.x - 25.0).abs() < 2.0, "25 px from the middle: {}", fx * target.size.x);
    let (_, (at, dir)) = { let (a, b) = h.app.cur().connector_ends(&c); (a, b) };
    assert!((at.x - spot.x).abs() < 2.0 && (at.y - top).abs() < 2.0, "{at:?} vs {spot:?}");
    assert!(dir.y < -0.9, "leaves upward: {dir:?}");

    // The end follows the shape when it moves.
    h.app.cur_mut().shape_mut(FULFILLS).unwrap().center += vec2(40.0, 0.0);
    let (_, (at2, _)) = h.app.cur().connector_ends(&c);
    assert!((at2.x - at.x - 40.0).abs() < 1.0, "{at:?} -> {at2:?}");
    h.app.cur_mut().shape_mut(FULFILLS).unwrap().center -= vec2(40.0, 0.0);

    // Close to the middle of a side it snaps into the usual center connection point.
    h.drag(arrow, h.screen(pos2(target.center.x + 4.0, top)));
    let c2 = h.app.cur().connectors.last().unwrap();
    assert!(matches!(c2.to, End::Point { shape: FULFILLS, idx: 0 }), "{:?}", c2.to);

    // Saved drawings keep the spot.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert!(back.pages[0].connectors.iter().any(|c| matches!(c.to, End::Edge { shape: FULFILLS, .. })));
    // And the Visio file still writes (the end is placed, without a glue point).
    crate::vsdx_write::write(&h.app.doc, &std::env::temp_dir().join("ds_edge.vsdx")).unwrap();
}

#[test]
fn a_shape_can_link_to_a_web_or_ssh_address_and_a_page_and_survive_a_visio_save() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    h.app.doc.pages.push(Page::new("Detail".into()));
    let id = h.app.cur().shapes[0].id;
    h.app.cur_mut().shapes[0].page_link = Some("Detail".into());
    h.app.set_link_url(id, Some("ssh://10.0.0.1".into()));
    h.frame();
    // Both badges are on the shape and each is clickable on its own.
    let view = crate::render::View { origin: h.app.canvas_rect.min + h.app.pan, zoom: h.app.zoom };
    let s = h.app.cur().shape(id).unwrap().clone();
    let corner = view.to_screen(s.bounds().right_top());
    assert_eq!(crate::pagelinks::badge_at(&h.app, &view, corner + vec2(-10.0, 10.0)), Some((id, false)));
    assert_eq!(crate::pagelinks::badge_at(&h.app, &view, corner + vec2(-30.0, 10.0)), Some((id, true)));
    // The typed address is checked before it's kept.
    h.app.start_url_edit(id);
    h.app.url_edit.as_mut().unwrap().text = "file:///etc/passwd".into();
    h.frame();
    assert!(h.app.url_edit.is_some());

    // Saved: one hyperlink row for the page and one for the address; both read back.
    let path = std::env::temp_dir().join("ds_links.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let linked = back.pages[0].shapes.iter().find(|s| s.link_url.is_some()).expect("the address comes back");
    assert_eq!((linked.link_url.as_deref(), linked.page_link.as_deref()), (Some("ssh://10.0.0.1"), Some("Detail")));

    // A single-page PDF holds just the page it was given.
    let mut one = h.app.doc.clone();
    one.pages = vec![h.app.cur().clone()];
    let pdf = std::env::temp_dir().join("ds_one_page.pdf");
    crate::pdf::write(&one, &pdf).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).to_string();
    assert!(text.contains("/Count 1"), "one page");
}

#[test]
fn the_text_tool_places_one_box_then_goes_back_to_the_pointer() {
    let mut h = Harness::new();
    let before = h.app.cur().shapes.len();
    h.app.tool = Tool::Text;
    h.click(h.screen(pos2(900.0, 700.0)));
    assert_eq!(h.app.cur().shapes.len(), before + 1, "a text box was placed");
    assert!(h.app.editing.is_some(), "and it's ready for typing");
    assert_eq!(h.app.tool, Tool::Pointer, "then it's the pointer again");
    h.type_text("Hello");
    h.key(Key::Escape, Modifiers::NONE);
    // A second click on empty page does not make another box.
    h.click(h.screen(pos2(1000.0, 400.0)));
    assert_eq!(h.app.cur().shapes.len(), before + 1);
}

#[test]
fn the_test_build_says_so_and_has_its_own_dock_picture() {
    // Tests are development builds: the name carries "Test Build" and the Dock icon has the orange band (a release build has neither).
    assert_eq!(crate::app_title(), "Crosspatch - Test Build");
    let icon = crate::dock_icon();
    let plain = eframe::icon_data::from_png_bytes(include_bytes!("../../installer/AppIcon-512.png")).unwrap();
    assert_eq!((icon.width, icon.height), (plain.width, plain.height));
    assert_ne!(icon.rgba, plain.rgba, "the test build's picture differs");
    let (w, h) = (icon.width as usize, icon.height as usize);
    let at = |img: &[u8], x: usize, y: usize| [img[(y * w + x) * 4], img[(y * w + x) * 4 + 1], img[(y * w + x) * 4 + 2]];
    assert_eq!(at(&icon.rgba, w / 2, h - 1 - h / 12), [0xF5, 0x9E, 0x0B], "orange band near the bottom");
    assert_eq!(at(&icon.rgba, w / 2, h / 4), at(&plain.rgba, w / 2, h / 4), "the top of the icon is untouched");
}

#[test]
fn dragging_a_bar_with_the_mouse_on_a_gantt_chart_reschedules_it() {
    let mut h = Harness::new();
    let rows: Vec<Vec<String>> = [["Plan", "2026-03-02", "2026-03-06", ""], ["Build", "2026-03-09", "2026-03-20", "Plan"]].iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect();
    let page = crate::wizards::gantt_with(&mut h.app.doc, &rows, [Some(0), Some(1), Some(2), None, None, None], Some(3), "plan").unwrap();
    h.app.doc.pages.push(page);
    h.app.switch_page(1);
    h.frame();
    let plan = h.app.cur().shapes.iter().find(|s| s.data.iter().any(|d| d.label == "Task" && d.value == "Plan")).unwrap().clone();
    let ppd = h.app.cur().generated.as_ref().unwrap().gantt.as_ref().unwrap().ppd;
    let from = h.screen(plan.center);
    h.app.undo.clear();
    h.drag(from, h.screen(plan.center + vec2(6.0 * ppd, 0.0)));
    let after = |h: &Harness, t: &str| {
        let b = h.app.cur().shapes.iter().find(|s| s.data.iter().any(|d| d.label == "Task" && d.value == t)).unwrap();
        (b.data.iter().find(|d| d.label == "Start").unwrap().value.clone(), b.data.iter().find(|d| d.label == "End").unwrap().value.clone())
    };
    assert_eq!(after(&h, "Plan"), ("2026-03-08".to_string(), "2026-03-12".to_string()));
    assert_eq!(after(&h, "Build").0, "2026-03-13", "Build waits for Plan and is pushed back");
    assert!(h.app.status.contains("pushed back"), "{}", h.app.status);
    // One undo takes the whole move back, dates included.
    h.app.do_undo();
    assert_eq!(after(&h, "Plan").0, "2026-03-02");
    assert_eq!(after(&h, "Build").0, "2026-03-09");
}

#[test]
fn undoing_back_to_the_saved_drawing_clears_the_unsaved_dot_and_redoing_brings_it_back() {
    let mut h = Harness::new();
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 700.0)), h.screen(pos2(1140.0, 760.0)));
    h.key(Key::Escape, Modifiers::NONE);
    // Pretend a save here: what Save does to the marks.
    h.app.dirty = false;
    h.app.saved_depth = Some(h.app.undo.len());
    h.app.saved_doc = Some(h.app.doc.clone());
    let shapes = h.app.cur().shapes.len();
    // Two changes: the dot comes on; undoing one leaves it on; undoing both clears it; redo brings it back.
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 500.0)), h.screen(pos2(1140.0, 560.0)));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.dirty, "a change turns the dot on");
    assert_eq!(h.app.cur().shapes.len(), shapes + 1);
    let steps = h.app.undo.len();
    h.app.do_undo();
    assert_eq!(h.app.cur().shapes.len(), shapes);
    assert_eq!(h.app.undo.len(), steps - 1);
    let back_at_saved = h.app.steps_from_saved() == Some(0);
    assert!(back_at_saved, "the test's change is one step");
    assert!(!h.app.dirty, "back to the saved drawing: no dot");
    h.app.do_redo();
    assert!(h.app.dirty, "redo changes it again: dot");
    h.app.do_undo();
    assert!(!h.app.dirty);
    // Even when the step count can no longer say so (a change after going back cut it off), a drawing equal to the saved copy is clean.
    h.app.saved_depth = None;
    h.app.dirty = true;
    h.app.do_redo();
    h.app.do_undo();
    assert!(!h.app.dirty, "same as the saved copy, whatever the step count");
    // A drawing that differs from the saved copy stays marked after an undo.
    h.app.do_redo();
    assert!(h.app.dirty);
    h.app.checkpoint();
    h.app.cur_mut().shapes.pop();
    h.app.do_undo();
    assert!(h.app.dirty, "it is not the saved drawing");
}

#[test]
fn a_shape_added_and_then_deleted_leaves_the_drawing_the_same_as_the_saved_one() {
    let mut h = Harness::new();
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 700.0)), h.screen(pos2(1140.0, 760.0)));
    h.key(Key::Escape, Modifiers::NONE);
    h.app.dirty = false;
    h.app.saved_depth = Some(h.app.undo.len());
    h.app.saved_doc = Some(h.app.doc.clone());
    let rest = |h: &mut Harness| {
        for _ in 0..3 {
            h.time += 0.4;
            h.frame();
        }
    };
    rest(&mut h);
    let count = h.app.cur().shapes.len();
    // Add a shape, then delete that same shape (the numbers given to new shapes have moved on, which is not a change to the drawing).
    h.app.checkpoint();
    let id = h.app.add_shape(ShapeKind::Rectangle, pos2(300.0, 300.0));
    rest(&mut h);
    assert!(h.app.dirty, "a new shape is a change");
    h.app.checkpoint();
    h.app.selection = vec![Sel::Shape(id)];
    h.app.delete_selection();
    assert_eq!(h.app.cur().shapes.len(), count);
    rest(&mut h);
    assert!(!h.app.dirty, "the drawing is back to how it was saved");
    h.app.settle_unsaved_marks();
    assert!(!h.app.any_unsaved(), "closing asks nothing");
    // The same with the mouse and the keyboard: draw a box, then delete it with the Delete key.
    h.app.tool = Tool::Shape;
    h.app.draw_kind = ShapeKind::Rectangle;
    h.drag(h.screen(pos2(300.0, 200.0)), h.screen(pos2(420.0, 260.0)));
    h.key(Key::Escape, Modifiers::NONE);
    rest(&mut h);
    assert_eq!(h.app.cur().shapes.len(), count + 1);
    assert!(h.app.dirty);
    h.app.selection = vec![Sel::Shape(h.app.cur().shapes.last().unwrap().id)];
    h.frame();
    h.key(Key::Delete, Modifiers::NONE);
    rest(&mut h);
    assert_eq!(h.app.cur().shapes.len(), count);
    assert!(!h.app.dirty && !h.app.any_unsaved(), "drawn and deleted: nothing to save");
}

#[test]
fn a_change_put_back_by_hand_clears_the_unsaved_dot_once_the_drawing_has_rested() {
    let mut h = Harness::new();
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 700.0)), h.screen(pos2(1140.0, 760.0)));
    h.key(Key::Escape, Modifiers::NONE);
    h.app.dirty = false;
    h.app.saved_depth = Some(h.app.undo.len());
    h.app.saved_doc = Some(h.app.doc.clone());
    let rest = |h: &mut Harness| {
        for _ in 0..3 {
            h.time += 0.4;
            h.frame();
        }
    };
    rest(&mut h);
    let id = h.app.cur().shapes.last().unwrap().id;
    // Bold switched on, then off again by hand: two undo steps, and the drawing is the saved one again.
    h.app.checkpoint();
    h.app.cur_mut().shape_mut(id).unwrap().style.bold = true;
    rest(&mut h);
    assert!(h.app.dirty, "bold is a real change");
    h.app.checkpoint();
    h.app.cur_mut().shape_mut(id).unwrap().style.bold = false;
    assert!(h.app.dirty, "not yet: the check waits for the drawing to rest");
    rest(&mut h);
    assert!(!h.app.dirty, "the same as the saved drawing again");
    // A different change stays marked.
    h.app.checkpoint();
    h.app.cur_mut().shape_mut(id).unwrap().style.italic = true;
    rest(&mut h);
    assert!(h.app.dirty);
    // Comparing a big drawing with its saved copy is quick (it happens once per change, after a pause).
    let mut big = crate::model::Document::blank();
    for i in 0..20_000u64 {
        big.pages[0].shapes.push(crate::model::Shape::new(1000 + i, ShapeKind::Rectangle, pos2(i as f32, 0.0)));
    }
    let copy = big.clone();
    let t = std::time::Instant::now();
    assert!(big == copy);
    assert!(t.elapsed().as_millis() < 500, "comparing 20,000 shapes took {:?}", t.elapsed());
    // A drawing that really differs (or differs by rounding) is looked at more closely, page by page: still quick at that size.
    let mut nudged = copy.clone();
    nudged.pages[0].shapes[7].center.y += 0.00002;
    let t = std::time::Instant::now();
    assert!(big.same_drawing_as(&nudged), "a rounding difference is not a change");
    let rounding = t.elapsed();
    nudged.pages[0].shapes[7].center.y += 5.0;
    assert!(!big.same_drawing_as(&nudged), "five points is a change");
    assert!(rounding.as_millis() < 2000, "looking closely at 20,000 shapes took {rounding:?}");
}

#[test]
fn closing_asks_about_changes_only_for_drawings_that_really_differ_from_their_saved_copy() {
    let mut h = Harness::new();
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 700.0)), h.screen(pos2(1140.0, 760.0)));
    h.key(Key::Escape, Modifiers::NONE);
    h.app.dirty = false;
    h.app.saved_depth = Some(h.app.undo.len());
    h.app.saved_doc = Some(h.app.doc.clone());
    let id = h.app.cur().shapes.last().unwrap().id;
    // Changed and put back by hand, and closed before the screen caught up: the mark is still on, but the drawing is the saved one.
    h.app.checkpoint();
    h.app.cur_mut().shape_mut(id).unwrap().style.bold = true;
    h.app.cur_mut().shape_mut(id).unwrap().style.bold = false;
    assert!(h.app.dirty && h.app.any_unsaved());
    h.app.settle_unsaved_marks();
    assert!(!h.app.dirty && !h.app.any_unsaved(), "nothing to save");
    // A real difference still asks.
    h.app.checkpoint();
    h.app.cur_mut().shape_mut(id).unwrap().style.bold = true;
    h.app.settle_unsaved_marks();
    assert!(h.app.dirty && h.app.any_unsaved());
    h.app.request_close_tab(0);
    assert!(h.app.closing_tab.is_some(), "the Save changes? question comes up");
    // The same for a drawing in another tab.
    h.app.closing_tab = None;
    h.app.cur_mut().shape_mut(id).unwrap().style.bold = false;
    h.app.new_tab();
    assert!(h.app.tabs[0].as_ref().unwrap().dirty, "parked as unsaved");
    h.app.settle_unsaved_marks();
    assert!(!h.app.tabs[0].as_ref().unwrap().dirty && !h.app.any_unsaved(), "the parked drawing equals its saved copy");
}

#[test]
fn unsaved_changes_show_as_a_dot_in_front_of_the_name_and_the_name_alone_is_used_in_file_names() {
    let mut h = Harness::new();
    h.app.dirty = false;
    let plain = h.app.doc_title();
    assert!(!plain.contains(SYM_DOT));
    h.app.dirty = true;
    let marked = h.app.doc_title();
    assert_eq!(marked, format!("{SYM_DOT} {plain}"), "the dot comes first, then the name");
    assert!(!marked.ends_with(SYM_DOT));
    assert_eq!(marked.trim_start_matches(SYM_DOT).trim(), plain, "stripping the dot gives the name back");
}

#[test]
fn a_drawing_marked_as_final_keeps_no_change_until_it_is_turned_off() {
    let mut h = Harness::new();
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 700.0)), h.screen(pos2(1140.0, 760.0)));
    h.key(Key::Escape, Modifiers::NONE);
    let shapes = h.app.cur().shapes.len();
    let steps = h.app.undo.len();
    h.app.toggle_final();
    h.frame();
    assert!(h.app.doc.info.marked_final);
    // Drawing another box is taken back at the end of the frame.
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 500.0)), h.screen(pos2(1140.0, 560.0)));
    assert_eq!(h.app.cur().shapes.len(), shapes, "the new box was not kept");
    assert!(h.app.status.contains("marked as final"), "{}", h.app.status);
    // Undo cannot go back past the mark either.
    h.app.do_undo();
    assert!(h.app.doc.info.marked_final);
    assert_eq!(h.app.cur().shapes.len(), shapes);
    assert!(h.app.undo.len() <= steps + 1);
    // The mark is saved with the drawing.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    assert!(json.contains("marked_final"));
    // Turned off, editing works again, and one undo takes the change back.
    h.app.toggle_final();
    h.frame();
    assert!(!h.app.doc.info.marked_final);
    h.app.tool = Tool::Text;
    h.drag(h.screen(pos2(900.0, 500.0)), h.screen(pos2(1140.0, 560.0)));
    assert_eq!(h.app.cur().shapes.len(), shapes + 1);
}

#[test]
fn the_text_tool_draws_a_box_where_it_is_dragged_and_is_ready_for_typing() {
    let mut h = Harness::new();
    let before = h.app.cur().shapes.len();
    h.app.tool = Tool::Text;
    let (a, b) = (h.screen(pos2(900.0, 700.0)), h.screen(pos2(1140.0, 760.0)));
    h.drag(a, b);
    assert_eq!(h.app.cur().shapes.len(), before + 1, "one text box");
    let s = h.app.cur().shapes.last().unwrap();
    assert_eq!(s.kind, ShapeKind::Text);
    assert!((s.size.x - 240.0).abs() < 2.0 && (s.size.y - 60.0).abs() < 2.0, "it is the size that was dragged: {:?}", s.size);
    assert!(h.app.editing.is_some(), "ready for typing");
    assert_eq!(h.app.tool, Tool::Pointer, "then it's the pointer again");
    h.type_text("Notes");
    h.key(Key::Escape, Modifiers::NONE);
    assert_eq!(h.app.cur().shapes.last().unwrap().text, "Notes");
}

#[test]
fn locked_shapes_can_not_be_moved_resized_or_edited_with_the_mouse_or_keys() {
    let mut h = Harness::new();
    let s = h.shape(REQUEST);
    h.app.set_lock(&[REQUEST], crate::shapetools::LockPart::Position, true);
    // Dragging it, and nudging it with the arrow keys, does nothing.
    let from = h.screen(s.center);
    h.drag(from, from + vec2(120.0, 40.0));
    assert_eq!(h.shape(REQUEST).center, s.center, "a locked position stays put");
    h.app.selection = vec![Sel::Shape(REQUEST)];
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(h.shape(REQUEST).center, s.center, "arrow keys don't move it either");
    h.app.set_lock(&[REQUEST], crate::shapetools::LockPart::Position, false);
    h.key(Key::ArrowRight, Modifiers::NONE);
    assert!(h.shape(REQUEST).center.x > s.center.x, "unlocked, it moves again");
    let s = h.shape(REQUEST);

    // Locked size: the resize handle doesn't resize.
    h.app.set_lock(&[REQUEST], crate::shapetools::LockPart::Size, true);
    h.click(h.screen(s.center));
    let right_mid = h.screen(s.center + vec2(s.size.x / 2.0, 0.0));
    h.drag(right_mid, right_mid + vec2(60.0, 0.0));
    assert_eq!(h.shape(REQUEST).size, s.size, "a locked size stays");

    // Locked text: double-click doesn't open the editor.
    h.app.set_lock(&[REQUEST], crate::shapetools::LockPart::Text, true);
    for _ in 0..40 {
        h.frame();
    }
    h.double_click(h.screen(h.shape(REQUEST).center));
    assert!(h.app.editing.is_none(), "locked text can't be edited");
    assert!(h.app.status.contains("locked"), "{}", h.app.status);
}

#[test]
fn format_painter_works_from_the_keyboard_on_a_whole_selection() {
    let mut h = Harness::new();
    let (a, b, c) = (REQUEST, FULFILLS, END);
    h.app.cur_mut().shape_mut(a).unwrap().style.fill = egui::Color32::from_rgb(10, 200, 10);
    h.app.selection = vec![Sel::Shape(a)];
    h.key(Key::C, Modifiers::COMMAND | Modifiers::ALT);
    assert!(h.app.brush.is_some(), "Cmd-Option-C picks up the look");
    h.app.selection = vec![Sel::Shape(b), Sel::Shape(c)];
    h.key(Key::V, Modifiers::COMMAND | Modifiers::ALT);
    for id in [b, c] {
        assert_eq!(h.shape(id).style.fill, egui::Color32::from_rgb(10, 200, 10), "Cmd-Option-V applies it to every selected shape");
    }
    assert!(h.app.brush.is_none());
    assert_eq!(h.app.cur().shapes.len(), h.app.cur().shapes.len());
    // One undo step puts both back.
    h.app.do_undo();
    assert_ne!(h.shape(b).style.fill, egui::Color32::from_rgb(10, 200, 10));
    assert_ne!(h.shape(c).style.fill, egui::Color32::from_rgb(10, 200, 10));
    // The mouse way: pick up, click the target.
    h.app.selection = vec![Sel::Shape(a)];
    h.app.pick_up_format();
    h.click(h.screen(h.shape(b).center));
    assert_eq!(h.shape(b).style.fill, egui::Color32::from_rgb(10, 200, 10));
    assert!(h.app.brush.is_none());
}

#[test]
fn gradient_fills_shadow_sizes_and_new_line_ends_draw_export_and_survive_a_visio_save() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    // A gradient, a large shadow and three new line ends.
    {
        let s = &mut h.app.cur_mut().shapes[0];
        s.style.fill2 = Some(egui::Color32::from_rgb(10, 20, 120));
        s.style.grad_vertical = false;
        s.style.shadow = true;
        s.style.shadow_size = 2;
    }
    h.app.cur_mut().connectors[0].start_arrow = ArrowHead::Diamond;
    h.app.cur_mut().connectors[0].end_arrow = ArrowHead::Dot;
    h.app.cur_mut().connectors[1].end_arrow = ArrowHead::Bar;
    h.frame();
    h.frame();
    // Drawn in the app, in SVG and in PDF.
    let svg = crate::export::page_to_svg(h.app.cur(), &h.app.doc.images);
    assert!(svg.contains("<linearGradient") && svg.contains("url(#g") && svg.contains("<circle") && svg.contains("L5,0.5"), "gradient, dot and diamond are in the SVG");
    let pdf = std::env::temp_dir().join("ds_style.pdf");
    crate::pdf::write(&h.app.doc, &pdf).unwrap();
    assert!(crate::export::render_page(h.app.cur(), &h.app.doc.images, 1.0).is_ok());
    assert_eq!(h.app.cur().shapes[0].style.shadow_offset(), 12.0);
    // The saved drawing and the Visio file both keep them.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(back.pages[0].shapes[0].style.fill2, Some(egui::Color32::from_rgb(10, 20, 120)));
    let path = std::env::temp_dir().join("ds_style.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let v = crate::vsdx_read::read(&path).unwrap().doc;
    let st = &v.pages[0].shapes[0].style;
    assert_eq!((st.fill2, st.grad_vertical, st.shadow, st.shadow_size), (Some(egui::Color32::from_rgb(10, 20, 120)), false, true, 2));
    let heads: Vec<(ArrowHead, ArrowHead)> = v.pages[0].connectors.iter().map(|c| (c.start_arrow, c.end_arrow)).collect();
    assert_eq!(heads[0], (ArrowHead::Diamond, ArrowHead::Dot));
    assert_eq!(heads[1].1, ArrowHead::Bar);
    // Older drawings without these settings still open as plain fills.
    let plain: Style = serde_json::from_str(&serde_json::to_string(&Style::default()).unwrap().replace(",\"fill2\":null", "").replace(",\"grad_vertical\":true", "").replace(",\"shadow_size\":0", "")).unwrap();
    assert!(plain.fill2.is_none() && plain.grad_vertical && plain.shadow_size == 0);
}

#[test]
fn pattern_fills_hatch_inside_the_shape_and_survive_saving() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    let mut ids = Vec::new();
    for (k, pat) in [1u8, 2, 3, 4, 5, 6, 7].into_iter().enumerate() {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Ellipse, pos2(150.0 + 160.0 * k as f32, 200.0));
        s.style.fill_pattern = pat;
        s.style.fill2 = Some(egui::Color32::from_rgb(20, 40, 120));
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    h.frame();
    // Every pattern draws lines or dots, and all of them stay inside the shape's outline.
    for id in &ids {
        let s = h.app.cur().shape(*id).unwrap();
        let (main, _) = s.outline();
        let poly: Vec<Pos2> = main.iter().map(|p| s.to_page(*p)).collect();
        let segs = crate::render::hatch(&poly, s.style.fill_pattern, 6.0);
        assert!(segs.len() > 5, "pattern {} makes marks", s.style.fill_pattern);
        let bounds = s.bounds().expand(1.5);
        assert!(segs.iter().all(|[a, b]| bounds.contains(*a) && bounds.contains(*b)), "pattern {} stays inside", s.style.fill_pattern);
    }
    let svg = crate::export::page_to_svg(h.app.cur(), &h.app.doc.images);
    assert_eq!(svg.matches("stroke-width=\"1.8\" fill=\"none\"").count(), 1, "the dots");
    crate::pdf::write(&h.app.doc, &std::env::temp_dir().join("ds_patterns.pdf")).unwrap();
    // Saved in a Visio file and in the drawing.
    let path = std::env::temp_dir().join("ds_patterns.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let pats: Vec<u8> = back.pages[0].shapes.iter().map(|s| s.style.fill_pattern).collect();
    assert_eq!(pats, vec![1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(back.pages[0].shapes[0].style.fill2, Some(egui::Color32::from_rgb(20, 40, 120)));
}

#[test]
fn shape_data_boxes_share_the_width_the_panel_has() {
    let ctx = egui::Context::default();
    let measure = |w: f32| {
        let mut out = (0.0, 0.0);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))), ..Default::default() };
        let mut full = ctx.run_ui(raw, |ui| {
            ui.allocate_ui(vec2(w, 100.0), |ui| out = crate::findlayers::data_box_widths(ui));
        });
        full.textures_delta.clear();
        out
    };
    let (narrow, medium, wide) = (measure(260.0), measure(420.0), measure(700.0));
    assert!(narrow.0 >= 48.0 && narrow.1 >= 72.0, "never too small to type in: {narrow:?}");
    assert!(medium.1 > narrow.1 + 80.0 && wide.1 > medium.1 + 150.0, "value boxes grow with the panel: {narrow:?} {medium:?} {wide:?}");
    assert!(wide.0 > narrow.0 && wide.0 + wide.1 + 36.0 <= 700.5, "and still fit inside it: {wide:?}");
    // Both kinds of data panel draw with a field in them.
    let mut h = Harness::new();
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(300.0, 300.0));
    s.data = vec![DataField { label: "Hostname".into(), value: "core-sw1.example.net".into() }];
    h.app.cur_mut().shapes.push(s);
    h.app.selection = vec![Sel::Shape(id)];
    for _ in 0..4 {
        h.frame();
    }
    assert_eq!(h.app.cur().shape(id).unwrap().data[0].value, "core-sw1.example.net");
}


#[test]
fn closing_the_window_asks_about_each_unsaved_drawing_before_anything_closes() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    // A drawing with nothing unsaved just closes.
    h.app.dirty = false;
    h.close_next = true;
    h.frame();
    assert!(!h.app.quitting && h.app.closing_tab.is_none(), "nothing to ask about");
    assert!(!h.commands.iter().any(|c| matches!(c, egui::ViewportCommand::CancelClose)), "the close goes ahead");
    // Two drawings with unsaved changes: the window does not close; the first is asked about.
    h.app.dirty = true;
    h.app.new_tab();
    h.app.dirty = true;
    h.close_next = true;
    h.frame();
    assert!(h.commands.iter().any(|c| matches!(c, egui::ViewportCommand::CancelClose)), "the close is held back");
    h.frame();
    assert!(h.app.quitting && h.app.closing_tab.is_some(), "the save question is up");
    assert!(!h.closing_window());
    // Cancel stops the whole thing and nothing is lost.
    let i = h.app.closing_tab.unwrap();
    h.app.apply_close_choice(i, 1);
    for _ in 0..3 {
        h.frame();
    }
    assert!(!h.app.quitting && h.app.closing_tab.is_none() && h.app.any_unsaved() && h.app.tabs.len() == 2);
    assert!(!h.closing_window());
    // Close again, say Don't Save to the first: the second is asked about, the window still open.
    h.close_next = true;
    h.frame();
    h.frame();
    let first = h.app.closing_tab.unwrap();
    h.app.apply_close_choice(first, 0);
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.quitting && h.app.closing_tab.is_some(), "the next unsaved drawing is asked about");
    assert!(!h.closing_window());
    // Don't Save to that one too: nothing is left to ask, so the window closes.
    let second = h.app.closing_tab.unwrap();
    h.app.apply_close_choice(second, 0);
    let mut closed = false;
    for _ in 0..4 {
        h.frame();
        closed |= h.closing_window();
    }
    assert!(closed && !h.app.quitting && !h.app.any_unsaved(), "closes once every drawing is settled");
}

#[test]
fn the_save_question_window_draws_and_a_normal_quit_clears_the_recovery_copies() {
    let dir = std::env::temp_dir().join(format!("ds_quit_recovery_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.recov.dir = Some(dir.clone());
    h.app.recov.session = "t1".into();
    h.app.dirty = true;
    h.app.autosave_now();
    assert_eq!(std::fs::read_dir(&dir).map(|r| r.count()).unwrap_or(0), 1, "unsaved work is kept safe");
    h.close_next = true;
    for _ in 0..4 {
        h.frame();
    }
    assert!(h.app.closing_tab.is_some(), "the question is showing and draws without trouble");
    assert_eq!(std::fs::read_dir(&dir).map(|r| r.count()).unwrap_or(0), 1, "still kept while the question is open");
    let i = h.app.closing_tab.unwrap();
    h.app.apply_close_choice(i, 0);
    h.close_next = true;
    for _ in 0..4 {
        h.frame();
    }
    // Don't Save means it: the recovery copy is gone and no other copy was made.
    let left: Vec<String> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_recovery_question_shows_at_start_and_recovering_opens_the_drawing() {
    let dir = std::env::temp_dir().join(format!("ds_start_recovery_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // An earlier run left an unsaved drawing behind.
    let mut old = App::with_ctx(&egui::Context::default(), None, vec![], false);
    old.doc = Document::blank();
    let id = old.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Router, egui::pos2(200.0, 200.0));
    s.text = "wan-rtr".into();
    old.cur_mut().shapes.push(s);
    old.doc_name = "Branch".into();
    old.dirty = true;
    old.recov.dir = Some(dir.clone());
    old.recov.session = "earlier".into();
    old.autosave_now();
    // The next start offers it.
    let mut h = Harness::new();
    h.app.recov.dir = Some(dir.clone());
    h.app.recov.session = "later".into();
    h.app.recov.found = crate::recovery::scan(&dir, "later");
    for _ in 0..3 {
        h.frame();
    }
    assert_eq!(h.app.recov.found.len(), 1, "the question is up and draws");
    h.app.recover_all();
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.cur().shapes.iter().any(|s| s.text == "wan-rtr") && h.app.dirty && h.app.doc_name.contains("Branch"));
    assert!(h.app.recov.found.is_empty());
}

#[test]
fn the_freehand_tool_draws_a_stroke_by_dragging_and_stays_on_until_escape() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    h.app.selection.clear();
    h.app.tool = Tool::Freehand;
    h.frame();
    // A hand-drawn S-ish stroke across the page.
    let path: Vec<Pos2> = (0..=24).map(|i| pos2(200.0 + i as f32 * 16.0, 300.0 + (i as f32 * 0.5).sin() * 60.0)).collect();
    h.move_to(h.screen(path[0]));
    h.button(true);
    for p in &path[1..] {
        h.move_to(h.screen(*p));
    }
    h.button(false);
    h.frame();
    assert_eq!(h.app.cur().shapes.len(), 1, "{}", h.app.status);
    let s = h.app.cur().shapes[0].clone();
    assert!(s.size.x > 300.0 && s.size.y > 60.0, "{:?}", s.size);
    assert_eq!(h.app.tool, Tool::Freehand, "the pencil stays in hand for the next stroke");
    assert_eq!(h.app.selection, vec![Sel::Shape(s.id)]);
    // A second stroke makes a second shape; a tap makes nothing.
    h.drag(h.screen(pos2(300.0, 500.0)), h.screen(pos2(500.0, 540.0)));
    assert_eq!(h.app.cur().shapes.len(), 2);
    h.click(h.screen(pos2(700.0, 500.0)));
    assert_eq!(h.app.cur().shapes.len(), 2);
    // Esc puts the pointer back; undo removes strokes one at a time.
    h.key(Key::Escape, Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Pointer);
    h.app.do_undo();
    assert_eq!(h.app.cur().shapes.len(), 1);
}

#[test]
fn hiding_a_category_lists_it_under_hidden_and_showing_it_again_removes_that_folder() {
    let mut h = Harness::new();
    h.app.show_shapes = true;
    for _ in 0..3 {
        h.frame();
    }
    let names: Vec<&str> = h.app.stencils.iter().map(|s| s.name).collect();
    let key = crate::folders::Folders::cat_key("Network");
    assert!(h.app.folders.visible_order(&names).contains(&key));
    h.app.folders.hide(&key);
    h.app.hidden_open = true;
    for _ in 0..3 {
        h.frame();
    }
    assert!(!h.app.folders.visible_order(&names).contains(&key) && h.app.folders.hidden == vec![key.clone()]);
    // Built-in categories are alphabetical and the folders come last, with the Hidden folder showing too.
    let shown = h.app.folders.visible_order(&names);
    let cats: Vec<&String> = shown.iter().filter(|k| k.starts_with("cat:")).collect();
    let mut sorted = cats.clone();
    sorted.sort_by_key(|k| k.to_lowercase());
    assert!(cats == sorted && cats.iter().any(|k| *k == "cat:Labeling") && cats.iter().any(|k| *k == "cat:Generic"), "{cats:?}");
    let first_folder = shown.iter().position(|k| k.starts_with("folder:")).unwrap_or(shown.len());
    assert!(shown[..first_folder].iter().all(|k| k.starts_with("cat:")) && shown[first_folder..].iter().all(|k| k.starts_with("folder:")));
    for _ in 0..3 {
        h.frame();
    }
    // Show it again: the Hidden folder is gone with it.
    h.app.folders.unhide(&key);
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.folders.hidden.is_empty() && h.app.folders.visible_order(&names).contains(&key));
    // Hiding something that no longer exists leaves nothing behind after a frame.
    h.app.folders.hide("cat:Not a category");
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.folders.hidden.is_empty(), "the Hidden folder goes away when nothing in it exists");
}

#[test]
fn big_stencil_shapes_arrive_a_sensible_size_and_the_title_boxes_fill_themselves_in() {
    use crate::stencils::{CustomStencil, MAX_DROP_SIZE, dropped_size};
    assert_eq!(dropped_size(vec2(100.0, 50.0)), vec2(100.0, 50.0));
    let big = dropped_size(vec2(2000.0, 4000.0));
    assert!(big.y <= MAX_DROP_SIZE + 0.01 && (big.x / big.y - 0.5).abs() < 0.001, "{big:?}");
    assert!(dropped_size(vec2(f32::NAN, 5.0)).x > 0.0 && dropped_size(vec2(0.0, 0.0)).x >= 6.0);
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    let mut it = crate::icons::generic_icons().items.remove(0);
    it.shape.size = vec2(3000.0, 9000.0);
    h.app.custom_stencils.push(CustomStencil { name: "Huge".into(), items: vec![it], bundled: false });
    let id = h.app.add_custom_item(h.app.custom_stencils.len() - 1, 0, pos2(300.0, 300.0)).unwrap();
    assert!(h.app.cur().shape(id).unwrap().size.y <= MAX_DROP_SIZE + 0.01);
    // The title boxes: drawn by / for, the date, the file name and the page number with the page count.
    let set = crate::icons::labeling_icons();
    let texts: Vec<String> = set.items.iter().filter(|i| i.shape.kind == ShapeKind::Rectangle).map(|i| i.shape.text.clone()).collect();
    assert!(texts.iter().any(|t| t == "Drawn for: Asaana Admin") && texts.iter().any(|t| t == "Drawn by: Your name"));
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    app.doc.pages.push(Page::new("Second".into()));
    app.doc.pages.push(Page::new("Third".into()));
    for it in set.items.iter().filter(|i| i.shape.kind == ShapeKind::Rectangle) {
        let sid = app.doc.alloc_id();
        let mut s = it.shape.clone();
        s.id = sid;
        app.doc.pages[1].shapes.push(s);
    }
    app.file = Some(std::path::PathBuf::from("/tmp/HQ network.vsdx"));
    let out = app.output_doc();
    let filled: Vec<&str> = out.pages[1].shapes.iter().map(|s| s.text.as_str()).collect();
    assert!(filled.contains(&"Page 2 of 3"), "{filled:?}");
    assert!(filled.iter().any(|t| t.starts_with("File: HQ network")), "{filled:?}");
    assert!(filled.iter().any(|t| t.starts_with("Date: 20")), "today's date: {filled:?}");
    assert!(app.doc.pages[1].shapes.iter().any(|s| s.text == "Page {page} of {pages}"), "the drawing keeps the fields");
}

#[test]
fn the_arc_tool_draws_a_quarter_ellipse_between_dragged_corners() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    h.app.selection.clear();
    h.app.tool = Tool::Arc;
    h.frame();
    h.drag(h.screen(pos2(200.0, 200.0)), h.screen(pos2(400.0, 320.0)));
    assert_eq!(h.app.cur().shapes.len(), 1, "{}", h.app.status);
    let s = h.app.cur().shapes[0].clone();
    assert!((s.size.x - 200.0).abs() < 2.0 && (s.size.y - 120.0).abs() < 2.0, "{:?}", s.size);
    assert!(s.paths[0].pts.len() > 20 && !s.paths[0].closed);
    assert_eq!(h.app.tool, Tool::Arc, "the arc tool stays in hand");
    // A straight drag makes no arc.
    h.drag(h.screen(pos2(200.0, 500.0)), h.screen(pos2(400.0, 500.0)));
    assert_eq!(h.app.cur().shapes.len(), 1);
    h.key(Key::Escape, Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Pointer);
}

#[test]
fn the_curve_tool_clicks_points_and_finishes_with_return_double_click_or_the_first_point() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    h.app.selection.clear();
    h.app.tool = Tool::Curve;
    h.frame();
    for p in [pos2(200.0, 300.0), pos2(300.0, 200.0), pos2(400.0, 300.0), pos2(500.0, 200.0)] {
        h.click(h.screen(p));
    }
    assert_eq!(h.app.curve_pts.len(), 4);
    assert!(h.app.cur().shapes.is_empty(), "nothing is drawn until it is finished");
    // Backspace takes back the last point; Return finishes.
    h.key(Key::Backspace, Modifiers::NONE);
    assert_eq!(h.app.curve_pts.len(), 3);
    h.key(Key::Enter, Modifiers::NONE);
    assert_eq!(h.app.cur().shapes.len(), 1, "{}", h.app.status);
    assert!(h.app.curve_pts.is_empty());
    assert!(!h.app.cur().shapes[0].paths[0].closed);
    // A double-click on the last point finishes without adding a duplicate point.
    h.click(h.screen(pos2(200.0, 500.0)));
    h.click(h.screen(pos2(300.0, 420.0)));
    h.time += 1.0; // (a double-click is two clicks close together in time: let the earlier clicks age)
    h.double_click(h.screen(pos2(400.0, 500.0)));
    assert_eq!(h.app.cur().shapes.len(), 2, "{}", h.app.status);
    assert!(h.app.curve_pts.is_empty());
    // Clicking back on the first point closes a loop.
    for p in [pos2(600.0, 300.0), pos2(700.0, 300.0), pos2(700.0, 400.0)] {
        h.click(h.screen(p));
    }
    h.click(h.screen(pos2(600.0, 300.0)));
    assert_eq!(h.app.cur().shapes.len(), 3, "{}", h.app.status);
    assert!(h.app.cur().shapes[2].paths[0].closed);
    // Esc throws a curve in progress away.
    h.click(h.screen(pos2(200.0, 600.0)));
    h.click(h.screen(pos2(300.0, 650.0)));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.app.curve_pts.is_empty() && h.app.cur().shapes.len() == 3 && h.app.tool == Tool::Pointer);
}

#[test]
fn option_dragging_a_connection_point_moves_it_and_lines_on_it_follow() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let id = h.app.add_shape(ShapeKind::Rectangle, pos2(400.0, 300.0));
    h.app.cur_mut().shape_mut(id).unwrap().size = vec2(200.0, 100.0);
    h.app.add_connection_point(id, pos2(400.0, 250.0));
    h.app.tool = Tool::Pointer;
    h.frame();
    let before = h.app.cur().shape(id).unwrap().custom_points[0];
    let from = h.screen(h.app.cur().shape(id).unwrap().connection_points()[4]);
    // A line attached to it.
    let other = h.app.add_shape(ShapeKind::Rectangle, pos2(400.0, 600.0));
    let pid = h.app.doc.alloc_id();
    h.app.cur_mut().connectors.push(Connector::new(pid, End::Point { shape: id, idx: 4 }, End::Shape { shape: other }, Routing::Straight));
    h.frame();
    // Option held: the drag moves the point.
    h.held = Modifiers::ALT;
    h.events.push(Event::ModifiersChanged(Modifiers::ALT));
    h.drag(from, from + vec2(60.0, 0.0) * h.app.zoom);
    h.held = Modifiers::NONE;
    h.events.push(Event::ModifiersChanged(Modifiers::NONE));
    h.frame();
    let after = h.app.cur().shape(id).unwrap().custom_points[0];
    assert!(after.x > before.x + 0.2 && (after.y - before.y).abs() < 0.01, "{before:?} -> {after:?}");
    assert_eq!(h.app.cur().connectors.len(), 1, "no new line was started");
    let ends = h.app.cur().connector_ends(h.app.cur().connector(pid).unwrap());
    let moved_to = h.app.cur().shape(id).unwrap().connection_points()[4];
    assert!(ends.0.0.distance(moved_to) < 1.0, "the attached line follows the point");
    h.app.do_undo();
    assert_eq!(h.app.cur().shape(id).unwrap().custom_points[0], before, "one Undo puts it back");
}


#[test]
fn the_shapes_tool_draws_whichever_shape_was_picked_in_the_drop_down() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.frame();
    assert_eq!(h.app.draw_kind, ShapeKind::Rectangle, "a rectangle until another is picked");
    for (i, kind) in [ShapeKind::Rectangle, ShapeKind::Hexagon, ShapeKind::Star, ShapeKind::Database, ShapeKind::ArrowRight].into_iter().enumerate() {
        h.app.draw_kind = kind;
        h.app.tool = Tool::Shape;
        let from = h.screen(pos2(100.0 + i as f32 * 200.0, 100.0));
        h.drag(from, from + vec2(120.0, 80.0));
        let drawn = h.app.cur().shapes.last().unwrap();
        assert_eq!(drawn.kind, kind);
        assert!(drawn.size.x > 40.0 && drawn.size.y > 30.0, "{kind:?} was dragged out to size: {:?}", drawn.size);
        assert_eq!(h.app.cur().shapes.len(), i + 1);
    }
    h.key(Key::Escape, Modifiers::NONE);
    assert_eq!(h.app.tool, Tool::Pointer, "Esc puts the pointer back");
    assert_eq!(h.app.draw_kind, ShapeKind::ArrowRight, "the last shape is remembered for next time");
}

#[test]
fn a_visio_file_carries_edge_glue_real_hatches_and_formatted_text() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    let (a, b, c) = (h.app.doc.alloc_id(), h.app.doc.alloc_id(), h.app.doc.alloc_id());
    let mut sa = Shape::new(a, ShapeKind::Rectangle, pos2(150.0, 150.0));
    let sb = Shape::new(b, ShapeKind::Rectangle, pos2(450.0, 150.0));
    let mut sc = Shape::new(c, ShapeKind::Rectangle, pos2(300.0, 350.0));
    // A hatched shape: blue lines over yellow.
    sa.style.fill = egui::Color32::from_rgb(255, 255, 0);
    sa.style.fill2 = Some(egui::Color32::from_rgb(0, 0, 255));
    sa.style.fill_pattern = 3;
    // A label with formatted runs, a bullet, line spacing and a chosen font.
    sc.text = "plain bold under".into();
    sc.rich = crate::richtext::runs("plain bold under", &[]).into_iter().flat_map(|(t, _)| t.chars().collect::<Vec<_>>()).enumerate().map(|(i, _)| CharStyle { bold: (6..10).contains(&i), underline: i >= 11, ..CharStyle::default() }).collect();
    sc.bullets = true;
    sc.line_spacing = 1.5;
    sc.style.font = 2;
    h.app.cur_mut().shapes.extend([sa, sb, sc]);
    // A line glued to a spot on the side of the first shape (a quarter of the way along its top), and one to a usual point.
    let mut edge = Connector::new(h.app.doc.alloc_id(), End::Edge { shape: a, fx: 0.25, fy: -0.5 }, End::Point { shape: b, idx: 3 }, Routing::Straight);
    edge.id = h.app.doc.alloc_id();
    h.app.cur_mut().connectors.push(edge);
    let path = std::env::temp_dir().join("ds_fidelity.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let xml = String::from_utf8(from_zip(&path, "visio/pages/page1.xml")).unwrap();
    // The spot is its own connection point (after the four usual ones) and the line is glued to it.
    assert!(xml.contains("<Row T=\"Connection\" IX=\"4\">"), "an extra connection point");
    assert!(xml.contains("FromCell=\"BeginX\"") && xml.contains("ToCell=\"Connections.X5\""), "the begin end is glued to it");
    assert!(xml.contains("ToCell=\"Connections.X4\""), "the end on a usual point is glued as before");
    // The hatch is Visio's own pattern: lines in the foreground, the fill behind them.
    assert!(xml.contains("<Cell N=\"FillPattern\" V=\"5\"/>"), "{}", xml.matches("FillPattern").count());
    assert!(xml.contains("<Cell N=\"FillForegnd\" V=\"#0000ff\"/>") && xml.contains("<Cell N=\"FillBkgnd\" V=\"#ffff00\"/>"));
    // Formatted runs, spacing, bullet and font.
    assert!(xml.contains("<cp IX=\"2\"/>bold") && xml.contains("<cp IX=\"4\"/>under"), "runs are marked in the text");
    assert!(xml.contains("<Cell N=\"Font\" V=\"Arial\"/>"));
    assert!(xml.contains("<Cell N=\"Style\" V=\"4\"/>") && xml.contains("<Cell N=\"Style\" V=\"1\"/>"), "underline and bold rows");
    assert!(xml.contains("<Cell N=\"SpLine\" V=\"-1.5\"/>") && xml.contains("<Cell N=\"Bullet\" V=\"1\"/>"));

    // Reopened here, everything is as it was.
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let p = &back.pages[0];
    let spot = p.connectors.iter().find_map(|c| if let End::Edge { fx, fy, .. } = c.from { Some((fx, fy)) } else { None }).expect("the edge spot comes back as an edge spot");
    assert!((spot.0 - 0.25).abs() < 0.01 && (spot.1 + 0.5).abs() < 0.01, "{spot:?}");
    let ra = p.shapes.iter().find(|s| s.style.fill_pattern == 3).expect("hatch kept");
    assert_eq!(ra.style.fill, egui::Color32::from_rgb(255, 255, 0));
    assert_eq!(ra.style.fill2, Some(egui::Color32::from_rgb(0, 0, 255)));
    let rc = p.shapes.iter().find(|s| s.text == "plain bold under").unwrap();
    assert!(rc.rich[7].bold && !rc.rich[0].bold && rc.rich[12].underline);
    assert!(rc.bullets && rc.line_spacing == 1.5 && rc.style.font == 2);
    assert!(!rc.style.bold, "the first run's look did not become the whole label's");
}

#[test]
fn new_dash_patterns_and_rounded_corners_draw_export_and_survive_saving() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    let (a, b) = (h.app.doc.alloc_id(), h.app.doc.alloc_id());
    h.app.cur_mut().shapes.push(Shape::new(a, ShapeKind::Rectangle, pos2(150.0, 150.0)));
    h.app.cur_mut().shapes.push(Shape::new(b, ShapeKind::Rectangle, pos2(450.0, 350.0)));
    let patterns = [LinePattern::LongDash, LinePattern::DashDot];
    for (i, pat) in patterns.into_iter().enumerate() {
        let mut c = Connector::new(h.app.doc.alloc_id(), End::Point { shape: a, idx: i + 1 }, End::Point { shape: b, idx: 0 }, Routing::RightAngle);
        c.style.pattern = pat;
        c.rounded = i == 0;
        h.app.cur_mut().connectors.push(c);
    }
    h.frame();
    // The picture export draws each pattern's own dashes and rounds only the line that asks for it.
    let svg = crate::export::page_to_svg(h.app.cur(), &h.app.doc.images);
    let w = 1.5_f32;
    assert!(svg.contains(&format!("stroke-dasharray=\"{} {}\"", 10.0 * w, 4.0 * w)), "long dash");
    assert!(svg.contains(&format!("stroke-dasharray=\"{} {} {} {}\"", 6.0 * w, 3.0 * w, w, 3.0 * w)), "dash-dot");
    // A Visio file and a draw.io file keep both.
    let path = std::env::temp_dir().join("ds_dashes.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let got: Vec<(LinePattern, bool)> = back.pages[0].connectors.iter().map(|c| (c.style.pattern, c.rounded)).collect();
    assert_eq!(got, vec![(LinePattern::LongDash, true), (LinePattern::DashDot, false)]);
    let dpath = std::env::temp_dir().join("ds_dashes.drawio");
    crate::drawio_write::write(&h.app.doc, &dpath).unwrap();
    let again = crate::drawio::read(&dpath).unwrap();
    let got: Vec<(LinePattern, bool)> = again.pages[0].connectors.iter().map(|c| (c.style.pattern, c.rounded)).collect();
    assert_eq!(got, vec![(LinePattern::LongDash, true), (LinePattern::DashDot, false)]);
    crate::pdf::write(&h.app.doc, &std::env::temp_dir().join("ds_dashes.pdf")).unwrap();
    // The drawing file keeps them too.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    let doc: Document = serde_json::from_str(&json).unwrap();
    assert!(doc.pages[0].connectors[0].rounded && doc.pages[0].connectors[1].style.pattern == LinePattern::DashDot);
}

/// How long the main jobs take on a big drawing. The limits are generous (they only catch something becoming unusable); the real
/// times are printed with `cargo test big_drawings -- --nocapture`.
#[test]
fn big_drawings_of_thousands_of_shapes_stay_usable() {
    use std::time::Instant;
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    let n = 5000usize;
    let mut ids = Vec::new();
    for i in 0..n {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(100.0 + (i % 100) as f32 * 120.0, 100.0 + (i / 100) as f32 * 80.0));
        s.text = format!("Box {i}");
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    for w in ids.windows(2).take(2500) {
        let c = Connector::new(h.app.doc.alloc_id(), End::Shape { shape: w[0] }, End::Shape { shape: w[1] }, Routing::Straight);
        h.app.cur_mut().connectors.push(c);
    }
    let time = |label: &str, limit: f32, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        let secs = t.elapsed().as_secs_f32();
        eprintln!("{label}: {secs:.2}s");
        assert!(secs < limit, "{label} took {secs:.1}s, more than {limit}s");
    };
    time("draw 3 frames", 30.0, &mut || {
        for _ in 0..3 {
            h.frame();
        }
    });
    let page = h.app.cur().clone();
    time("route every line", 20.0, &mut || {
        let _ = page.connector_paths();
    });
    time("picture export (SVG)", 20.0, &mut || {
        let _ = crate::export::page_to_svg(&page, &h.app.doc.images);
    });
    time("save as Visio", 30.0, &mut || {
        crate::vsdx_write::write(&h.app.doc, &std::env::temp_dir().join("ds_big.vsdx")).unwrap();
    });
    time("open the Visio file again", 30.0, &mut || {
        let back = crate::vsdx_read::read(&std::env::temp_dir().join("ds_big.vsdx")).unwrap().doc;
        assert_eq!(back.pages[0].shapes.len(), n);
    });
    time("find text in every shape", 5.0, &mut || {
        h.app.feat.find = "Box 4999".into();
        h.app.find_next();
    });
    time("select all and move", 10.0, &mut || {
        h.app.selection = h.app.cur().shapes.iter().map(|s| Sel::Shape(s.id)).collect();
        h.key(Key::ArrowRight, Modifiers::NONE);
        h.frame();
    });
}

#[test]
fn every_ribbon_tab_fits_inside_the_ribbon_card() {
    // The Design tab once had a column of five rows that ran out of the bottom of the card. The card holds 111 points under its padding.
    let mut h = Harness::new();
    for tab in [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data] {
        h.app.tab = tab;
        h.frame();
        h.frame();
        assert!(h.app.ribbon_content_h > 40.0 && h.app.ribbon_content_h <= 111.0, "{tab:?} is {} points tall, the card holds 111", h.app.ribbon_content_h);
    }
}

#[test]
fn a_ribbon_label_never_needs_a_third_row_that_the_button_would_cut_off() {
    // "Depends On Selected" wrapped into three rows and the last one ("Selected") ran out of the bottom of its highlighted button.
    let mut h = Harness::new();
    h.app.tab = Tab::Servers;
    for _ in 0..3 {
        h.frame();
    }
    let (_, r) = h.text_places.iter().find(|(t, _)| t.starts_with("Depends On Selected")).expect("the button is on the Servers tab");
    assert!(r.height() < 30.0, "the label is {:.0} points tall: two rows fit, three do not", r.height());
}

#[test]
fn the_depends_on_selected_menu_says_what_to_do_and_what_each_choice_will_do() {
    let mut h = Harness::new();
    h.app.doc = crate::servers::example_network_and_servers();
    h.app.page = 1;
    h.app.tab = Tab::Servers;
    for _ in 0..3 {
        h.frame();
    }
    let open_menu = |h: &mut Harness| {
        let at = h.text_places.iter().find(|(t, _)| t.starts_with("Depends On Selected")).map(|(_, r)| r.center()).expect("the button");
        h.click(at);
        for _ in 0..3 {
            h.frame();
        }
    };
    // Nothing selected: the menu says what to do first.
    open_menu(&mut h);
    assert!(h.last_text.contains("Select two or more shapes first"), "{}", h.last_text);
    h.key(egui::Key::Escape, egui::Modifiers::NONE);
    h.frame();
    // Three shapes selected in order: the menu names them and spells out each choice.
    let id = |h: &Harness, name: &str| h.app.cur().shapes.iter().find(|s| s.text == name).unwrap().id;
    h.app.selection = ["web01", "app01", "db01"].iter().map(|n| Sel::Shape(id(&h, n))).collect();
    h.frame();
    open_menu(&mut h);
    assert!(h.last_text.contains("Clicked in this order: web01, app01, db01"), "{}", h.last_text);
    assert!(h.last_text.contains("web01, app01 \u{2192} needs \u{2192} db01"), "{}", h.last_text);
    assert!(h.last_text.contains("web01 \u{2192} needs \u{2192} app01, db01"), "{}", h.last_text);
}

#[test]
fn every_ribbon_tab_fits_a_1440_point_window_without_scrolling() {
    // The ribbon can scroll sideways, but on an ordinary window it should not have to. (Home was the one tab that ran past the edge.)
    let mut h = Harness::new();
    for tab in [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data] {
        h.app.tab = tab;
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.ribbon_content_w <= h.app.ribbon_room_w + 1.0, "{tab:?} needs {:.0} points and the ribbon has {:.0}", h.app.ribbon_content_w, h.app.ribbon_room_w);
    }
}


#[test]
fn a_closed_side_panel_leaves_a_tab_on_the_window_edge_that_opens_it_again() {
    let mut h = Harness::new();
    h.app.show_shapes = false;
    h.app.show_format = false;
    for _ in 0..3 {
        h.frame();
    }
    // The tab on the left edge brings the Shapes panel back, the one on the right the Format panel.
    h.click(pos2(13.0, 250.0));
    h.frame();
    assert!(h.app.show_shapes && !h.app.show_format, "the left tab opens Shapes");
    h.app.show_shapes = false;
    h.frame();
    h.frame();
    h.click(pos2(1440.0 - 13.0, 250.0));
    h.frame();
    assert!(h.app.show_format && !h.app.show_shapes, "the right tab opens Format Shape");
}

#[test]
fn the_new_keyboard_shortcuts_step_through_shapes_change_the_order_and_paste_in_place() {
    use eframe::egui::{Key, Modifiers};
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    let mut ids = Vec::new();
    for (i, x) in [200.0f32, 260.0, 320.0].iter().enumerate() {
        let id = h.app.add_shape(ShapeKind::Rectangle, pos2(*x, 200.0));
        let s = h.app.cur_mut().shape_mut(id).unwrap();
        s.center = pos2(*x, 200.0);
        s.size = vec2(120.0, 60.0);
        s.text = format!("S{i}");
        ids.push(id);
    }
    h.frame();
    // Option-Tab steps through the shapes in reading order, Shift-Option-Tab goes back.
    h.app.selection.clear();
    h.key(Key::Tab, Modifiers::ALT);
    assert_eq!(h.app.selected_shapes(), vec![ids[0]]);
    h.key(Key::Tab, Modifiers::ALT);
    assert_eq!(h.app.selected_shapes(), vec![ids[1]]);
    h.key(Key::Tab, Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(h.app.selected_shapes(), vec![ids[0]]);
    // Command-] brings the first shape one step forward (past the second, which it overlaps); Command-Shift-[ sends it to the very back.
    h.key(Key::CloseBracket, Modifiers::COMMAND);
    let order = |h: &Harness| h.app.cur().shapes.iter().map(|s| s.id).collect::<Vec<u64>>();
    assert_eq!(order(&h), vec![ids[1], ids[0], ids[2]]);
    h.key(Key::CloseBracket, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(order(&h), vec![ids[1], ids[2], ids[0]], "to the front");
    h.key(Key::OpenBracket, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(order(&h), vec![ids[0], ids[1], ids[2]], "to the back");
    // Command-Shift-V pastes in place, and only once.
    h.app.copy_selection();
    let before = h.app.cur().shapes.len();
    h.key(Key::V, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(h.app.cur().shapes.len(), before + 1);
    let copy = h.app.cur().shapes.last().unwrap();
    assert_eq!(copy.center, h.app.cur().shape(ids[0]).unwrap().center, "exactly where the original is");
}



#[test]
fn undoing_a_colour_change_on_a_container_puts_the_old_colour_back() {
    let mut h = Harness::new();
    let id = h.app.doc.alloc_id();
    let mut c = Shape::new(id, ShapeKind::Container, pos2(600.0, 400.0));
    c.size = vec2(400.0, 300.0);
    let before = c.style.fill;
    h.app.cur_mut().shapes.insert(0, c);
    h.app.selection = vec![Sel::Shape(id)];
    // One change, one undo.
    h.app.style_selection(|s| s.fill = egui::Color32::from_rgb(200, 30, 30));
    assert_eq!(h.shape(id).style.fill, egui::Color32::from_rgb(200, 30, 30));
    h.app.do_undo();
    assert_eq!(h.shape(id).style.fill, before, "one undo takes the colour back");
    // A colour dragged through a picker makes many small changes in a row: one undo takes them all back.
    for g in 0..40u8 {
        h.app.style_selection_run(1.0 + g as f64 * 0.016, move |s| s.fill = egui::Color32::from_rgb(g * 5, 100, 100));
    }
    assert_ne!(h.shape(id).style.fill, before);
    h.app.do_undo();
    assert_eq!(h.shape(id).style.fill, before, "the whole drag is one step");
}

#[test]
fn closing_the_last_drawing_gives_a_fresh_drawing_1_every_time_not_a_climbing_number() {
    let mut h = Harness::new();
    assert_eq!(h.app.doc_name, "Drawing1");
    for _ in 0..3 {
        h.app.close_tab_now(0);
        assert_eq!((h.app.tabs.len(), h.app.doc_name.as_str()), (1, "Drawing1"));
    }
    // With several open, new drawings still get new numbers, and closing back down to one starts over.
    h.app.new_tab();
    h.app.new_tab();
    assert_eq!(h.app.doc_name, "Drawing3");
    h.app.close_tab_now(2);
    h.app.close_tab_now(1);
    h.app.close_tab_now(0);
    assert_eq!((h.app.tabs.len(), h.app.doc_name.as_str()), (1, "Drawing1"));
}

/// Every way of changing a drawing and then putting it back by hand must leave it the same as the saved one (so the unsaved-changes dot goes and closing asks
/// nothing). Each case is (what it does, the change, what puts it back).
#[test]
fn every_change_that_is_put_back_by_hand_leaves_the_drawing_the_same_as_the_saved_one() {
    type Step = fn(&mut crate::app::App);
    let png = {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 30, 30, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let cases: Vec<(&str, Step, Step)> = vec![
        ("add a shape, delete it", |a| { a.add_shape(ShapeKind::Rectangle, pos2(50.0, 50.0)); }, |a| { let id = a.cur().shapes.last().unwrap().id; a.selection = vec![Sel::Shape(id)]; a.delete_selection(); }),
        ("add a page, delete it", |a| a.new_page(), |a| { let i = a.doc.pages.len() - 1; a.delete_page(i); a.page = 0; }),
        ("duplicate a page, delete the copy", |a| a.duplicate_page(0), |a| { let i = a.doc.pages.len() - 1; a.delete_page(i); a.page = 0; }),
        ("group two shapes, ungroup them", |a| { let ids: Vec<u64> = a.cur().shapes.iter().take(2).map(|s| s.id).collect(); a.selection = ids.into_iter().map(Sel::Shape).collect(); a.group(); }, |a| a.ungroup()),
        ("rotate, rotate back", |a| { let id = a.cur().shapes[0].id; a.selection = vec![Sel::Shape(id)]; a.rotate_selection(30.0); }, |a| a.rotate_selection(-30.0)),
        ("bring to the front, send to the back", |a| { let id = a.cur().shapes[0].id; a.selection = vec![Sel::Shape(id)]; a.bring_to_front(true); }, |a| a.bring_to_front(false)),
        ("duplicate, delete the copy", |a| { let id = a.cur().shapes[0].id; a.selection = vec![Sel::Shape(id)]; a.duplicate(); }, |a| a.delete_selection()),
        ("copy and paste, delete the pasted", |a| { let id = a.cur().shapes[0].id; a.selection = vec![Sel::Shape(id)]; a.copy_selection(); a.paste(); }, |a| a.delete_selection()),
        ("add a comment, delete it", |a| { a.selection.clear(); a.add_comment(); }, |a| { a.cur_mut().comments.pop(); }),
        ("insert a picture, delete it", |a| { a.insert_picture("dot.png", vec![], None); }, |a| { a.delete_selection(); }),
    ];
    let mut failures = Vec::new();
    for (name, change, back) in cases {
        let mut a = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::sample();
        a.page = 0;
        let saved = a.doc.clone();
        change(&mut a);
        if name.contains("picture") {
            // (the picture case needs real bytes)
            a.doc = saved.clone();
            a.page = 0;
            a.insert_picture("dot.png", png.clone(), None);
        }
        if a.doc.same_drawing_as(&saved) {
            failures.push(format!("{name}: the change itself made no difference (the case does nothing)"));
            continue;
        }
        back(&mut a);
        if !a.doc.same_drawing_as(&saved) {
            let (p, q) = (serde_json::to_value(&a.doc).unwrap(), serde_json::to_value(&saved).unwrap());
            let what: Vec<String> = p.as_object().unwrap().keys().filter(|k| p[*k] != q[*k]).cloned().collect();
            failures.push(format!("{name}: differs in {what:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A change that makes no undo step (a checkbox, the title block) and is then put back is recognised too, for a drawing that was opened from a file.
#[test]
fn a_change_without_an_undo_step_that_is_put_back_clears_the_unsaved_dot() {
    let mut h = Harness::new();
    let dir = std::env::temp_dir().join(format!("cp_loose_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("opened.diagram");
    std::fs::write(&file, serde_json::to_string(&Document::sample()).unwrap()).unwrap();
    h.app.open_path(file.clone());
    for _ in 0..3 {
        h.time += 0.4;
        h.frame();
    }
    assert!(h.app.saved_doc.is_some() && !h.app.dirty, "an opened drawing keeps a copy of itself from the start");
    let rest = |h: &mut Harness| {
        for _ in 0..3 {
            h.time += 0.4;
            h.frame();
        }
    };
    h.app.doc.visio_effect_cells = true;
    h.app.mark_changed();
    rest(&mut h);
    assert!(h.app.dirty && h.app.any_unsaved(), "a real change");
    h.app.doc.visio_effect_cells = false;
    h.app.mark_changed();
    rest(&mut h);
    assert!(!h.app.dirty && !h.app.any_unsaved(), "put back: nothing to save");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same, done with the mouse and keyboard the way a person would: each change is made and then reversed, and the drawing has to match the saved one again.
#[test]
fn changes_made_with_the_mouse_and_keyboard_and_reversed_leave_the_drawing_the_same_as_the_saved_one() {
    fn rest(h: &mut Harness) {
        for _ in 0..3 {
            h.time += 0.4;
            h.frame();
        }
    }
    let mut failures = Vec::new();
    let names = ["move a shape and move it back", "draw a line between two shapes and delete it", "type into a shape and delete what was typed", "resize a shape and resize it back", "change the fill and change it back", "add a data field and remove it"];
    for (n, name) in names.iter().enumerate() {
        let mut h = Harness::new();
        h.app.doc = Document::sample();
        h.app.page = 0;
        h.app.dirty = false;
        h.app.saved_depth = Some(h.app.undo.len());
        h.app.saved_doc = Some(h.app.doc.clone());
        rest(&mut h);
        let saved = h.app.doc.clone();
        let shape = |h: &Harness, text: &str| h.app.cur().shapes.iter().find(|s| s.text == text).unwrap().clone();
        let (a, b) = (shape(&h, "Receive request"), shape(&h, "Fulfills order"));
        match n {
            0 => {
                // A note that is joined to nothing, with snapping and guides off: dragging a shape back by eye with them on lands where they pull it, which is a
                // real few points away from where it started (undo is the way back then).
                h.app.snap = false;
                h.app.show_guides = false;
                let note = shape(&h, "Drag shapes from\nthe left panel\nonto the page");
                h.drag(h.screen(note.center), h.screen(note.center + vec2(0.0, 150.0)));
                rest(&mut h);
                assert!(!h.app.doc.same_drawing_as(&saved), "{name}: the move did nothing");
                let now = shape(&h, "Drag shapes from\nthe left panel\nonto the page");
                h.drag(h.screen(now.center), h.screen(note.center));
            }
            1 => {
                h.app.tool = Tool::Connector;
                h.drag(h.screen(a.center), h.screen(b.center));
                h.key(Key::Escape, Modifiers::NONE);
                h.app.tool = Tool::Pointer;
                rest(&mut h);
                assert!(!h.app.doc.same_drawing_as(&saved), "{name}: the line was not drawn");
                let id = h.app.cur().connectors.last().unwrap().id;
                h.app.selection = vec![Sel::Conn(id)];
                h.frame();
                h.key(Key::Delete, Modifiers::NONE);
            }
            2 => {
                h.double_click(h.screen(a.center));
                h.type_text("zz");
                h.key(Key::Backspace, Modifiers::NONE);
                h.key(Key::Backspace, Modifiers::NONE);
                h.key(Key::Escape, Modifiers::NONE);
            }
            3 => {
                h.app.selection = vec![Sel::Shape(a.id)];
                h.frame();
                let corner = a.center + a.size / 2.0;
                h.drag(h.screen(corner), h.screen(corner + vec2(40.0, 30.0)));
                rest(&mut h);
                assert!(!h.app.doc.same_drawing_as(&saved), "{name}: the resize did nothing");
                let now = shape(&h, "Receive request");
                let corner_now = now.center + now.size / 2.0;
                h.drag(h.screen(corner_now), h.screen(corner));
            }
            4 => {
                h.app.selection = vec![Sel::Shape(a.id)];
                h.app.checkpoint();
                h.app.cur_mut().shape_mut(a.id).unwrap().style.fill = eframe::egui::Color32::from_rgb(1, 2, 3);
                rest(&mut h);
                h.app.checkpoint();
                h.app.cur_mut().shape_mut(a.id).unwrap().style.fill = a.style.fill;
            }
            _ => {
                h.app.selection = vec![Sel::Shape(a.id)];
                h.app.checkpoint();
                h.app.cur_mut().shape_mut(a.id).unwrap().data.push(DataField { label: "Owner".into(), value: "x".into() });
                rest(&mut h);
                h.app.checkpoint();
                h.app.cur_mut().shape_mut(a.id).unwrap().data.pop();
            }
        }
        h.key(Key::Escape, Modifiers::NONE);
        rest(&mut h);
        if !h.app.doc.same_drawing_as(&saved) {
            let (p, q) = (serde_json::to_value(&h.app.doc.pages[0]).unwrap(), serde_json::to_value(&saved.pages[0]).unwrap());
            let what: Vec<String> = p.as_object().unwrap().keys().filter(|k| p[*k] != q[*k]).cloned().collect();
            let detail: Vec<String> = h.app.doc.pages[0].shapes.iter().zip(saved.pages[0].shapes.iter()).filter(|(x, y)| x != y).map(|(x, y)| { let (p, q) = (serde_json::to_value(x).unwrap(), serde_json::to_value(y).unwrap()); let keys: Vec<String> = p.as_object().unwrap().keys().filter(|k| p[*k] != q[*k]).map(|k| format!("{k}: {} vs {}", p[k], q[k])).collect(); format!("{keys:?} (raw {:?} vs {:?})", x.center, y.center) }).collect();
            failures.push(format!("{name}: differs in page fields {what:?} {detail:?}"));
        } else if h.app.dirty || h.app.any_unsaved() {
            failures.push(format!("{name}: the drawing matches but the unsaved dot is still on"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
