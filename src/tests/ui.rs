//! End-to-end tests that drive the real app with simulated mouse and keyboard input
//! (no window needed): selecting, moving, resizing, rotating, connecting, text editing,
//! undo, delete, tabs and the close prompt, plus file features.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

/// All the text in a painted shape (and the shapes inside it).
fn collect_text(shape: &egui::epaint::Shape, out: &mut String) {
    match shape {
        egui::epaint::Shape::Text(t) => {
            out.push_str(t.galley.text());
            out.push('\n');
        }
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_text(s, out)),
        _ => {}
    }
}

pub(crate) struct Harness {
    /// Height of the simulated window (900 unless a test wants room).
    pub(crate) screen_h: f32,
    pub(crate) ctx: egui::Context,
    pub(crate) app: App,
    events: Vec<Event>,
    time: f64,
    pointer: Pos2,
    /// Commands the app sent to the window on the last frame.
    commands: Vec<egui::ViewportCommand>,
    /// Ask for the window to close on the next frame (the red close button).
    close_next: bool,
    /// Modifier keys held down during pointer presses (none unless a test sets them).
    held: Modifiers,
    /// Every piece of text painted on the last frame (to see what a menu shows).
    pub(crate) last_text: String,
}

impl Harness {
    pub(crate) fn new() -> Self {
        let ctx = egui::Context::default();
        let app = App::with_ctx(&ctx, None, vec![], false);
        let mut h = Harness { screen_h: 900.0, ctx, app, events: Vec::new(), time: 0.0, pointer: Pos2::ZERO, commands: Vec::new(), close_next: false, held: Modifiers::NONE, last_text: String::new() };
        for _ in 0..4 {
            h.frame();
        }
        h
    }

    pub(crate) fn frame(&mut self) {
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, self.screen_h))),
            time: Some(self.time),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        if std::mem::take(&mut self.close_next) {
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        }
        self.time += 1.0 / 60.0;
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(raw, |ui| app.draw(ui));
        // Turn the drawing into triangles as the real window does, so a drawing that the painter cannot handle fails here too (no GPU needed).
        let shapes = std::mem::take(&mut out.shapes);
        self.last_text.clear();
        for clipped in &shapes {
            collect_text(&clipped.shape, &mut self.last_text);
        }
        let _ = self.ctx.tessellate(shapes, out.pixels_per_point);
        // No GPU here: drop the texture uploads.
        out.textures_delta.clear();
        self.commands = out.viewport_output.values().flat_map(|v| v.commands.clone()).collect();
    }

    fn closing_window(&self) -> bool {
        self.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close))
    }

    /// Page point -> screen point with the app's current view.
    pub(crate) fn screen(&self, p: Pos2) -> Pos2 {
        self.app.canvas_rect.min + self.app.pan + p.to_vec2() * self.app.zoom
    }

    fn move_to(&mut self, p: Pos2) {
        self.pointer = p;
        self.events.push(Event::PointerMoved(p));
        self.frame();
    }

    fn button(&mut self, pressed: bool) {
        self.events.push(Event::PointerButton { pos: self.pointer, button: PointerButton::Primary, pressed, modifiers: self.held });
        self.frame();
    }

    pub(crate) fn click(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(true);
        self.button(false);
        self.frame();
    }

    pub(crate) fn double_click(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(true);
        self.button(false);
        self.button(true);
        self.button(false);
        self.frame();
    }

    pub(crate) fn drag(&mut self, from: Pos2, to: Pos2) {
        self.move_to(from);
        self.frame();
        self.button(true);
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            self.move_to(from + (to - from) * t);
        }
        self.button(false);
        self.frame();
        self.frame();
    }

    pub(crate) fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.events.push(Event::ModifiersChanged(modifiers));
        self.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        self.frame();
        self.events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
        self.events.push(Event::ModifiersChanged(Modifiers::NONE));
        self.frame();
    }

    fn type_text(&mut self, s: &str) {
        self.events.push(Event::Text(s.into()));
        self.frame();
    }

    fn shape(&self, id: u64) -> Shape {
        self.app.cur().shape(id).cloned().expect("shape exists")
    }
}

// Sample drawing ids (see Document::sample): 2 = "Receive request", 4 = "Fulfil order", 5 = "End".
const REQUEST: u64 = 2;
const FULFIL: u64 = 4;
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
    let above = h.shape(FULFIL);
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
    assert_eq!(ends(&c.to), Some(FULFIL));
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
    assert!(h.app.cur().shapes.iter().any(|s| s.text == "Fulfil request"));
    // Layers: hidden layer shapes can't be clicked.
    h.app.cur_mut().layers.push(Layer { id: 1, name: "Flow".into(), visible: false, locked: false });
    h.app.cur_mut().shape_mut(REQUEST).unwrap().layer = Some(1);
    h.app.selection.clear();
    h.click(h.screen(h.shape(REQUEST).center));
    assert!(!h.app.selection.contains(&Sel::Shape(REQUEST)), "hidden shape not selectable");
    // Comments: add one and click its marker.
    h.app.selection = vec![Sel::Shape(FULFIL)];
    h.app.add_comment();
    let c = h.app.cur().comments[0].clone();
    h.app.feat.comments_open = false;
    h.frame();
    h.click(h.screen(c.pos));
    assert!(h.app.feat.comments_open, "clicking a comment marker opens comments");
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

/// The vendor ZIP and old-format files supplied for the bundle.
fn bundle_file(name: &str) -> Option<std::path::PathBuf> {
    // Taken-out files are kept in removed-stencils/ until you empty it; the test just skips if they are gone.
    ["bundled-stencils", "removed-stencils"].iter().map(|d| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(d).join(name)).find(|p| p.exists())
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
    let Some(zip) = bundle_file("Switches_Catalyst_3850_051013.zip") else { return };
    let (stencils, report) = crate::stencils::import(&[zip]);
    assert_eq!(stencils.len(), 1, "{report}");
    assert!(stencils[0].items.len() >= 10, "{report}");
    assert!(stencils[0].items.iter().all(|i| !i.shape.images.is_empty()), "every Cisco shape has its picture");
}

#[test]
fn old_vsd_drawings_open() {
    let Some(zip) = bundle_file("Stencils.zip") else { return };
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
    // Drop the shape so its centre is just inside the container's right edge.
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

/// A small network drawing using port labels, link types, colour rules, legend and title block.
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
    link(&mut doc, fw, 1, core, 3, "port1", "Te1/0/1", LinkType::Fibre);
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
fn network_features_render_report_and_round_trip() {
    let doc = network_demo();
    let dir = std::env::temp_dir();
    std::fs::write(dir.join("ds_network.diagram"), serde_json::to_string(&doc).unwrap()).unwrap();
    crate::pdf::write(&doc, &dir.join("ds_network.pdf")).unwrap();
    // Cable list: both ends, ports and link data.
    let (csv, n) = crate::netdocs::cable_csv(&doc);
    assert_eq!(n, 3);
    assert!(csv.contains("\"core-sw1\",\"Te1/0/10\",\"acc-sw1\",\"Te1/1/1\",\"Trunk\""), "{csv}");
    assert!(csv.lines().next().unwrap().ends_with("\"Speed\""));
    // Inventory counts by model.
    assert!(crate::netdocs::inventory_csv(&doc).contains("\"C9300-48P\",2"));
    // Colour rule matches the Down switch.
    let p = &doc.pages[0];
    assert!(crate::netdocs::rule_color(p, &p.shapes[2]).is_some());
    // Ports, link type and link data survive a Visio round trip.
    let path = dir.join("ds_network.vsdx");
    crate::vsdx_write::write(&doc, &path).unwrap();
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let c = &back.pages[0].connectors[1];
    assert_eq!((c.start_label.as_str(), c.end_label.as_str()), ("Te1/0/10", "Te1/1/1"));
    assert_eq!(c.link_type, Some(LinkType::Trunk));
    assert_eq!(c.data[0].value, "10G");
    // And it all draws in the app.
    let mut h = Harness::new();
    h.app.doc = doc;
    h.app.need_fit = true;
    h.frame();
    h.frame();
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
    assert_eq!(wb.sheet_names(), vec!["Cable list", "Expected neighbours", "Inventory", "Shape data"]);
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
    h.app.bundled_rx = None;
    h.app.folders = crate::folders::Folders::at(std::env::temp_dir().join("ds_ui_folders.json"));
    h.app.custom_stencils = ["Cisco: Switches", "Cisco: Routers", "Palo Alto: Firewalls", "Palo Alto: Icons", "My icons"]
        .iter()
        .map(|n| crate::stencils::CustomStencil { name: n.to_string(), items: vec![], bundled: !n.starts_with("My") })
        .collect();
    h.app.custom_open = vec![false; 5];
    h.app.show_shapes = true;
    for _ in 0..3 {
        h.frame();
    }
    // First run: one folder per built-in vendor; the person's own stencil stays loose.
    let f = &h.app.folders;
    assert_eq!(f.folders.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Cisco", "Palo Alto", "Fortinet"]);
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
    for pos in (1..=3).rev() {
        h.app.folders.move_by(pos, -1);
    }
    h.app.folders.save();
    for _ in 0..3 {
        h.frame();
    }
    let names: Vec<&str> = h.app.folders.folders.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Mine", "Cisco", "Palo Alto", "Fortinet"]);
    let back: crate::folders::Folders = serde_json::from_str(&std::fs::read_to_string(std::env::temp_dir().join("ds_ui_folders.json")).unwrap()).unwrap();
    assert_eq!(back.folders[0].name, "Mine");
    assert_eq!(back.folders[0].members, ["My icons"]);
}

#[test]
fn connectors_attach_anywhere_along_a_side_and_snap_to_its_middle() {
    let mut h = Harness::new();
    let end = h.shape(END);
    let target = h.shape(FULFIL);
    let top = target.bounds().min.y;
    // With the connector tool, dragging out of the middle of a shape starts a link from it.
    h.app.tool = Tool::Connector;
    let arrow = h.screen(end.center);
    h.move_to(arrow);
    h.frame();

    // Dropped 25 px right of the top-centre: sticks to exactly that spot on the side.
    let before = h.app.cur().connectors.len();
    let spot = pos2(target.center.x + 25.0, top);
    h.drag(arrow, h.screen(spot));
    let c = h.app.cur().connectors.last().unwrap().clone();
    assert_eq!(h.app.cur().connectors.len(), before + 1);
    let End::Edge { shape, fx, fy } = c.to else { panic!("expected an edge spot, got {:?}", c.to) };
    assert_eq!(shape, FULFIL);
    assert!((fy + 0.5).abs() < 0.02, "on the top side: {fy}");
    assert!((fx * target.size.x - 25.0).abs() < 2.0, "25 px from the middle: {}", fx * target.size.x);
    let (_, (at, dir)) = { let (a, b) = h.app.cur().connector_ends(&c); (a, b) };
    assert!((at.x - spot.x).abs() < 2.0 && (at.y - top).abs() < 2.0, "{at:?} vs {spot:?}");
    assert!(dir.y < -0.9, "leaves upward: {dir:?}");

    // The end follows the shape when it moves.
    h.app.cur_mut().shape_mut(FULFIL).unwrap().center += vec2(40.0, 0.0);
    let (_, (at2, _)) = h.app.cur().connector_ends(&c);
    assert!((at2.x - at.x - 40.0).abs() < 1.0, "{at:?} -> {at2:?}");
    h.app.cur_mut().shape_mut(FULFIL).unwrap().center -= vec2(40.0, 0.0);

    // Close to the middle of a side it snaps into the usual centre connection point.
    h.drag(arrow, h.screen(pos2(target.center.x + 4.0, top)));
    let c2 = h.app.cur().connectors.last().unwrap();
    assert!(matches!(c2.to, End::Point { shape: FULFIL, idx: 0 }), "{:?}", c2.to);

    // Saved drawings keep the spot.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert!(back.pages[0].connectors.iter().any(|c| matches!(c.to, End::Edge { shape: FULFIL, .. })));
    // And the Visio file still writes (the end is placed, without a glue point).
    crate::vsdx_write::write(&h.app.doc, &std::env::temp_dir().join("ds_edge.vsdx")).unwrap();
}

#[test]
fn ip_check_and_topology_windows_draw_and_work() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    for s in h.app.doc.pages[0].shapes.iter_mut().take(2) {
        s.data.push(DataField { label: "IP address".into(), value: "10.9.9.9".into() });
    }
    h.app.run_ip_check();
    h.frame();
    h.frame();
    let issues = h.app.net.ip_issues.clone().unwrap();
    assert_eq!(issues.iter().filter(|i| i.message.contains("10.9.9.9 is used by 2")).count(), 2);
    h.app.go_to_shape(issues[0].page, issues[0].shape);
    assert_eq!(h.app.selection.len(), 1);

    h.app.net.topo.open = true;
    h.app.net.topo.text = "sw1,Gi1/0/1,sw2,Gi1/0/2\nsw1,Gi1/0/3,rtr1,Gi0/0\n".into();
    h.frame();
    h.frame();
    let found = crate::topology::parse(&h.app.net.topo.text, "");
    let page = crate::topology::build_page(&mut h.app.doc, 0, &found, Routing::RightAngle);
    h.app.page = page;
    h.frame();
    assert_eq!(h.app.doc.pages.len(), 2, "the demo page isn't empty, so the topology gets its own page");
    assert_eq!(h.app.cur().shapes.len(), 3);
}

#[test]
fn topology_window_stays_a_fixed_height_when_the_pasted_text_is_long() {
    let mut h = Harness::new();
    // A tall window, so the dialog's own height (not the screen) is what is measured.
    h.screen_h = 1400.0;
    h.app.net.topo.open = true;
    h.app.net.topo.text = "sw1,Gi1/0/1,sw2,Gi1/0/2\n".to_string();
    for _ in 0..3 {
        h.frame();
    }
    let height = |h: &Harness| {
        h.ctx
            .memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.height()).fold(0.0, f32::max))
    };
    let small = height(&h);
    // With ports and addresses to choose from, the choices stay folded under "Options" so the window stays compact.
    h.app.net.topo.text = "sw1,Gi1/0/1,sw2,Gi1/0/2\n".to_string();
    h.app.net.topo.text = "-----\nDevice ID: sw2\nIP address: 10.0.0.2\nPlatform: cisco WS-C3850-24P,  Capabilities: Switch\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi1/0/2\n".to_string();
    for _ in 0..3 {
        h.frame();
    }
    let with_options = height(&h);
    assert!(with_options < small + 60.0, "the options are folded away, not shown in front: {small} -> {with_options}");
    let small = with_options;
    h.app.net.topo.text += &"some other line of text\n".repeat(400);
    for _ in 0..3 {
        h.frame();
    }
    let big = height(&h);
    assert!(small > 100.0, "window was found: {small}");
    assert!((big - small).abs() < 2.0, "the window doesn't grow with the pasted text (the text box scrolls): {small} -> {big}");
}

#[test]
fn port_names_are_drawn_above_every_line() {
    let mut doc = network_demo();
    // (The legend is drawn last and has lines of its own.)
    doc.pages[0].show_legend = false;
    doc.pages[0].title_block = None;
    let svg = crate::export::page_to_svg(&doc.pages[0], &doc.images);
    let last_line = svg.rfind("<polyline").expect("lines are drawn");
    for port in ["Te1/0/10", "Te1/1/1", "port1"] {
        let at = svg.find(port).unwrap_or_else(|| panic!("{port} is drawn"));
        assert!(at > last_line, "{port} is drawn after the last line, so no line covers it");
    }
}

#[test]
fn double_clicking_an_address_under_a_device_edits_it() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    h.app.cur_mut().data_graphics = vec!["Model".into()];
    h.app.need_fit = true;
    h.frame();
    h.frame();
    let shape = h.app.cur().shapes[0].clone();
    let (at, w) = crate::datalink::data_anchor(&shape);
    let spot = h.screen(pos2(at.x + w / 2.0, at.y + 6.0));
    h.double_click(spot);
    let edit = h.app.data_edit.clone().expect("the editor opened on the line that was clicked");
    assert_eq!((edit.shape, edit.label.as_str()), (shape.id, "Model"));
    assert_eq!(edit.text, "C9500-48Y4C");
    h.frame();
    h.frame();
    // Type a different address and keep it: the value changes, in one undo step.
    h.app.data_edit.as_mut().unwrap().text = "10.9.9.9".into();
    h.app.commit_data_edit();
    let value = |h: &Harness| h.app.cur().shapes[0].data.iter().find(|d| d.label == "Model").unwrap().value.clone();
    assert_eq!(value(&h), "10.9.9.9");
    h.app.do_undo();
    assert_eq!(value(&h), "C9500-48Y4C");
    // Cancelling (Esc) leaves it alone.
    for _ in 0..40 {
        h.frame();
    }
    h.double_click(spot);
    assert!(h.app.data_edit.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    h.frame();
    assert!(h.app.data_edit.is_none());
    assert_eq!(value(&h), "C9500-48Y4C");
}

#[test]
fn an_address_entered_on_one_stack_member_is_entered_on_all_of_them() {
    use crate::vsdx_read::StencilItem;
    let text = "core1#show cdp neighbors detail
-------------------------
Device ID: DEMO-Core
IP address: 10.1.0.1
Platform: cisco C9606R,  Capabilities: Router Switch IGMP
Interface: TwentyFiveGigE1/0/46,  Port ID (outgoing port): FiftyGigE2/5/0/10
-------------------------
Device ID: DEMO-Core
IP address: 10.1.0.1
Platform: cisco C9606R,  Capabilities: Router Switch IGMP
Interface: TwentyFiveGigE2/0/46,  Port ID (outgoing port): FiftyGigE1/5/0/10
";
    let t = crate::topology::parse(text, "");
    let art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    let item = StencilItem { name: "x".into(), shape: art, images: Default::default() };
    let picks: Vec<Option<StencilItem>> = t.devices.iter().map(|_| Some(item.clone())).collect();
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    // Stencils give separate member boxes (four numbers in the interface); the root is split too when asked.
    crate::topology::build_page_opts(&mut h.app.doc, 0, &t, Routing::RightAngle, &picks, crate::topology::Include { stack: true, ..Default::default() });
    let ip = |h: &Harness, name: &str| -> String {
        let s = h.app.cur().shapes.iter().find(|s| s.text == name).unwrap_or_else(|| panic!("{name}"));
        s.data.iter().find(|d| d.label == "IP address").map(|d| d.value.clone()).unwrap_or_default()
    };
    let id = |h: &Harness, name: &str| h.app.cur().shapes.iter().find(|s| s.text == name).unwrap().id;
    assert_eq!((ip(&h, "DEMO-Core (1)"), ip(&h, "DEMO-Core (2)")), ("10.1.0.1".into(), "10.1.0.1".into()));
    h.app.start_data_edit(id(&h, "DEMO-Core (1)"), "IP address");
    h.app.data_edit.as_mut().unwrap().text = "10.9.9.9".into();
    h.app.commit_data_edit();
    assert_eq!((ip(&h, "DEMO-Core (1)"), ip(&h, "DEMO-Core (2)")), ("10.9.9.9".into(), "10.9.9.9".into()), "both members changed");
    // Each box keeps its own name.
    assert!(h.app.cur().shapes.iter().any(|s| s.text == "DEMO-Core (2)"));
    // One undo puts both back.
    h.app.do_undo();
    assert_eq!((ip(&h, "DEMO-Core (1)"), ip(&h, "DEMO-Core (2)")), ("10.1.0.1".into(), "10.1.0.1".into()));
}

#[test]
fn right_clicking_a_switch_can_turn_it_into_a_stack_of_any_size() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    let sw = h.app.cur().shapes[2].clone();
    let before = h.app.cur().shapes.len();
    // A plain switch: gets an outline and a small note, grouped with it.
    h.app.make_stack(sw.id, 6);
    let p = h.app.cur();
    assert_eq!(p.shapes.len(), before + 2);
    let note = p.shapes.iter().find(|s| s.text == "6x").expect("the 6x note");
    assert_eq!(p.shapes.iter().filter(|s| s.group == note.group).count(), 3, "outline, switch and note are one object");
    h.frame();
    h.app.do_undo();
    assert_eq!(h.app.cur().shapes.len(), before);

    // A stencil picture: six pictures, one under the other, grouped; the name goes under the bottom one.
    let mut pic = Shape::new(h.app.doc.alloc_id(), ShapeKind::Custom, pos2(300.0, 300.0));
    pic.size = vec2(80.0, 30.0);
    pic.text = "edge-sw".into();
    pic.data = vec![DataField { label: "Hostname".into(), value: "edge-sw".into() }, DataField { label: "IP address".into(), value: "10.0.0.5".into() }];
    let pid = pic.id;
    h.app.cur_mut().shapes.push(pic);
    h.app.make_stack(pid, 6);
    let members: Vec<Shape> = h.app.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Stack" && d.value == "edge-sw")).cloned().collect();
    assert_eq!(members.len(), 6);
    assert!(members.iter().all(|s| s.group == members[0].group && s.group.is_some()));
    let mut ys: Vec<i32> = members.iter().map(|s| s.center.y as i32).collect();
    ys.sort();
    ys.dedup();
    assert_eq!(ys.len(), 6, "stacked one under the other");
    assert_eq!(members.iter().filter(|s| !s.text.is_empty()).count(), 1, "one name, under the bottom picture");
    // And an address changed on one is changed on all six.
    h.app.start_data_edit(members[0].id, "IP address");
    h.app.data_edit.as_mut().unwrap().text = "10.0.0.99".into();
    h.app.commit_data_edit();
    let ips: Vec<String> = h.app.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Stack")).map(|s| s.data.iter().find(|d| d.label == "IP address").unwrap().value.clone()).collect();
    assert_eq!(ips, vec!["10.0.0.99"; 6]);
}

#[test]
fn the_neighbors_dialog_shows_every_setting_without_scrolling_on_a_normal_window() {
    let text = "DEMOLAND-Core#show cdp neighbors detail
-------------------------
Device ID: SITE-A
IP address: 10.1.0.2
Platform: cisco C9300X-48HX,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE1/0/1,  Port ID (outgoing port): TwentyFiveGigE1/1/7
-------------------------
Device ID: SITE-A
IP address: 10.1.0.2
Platform: cisco C9300X-48HX,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE2/0/1,  Port ID (outgoing port): TwentyFiveGigE2/1/8
";
    let mut h = Harness::new();
    h.app.net.topo.open = true;
    h.app.net.topo.text = text.into();
    // Everything that can appear at once: stencil question, root model box with a "didn't match" notice, all options.
    h.app.net.topo.use_stencils = true;
    h.app.net.topo.root_model = "C9606X".into();
    h.app.custom_stencils = vec![crate::stencils::CustomStencil { name: "Cisco: Cores".into(), items: vec![], bundled: true }];
    let height_at = |h: &mut Harness, screen_h: f32| -> f32 {
        let mut last = 0.0;
        for _ in 0..4 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, screen_h))),
                time: Some(h.time),
                focused: true,
                ..Default::default()
            };
            h.time += 1.0 / 60.0;
            let app = &mut h.app;
            let mut out = h.ctx.run_ui(raw, |ui| app.draw(ui));
            out.textures_delta.clear();
            last = h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.height()).fold(0.0, f32::max));
        }
        last
    };
    let normal = height_at(&mut h, 900.0);
    let tall = height_at(&mut h, 2000.0);
    assert!(tall > 300.0, "the dialog is showing: {tall}");
    assert!((normal - tall).abs() < 2.0, "on a 900-tall window the dialog is as tall as it needs to be ({normal} vs {tall}), so nothing needs scrolling");
}

#[test]
fn a_device_opens_its_own_page_and_that_page_leads_back() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    h.app.doc.pages[0].name = "Top level".into();
    let dist = h.app.cur().shapes[0].clone();
    let before = h.app.doc.pages.len();
    h.app.new_page_for_shape(dist.id);
    // A new page named after the device, with a way back; the device links to it.
    assert_eq!(h.app.doc.pages.len(), before + 1);
    assert_eq!(h.app.page, before, "you land on the new page");
    assert_eq!(h.app.cur().name, "core-sw1");
    let back = h.app.cur().shapes.iter().find(|s| s.page_link.as_deref() == Some("Top level")).expect("a Back button").clone();
    assert!(back.text.contains("Back to Top level"));
    assert_eq!(h.app.doc.pages[0].shape(dist.id).unwrap().page_link.as_deref(), Some("core-sw1"));
    h.frame();
    h.frame();

    // Double-click the Back button: the top-level diagram. Double-click the device: its page again.
    let at = h.screen(back.center);
    h.double_click(at);
    assert_eq!(h.app.page, 0, "the Back button returns to the top level");
    assert!(h.app.editing.is_none(), "it opened the page instead of editing the text");
    for _ in 0..40 {
        h.frame();
    }
    let spot = h.screen(dist.center);
    h.double_click(spot);
    assert_eq!(h.app.doc.pages[h.app.page].name, "core-sw1", "double-clicking the device opens its page");
    // The badge on a linked shape also opens the page (one click).
    h.app.switch_page(0);
    for _ in 0..40 {
        h.frame();
    }
    let corner = h.screen(h.app.cur().shape(dist.id).unwrap().bounds().right_top()) + vec2(-10.0, 10.0);
    h.click(corner);
    assert_eq!(h.app.doc.pages[h.app.page].name, "core-sw1", "the arrow badge opens it too");

    // Linking to an existing page adds one Back button there, however many times it's linked.
    h.app.switch_page(0);
    h.app.doc.pages.push(Page::new("Branch".into()));
    let other = h.app.cur().shapes[1].id;
    h.app.link_shape_to_page(other, h.app.doc.pages.len() - 1);
    h.app.link_shape_to_page(other, h.app.doc.pages.len() - 1);
    let branch = h.app.doc.pages.last().unwrap();
    assert_eq!(branch.shapes.iter().filter(|s| s.page_link.as_deref() == Some("Top level")).count(), 1);

    // Renaming a page keeps every link and Back button pointing at it.
    h.app.rename_page(1, "Distribution A");
    assert_eq!(h.app.doc.pages[0].shape(dist.id).unwrap().page_link.as_deref(), Some("Distribution A"));
    assert!(h.app.doc.pages[1].shapes.iter().any(|s| s.page_link.as_deref() == Some("Top level")));
    h.app.rename_page(0, "Core and distribution");
    assert!(h.app.doc.pages[1].shapes.iter().any(|s| s.text == "\u{2190} Back to Core and distribution"));

    // Saved as a Visio file: ordinary page hyperlinks that pass the file check and read back.
    let path = std::env::temp_dir().join("ds_pagelinks.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back_in = crate::vsdx_read::read(&path).unwrap().doc;
    assert_eq!(back_in.pages[0].shape(dist.id).map(|s| s.page_link.clone()).unwrap_or(None).as_deref().or(back_in.pages[0].shapes.iter().find_map(|s| s.page_link.as_deref().filter(|l| *l == "Distribution A"))), Some("Distribution A"));
    assert!(back_in.pages[1].shapes.iter().any(|s| s.page_link.as_deref() == Some("Core and distribution")), "the Back button survives");
    // A link to a page that isn't in the file is dropped, and the check notices a broken one.
    let mut broken = h.app.doc.clone();
    broken.pages[0].shapes[0].page_link = Some("No such page".into());
    let bad = std::env::temp_dir().join("ds_pagelinks_bad.vsdx");
    crate::vsdx_write::write(&broken, &bad).unwrap();
    assert!(crate::vsdx_check::validate(&bad).iter().any(|p| p.contains("doesn't exist")));
    assert!(crate::vsdx_read::read(&bad).unwrap().doc.pages[0].shapes.iter().all(|s| s.page_link.as_deref() != Some("No such page")));

    // Deleting a page drops the links to it.
    h.app.delete_page(1);
    assert!(h.app.doc.pages[0].shapes.iter().all(|s| s.page_link.as_deref() != Some("Distribution A")));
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
    let (a, b, c) = (REQUEST, FULFIL, END);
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
fn a_stack_lists_its_address_once_under_the_last_box_and_is_not_a_duplicate() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    // Three boxes stacked one on top of the other: same device, same address.
    let mut ids = Vec::new();
    for k in 0..3 {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(300.0, 200.0 + 50.0 * k as f32));
        s.text = if k == 2 { "dist-stack".into() } else { String::new() };
        s.data = vec![DataField { label: "Hostname".into(), value: "dist-stack".into() }, DataField { label: "IP address".into(), value: "10.0.0.9".into() }, DataField { label: "Stack".into(), value: "dist-stack".into() }];
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    h.app.cur_mut().data_graphics = vec!["IP address".into()];
    let page = h.app.cur();
    let shown: Vec<bool> = ids.iter().map(|id| !crate::datalink::data_lines(page, page.shape(*id).unwrap()).is_empty()).collect();
    assert_eq!(shown, vec![false, false, true], "only the last (lowest) box shows the address");
    // Side by side: listed once too, under the last (rightmost) one.
    let mut side = Document::blank();
    for k in 0..2 {
        let id = side.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(200.0 + 150.0 * k as f32, 200.0));
        s.data = vec![DataField { label: "IP address".into(), value: "10.0.0.5".into() }, DataField { label: "Stack".into(), value: "core".into() }];
        side.pages[0].shapes.push(s);
    }
    side.pages[0].data_graphics = vec!["IP address".into()];
    let shown: Vec<bool> = side.pages[0].shapes.iter().map(|s| !crate::datalink::data_lines(&side.pages[0], s).is_empty()).collect();
    assert_eq!(shown, vec![false, true]);
    // The IP check doesn't call a stack sharing its address a duplicate; two different devices still are.
    h.app.run_ip_check();
    assert!(h.app.net.ip_issues.clone().unwrap().iter().all(|i| !i.message.contains("is used by")), "{:?}", h.app.net.ip_issues);
    let other = h.app.doc.alloc_id();
    let mut s = Shape::new(other, ShapeKind::Switch, pos2(600.0, 200.0));
    s.data = vec![DataField { label: "IP address".into(), value: "10.0.0.9".into() }];
    h.app.cur_mut().shapes.push(s);
    h.app.run_ip_check();
    assert!(h.app.net.ip_issues.clone().unwrap().iter().any(|i| i.message.contains("10.0.0.9 is used by 2")));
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
fn topology_window_reads_pasted_running_configs_and_keeps_its_fixed_text_box() {
    let mut h = Harness::new();
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = "hostname sw1\nvlan 10\ninterface Gi1/0/1\n description to sw2 Gi1/0/2\n switchport mode trunk\n switchport trunk allowed vlan 10\n ip address 10.0.0.1 255.255.255.0\nend\nhostname sw2\ninterface Gi1/0/2\n description to sw1 Gi1/0/1\n switchport mode trunk\nend\n".to_string();
    for _ in 0..3 {
        h.frame();
    }
    let height = |h: &Harness| {
        h.ctx
            .memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.height()).fold(0.0, f32::max))
    };
    let small = height(&h);
    let found = crate::topology::parse_config(&h.app.net.cfg.text, "");
    assert_eq!((found.devices.len(), found.links.len()), (2, 1));
    h.app.net.cfg.text += &"! a comment line\n".repeat(500);
    for _ in 0..3 {
        h.frame();
    }
    assert!((height(&h) - small).abs() < 2.0, "the pasted-text box scrolls instead of growing the window");
}

#[test]
fn set_subnet_window_draws_and_applies_from_its_button_path() {
    let mut h = Harness::new();
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(200.0, 200.0));
    s.text = "sw1".into();
    s.data = vec![DataField { label: "IP address".into(), value: "10.4.0.9".into() }];
    h.app.cur_mut().shapes.push(s);
    h.app.selection = vec![Sel::Shape(id)];
    h.app.start_subnet_edit();
    h.app.subnet_edit.as_mut().unwrap().text = "10.4.0.0/22".into();
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.subnet_edit.is_some(), "the window stays open until Set subnet is pressed");
    assert!(h.app.apply_subnet_edit());
    let s = h.app.cur().shape(id).unwrap();
    assert!(s.data.iter().any(|d| d.label == "IP address" && d.value == "10.4.0.9/22") && s.data.iter().any(|d| d.label == "Subnet" && d.value == "10.4.0.0/22"));
}

/// Two switches joined by a right-angle line, for the line-reshaping tests.
fn reshape_demo(h: &mut Harness) -> (u64, u64, u64) {
    h.app.doc = Document::blank();
    h.app.page = 0;
    h.app.selection.clear();
    let mk = |h: &mut Harness, x: f32, y: f32| {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(80.0, 40.0);
        h.app.cur_mut().shapes.push(s);
        id
    };
    let (a, b) = (mk(h, 200.0, 200.0), mk(h, 600.0, 400.0));
    let id = h.app.doc.alloc_id();
    let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::RightAngle);
    c.end_arrow = ArrowHead::None;
    h.app.cur_mut().connectors.push(c);
    for _ in 0..3 {
        h.frame();
    }
    (a, b, id)
}

fn square(path: &[Pos2]) -> bool {
    path.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.6 || (w[0].y - w[1].y).abs() < 0.6)
}

#[test]
fn dragging_a_stretch_of_a_selected_line_pushes_it_sideways_and_undo_puts_it_back() {
    let mut h = Harness::new();
    let (_, _, id) = reshape_demo(&mut h);
    h.app.selection = vec![Sel::Conn(id)];
    h.frame();
    let page = h.app.cur().clone();
    let route = page.route_points(page.connector(id).unwrap());
    // Across, down, across: drag each of the three stretches by its own handle.
    for (k, push, check_y) in [(0usize, vec2(0.0, 70.0), true), (1, vec2(70.0, 0.0), false), (2, vec2(0.0, -70.0), true)] {
        h.app.doc = Document::blank();
        h.app.doc.pages[0] = page.clone();
        h.app.selection = vec![Sel::Conn(id)];
        h.frame();
        let (at, _) = h.app.cur().reshape_handles(id).into_iter().find(|(_, hd)| *hd == crate::reshape::Handle::Segment(k)).expect("a handle on every stretch");
        h.drag(h.screen(at), h.screen(at) + push * h.app.zoom);
        let c = h.app.cur().connector(id).unwrap().clone();
        assert!(!c.waypoints.is_empty(), "stretch {k}: the line now has its own route");
        let path = h.app.cur().connector_path(&c);
        assert!(square(&path), "stretch {k}: {path:?}");
        assert!(path.windows(3).all(|w| {
            let (d1, d2) = (w[1] - w[0], w[2] - w[1]);
            !(d1.dot(d2) < -0.01 && (d1.x * d2.y - d1.y * d2.x).abs() < 0.01)
        }), "stretch {k} doubles back: {path:?}");
        assert!(path[0].distance(route[0]) < 0.5 && path.last().unwrap().distance(*route.last().unwrap()) < 0.5);
        let target = if check_y { route[k].y + push.y } else { route[k].x + push.x };
        let hit = path.iter().any(|p| ((if check_y { p.y } else { p.x }) - target).abs() <= 6.0);
        assert!(hit, "stretch {k}: nothing runs along {target}: {path:?}");
        // Undo is one step; the line is automatic again.
        h.app.do_undo();
        assert!(h.app.cur().connector(id).unwrap().waypoints.is_empty());
    }
}

#[test]
fn dragging_the_body_of_an_unselected_line_reshapes_it_and_both_devices_moving_carry_its_bends() {
    let mut h = Harness::new();
    let (a, b, id) = reshape_demo(&mut h);
    h.app.selection.clear();
    h.frame();
    let page = h.app.cur().clone();
    let bends = page.bend_points(page.connector(id).unwrap());
    // A spot on the long middle stretch, away from its handle.
    let k = (0..bends.len() - 1).max_by(|i, j| bends[*i].distance(bends[*i + 1]).total_cmp(&bends[*j].distance(bends[*j + 1]))).unwrap();
    let spot = bends[k].lerp(bends[k + 1], 0.25);
    let vertical = (bends[k].x - bends[k + 1].x).abs() < 0.5;
    let push = if vertical { vec2(-60.0, 0.0) } else { vec2(0.0, -60.0) };
    h.drag(h.screen(spot), h.screen(spot) + push * h.app.zoom);
    assert_eq!(h.app.selection, vec![Sel::Conn(id)], "the line is selected by the drag");
    let own = h.app.cur().connector(id).unwrap().waypoints.clone();
    assert!(!own.is_empty());
    // Moving both devices together keeps the line's shape.
    h.app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
    h.frame();
    let from = h.app.cur().shape(a).unwrap().center;
    h.drag(h.screen(from), h.screen(from + vec2(90.0, 30.0)));
    let delta = h.app.cur().shape(a).unwrap().center - from;
    assert!(delta.length() > 20.0, "the devices moved: {delta:?}");
    let now = &h.app.cur().connector(id).unwrap().waypoints;
    for (o, n) in own.iter().zip(now.iter()) {
        assert!(((*n - *o) - delta).length() < 0.6, "bend moved with the devices: {o:?} -> {n:?} for {delta:?}");
    }
}

#[test]
fn space_while_dragging_a_new_line_adds_a_bend_that_is_kept() {
    let mut h = Harness::new();
    let (a, b, _) = reshape_demo(&mut h);
    h.app.cur_mut().connectors.clear();
    h.app.tool = Tool::Connector;
    h.frame();
    let from = h.app.cur().shape(a).unwrap().center;
    let to = h.app.cur().shape(b).unwrap().center;
    h.move_to(h.screen(from));
    h.button(true);
    let bend = pos2(600.0, 120.0);
    for i in 1..=8 {
        h.move_to(h.screen(from.lerp(bend, i as f32 / 8.0)));
    }
    h.key(Key::Space, Modifiers::NONE);
    for i in 1..=8 {
        h.move_to(h.screen(bend.lerp(to, i as f32 / 8.0)));
    }
    h.button(false);
    h.frame();
    let page = h.app.cur();
    assert_eq!(page.connectors.len(), 1, "{}", h.app.status);
    let c = &page.connectors[0];
    assert_eq!(c.waypoints.len(), 1, "one bend kept");
    assert!(c.waypoints[0].distance(bend) < 80.0, "near where Space was pressed: {:?}", c.waypoints);
    assert!(page.connector_path(c).iter().any(|p| p.distance(c.waypoints[0]) < 0.6));
    assert_eq!(c.routing, Routing::Straight, "a line with a bend of its own is Straight");
}

#[test]
fn custom_line_paths_survive_saving_to_visio_and_pass_the_file_check() {
    let mut h = Harness::new();
    let (_, _, id) = reshape_demo(&mut h);
    let bends = {
        let page = h.app.cur();
        
        page.bend_points(page.connector(id).unwrap())
    };
    let ends = {
        let page = h.app.cur();
        let ((a, _), (b, _)) = page.connector_ends(page.connector(id).unwrap());
        (a, b)
    };
    let moved = crate::reshape::reshape(Routing::RightAngle, ends, &bends, crate::reshape::Handle::Vertex(1), vec2(40.0, 25.0), false, 0.0);
    h.app.cur_mut().connectors[0].waypoints = moved;
    // A second, slanted line with its own bends.
    let c2 = h.app.doc.alloc_id();
    let (a, b) = (h.app.cur().shapes[0].id, h.app.cur().shapes[1].id);
    let mut slanted = Connector::new(c2, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    slanted.waypoints = vec![pos2(300.0, 100.0), pos2(500.0, 480.0)];
    h.app.cur_mut().connectors.push(slanted);
    let before: Vec<Vec<Pos2>> = h.app.cur().connectors.iter().map(|c| h.app.cur().connector_path(c)).collect();
    let path = std::env::temp_dir().join("ds_reshape.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let p = &back.pages[0];
    assert_eq!(p.connectors.len(), 2);
    for (c, orig) in p.connectors.iter().zip(h.app.cur().connectors.iter()) {
        assert_eq!(c.waypoints.len(), orig.waypoints.len());
        for (x, y) in c.waypoints.iter().zip(orig.waypoints.iter()) {
            assert!(x.distance(*y) < 0.02, "{x:?} vs {y:?}");
        }
        assert_eq!(c.routing, orig.routing);
    }
    // Reopened, the lines are drawn along the same route.
    for (c, orig_path) in p.connectors.iter().zip(before.iter()) {
        let again = p.connector_path(c);
        assert_eq!(again.len(), orig_path.len(), "{again:?} vs {orig_path:?}");
        assert!(again.iter().zip(orig_path.iter()).all(|(x, y)| x.distance(*y) < 1.0));
    }
}

const CDP_TEXT: &str = "core1#show cdp neighbors detail\n-------------------------\nDevice ID: dist-sw2\nIP address: 10.0.0.2\nPlatform: cisco WS-C3850-24P,  Capabilities: Switch\nInterface: GigabitEthernet1/0/3,  Port ID (outgoing port): TenGigabitEthernet1/1/4\n";
const CONFIG_TEXT: &str = "hostname edge-sw1\nvlan 10\ninterface GigabitEthernet1/0/1\n description to ap1\n switchport access vlan 10\n ip address 10.4.0.5 255.255.255.0\nend\n";

#[test]
fn closing_either_builder_empties_its_paste_but_keeps_its_choices_and_leaves_the_other_alone() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    // Both windows open with something pasted, typed boxes filled in and options changed.
    h.app.net.topo.open = true;
    h.app.net.cfg.open = true;
    h.app.net.topo.text = CDP_TEXT.into();
    h.app.net.topo.local = "core1".into();
    h.app.net.topo.root_model = "C9606R".into();
    h.app.net.topo.root_ip = "10.0.0.1".into();
    h.app.net.topo.use_stencils = true;
    h.app.net.topo.include.ips = false;
    h.app.net.topo.include.ports = false;
    h.app.net.topo.include.stack = true;
    h.app.net.cfg.text = CONFIG_TEXT.into();
    h.app.net.cfg.local = "edge-sw1".into();
    h.app.net.cfg.include.ips = false;
    for _ in 0..3 {
        h.frame();
    }
    assert_eq!(h.app.net.topo.text, CDP_TEXT, "an open window keeps what was pasted");
    // The neighbours window is closed without drawing (as the X or the ribbon button does).
    h.app.net.topo.open = false;
    for _ in 0..3 {
        h.frame();
    }
    let n = &h.app.net.topo;
    assert!(n.text.is_empty() && n.local.is_empty() && n.root_model.is_empty() && n.root_ip.is_empty() && n.note.is_empty(), "the paste and what was typed for it are gone");
    assert!(n.use_stencils && !n.include.ips && !n.include.ports && n.include.stack, "the choices stay");
    // The config window is untouched, still open, with its text.
    assert!(h.app.net.cfg.open && h.app.net.cfg.text == CONFIG_TEXT && h.app.net.cfg.local == "edge-sw1" && !h.app.net.cfg.include.ips);
    // Now the config window closes: it empties, and the neighbours one is not touched.
    h.app.net.topo.text = "typed while closed".into();
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.cfg.text.is_empty() && h.app.net.cfg.local.is_empty() && !h.app.net.cfg.include.ips);
    assert_eq!(h.app.net.topo.text, "typed while closed", "closing one window doesn't touch the other's text");
    // Reopened right away, the window is fine and starts empty.
    h.app.net.cfg.open = true;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.cfg.open && h.app.net.cfg.text.is_empty());
    assert!(crate::topology::parse_config(&h.app.net.cfg.text, "").devices.is_empty(), "so it says nothing is recognised yet");
}

#[test]
fn a_drawn_network_keeps_all_its_data_after_the_windows_close() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    // Draw from a neighbours paste and a config paste, as the windows do, then close both.
    for config in [false, true] {
        let found = if config { crate::topology::parse_config(CONFIG_TEXT, "") } else { crate::topology::parse(CDP_TEXT, "core1") };
        assert!(!found.devices.is_empty());
        crate::topology::build_page_opts(&mut h.app.doc, h.app.page, &found, Routing::RightAngle, &[], crate::topology::Include::default());
        if config {
            h.app.net.cfg.open = true;
            h.app.net.cfg.text = CONFIG_TEXT.into();
        } else {
            h.app.net.topo.open = true;
            h.app.net.topo.text = CDP_TEXT.into();
        }
    }
    for _ in 0..3 {
        h.frame();
    }
    // Open windows keep the text; the drawings already hold everything.
    assert!(!h.app.net.topo.text.is_empty() && !h.app.net.cfg.text.is_empty());
    h.app.net.topo.open = false;
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.topo.text.is_empty() && h.app.net.cfg.text.is_empty());
    let pages = &h.app.doc.pages;
    let find = |name: &str| pages.iter().flat_map(|p| p.shapes.iter()).find(|s| s.data.iter().any(|d| d.label == "Hostname" && d.value == name)).cloned();
    let sw = find("edge-sw1").expect("the config device is still drawn");
    let get = |s: &Shape, l: &str| s.data.iter().find(|d| d.label == l).map(|d| d.value.clone());
    assert_eq!(get(&sw, "IP address").as_deref(), Some("10.4.0.5/24"));
    assert_eq!(get(&sw, "Subnet").as_deref(), Some("10.4.0.0/24"));
    assert_eq!(get(&sw, "VLANs").as_deref(), Some("10"));
    assert!(get(&sw, "Port Gi1/0/1").is_some_and(|v| v.contains("access VLAN 10")));
    let dist = find("dist-sw2").expect("the neighbour is still drawn");
    assert_eq!(get(&dist, "IP address").as_deref(), Some("10.0.0.2"));
    assert_eq!(get(&dist, "Model").as_deref(), Some("WS-C3850-24P"));
    assert!(pages.iter().flat_map(|p| p.connectors.iter()).any(|c| c.start_label == "Gi1/0/3" && c.end_label == "Te1/1/4"));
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
fn a_line_that_snapped_straight_can_be_given_its_narrow_step_back_from_the_right_click_menu() {
    let mut h = Harness::new();
    let (a, _, id) = reshape_demo(&mut h);
    // Full size, so a 4 px push is a 4 px drag.
    h.app.need_fit = false;
    h.app.zoom = 1.0;
    h.app.selection = vec![Sel::Conn(id)];
    h.frame();
    let page = h.app.cur().clone();
    let auto = page.connector_path(page.connector(id).unwrap());
    let (at, _) = page.reshape_handles(id).into_iter().find(|(_, hd)| *hd == crate::reshape::Handle::Segment(0)).unwrap();
    // Push the first run down by 4 px: a very small step, so it snaps back straight.
    // (A drag only starts once the pointer has moved a few pixels, so pull out to 12 px and come back to 4 px.)
    h.move_to(h.screen(at));
    h.button(true);
    for y in [3.0, 8.0, 12.0, 8.0, 4.0] {
        h.move_to(h.screen(at) + vec2(0.0, y));
    }
    h.button(false);
    h.frame();
    let c = h.app.cur().connector(id).unwrap().clone();
    assert_eq!(h.app.cur().connector_path(&c), auto, "snapped straight");
    assert!(c.snap_undo.is_some() && h.app.selection_can_undo_snap(), "the snap can be undone: {:?} / {:?}", c.snap_undo, c.waypoints);
    // Undo the snap: the narrow step is back, orthogonal, and this is one undoable step.
    h.app.undo_line_snap();
    let path = h.app.cur().connector_path(h.app.cur().connector(id).unwrap());
    assert!(path.len() > auto.len() && square(&path), "{path:?}");
    assert!(path.iter().any(|p| (p.y - (auto[0].y + 4.0)).abs() < 1.0), "the 4 px step is there: {path:?}");
    assert!(!h.app.selection_can_undo_snap(), "only once");
    h.app.do_undo();
    assert_eq!(h.app.cur().connector_path(h.app.cur().connector(id).unwrap()), auto, "undo puts the snap back");
    assert!(h.app.selection_can_undo_snap(), "and the option with it");
    // Once the route has changed another way (a device moved with it), the old step is no longer offered.
    h.app.cur_mut().connectors[0].waypoints[0].y += 30.0;
    assert!(!h.app.selection_can_undo_snap());
    h.app.undo_line_snap();
    assert!(h.app.status.contains("Nothing to undo"));
    // A drag that doesn't snap offers nothing; resetting the path forgets it.
    h.app.cur_mut().connectors[0].snap_undo = Some((vec![], vec![]));
    h.app.selection = vec![Sel::Conn(id)];
    h.app.reset_line_path();
    assert!(h.app.cur().connector(id).unwrap().snap_undo.is_none());
    let _ = a;
}

#[test]
fn the_builders_say_so_when_pasted_text_has_no_neighbors_or_no_config_and_only_then() {
    // Text with neither: each says what it could not find.
    let junk = "hello world\nthis is not network output\n";
    assert!(crate::topology::parse(junk, "").devices.is_empty());
    assert!(crate::topology::parse_config(junk, "").devices.is_empty());
    assert!(crate::topology::nothing_found_message(false).starts_with("No neighbors found"));
    assert!(crate::topology::nothing_found_message(true).starts_with("No device configuration found"));
    // Real input in the right builder finds something; the message is not needed.
    assert!(!crate::topology::parse(CDP_TEXT, "core1").devices.is_empty());
    assert!(!crate::topology::parse_config(CONFIG_TEXT, "").devices.is_empty());
    // Both windows draw with junk pasted, and with nothing pasted, without trouble.
    let mut h = Harness::new();
    h.app.net.topo.open = true;
    h.app.net.cfg.open = true;
    h.app.net.topo.text = junk.into();
    h.app.net.cfg.text = junk.into();
    for _ in 0..3 {
        h.frame();
    }
    h.app.net.topo.text.clear();
    h.app.net.cfg.text.clear();
    for _ in 0..3 {
        h.frame();
    }
}

#[test]
fn pulling_a_right_angle_line_makes_it_straight_and_setting_right_angle_puts_it_back() {
    let mut h = Harness::new();
    let (_, _, id) = reshape_demo(&mut h);
    h.app.need_fit = false;
    h.app.zoom = 1.0;
    h.frame();
    let page = h.app.cur().clone();
    let auto = page.connector_path(page.connector(id).unwrap());
    // Grab the first long stretch a quarter of the way along, away from its round handle, and pull it up.
    let grab = auto[0].lerp(auto[1], 0.25);
    h.drag(h.screen(grab), h.screen(grab) + vec2(0.0, -50.0));
    let c = h.app.cur().connector(id).unwrap().clone();
    assert_eq!(c.routing, Routing::Straight, "{}", h.app.status);
    assert!(c.waypoints.len() >= 3 && c.waypoints.iter().any(|w| (w.y - (grab.y - 50.0)).abs() < 8.0));
    assert!(h.app.status.contains("Right angle") || h.app.status.contains("Bend added"), "{}", h.app.status);
    // Setting it to Right angle puts it back to the single automatic right-angle route.
    h.app.selection = vec![Sel::Conn(id)];
    h.app.set_routing(Routing::RightAngle);
    let c = h.app.cur().connector(id).unwrap().clone();
    assert!(c.waypoints.is_empty() && c.routing == Routing::RightAngle);
    assert_eq!(h.app.cur().connector_path(&c), auto);
    // Adding a bend again makes it Straight again; undo goes back one step at a time.
    h.drag(h.screen(grab), h.screen(grab) + vec2(0.0, 50.0));
    assert_eq!(h.app.cur().connector(id).unwrap().routing, Routing::Straight);
    h.app.do_undo();
    assert_eq!(h.app.cur().connector(id).unwrap().routing, Routing::RightAngle);
}

#[test]
fn a_line_can_be_attached_to_any_side_of_its_device_from_the_menu() {
    let mut h = Harness::new();
    let (a, b, id) = reshape_demo(&mut h);
    let side_of = |h: &Harness, start: bool| {
        let page = h.app.cur();
        let c = page.connector(id).unwrap();
        let ((p, _), (q, _)) = page.connector_ends(c);
        let (pt, shape) = if start { (p, a) } else { (q, b) };
        let s = page.shape(shape).unwrap();
        s.connection_points().iter().position(|cp| cp.distance(pt) < 0.5)
    };
    // Facing each other by default (right of the first, left of the second).
    assert_eq!((side_of(&h, true), side_of(&h, false)), (Some(1), Some(3)));
    h.app.attach_end_to_side(id, true, 0);
    h.app.attach_end_to_side(id, false, 2);
    assert_eq!((side_of(&h, true), side_of(&h, false)), (Some(0), Some(2)));
    h.app.do_undo();
    assert_eq!(side_of(&h, false), Some(3));
    // Nonsense changes nothing.
    h.app.attach_end_to_side(id, true, 9);
    h.app.attach_end_to_side(12345, true, 1);
    assert_eq!(side_of(&h, true), Some(0));
    // A line with a bend leaves by the side that faces its bend.
    h.app.cur_mut().connectors[0].from = End::Shape { shape: a };
    h.app.cur_mut().connectors[0].to = End::Shape { shape: b };
    h.app.cur_mut().connectors[0].routing = Routing::Straight;
    h.app.cur_mut().connectors[0].waypoints = vec![pos2(200.0, 40.0)];
    assert_eq!(side_of(&h, true), Some(0), "the bend is above the first device, so it leaves from the top");
}

#[test]
fn hiding_a_category_lists_it_under_hidden_and_showing_it_again_removes_that_folder() {
    let mut h = Harness::new();
    h.app.show_shapes = true;
    h.app.bundled_rx = None;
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
fn a_switch_stack_drawn_as_several_pictures_takes_one_link_for_the_whole_stack_on_its_top_picture() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.doc.pages.push(Page::new("Detail".into()));
    let gid = h.app.doc.alloc_id();
    let mut ids = Vec::new();
    for y in [300.0, 340.0, 380.0] {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(300.0, y));
        s.group = Some(gid);
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    // Selecting the stack selects every picture in it; the link belongs to the top one.
    h.app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
    assert_eq!(h.app.link_target(), Some(ids[0]), "the top picture holds the link");
    h.app.set_link_url(ids[0], Some("ssh://stack-sw1".into()));
    h.app.link_shape_to_page(ids[0], 1);
    // Clicking any picture in the stack finds the stack's link.
    assert!(ids.iter().all(|i| h.app.link_owner(*i) == ids[0]));
    // Plain cases: one shape; several shapes that aren't one stack; nothing.
    h.app.selection = vec![Sel::Shape(ids[1])];
    assert_eq!(h.app.link_target(), Some(ids[1]));
    let loose = h.app.doc.alloc_id();
    h.app.cur_mut().shapes.push(Shape::new(loose, ShapeKind::Router, pos2(600.0, 300.0)));
    h.app.selection = vec![Sel::Shape(ids[0]), Sel::Shape(loose)];
    assert_eq!(h.app.link_target(), None);
    h.app.selection.clear();
    assert_eq!(h.app.link_target(), None);
    assert_eq!(h.app.link_owner(loose), loose);
    assert_eq!(h.app.link_owner(99_999), 99_999);
}

#[test]
fn right_click_add_neighbors_and_add_config_work_around_the_device_that_was_clicked() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(500.0, 200.0));
    s.text = "core1".into();
    s.data = vec![DataField { label: "Hostname".into(), value: "core1".into() }];
    h.app.cur_mut().shapes.push(s);
    // Add neighbors: the window opens for that device with its name filled in.
    h.app.open_neighbors_for(id);
    assert!(h.app.net.topo.open && h.app.net.topo.attach_to == Some(id) && h.app.net.topo.local == "core1");
    h.app.net.topo.text = CDP_TEXT.into();
    for _ in 0..3 {
        h.frame();
    }
    // What the paste found is added around the device: new devices below it, links with port names.
    let found = crate::topology::parse(CDP_TEXT, "core1");
    let (devices, links) = crate::topology::add_neighbors_to_page(&mut h.app.doc, 0, id, &found, crate::topology::Include::default());
    assert_eq!((devices, links), (1, 1), "dist-sw2 is new; core1 is the device that was clicked");
    let page = h.app.cur();
    let dist = page.shapes.iter().find(|s| s.text == "dist-sw2").expect("the neighbor is drawn");
    assert!(dist.center.y > 200.0 + 60.0, "below the device: {:?}", dist.center);
    assert!(dist.data.iter().any(|d| d.label == "IP address" && d.value == "10.0.0.2"));
    let c = &page.connectors[0];
    assert_eq!((c.start_label.as_str(), c.end_label.as_str()), ("Gi1/0/3", "Te1/1/4"));
    assert_eq!((c.from.glued_shape(), c.to.glued_shape()), (Some(id), Some(dist.id)));
    assert_eq!(page.shapes.iter().filter(|s| s.text == "core1").count(), 1, "the clicked device isn't drawn twice");
    // Pasting the same thing again adds nothing.
    assert_eq!(crate::topology::add_neighbors_to_page(&mut h.app.doc, 0, id, &found, crate::topology::Include::default()), (0, 0));
    // A missing device adds nothing and doesn't crash.
    assert_eq!(crate::topology::add_neighbors_to_page(&mut h.app.doc, 0, 424242, &found, crate::topology::Include::default()), (0, 0));
    // Closing the window forgets which device it was for.
    h.app.net.topo.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.topo.attach_to.is_none() && h.app.net.topo.text.is_empty());
    // Add running config: the device gets its subnets, VLANs, addresses and described ports.
    h.app.open_config_for(id);
    assert!(h.app.net.cfg.open && h.app.net.cfg.attach_to == Some(id));
    h.app.net.cfg.text = CONFIG_TEXT.into();
    for _ in 0..3 {
        h.frame();
    }
    let cfgs = crate::topology::parse_config(CONFIG_TEXT, "core1");
    let mut shape = h.app.cur().shape(id).unwrap().clone();
    assert!(crate::topology::add_config_to_shape(&mut shape, &cfgs, crate::topology::Include::default()));
    let get = |l: &str| shape.data.iter().find(|d| d.label == l).map(|d| d.value.clone());
    assert_eq!(get("Subnet").as_deref(), Some("10.4.0.0/24"));
    assert_eq!(get("VLANs").as_deref(), Some("10"));
    assert!(get("Port Gi1/0/1").is_some_and(|v| v.contains("access VLAN 10")));
    assert_eq!(get("Hostname").as_deref(), Some("edge-sw1"), "the configuration's own hostname");
    // Nothing to add from text with no configuration.
    let mut other = h.app.cur().shape(id).unwrap().clone();
    assert!(!crate::topology::add_config_to_shape(&mut other, &crate::topology::parse_config("nothing here", ""), crate::topology::Include::default()));
}

#[test]
fn the_second_paste_in_either_builder_is_used_and_cleared_with_the_rest() {
    let neighbors = "core1#show cdp neighbors
Device ID        Local Intrfce     Holdtme    Capability  Platform  Port ID
acc-sw1          Gig 1/0/1         141              S I   WS-C3850-48 Gig 1/0/48
";
    let config = "hostname core1
vlan 10
interface Vlan10
 ip address 10.1.10.1 255.255.255.0
";
    let mut h = Harness::new();
    // From Neighbors with a running-config added.
    h.app.net.topo.open = true;
    h.app.net.topo.text = neighbors.into();
    h.app.net.topo.extra_text = config.into();
    // From Config with neighbors added.
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = config.into();
    h.app.net.cfg.extra_text = neighbors.into();
    for _ in 0..3 {
        h.frame();
    }
    let both = crate::topology::parse_both(neighbors, config, "");
    assert_eq!(both.links.len(), 1);
    assert!(both.devices.iter().any(|d| d.name == "core1" && d.cfg.is_some()));
    // Closing a window empties both of its boxes.
    h.app.net.topo.open = false;
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.topo.text.is_empty() && h.app.net.topo.extra_text.is_empty());
    assert!(h.app.net.cfg.text.is_empty() && h.app.net.cfg.extra_text.is_empty());
}

#[test]
fn a_big_paste_is_read_once_not_on_every_screen_refresh() {
    let mut h = Harness::new();
    h.screen_h = 1400.0;
    let mut text = String::new();
    for k in 0..300 {
        text += &format!("hostname sw{k}\ninterface GigabitEthernet1/0/1\n description to sw{} Gi1/0/2\n switchport mode trunk\n", k + 1);
    }
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = text;
    h.frame();
    h.frame();
    let first = h.app.net.cfg.read_cache.clone().expect("the paste was read");
    for _ in 0..5 {
        h.frame();
    }
    let later = h.app.net.cfg.read_cache.clone().unwrap();
    assert!(std::rc::Rc::ptr_eq(&first.found, &later.found), "five more frames didn't read it again");
    assert!(first.found.devices.len() >= 300);
    // Changing the text (or the typed name of the device) reads it again.
    h.app.net.cfg.text.push_str("hostname extra\ninterface GigabitEthernet1/0/1\n description uplink\n switchport mode trunk\n");
    h.frame();
    let changed = h.app.net.cfg.read_cache.clone().unwrap();
    assert!(!std::rc::Rc::ptr_eq(&first.found, &changed.found));
    assert!(changed.found.devices.iter().any(|d| d.name == "extra"));
    // Closing the window drops the text and what was read from it.
    h.app.net.cfg.open = false;
    h.frame();
    h.frame();
    assert!(h.app.net.cfg.text.is_empty() && h.app.net.cfg.read_cache.is_none());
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
fn weak_points_on_the_example_network_draw_and_survive_every_click_and_page() {
    let mut h = Harness::new();
    h.app.new_from_template(crate::templates::Template::Example);
    for _ in 0..3 {
        h.frame();
    }
    h.app.find_weak_points();
    for _ in 0..4 {
        h.frame();
    }
    assert!(h.app.netcheck.open && !h.app.netcheck.findings.is_empty());
    // Click every finding (it switches page and selects), on every page, with the marks drawn each time.
    let spots: Vec<_> = h.app.netcheck.findings.iter().map(|f| f.spot).collect();
    for s in spots {
        h.app.switch_page(s.page);
        h.app.selection = vec![Sel::Shape(s.shape)];
        h.frame();
        h.frame();
    }
    for p in 0..h.app.doc.pages.len() {
        h.app.switch_page(p);
        h.frame();
        h.frame();
    }
    h.app.netcheck.all_pages = false;
    h.app.find_weak_points();
    for p in 0..h.app.doc.pages.len() {
        h.app.switch_page(p);
        h.app.find_weak_points();
        h.frame();
        h.frame();
    }
}

#[test]
fn trace_path_with_nothing_selected_asks_for_two_clicks_then_traces() {
    let mut h = Harness::new();
    h.app.new_from_template(crate::templates::Template::Example);
    h.app.need_fit = true;
    for _ in 0..4 {
        h.frame();
    }
    let centre = |h: &Harness, name: &str| -> Pos2 {
        let s = h.app.cur().shapes.iter().find(|s| s.text == name).unwrap_or_else(|| panic!("no {name}"));
        h.screen(s.bounds().center())
    };
    // Nothing selected: the button starts waiting for clicks instead of doing nothing.
    h.app.trace_selected_path();
    assert_eq!(h.app.net_pick, Some(crate::netcheck::Pick::TraceFirst));
    h.frame();
    let a = centre(&h, "dist1");
    h.click(a);
    h.frame();
    assert!(matches!(h.app.net_pick, Some(crate::netcheck::Pick::TraceSecond(_))), "the first click is taken: {:?}", h.app.net_pick);
    // Choosing the same device again does not finish it.
    if let Some(crate::netcheck::Pick::TraceSecond(first)) = h.app.net_pick {
        h.app.selection = vec![Sel::Shape(first.shape)];
    }
    h.frame();
    assert!(matches!(h.app.net_pick, Some(crate::netcheck::Pick::TraceSecond(_))));
    let b = centre(&h, "dist2");
    h.click(b);
    h.frame();
    h.frame();
    assert_eq!(h.app.net_pick, None);
    assert!(h.app.netcheck.open && h.app.netcheck.trace.is_some(), "the path is shown: {}", h.app.status);
    // One device already selected: the next click on another finishes the trace.
    h.app.netcheck.open = false;
    h.app.selection = vec![Sel::Shape(h.app.cur().shapes.iter().find(|s| s.text == "dist1").unwrap().id)];
    h.app.trace_selected_path();
    assert!(matches!(h.app.net_pick, Some(crate::netcheck::Pick::TraceSecond(_))));
    // Esc gives up.
    h.key(Key::Escape, Modifiers::NONE);
    h.frame();
    assert_eq!(h.app.net_pick, None);
    // Failure Test with nothing selected waits for one click.
    h.app.selection.clear();
    h.app.failure_test_selected();
    assert_eq!(h.app.net_pick, Some(crate::netcheck::Pick::FailDevice));
    h.frame();
    h.click(centre(&h, "dist1"));
    h.frame();
    h.frame();
    assert_eq!(h.app.net_pick, None);
    assert!(h.app.netcheck.title.starts_with("If dist1 fails"), "{}", h.app.netcheck.title);
}

#[test]
fn from_config_can_put_configs_on_drawn_devices_without_drawing_a_new_page() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    for name in ["edge-sw1", "other-sw"] {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(300.0, 200.0));
        s.text = name.to_uppercase();
        h.app.cur_mut().shapes.push(s);
    }
    let pages_before = h.app.doc.pages.len();
    let shapes_before = h.app.cur().shapes.len();
    // The window, in config mode with text pasted: it draws, with the Options folded away.
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = CONFIG_TEXT.into();
    for _ in 0..4 {
        h.frame();
    }
    let found = crate::topology::parse_config(CONFIG_TEXT, "");
    let m = crate::topology::existing_matches(&h.app.doc, &found);
    assert_eq!((m.configs, m.unmatched.len()), (1, 0), "the hostname matches in any case: {:?}", m.unmatched);
    let r = crate::topology::apply_configs_to_existing(&mut h.app.doc, &found, crate::topology::Include::default());
    assert_eq!((r.configs, r.devices), (1, 1));
    assert_eq!(h.app.doc.pages.len(), pages_before, "no page is made");
    assert_eq!(h.app.cur().shapes.len(), shapes_before, "nothing is drawn");
    let sw = h.app.cur().shapes.iter().find(|s| s.text == "EDGE-SW1").unwrap();
    assert!(sw.data.iter().any(|d| d.label == "Subnet" && d.value == "10.4.0.0/24"), "{:?}", sw.data);
    assert_eq!(sw.data.iter().find(|d| d.label == "Hostname").map(|d| d.value.as_str()), Some("EDGE-SW1"), "it keeps the name it was drawn with");
    assert!(h.app.cur().shapes.iter().find(|s| s.text == "OTHER-SW").unwrap().data.is_empty(), "other devices are untouched");
    // A config for a device that is not drawn is reported, and nothing is added for it.
    let none = crate::topology::parse_config("hostname ghost-sw\ninterface Vlan1\n ip address 10.9.9.1 255.255.255.0\n", "");
    let m2 = crate::topology::existing_matches(&h.app.doc, &none);
    assert_eq!(m2.unmatched, vec!["ghost-sw".to_string()]);
}

#[test]
fn right_clicking_a_device_offers_device_tools_and_a_plain_text_box_does_not() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let (a, b) = (h.app.doc.alloc_id(), h.app.doc.alloc_id());
    let mut sw = Shape::new(a, ShapeKind::Switch, egui::pos2(300.0, 300.0));
    sw.text = "core1".into();
    let mut note = Shape::new(b, ShapeKind::Text, egui::pos2(700.0, 300.0));
    note.text = "a label".into();
    h.app.cur_mut().shapes.extend([sw, note]);
    h.app.need_fit = true;
    for _ in 0..3 {
        h.frame();
    }
    let right_click = |h: &mut Harness, id: u64| {
        let at = h.screen(h.app.cur().shape(id).unwrap().center);
        h.events.push(Event::PointerMoved(at));
        h.frame();
        h.events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
        h.events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
        h.frame();
        h.frame();
        h.frame();
    };
    right_click(&mut h, a);
    assert!(h.last_text.contains("Device tools"), "a device offers Device tools: {}", h.last_text);
    assert!(!h.last_text.contains("Rack unit height") && !h.last_text.contains("Add network settings"), "its options are one level down");
    h.key(Key::Escape, Modifiers::NONE);
    h.app.selection.clear();
    h.frame();
    right_click(&mut h, b);
    assert!(h.last_text.contains("Paste") && !h.last_text.contains("Device tools"), "a text box has no device tools: {}", h.last_text);
}

#[test]
fn right_click_set_link_speed_writes_the_speed_field_on_every_selected_line_and_clear_removes_it() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let (a, b, c) = (h.app.doc.alloc_id(), h.app.doc.alloc_id(), h.app.doc.alloc_id());
    for (id, x) in [(a, 100.0), (b, 300.0), (c, 500.0)] {
        h.app.cur_mut().shapes.push(Shape::new(id, ShapeKind::Switch, egui::pos2(x, 300.0)));
    }
    let (l1, l2) = (h.app.doc.alloc_id(), h.app.doc.alloc_id());
    let mut first = Connector::new(l1, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    first.data.push(DataField { label: "Speed".into(), value: "100M".into() });
    first.data.push(DataField { label: "Cable ID".into(), value: "C-12".into() });
    h.app.cur_mut().connectors.push(first);
    h.app.cur_mut().connectors.push(Connector::new(l2, End::Shape { shape: b }, End::Shape { shape: c }, Routing::Straight));
    h.app.selection = vec![Sel::Conn(l1), Sel::Conn(l2)];
    h.app.set_link_speed(Some("10G"));
    for id in [l1, l2] {
        let c = h.app.cur().connector(id).unwrap();
        assert_eq!(c.data.iter().filter(|d| d.label == "Speed").map(|d| d.value.as_str()).collect::<Vec<_>>(), vec!["10G"], "one Speed field, the new value");
    }
    assert!(h.app.cur().connector(l1).unwrap().data.iter().any(|d| d.label == "Cable ID"), "other link data is kept");
    h.app.set_link_speed(None);
    assert!(h.app.cur().connector(l1).unwrap().data.iter().all(|d| d.label != "Speed"));
    h.app.do_undo();
    assert!(h.app.cur().connector(l1).unwrap().data.iter().any(|d| d.label == "Speed"), "one undo puts the speed back");
    h.app.selection.clear();
    h.app.set_link_speed(Some("1G"));
    assert!(h.app.status.contains("Select"), "{}", h.app.status);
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


/// The windows (not menus or tips) on screen right now, with where and how big each is.
fn open_windows(h: &Harness) -> Vec<(egui::Id, Rect)> {
    h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id).map(|r| (l.id, r))).collect())
}

/// Run every command in the command search, one at a time, on a fresh program with a drawing in it; for each command that opens a window, watch that window
/// for a while. A window must settle to one size (not creep bigger a little every frame, as the From Template window once did) and must fit on the screen.
fn watch_every_window(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32) -> Vec<String> {
    let mut problems = Vec::new();
    for cmd in crate::commands::COMMANDS {
        let mut h = Harness::new();
        h.screen_h = screen_h;
        load(&mut h.app);
        for _ in 0..3 {
            h.frame();
        }
        let before: std::collections::HashSet<egui::Id> = open_windows(&h).into_iter().map(|w| w.0).collect();
        let ctx = h.ctx.clone();
        (cmd.run)(&mut h.app, &ctx);
        for _ in 0..4 {
            h.frame();
        }
        let opened: Vec<egui::Id> = open_windows(&h).into_iter().map(|w| w.0).filter(|id| !before.contains(id)).collect();
        if opened.is_empty() {
            continue;
        }
        // Let it settle, then watch: its size must not change from frame to frame.
        for _ in 0..12 {
            h.frame();
        }
        let steady: std::collections::HashMap<egui::Id, Rect> = open_windows(&h).into_iter().filter(|w| opened.contains(&w.0)).collect();
        for frame in 0..30 {
            h.frame();
            for (id, r) in open_windows(&h).into_iter().filter(|w| opened.contains(&w.0)) {
                let Some(base) = steady.get(&id) else { continue };
                if (r.width() - base.width()).abs() > 1.0 || (r.height() - base.height()).abs() > 1.0 {
                    problems.push(format!("[{doc_name}, screen {screen_h}] \"{}\": a window kept changing size ({:.0}x{:.0} -> {:.0}x{:.0}, frame {frame} after settling)", cmd.name, base.width(), base.height(), r.width(), r.height()));
                    break;
                }
            }
        }
        for (id, r) in open_windows(&h).into_iter().filter(|w| opened.contains(&w.0)) {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, screen_h));
            if r.width() > screen.width() + 1.0 || r.height() > screen.height() + 1.0 {
                problems.push(format!("[{doc_name}, screen {screen_h}] \"{}\": a window is bigger than the screen ({:.0}x{:.0} on {:.0}x{:.0}) {id:?}", cmd.name, r.width(), r.height(), screen.width(), screen.height()));
            }
        }
    }
    problems
}

#[test]
fn every_window_the_commands_open_settles_to_one_size_and_fits_the_screen() {
    let mut problems = Vec::new();
    problems.extend(watch_every_window("sample", &|_| {}, 900.0));
    problems.extend(watch_every_window(
        "example servers, two selected",
        &|a| {
            a.doc = crate::servers::example_servers();
            a.page = 0;
            a.selection = a.doc.pages[0].shapes.iter().take(2).map(|s| Sel::Shape(s.id)).collect();
        },
        700.0,
    ));
    problems.extend(watch_every_window(
        "example network",
        &|a| {
            a.doc = crate::examples::example_network();
            a.page = 0;
            a.selection.clear();
        },
        560.0,
    ));
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}


/// Do something a person might do inside a window, at a random spot of it, and describe it.
fn poke(h: &mut Harness, r: Rect, rng: &mut crate::tests::random_edits::Rng) -> String {
    use eframe::egui::{Event, Key, MouseWheelUnit};
    let at = pos2(r.min.x + 4.0 + rng.range(0.0, (r.width() - 8.0).max(1.0)), r.min.y + 4.0 + rng.range(0.0, (r.height() - 8.0).max(1.0)));
    match rng.below(8) {
        0 | 1 => {
            h.click(at);
            format!("click at {:.0},{:.0}", at.x, at.y)
        }
        2 | 3 => {
            h.move_to(at);
            let delta = vec2(0.0, rng.range(-250.0, 250.0));
            h.events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase: eframe::egui::TouchPhase::Move, source: eframe::egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
            h.frame();
            format!("scroll {:.0} at {:.0},{:.0}", delta.y, at.x, at.y)
        }
        4 => {
            h.move_to(at);
            let delta = vec2(rng.range(-200.0, 200.0), rng.range(-50.0, 50.0));
            h.events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase: eframe::egui::TouchPhase::Move, source: eframe::egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
            h.frame();
            "sideways scroll".to_string()
        }
        5 => {
            h.move_to(at);
            let z = if rng.chance(50) { 1.15 } else { 0.87 };
            h.events.push(Event::Zoom(z));
            h.frame();
            format!("pinch zoom {z}")
        }
        6 => {
            let word = ["a", "net", "10.0", "zzz", "x y"][rng.below(5)];
            h.events.push(Event::Text(word.into()));
            h.frame();
            format!("type {word:?}")
        }
        _ => {
            let key = [Key::Enter, Key::Tab, Key::ArrowDown, Key::ArrowRight, Key::Backspace][rng.below(5)];
            h.key(key, Modifiers::NONE);
            format!("key {key:?}")
        }
    }
}

/// Where each open window is: its name and its box.
type WindowSizes = Vec<(egui::Id, Rect)>;

/// How big each window is, after letting the program draw a few frames: the sizes of every window, checked twice a few frames apart.
fn sizes_after_settling(h: &mut Harness) -> (WindowSizes, WindowSizes) {
    for _ in 0..6 {
        h.frame();
    }
    let first = open_windows(h);
    for _ in 0..8 {
        h.frame();
    }
    (first, open_windows(h))
}

/// Poke at the windows that are open, like a person: clicks, scrolling, pinching, typing and keys. After every poke the windows must settle to a steady size,
/// and none may be bigger than the screen. Returns what went wrong, with the pokes that led to it.
fn poke_open_windows(h: &mut Harness, screen_h: f32, pokes: usize, rng: &mut crate::tests::random_edits::Rng) -> Option<String> {
    let mut done: Vec<String> = Vec::new();
    for k in 0..pokes {
        let wins = open_windows(h);
        let &(_, r) = wins.get(rng.below(wins.len().max(1)))?;
        done.push(poke(h, r, rng));
        let (first, second) = sizes_after_settling(h);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, screen_h));
        let mut bad = None;
        let moved = |a: &Rect, b: &Rect| (a.width() - b.width()).abs() > 1.0 || (a.height() - b.height()).abs() > 1.0;
        if first.iter().any(|(id, a)| second.iter().any(|(i2, b)| i2 == id && moved(a, b))) {
            // Still changing between the two looks: a window that is only slow to settle stops soon, one that keeps growing does not.
            for _ in 0..90 {
                h.frame();
            }
            let third = open_windows(h);
            for (id, b) in &second {
                if let Some((_, c)) = third.iter().find(|w| w.0 == *id)
                    && moved(b, c)
                {
                    bad = Some(format!("a window kept changing size ({:.0}x{:.0} -> {:.0}x{:.0} 90 frames later)", b.width(), b.height(), c.width(), c.height()));
                }
            }
        }
        for (_, b) in &second {
            if b.width() > screen.width() + 1.0 || b.height() > screen.height() + 1.0 {
                bad = Some(format!("a window is bigger than the screen ({:.0}x{:.0})", b.width(), b.height()));
            }
        }
        if let Some(what) = bad {
            return Some(format!("after poke {k}: {what}. The pokes so far: {}", done.join("; ")));
        }
    }
    None
}

/// Open every window a command can open, then poke at it (see `poke_open_windows`).
fn poke_every_window(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32, pokes: usize, seed: u64) -> Vec<String> {
    let mut problems = Vec::new();
    for (n, cmd) in crate::commands::COMMANDS.iter().enumerate() {
        let mut h = Harness::new();
        h.screen_h = screen_h;
        load(&mut h.app);
        for _ in 0..3 {
            h.frame();
        }
        let before: std::collections::HashSet<egui::Id> = open_windows(&h).into_iter().map(|w| w.0).collect();
        let ctx = h.ctx.clone();
        (cmd.run)(&mut h.app, &ctx);
        for _ in 0..4 {
            h.frame();
        }
        if open_windows(&h).iter().all(|w| before.contains(&w.0)) {
            continue;
        }
        let mut rng = crate::tests::random_edits::Rng(seed * 1_000_003 + n as u64 * 7_919 + 88172645463325252);
        if let Some(what) = poke_open_windows(&mut h, screen_h, pokes, &mut rng) {
            problems.push(format!("[{doc_name}, screen {screen_h}] \"{}\" {what}", cmd.name));
        }
    }
    problems
}

/// How many times a ribbon click left a window open (a check that the clicking really reaches windows).
static RIBBON_WINDOWS_SEEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Click about on each ribbon tab (every button is somewhere along it) and poke at whatever windows open. This reaches the windows no command opens.
fn click_through_the_ribbon(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32, clicks: usize, pokes: usize, seed: u64) -> Vec<String> {
    let mut problems = Vec::new();
    for (t, tab) in [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data].into_iter().enumerate() {
        let mut h = Harness::new();
        h.screen_h = screen_h;
        load(&mut h.app);
        h.app.tab = tab;
        for _ in 0..4 {
            h.frame();
        }
        let mut rng = crate::tests::random_edits::Rng(seed * 998_244_353 + t as u64 * 104_729 + 88172645463325252);
        for k in 0..clicks {
            // The ribbon band: under the tab names and the top bar, above the drawing.
            let at = pos2(rng.range(6.0, 1434.0), rng.range(52.0, 150.0));
            h.click(at);
            for _ in 0..4 {
                h.frame();
            }
            if !open_windows(&h).is_empty() {
                RIBBON_WINDOWS_SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(what) = poke_open_windows(&mut h, screen_h, pokes, &mut rng) {
                problems.push(format!("[{doc_name}, screen {screen_h}] ribbon tab {tab:?}, click {k} at {:.0},{:.0}: {what}", at.x, at.y));
                break;
            }
            // Put the tab back (a click may have gone to another one) and close any menu.
            h.app.tab = tab;
        }
    }
    problems
}

#[test]
fn clicking_scrolling_and_typing_in_any_window_never_makes_it_keep_growing() {
    let mut problems = Vec::new();
    problems.extend(poke_every_window("sample", &|_| {}, 900.0, 10, 1));
    problems.extend(poke_every_window(
        "example servers",
        &|a| {
            a.doc = crate::servers::example_servers();
            a.page = 0;
            a.selection = a.doc.pages[0].shapes.iter().take(2).map(|s| Sel::Shape(s.id)).collect();
        },
        640.0,
        10,
        2,
    ));
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}

#[test]
#[ignore = "a longer hunt: cargo test poke_every_window_long -- --ignored"]
fn poke_every_window_long() {
    let mut problems = Vec::new();
    for seed in 1..=4u64 {
        problems.extend(poke_every_window("sample", &|_| {}, 900.0, 40, seed));
        problems.extend(poke_every_window("sample, small screen", &|_| {}, 560.0, 40, seed + 10));
        problems.extend(poke_every_window(
            "example servers",
            &|a| {
                a.doc = crate::servers::example_servers();
                a.page = 0;
                a.selection = a.doc.pages[0].shapes.iter().take(3).map(|s| Sel::Shape(s.id)).collect();
            },
            700.0,
            40,
            seed + 20,
        ));
        problems.extend(poke_every_window(
            "example network",
            &|a| {
                a.doc = crate::examples::example_network();
                a.page = 0;
                a.selection.clear();
            },
            760.0,
            40,
            seed + 30,
        ));
    }
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}


#[test]
fn clicking_through_the_ribbon_and_poking_what_opens_never_makes_a_window_keep_growing() {
    let problems = click_through_the_ribbon("sample", &|_| {}, 900.0, 25, 4, 5);
    assert!(RIBBON_WINDOWS_SEEN.load(std::sync::atomic::Ordering::Relaxed) >= 5, "the ribbon clicks opened hardly any windows, so the test proved little: {}", RIBBON_WINDOWS_SEEN.load(std::sync::atomic::Ordering::Relaxed));
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}

#[test]
#[ignore = "a longer hunt: cargo test click_through_the_ribbon_long -- --ignored"]
fn click_through_the_ribbon_long() {
    let mut problems = Vec::new();
    for seed in 1..=4u64 {
        problems.extend(click_through_the_ribbon("sample", &|_| {}, 900.0, 80, 8, seed));
        problems.extend(click_through_the_ribbon(
            "example servers, small screen",
            &|a| {
                a.doc = crate::servers::example_servers();
                a.page = 0;
                a.selection = a.doc.pages[0].shapes.iter().take(3).map(|s| Sel::Shape(s.id)).collect();
            },
            600.0,
            80,
            8,
            seed + 10,
        ));
    }
    assert!(problems.is_empty(), "{} window problem(s):\n{}", problems.len(), problems.join("\n"));
}

/// Undo steps made by all the random use together.
static RANDOM_USE_CHANGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A person using the program at random: clicks, double clicks, right clicks, drags (with Option or Shift held now and then), shortcuts, typing and scrolling,
/// anywhere on the whole screen, on a real drawing. After every action nothing may panic, the drawing must be intact, and every window must settle.
fn use_the_program_at_random(doc_name: &str, load: &dyn Fn(&mut App), screen_h: f32, actions: usize, seed: u64) -> Result<(), String> {
    use eframe::egui::{Event, Key, PointerButton};
    let mut h = Harness::new();
    h.screen_h = screen_h;
    load(&mut h.app);
    h.app.need_fit = true;
    for _ in 0..4 {
        h.frame();
    }
    let mut rng = crate::tests::random_edits::Rng(seed * 6_700_417 + 88172645463325252);
    let mut done: Vec<String> = Vec::new();
    for n in 0..actions {
        // Most pointer actions aim at a shape (or near one), the rest anywhere on the screen.
        let on_a_shape = |h: &Harness, rng: &mut crate::tests::random_edits::Rng| -> Pos2 {
            let page = h.app.cur();
            if !page.shapes.is_empty() && rng.chance(70) {
                let s = &page.shapes[rng.below(page.shapes.len())];
                let p = h.screen(s.center + vec2(rng.range(-0.4, 0.4) * s.size.x, rng.range(-0.4, 0.4) * s.size.y));
                pos2(p.x.clamp(2.0, 1438.0), p.y.clamp(2.0, screen_h - 2.0))
            } else {
                pos2(rng.range(2.0, 1438.0), rng.range(2.0, screen_h - 2.0))
            }
        };
        let at = on_a_shape(&h, &mut rng);
        let to = if rng.chance(70) { pos2((at.x + rng.range(-250.0, 250.0)).clamp(2.0, 1438.0), (at.y + rng.range(-200.0, 200.0)).clamp(2.0, screen_h - 2.0)) } else { pos2(rng.range(2.0, 1438.0), rng.range(2.0, screen_h - 2.0)) };
        let what = match rng.below(14) {
            0..=3 => {
                h.click(at);
                format!("click {:.0},{:.0}", at.x, at.y)
            }
            4 => {
                h.double_click(at);
                format!("double click {:.0},{:.0}", at.x, at.y)
            }
            5 | 6 => {
                h.move_to(at);
                for pressed in [true, false] {
                    h.events.push(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
                    h.frame();
                }
                h.frame();
                format!("right click {:.0},{:.0}", at.x, at.y)
            }
            7 | 8 => {
                h.held = if rng.chance(30) { Modifiers::ALT } else if rng.chance(30) { Modifiers::SHIFT } else { Modifiers::NONE };
                h.drag(at, to);
                let note = format!("drag {:.0},{:.0} to {:.0},{:.0} holding {:?}", at.x, at.y, to.x, to.y, h.held);
                h.held = Modifiers::NONE;
                note
            }
            9 => {
                let (key, mods) = [
                    (Key::A, Modifiers::COMMAND),
                    (Key::D, Modifiers::COMMAND),
                    (Key::G, Modifiers::COMMAND),
                    (Key::G, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::Z, Modifiers::COMMAND),
                    (Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::C, Modifiers::COMMAND),
                    (Key::V, Modifiers::COMMAND),
                    (Key::V, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::Delete, Modifiers::NONE),
                    (Key::Escape, Modifiers::NONE),
                    (Key::Tab, Modifiers::ALT),
                    (Key::CloseBracket, Modifiers::COMMAND),
                    (Key::OpenBracket, Modifiers::COMMAND | Modifiers::SHIFT),
                    (Key::ArrowLeft, Modifiers::SHIFT),
                    (Key::Num1, Modifiers::COMMAND),
                    (Key::Num3, Modifiers::COMMAND),
                    (Key::K, Modifiers::COMMAND),
                    (Key::Enter, Modifiers::NONE),
                    (Key::F2, Modifiers::NONE),
                ][rng.below(20)];
                h.key(key, mods);
                format!("key {key:?} {mods:?}")
            }
            10 => {
                h.move_to(at);
                let delta = vec2(rng.range(-80.0, 80.0), rng.range(-300.0, 300.0));
                h.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
                h.frame();
                format!("scroll {:.0},{:.0}", delta.x, delta.y)
            }
            11 => {
                let word = ["a", "net", "core", "10.0.0.1", "x\ny", "servers"][rng.below(6)];
                h.events.push(Event::Text(word.into()));
                h.frame();
                format!("type {word:?}")
            }
            12 => {
                h.app.tab = [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data][rng.below(9)];
                h.frame();
                format!("switch to the {:?} tab", h.app.tab)
            }
            _ => {
                let g = h.app.page.min(h.app.doc.pages.len() - 1);
                h.app.selection = h.app.doc.pages[g].shapes.iter().filter(|_| rng.chance(30)).map(|s| Sel::Shape(s.id)).collect();
                h.frame();
                "select some shapes".to_string()
            }
        };
        done.push(what);
        for _ in 0..3 {
            h.frame();
        }
        if let Some(bad) = crate::tests::random_edits::damage(&h.app) {
            let last: Vec<&String> = done.iter().rev().take(8).collect();
            return Err(format!("[{doc_name}, seed {seed}] after action {n}: {bad}. The last actions (newest first): {last:?}"));
        }
        // No window may be bigger than the screen.
        for (_, r) in open_windows(&h) {
            if r.width() > 1441.0 || r.height() > screen_h + 1.0 {
                let last: Vec<&String> = done.iter().rev().take(8).collect();
                return Err(format!("[{doc_name}, seed {seed}] after action {n}: a window is bigger than the screen ({:.0}x{:.0}). The last actions (newest first): {last:?}", r.width(), r.height()));
            }
        }
    }
    // (How much the random use changed the drawing is added up over all the runs, to check that they proved something.)
    RANDOM_USE_CHANGES.fetch_add(h.app.undo.len() + h.app.redo.len(), std::sync::atomic::Ordering::Relaxed);
    // Finally every window must be steady.
    let (first, second) = sizes_after_settling(&mut h);
    for (id, a) in &first {
        if let Some((_, b)) = second.iter().find(|w| w.0 == *id)
            && ((a.width() - b.width()).abs() > 1.0 || (a.height() - b.height()).abs() > 1.0)
        {
            for _ in 0..90 {
                h.frame();
            }
            let third = open_windows(&h);
            if let Some((_, c)) = third.iter().find(|w| w.0 == *id)
                && ((b.width() - c.width()).abs() > 1.0 || (b.height() - c.height()).abs() > 1.0)
            {
                return Err(format!("[{doc_name}, seed {seed}] at the end: a window kept changing size ({:.0}x{:.0} -> {:.0}x{:.0}). The last actions: {:?}", b.width(), b.height(), c.width(), c.height(), done.iter().rev().take(8).collect::<Vec<_>>()));
            }
        }
    }
    Ok(())
}

#[test]
fn using_the_program_at_random_on_a_real_drawing_never_breaks_it() {
    let mut problems = Vec::new();
    for seed in 1..=3u64 {
        if let Err(e) = use_the_program_at_random("example servers", &|a| a.doc = crate::servers::example_servers(), 800.0, 60, seed) {
            problems.push(e);
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(RANDOM_USE_CHANGES.load(std::sync::atomic::Ordering::Relaxed) >= 6, "the random use hardly changed anything, so the test proved little");
}

#[test]
#[ignore = "a longer hunt: cargo test use_the_program_long -- --ignored"]
fn use_the_program_long() {
    let mut problems = Vec::new();
    for seed in 1..=12u64 {
        for (name, doc, h) in [("example servers", 0u8, 800.0f32), ("example network", 1, 600.0), ("sample", 2, 900.0)] {
            let load = move |a: &mut App| match doc {
                0 => a.doc = crate::servers::example_servers(),
                1 => a.doc = crate::examples::example_network(),
                _ => {}
            };
            if let Err(e) = use_the_program_at_random(name, &load, h, 400, seed) {
                problems.push(e);
            }
        }
    }
    assert!(problems.is_empty(), "{} problem(s):\n{}", problems.len(), problems.join("\n"));
    assert!(RANDOM_USE_CHANGES.load(std::sync::atomic::Ordering::Relaxed) >= 100, "the random use hardly changed anything, so the test proved little");
}

/// Typing into the From Neighbors box made its "nothing recognised" message (one long line that could not wrap) stretch the window to 1,532 pixels, wider than
/// the screen (found by the window hunt after the window toolkit was updated to 0.38). The window must stay at its own width whatever is typed.
#[test]
fn from_neighbors_keeps_its_width_when_text_is_typed() {
    use eframe::egui::{Event, Key};
    let mut h = Harness::new();
    h.screen_h = 900.0;
    for _ in 0..3 {
        h.frame();
    }
    h.app.net.topo.open = true;
    for _ in 0..15 {
        h.frame();
    }
    let width = |h: &Harness| open_windows(h).into_iter().map(|(_, r)| r.width()).fold(0.0f32, f32::max);
    let opened = width(&h);
    assert!(opened > 100.0 && opened <= 561.0, "the window opened {opened} wide");
    let (_, r) = open_windows(&h)[0];
    h.click(pos2(r.center().x, r.min.y + 120.0));
    for word in ["a", "net", "10.0", "x y"] {
        h.events.push(Event::Text(word.into()));
        for _ in 0..4 {
            h.frame();
        }
        assert!(width(&h) <= 561.0, "typing {word:?} stretched the window to {}", width(&h));
    }
    h.key(Key::Enter, Modifiers::NONE);
    for _ in 0..6 {
        h.frame();
    }
    assert!(width(&h) <= 561.0, "Enter stretched the window to {}", width(&h));
}
