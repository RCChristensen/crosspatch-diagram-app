// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Entry points for the fuzz targets in `fuzz/`: each takes arbitrary bytes and runs one reader on them, without the panic guard the
//! real program puts around file reading, so that a panic, a hang or a runaway use of memory shows up as a find. Nothing here is
//! called by the program.

use crate::model::*;

/// A scratch file for readers that only take a path (one per process; the fuzzer runs one input at a time).
fn scratch(ext: &str, data: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("crosspatch-fuzz-{}.{ext}", std::process::id()));
    let _ = std::fs::write(&path, data);
    path
}

/// The parts of a small valid .vsdx (made once), so that fuzzing can change one part and keep the zip around it valid.
fn template_parts() -> &'static Vec<(String, Vec<u8>)> {
    static PARTS: std::sync::OnceLock<Vec<(String, Vec<u8>)>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| {
        let doc = crate::templates::build(crate::templates::Template::Network);
        let path = std::env::temp_dir().join(format!("crosspatch-fuzz-template-{}.vsdx", std::process::id()));
        crate::vsdx_write::write(&doc, &path).expect("the template saves");
        let bytes = std::fs::read(&path).unwrap_or_default();
        template_parts_of(&bytes)
    })
}

/// Every part (name and bytes) of a zip file.
pub fn template_parts_of(zip_bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read;
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)) else { return Vec::new() };
    (0..z.len())
        .filter_map(|i| {
            let mut f = z.by_index(i).ok()?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).ok()?;
            Some((f.name().ok()?.to_string(), buf))
        })
        .collect()
}

/// The names of the XML parts of the template, in order: the first byte of a `vsdx_parts` input picks one by number.
pub fn part_names() -> Vec<String> {
    template_parts().iter().map(|(n, _)| n.clone()).filter(|n| n.ends_with(".xml") || n.ends_with(".rels")).collect()
}

/// A valid .vsdx whose one XML part (picked by the first byte) is replaced by the rest of the input. A plain mutated zip is refused at
/// the zip layer almost every time; this goes deep into the XML reading.
pub fn vsdx_parts(data: &[u8]) {
    use std::io::Write;
    let Some((pick, body)) = data.split_first() else { return };
    let names = part_names();
    if names.is_empty() {
        return;
    }
    let target = &names[*pick as usize % names.len()];
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut out);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in template_parts() {
            if w.start_file(name.as_str(), opts).is_err() {
                return;
            }
            let _ = w.write_all(if name == target { body } else { bytes });
        }
        let _ = w.finish();
    }
    let _ = crate::vsdx_read::read_bytes(&out.into_inner());
}

/// A .vsdx (zip of XML parts).
pub fn vsdx(data: &[u8]) {
    let _ = crate::vsdx_read::read_bytes(data);
}

/// A Visio XML 2003 (.vdx) file, converted and then read as a .vsdx.
pub fn vdx(data: &[u8]) {
    if let Ok(zip) = crate::vdx::to_vsdx(data) {
        let _ = crate::vsdx_read::read_bytes(&zip);
    }
}

/// The old binary Visio formats (.vsd, .vss, .vst).
pub fn vsd(data: &[u8]) {
    let _ = crate::vss_convert::convert(data);
}

/// A draw.io / diagrams.net file.
pub fn drawio(data: &[u8]) {
    let _ = crate::drawio::read_text(&String::from_utf8_lossy(data));
}

/// An EMF picture.
pub fn emf(data: &[u8]) {
    let _ = crate::emf::render(data, 128);
}

/// A SQLite database file: its table list and the first table.
pub fn sqlite(data: &[u8]) {
    let path = scratch("sqlite", data);
    let _ = crate::sqlite::tables(&path);
    let _ = crate::sqlite::read_table(&path, None);
    // The entity-relationship diagram reads the same file's table definitions and draws them.
    if let Ok(tables) = crate::sqlite::erd_tables(&path) {
        let _ = crate::erd::erd_page(&tables, &mut crate::model::Document::blank(), "fuzz");
    }
}

/// Diagrams from files: the first byte picks the kind (docker-compose, Kubernetes, Terraform, an Ansible inventory, a JSON tree, a YAML tree), the rest is the file.
pub fn file_graph(data: &[u8]) {
    let Some((kind, rest)) = data.split_first() else { return };
    let text = String::from_utf8_lossy(rest);
    let (name, ext) = match kind % 6 {
        0 => ("docker-compose.yml", "yml"),
        1 => ("app.yaml", "yaml"),
        2 => ("main.tf", "tf"),
        3 => ("inventory", ""),
        4 => ("tree.json", "json"),
        _ => ("tree.yaml", "yaml"),
    };
    if let Ok(g) = crate::filegraph::graph_from_text(name, ext, &text) {
        let index: std::collections::HashMap<&str, usize> = g.nodes.iter().enumerate().map(|(i, n)| (n.key.as_str(), i)).collect();
        let edges: Vec<(usize, usize)> = g.edges.iter().filter_map(|(a, b, _)| Some((*index.get(a.as_str())?, *index.get(b.as_str())?))).collect();
        let _ = crate::filegraph::layer_ranks(g.nodes.len(), &edges);
    }
}

/// A PNG picture opened in the hope of a drawing inside it.
pub fn png_doc(data: &[u8]) {
    let _ = crate::pngdoc::unpack(data);
}

/// A spreadsheet of process steps, read and laid out.
pub fn process_table(data: &[u8]) {
    let rows = crate::datalink::parse_csv(&String::from_utf8_lossy(data));
    if rows.len() >= 2
        && let Ok(steps) = crate::crossfunc::parse_table(&rows[0], &rows[1..])
    {
        let _ = crate::crossfunc::layout_columns(&steps);
    }
}

/// A label laid out with tab stops, columns and a hanging indent: the first bytes are the width (any number at all, NaN too), the columns, the hang and a few
/// tab stops, the rest is the text.
pub fn text_layout(data: &[u8]) {
    if data.len() < 12 {
        return;
    }
    let width = f32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let tabs: Vec<f32> = data[6..10].iter().map(|b| *b as f32 * 7.0).chain([f32::from_le_bytes([data[10], data[11], 0, 0x40])]).collect();
    let text: String = String::from_utf8_lossy(&data[12..]).chars().take(20_000).collect();
    // Space around paragraphs from bytes the tabs also use (one byte value stands for "not a number", which must be treated as none).
    let para = (if data[8] == 255 { f32::NAN } else { data[8] as f32 }, if data[9] == 255 { f32::INFINITY } else { data[9] as f32 * 2.0 });
    let measure = |c: char, _: &CharStyle| if c == '\t' { 0.0 } else { 7.0 };
    let _ = crate::richtext::layout_advanced(&text, &[], &Style::default(), crate::richtext::Marks::default(), &tabs, data[4], data[5], 1.0, para, width, &measure);
}

/// Dates, times, numbers with units and tags typed by a person, one per line.
pub fn date_text(data: &[u8]) {
    for line in String::from_utf8_lossy(data).lines().take(200) {
        let _ = crate::planning::parse_when(line);
        let _ = crate::wizards::parse_date(line);
        let _ = crate::schedules::number_in(line);
        let _ = crate::tags::parse_tags(line);
    }
}

/// A pasted table (CSV).
pub fn csv(data: &[u8]) {
    let _ = crate::datalink::parse_csv(&String::from_utf8_lossy(data));
}

/// An Excel workbook, through the third-party reader.
pub fn workbook(data: &[u8]) {
    // The program catches a panic inside that reader and shows a message (a known overflow in it, found by fuzzing). The fuzzer would still
    // stop at the catch because its own panic handler aborts on any panic, so for this one target the handler is silenced: a panic that
    // escapes the program's catch still unwinds out of this function and the fuzzer aborts on it.
    std::panic::set_hook(Box::new(|_| {}));
    let path = scratch("xlsx", data);
    let _ = crate::datalink::read_table_in(&path, "");
}

/// An old-format spreadsheet (.xls, .xlsb or .ods; the first byte picks which), through the third-party reader: the formats of RUSTSEC-2026-0628.
pub fn legacy_sheets(data: &[u8]) {
    // Silenced as in `workbook`: the program catches a panic inside that reader; one that escapes the catch still unwinds out of here and is a find.
    std::panic::set_hook(Box::new(|_| {}));
    let (ext, body) = match data.split_first() {
        Some((b, rest)) => (["xls", "xlsb", "ods"][(*b % 3) as usize], rest),
        None => return,
    };
    let path = scratch(ext, body);
    let _ = crate::datalink::read_table_in(&path, "");
}

/// A downloaded stencil ZIP (or a single stencil file).
pub fn stencil(data: &[u8]) {
    let path = scratch("zip", data);
    let _ = crate::stencils::import(&[path]);
}

/// A stencil saved in the app's own folder (the only place these files are read from). The input is the stencil's text: it is read once as it is
/// (a damaged packed file) and once packed the way the app packs it. Then every shape is dropped on a page the way a drag from the panel does it
/// (its pictures, its size, the containers around it), and the page is drawn as a picture description with its lines routed.
pub fn saved_stencil(data: &[u8]) {
    const LIMIT: usize = 16 * 1024 * 1024;
    let _ = crate::stencils::unpack_saved_stencil(data, LIMIT);
    let packed = miniz_oxide::deflate::compress_to_vec(data, 1);
    let Some(st) = crate::stencils::unpack_saved_stencil(&packed, LIMIT) else { return };
    let mut doc = Document::blank();
    for it in st.items.iter().take(32) {
        for (k, v) in &it.images {
            doc.images.entry(k.clone()).or_insert_with(|| v.clone());
        }
        let mut s = it.shape.clone();
        s.id = doc.alloc_id();
        s.group = None;
        s.center = eframe::egui::pos2(300.0, 300.0);
        s.size = crate::stencils::dropped_size(s.size);
        doc.pages[0].shapes.push(s);
        doc.pages[0].fit_containers();
    }
    let _ = crate::export::page_to_svg(&doc.pages[0], &doc.images);
    let _ = doc.pages[0].connector_paths();
    let _ = serde_json::to_vec(&st);
}

/// Text for Diagram from Text.
pub fn text_diagram(data: &[u8]) {
    let _ = crate::textdiagram::build(&String::from_utf8_lossy(data), &mut Document::blank());
}

/// A macro file.
pub fn macro_text(data: &[u8]) {
    let _ = crate::macros::parse(&String::from_utf8_lossy(data));
}

/// A ShapeSheet formula (these arrive inside other people's drawings).
pub fn formula(data: &[u8]) {
    let page = Page::new("Page-1".to_string());
    let mut shape = Shape::new(1, ShapeKind::Rectangle, eframe::egui::pos2(100.0, 100.0));
    shape.text = "x".into();
    let _ = crate::shapesheet::eval(&String::from_utf8_lossy(data), &page, &shape);
}

/// The stream parser of the old binary Visio format, on its own (the `vsd` target goes through the whole converter).
pub fn vss_stream(data: &[u8]) {
    let _ = crate::vss_read::parse(data);
}

/// A device picture inside an EMF: the first two bytes are the offsets of the header and the pixels, the rest is the picture.
pub fn emf_dib(data: &[u8]) {
    if data.len() < 4 {
        return;
    }
    let (a, b) = (data[0] as usize, data[1] as usize);
    let body = &data[2..];
    let _ = crate::emf::decode_dib(body, a, b);
    let _ = crate::emf::dib_to_png(body);
}

/// An icon picture for a stencil: the first byte picks the kind (PNG, JPEG, GIF, BMP, SVG), the rest is the file.
pub fn icon(data: &[u8]) {
    // (Silenced for the same reason as in `workbook`: the program catches a panic inside the picture drawing code.)
    std::panic::set_hook(Box::new(|_| {}));
    let Some((k, body)) = data.split_first() else { return };
    let ext = ["png", "jpg", "gif", "bmp", "svg", "svgz"][*k as usize % 6];
    let path = scratch(ext, body);
    let _ = crate::stencils::import(&[path]);
}

/// Pasted network output: the first half is read as neighbor output (CDP, LLDP or CSV), the second as a running configuration.
pub fn config_text(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let mid = text.char_indices().nth(text.chars().count() / 2).map_or(0, |(i, _)| i);
    let _ = crate::topology::parse_both(&text[..mid], &text[mid..], "");
}

/// Server text in three parts: the first third is a pasted host printout (read and put on a shape), the second an inventory table (read and compared with
/// the drawing), the third becomes the data fields of a few shapes (needs, hosts, VMs) for the dependency map and the capacity check.
pub fn server_inventory(data: &[u8]) {
    use crate::model::*;
    let text = String::from_utf8_lossy(data);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let cut = |n: usize| chars.get(chars.len() * n / 3).map_or(text.len(), |c| c.0);
    let (a, b) = (cut(1), cut(2));
    let (paste, table, fields) = (&text[..a], &text[a..b], &text[b..]);
    let inv = crate::servers::parse(paste);
    let mut doc = Document::blank();
    let mut shape = Shape::new(1, ShapeKind::Server, eframe::egui::pos2(100.0, 100.0));
    shape.text = "web01".into();
    crate::servers::apply(&inv, &mut shape);
    let _ = inv.summary();
    // The drawing: the host above, and shapes whose data comes from the third part (each line "label=value", the shape number in front of a ':').
    let mut shapes = vec![shape];
    for (i, line) in fields.lines().take(200).enumerate() {
        let mut s = Shape::new(2 + i as u64, ShapeKind::Server, eframe::egui::pos2((i % 20) as f32 * 30.0, (i / 20) as f32 * 30.0));
        s.size = eframe::egui::vec2(25.0 + (i % 7) as f32 * 60.0, 25.0 + (i % 5) as f32 * 60.0);
        let mut parts = line.splitn(4, ';');
        s.text = parts.next().unwrap_or("").chars().take(40).collect();
        for (label, value) in [crate::servers::DEPENDS_ON, crate::servers::HOST_OF, crate::servers::VCPU].iter().zip(parts.by_ref()) {
            s.data.push(DataField { label: (*label).into(), value: value.chars().take(200).collect() });
        }
        for (label, value) in [crate::servers::RAM, crate::servers::CPU_CORES, crate::servers::CLUSTER].iter().zip(line.rsplit(';')) {
            s.data.push(DataField { label: (*label).into(), value: value.chars().take(60).collect() });
        }
        shapes.push(s);
    }
    if let Some(p) = doc.pages.first_mut() {
        p.shapes = shapes;
    }
    if let Ok(rows) = crate::servers::read_text(table) {
        let _ = crate::servers::compare(&doc, &rows);
    }
    let map = crate::servers::DepMap::build(&doc);
    for i in 0..map.nodes.len().min(50) {
        let _ = (map.blast_radius(i), map.needs_chain(i));
    }
    let _ = (map.startup_order(), map.circles());
    let _ = crate::servers::order_text(&map);
    let _ = crate::servers::analyze(&doc);
}

/// What a person types into the Set subnet box.
pub fn subnet_input(data: &[u8]) {
    let _ = crate::ipcheck::parse_subnet_input(&String::from_utf8_lossy(data));
}

/// A pasted `show ip route`: read, kept on a device, and turned into the routes a trace follows.
pub fn route_table(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let routes = crate::routetable::parse(&text);
    let mut s = Shape::new(1, ShapeKind::Router, eframe::egui::pos2(0.0, 0.0));
    s.text = "r1".into();
    s.data.push(DataField { label: "IP address".into(), value: text.chars().take(200).collect() });
    crate::routetable::put_routes(&mut s, &routes);
    let mut doc = Document::blank();
    doc.pages[0].shapes.push(s);
    let _ = crate::reachability::devs_from_drawing(&doc);
    let _ = crate::routetable::summary(&routes);
}

/// A pasted `show vlan brief`.
pub fn vlan_table(data: &[u8]) {
    let vlans = crate::vlantable::parse(&String::from_utf8_lossy(data));
    let mut s = Shape::new(1, ShapeKind::Switch, eframe::egui::pos2(0.0, 0.0));
    s.text = "sw1".into();
    crate::vlantable::put_vlans(&mut s, &vlans);
    let mut page = Page::new("p".to_string());
    page.shapes.push(s);
    let _ = crate::vlantable::names_on(&page);
}

/// A pasted `show interfaces status`, applied to a small drawing whose lines have port names to match.
pub fn if_status(data: &[u8]) {
    let devs = crate::ifstatus::parse(&String::from_utf8_lossy(data));
    let mut doc = Document::blank();
    let (a, b) = (doc.alloc_id(), doc.alloc_id());
    for (id, name) in [(a, "sw1"), (b, "sw2")] {
        let mut s = Shape::new(id, ShapeKind::Switch, eframe::egui::pos2(0.0, 0.0));
        s.text = name.into();
        doc.pages[0].shapes.push(s);
    }
    let cid = doc.alloc_id();
    let mut c = Connector::new(cid, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    c.start_label = "Gi1/0/1".into();
    c.end_label = "Te1/1/1".into();
    doc.pages[0].connectors.push(c);
    let _ = crate::ifstatus::apply(&mut doc, &devs, Some("sw1"));
    let _ = crate::ifstatus::summary(&devs);
    let _ = crate::ifstatus::parse_speed(&String::from_utf8_lossy(data));
}

/// An Active Directory export: the first line is split into columns like a CSV table and every row read as a distinguished name.
pub fn directory(data: &[u8]) {
    let rows = crate::datalink::parse_csv(&String::from_utf8_lossy(data));
    let _ = crate::wizards::directory_chart(&mut Document::blank(), &rows, [Some(0), Some(1), Some(2), None, None, None], "fuzz");
}

/// A native .diagram file (JSON) opened as the program opens it, then taken through what happens to a drawing next: its links checked, its size judged,
/// every page drawn as a picture description, every line routed, and written out as draw.io.
pub fn diagram_json(data: &[u8]) {
    let Ok(mut doc) = serde_json::from_slice::<crate::model::Document>(data) else { return };
    let _ = crate::pagelinks::sanitize_links(&mut doc);
    if matches!(crate::limits::size_verdict(&doc), crate::limits::SizeVerdict::TooBig(_)) {
        return;
    }
    for page in doc.pages.iter().take(8) {
        let _ = crate::export::page_to_svg(page, &doc.images);
        let _ = page.connector_paths();
    }
    let _ = crate::drawio_write::to_xml(&doc);
}

/// A Microsoft Project XML file read as a table of tasks, and the Gantt chart made from it.
pub fn msproject(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    if let Ok((h, rows)) = crate::msproject::read_text(&text) {
        let col = |name: &str| h.iter().position(|x| x == name);
        let _ = crate::wizards::gantt_with(&mut crate::model::Document::blank(), &rows, [col("Task"), col("Start"), col("End"), None, col("Owner"), col("Percent complete")], col("Depends on"), "fuzz");
    }
}

/// An SVG drawing turned into one shape of outlines (Insert > SVG as Shapes).
pub fn svg_shapes(data: &[u8]) {
    let _ = crate::svgshapes::svg_to_shape(data);
}

/// A running configuration read for routes and interface addresses (the reachability test), and the speed and duplex a port sets.
pub fn reachability(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let devs = crate::reachability::read(&text);
    let mid = text.char_indices().nth(text.chars().count() / 2).map_or(0, |(i, _)| i);
    let from = crate::reachability::addresses_in(&text[..mid]).first().map(|a| a.0);
    let to = crate::reachability::addresses_in(&text[mid..]).first().map(|a| a.0);
    if let (Some(a), Some(b)) = (from, to) {
        let _ = crate::reachability::check(&devs, a, b);
    }
    let _ = crate::reachability::summary(&devs);
}

/// A web, ssh or mail address from a drawing (what the app will open after asking).
pub fn address(data: &[u8]) {
    let _ = crate::pagelinks::allowed_url(&String::from_utf8_lossy(data));
}

#[cfg(test)]
mod target_lists {
    use std::collections::BTreeSet;

    /// Every fuzz target is built (fuzz/Cargo.toml), run by `./fuzz.sh` and given time by `./fuzz_deep.sh`: a target missing from one of them is never
    /// fuzzed by that run (the old-spreadsheet target was missing from the deep run's plan until the assessment of 26 December 2026).
    #[test]
    fn every_fuzz_target_is_in_every_list() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let words = |s: &str| -> BTreeSet<String> { s.split_whitespace().map(String::from).collect() };
        let built: BTreeSet<String> = read("fuzz/Cargo.toml")
            .lines()
            .filter_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"'))
            .filter(|n| *n != "crosspatch-fuzz")
            .map(String::from)
            .collect();
        let quick = words(read("fuzz.sh").lines().find_map(|l| l.strip_prefix("TARGETS=\"")).unwrap().trim_end_matches('"'));
        let deep_script = read("fuzz_deep.sh");
        let plan = deep_script.split("PLAN=\"${PLAN:-").nth(1).and_then(|s| s.split("}\"").next()).unwrap();
        let deep: BTreeSet<String> = plan.lines().filter_map(|l| l.split_whitespace().next()).map(String::from).collect();
        let files: BTreeSet<String> = std::fs::read_dir(root.join("fuzz/fuzz_targets"))
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".rs").map(String::from))
            .collect();
        assert!(built.len() >= 35, "{built:?}");
        assert_eq!(quick, built, "fuzz.sh and fuzz/Cargo.toml list different targets");
        assert_eq!(deep, built, "fuzz_deep.sh and fuzz/Cargo.toml list different targets");
        assert_eq!(files, built, "fuzz/fuzz_targets and fuzz/Cargo.toml hold different targets");
    }
}

#[cfg(test)]
mod seeds {

    fn put(target: &str, name: &str, data: &[u8]) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/corpus").join(target);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), data).unwrap();
    }

    /// Make the good files the fuzzer starts from (`./fuzz.sh` runs this): `cargo test make_fuzz_seeds -- --ignored`.
    #[test]
    #[ignore = "writes the fuzz seed files; run by ./fuzz.sh"]
    fn make_fuzz_seeds() {
        use crate::templates::{ALL, Template, build};
        let tmp = std::env::temp_dir().join("ds_fuzz_seed");
        // Drawings: every starter template as .vsdx and .drawio (also a stencil seed: a .vsdx is a zip the stencil importer opens).
        for (t, name, _) in ALL {
            let doc = build(t);
            let base = name.split_whitespace().next().unwrap_or("t").to_lowercase();
            crate::vsdx_write::write(&doc, &tmp).unwrap();
            let bytes = std::fs::read(&tmp).unwrap();
            put("vsdx", &format!("{base}-{t:?}.vsdx"), &bytes);
            if matches!(t, Template::Network | Template::Flowchart) {
                put("stencil", &format!("{base}.zip"), &bytes);
            }
            crate::drawio_write::write(&doc, &tmp).unwrap();
            put("drawio", &format!("{base}-{t:?}.drawio"), &std::fs::read(&tmp).unwrap());
        }
        // Every XML part of a drawing, each behind the byte that picks it (for the `vsdx_parts` target).
        let mut parts = std::collections::BTreeMap::new();
        for (t, _, _) in ALL {
            crate::vsdx_write::write(&build(t), &tmp).unwrap();
            for (name, bytes) in super::template_parts_of(&std::fs::read(&tmp).unwrap()) {
                parts.entry(name).or_insert(bytes);
            }
        }
        let names = super::part_names();
        for (i, (name, bytes)) in parts.iter().enumerate() {
            if let Some(k) = names.iter().position(|n| n == name) {
                let mut seed = vec![k as u8];
                seed.extend_from_slice(bytes);
                put("vsdx_parts", &format!("part{i}-{k}"), &seed);
            }
        }
        // A Visio XML 2003 file.
        put("vdx", "small.vdx", br##"<?xml version='1.0' encoding='utf-8' ?>
<VisioDocument xmlns='http://schemas.microsoft.com/visio/2003/core'>
 <Colors><ColorEntry IX='0' RGB='#000000'/><ColorEntry IX='24' RGB='#12AB34'/></Colors>
 <StyleSheets><StyleSheet ID='0' NameU='No Style'><Line><LineWeight>0.01</LineWeight><LineColor>0</LineColor><LinePattern>1</LinePattern></Line><Fill><FillForegnd>24</FillForegnd><FillPattern>1</FillPattern></Fill></StyleSheet></StyleSheets>
 <Masters><Master ID='2' NameU='Server box'><Shapes><Shape ID='5' Type='Shape' LineStyle='0' FillStyle='0'>
   <XForm><PinX>0.5</PinX><PinY>0.5</PinY><Width>1</Width><Height>1</Height></XForm>
   <Geom IX='0'><NoFill>0</NoFill><MoveTo IX='1'><X>0</X><Y>0</Y></MoveTo><LineTo IX='2'><X>1</X><Y>0</Y></LineTo><LineTo IX='3'><X>0.5</X><Y>1</Y></LineTo><LineTo IX='4'><X>0</X><Y>0</Y></LineTo></Geom>
 </Shape></Shapes></Master></Masters>
 <Pages><Page ID='0' NameU='Net'>
  <PageSheet><PageProps><PageWidth Unit='IN'>11</PageWidth><PageHeight>8.5</PageHeight></PageProps></PageSheet>
  <Shapes>
   <Shape ID='1' Master='2'><XForm><PinX>2</PinX><PinY>6</PinY></XForm><Text><cp IX='0'/>web01</Text>
     <Prop NameU='IP'><Value Unit='STR'>10.9.9.9</Value><Label>IP Address</Label></Prop></Shape>
   <Shape ID='3' Type='Shape'><XForm1D><BeginX>2.5</BeginX><BeginY>6</BeginY><EndX>5</EndX><EndY>6</EndY></XForm1D><Line><EndArrow>4</EndArrow></Line></Shape>
  </Shapes>
  <Connects><Connect FromSheet='3' FromCell='BeginX' ToSheet='1' ToCell='PinX'/></Connects>
 </Page></Pages>
</VisioDocument>"##);
        // The old binary Visio format starts with this signature; a few bytes give the fuzzer the way in.
        put("vsd", "header", b"Visio (TM) Drawing\r\n\x1a\x00\x00\x00\x00\x00\x00\x00");
        // A small EMF with a polygon.
        let rec = |t: u32, body: &[u8]| {
            let mut v = Vec::new();
            v.extend_from_slice(&t.to_le_bytes());
            v.extend_from_slice(&((8 + body.len()) as u32).to_le_bytes());
            v.extend_from_slice(body);
            v
        };
        let ints = |v: &[i32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        let mut h = vec![0u8; 100];
        h[0..4].copy_from_slice(&1u32.to_le_bytes());
        h[4..8].copy_from_slice(&100u32.to_le_bytes());
        h[8..24].copy_from_slice(&ints(&[0, 0, 99, 99]));
        h[40..44].copy_from_slice(b" EMF");
        h[72..88].copy_from_slice(&ints(&[1000, 1000, 260, 260]));
        let mut emf = h;
        emf.extend(rec(39, &ints(&[1, 0, 0x0000ff, 0])));
        emf.extend(rec(37, &ints(&[1])));
        let mut poly = ints(&[0, 0, 99, 99, 3]);
        for p in [(10i16, 10i16), (90, 10), (50, 90)] {
            poly.extend(p.0.to_le_bytes());
            poly.extend(p.1.to_le_bytes());
        }
        emf.extend(rec(86, &poly));
        emf.extend(rec(14, &ints(&[0, 0, 0])));
        put("emf", "polygon.emf", &emf);
        // A SQLite database, tables and CSV, a workbook.
        put("sqlite", "inventory.sqlite", &std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/inventory.sqlite")).unwrap());
        put("csv", "devices.csv", b"name,ip,site\r\ncore-sw1,10.0.0.1,HQ\r\n\"edge, fw\",10.0.0.254,\"HQ \"\"main\"\"\"\r\n");
        crate::xlsx::write(&tmp, &[crate::xlsx::Sheet { name: "Devices".into(), rows: vec![vec!["name".into(), "ip".into()], vec!["core-sw1".into(), "10.0.0.1".into()]] }]).unwrap();
        put("workbook", "devices.xlsx", &std::fs::read(&tmp).unwrap());
        // The old spreadsheet formats (first byte: 0 = .xls, 1 = .xlsb, 2 = .ods).
        let with = |tag: u8, body: Vec<u8>| {
            let mut v = vec![tag];
            v.extend(body);
            v
        };
        put("legacy_sheets", "small.xls", &with(0, crate::tests::legacy_sheets::minimal_xls()));
        put("legacy_sheets", "junk.xlsb", &with(1, crate::tests::legacy_sheets::minimal_xlsb()));
        put("legacy_sheets", "small.ods", &with(2, crate::tests::legacy_sheets::minimal_ods()));
        // Old Visio stream parser, picture offsets, icons and pasted network output.
        put("vss_stream", "header", b"Visio (TM) Drawing\r\n\x1a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        let mut dib = vec![40u8, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        dib.extend([255u8, 0, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 0, 0, 0, 0]);
        let mut seed = vec![0u8, 40];
        seed.extend(&dib);
        put("emf_dib", "tiny", &seed);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut icon = vec![0u8];
        icon.extend(png.into_inner());
        put("icon", "red.png", &icon);
        let mut svg = vec![4u8];
        svg.extend(b"<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20' fill='#c00'/><circle cx='10' cy='10' r='5' fill='#fff'/></svg>");
        put("icon", "box.svg", &svg);
        // Saved stencils (the app's own folder) as their text: the first few shapes of every built-in set, and an imported icon picture with its picture data.
        for (i, st) in crate::stencils::built_in_sets().into_iter().enumerate() {
            let small = crate::stencils::CustomStencil { items: st.items.into_iter().take(4).collect(), ..st };
            put("saved_stencil", &format!("set{i}"), serde_json::to_string(&small).unwrap().as_bytes());
        }
        let red = std::env::temp_dir().join("ds_fuzz_seed_red.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255])).save(&red).unwrap();
        for st in crate::stencils::import(&[red]).0 {
            put("saved_stencil", "icon", serde_json::to_string(&st).unwrap().as_bytes());
        }
        put("config_text", "arista-lldp", b"leaf1#show lldp neighbors\nPort       Neighbor Device ID       Neighbor Port ID    TTL\nEt1        spine1.example.com       Ethernet3           120\nInterface Ethernet1 detected 1 LLDP neighbors:\n  - Port ID type: Interface name (5)\n    Port ID        : \"Ethernet3\"\n  - System Name: \"spine1.example.com\"\n    Management Address     : 10.0.0.1\n");
        put("config_text", "juniper-lldp", b"admin@edge1> show lldp neighbors\nLocal Interface    Parent Interface    Chassis Id          Port info          System Name\nge-0/0/0           -                   00:11:22:33:44:55   ge-0/0/1           sw2\nLocal Interface    : ge-0/0/0\nPort ID            : ge-0/0/1\nSystem name        : sw2.example.net\n");
        put("config_text", "aruba-lldp", b"cx1# show lldp neighbor-info\nLOCAL-PORT  CHASSIS-ID          PORT-ID       PORT-DESC            TTL    SYS-NAME\n1/1/1       aa:bb:cc:dd:ee:ff   1/1/48        1/1/48               120    core-sw\nPort                          : 1/1/1\nNeighbor Chassis-Name         : core-sw\nNeighbor Port-ID              : 1/1/48\n  LocalPort | ChassisId                 PortId PortDescr SysName\n  1         | 00 11 22 33 44 55         1      1         sw2\n");
        put("config_text", "mikrotik-neighbors", b"[admin@mt1] > /ip neighbor print\n#  INTERFACE  ADDRESS   MAC-ADDRESS        IDENTITY  VERSION  BOARD\n0  ether1     10.0.0.2  AA:BB:CC:DD:EE:FF  sw2       7.13     CRS326\n");
        put("config_text", "cdp", b"Device ID: sw2\nInterface: Gi1/0/1, Port ID (outgoing port): Gi1/0/2\nPlatform: cisco WS-C3850, Capabilities: Switch\nIP address: 10.0.0.2\n---\nhostname sw1\ninterface Gi1/0/1\n description to sw2\n ip address 10.0.0.1 255.255.255.0\n");
        put("config_text", "junos", b"set system host-name edge-sw1\nset interfaces ge-0/0/0 description \"to core1 xe-0/0/1\"\nset interfaces ge-0/0/0 unit 0 family inet address 10.1.1.1/30\nset interfaces ge-0/0/1 unit 0 family ethernet-switching interface-mode access\nset interfaces ge-0/0/1 unit 0 family ethernet-switching vlan members users\nset vlans users vlan-id 10\nset routing-options static route 0.0.0.0/0 next-hop 10.1.1.2\n");
        put("config_text", "fortigate", b"#config-version=FGT60F-7.2.5\nconfig system global\n    set hostname \"fw-hq\"\nend\nconfig system interface\n    edit \"lan\"\n        set ip 10.0.0.1 255.255.255.0\n        set description \"to sw1\"\n    next\nend\nconfig router static\n    edit 1\n        set gateway 10.0.0.254\n    next\nend\nconfig firewall policy\nend\n");
        put("config_text", "fortiswitch", b"config system global\n    set hostname \"fsw-1\"\nend\nconfig switch vlan\n    edit 10\n    next\nend\nconfig switch interface\n    edit \"port1\"\n        set native-vlan 10\n        set allowed-vlans 10,20\n    next\nend\nconfig switch trunk\n    edit \"trunk1\"\n        set members \"port1\" \"port2\"\n    next\nend\n");
        put("config_text", "mikrotik", b"# by RouterOS 7.13\n/interface ethernet\nset [ find default-name=ether1 ] comment=\"to isp\" name=ether1-wan\n/interface bridge port\nadd bridge=bridge1 interface=ether3 pvid=10\n/ip address\nadd address=203.0.113.2/30 interface=ether1-wan\n/ip route\nadd dst-address=0.0.0.0/0 gateway=203.0.113.1\n/system identity\nset name=mt-edge\n");
        put("config_text", "aruba", b"!Version ArubaOS-CX FL.10.09\nhostname cx1\nvlan 10\n    name Users\ninterface lag 1\n    vlan trunk allowed 10,20\ninterface 1/1/1\n    lag 1\ninterface 1/1/2\n    vlan access 10\ninterface vlan 10\n    ip address 10.10.0.1/24\n");
        // Diagrams from files, process tables, pictures with a drawing inside, label layouts and typed dates.
        let kinded = |k: u8, t: &[u8]| {
            let mut v = vec![k];
            v.extend_from_slice(t);
            v
        };
        put("file_graph", "compose", &kinded(0, b"services:\n  web:\n    image: nginx\n    ports:\n      - \"80:80\"\n    depends_on:\n      - db\n    networks: [front]\n  db:\n    image: postgres\n    volumes:\n      - data:/var/lib\nnetworks:\n  front: {}\nvolumes:\n  data:\n"));
        put("file_graph", "k8s", &kinded(1, b"apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: shop\nspec:\n  template:\n    metadata:\n      labels:\n        app: shop\n    spec:\n      containers:\n        - name: shop\n          image: shop:1\n---\napiVersion: v1\nkind: Service\nmetadata:\n  name: shop-svc\nspec:\n  selector:\n    app: shop\n"));
        put("file_graph", "terraform", &kinded(2, b"resource \"aws_vpc\" \"main\" {\n  cidr_block = \"10.0.0.0/16\"\n}\nresource \"aws_subnet\" \"a\" {\n  vpc_id = aws_vpc.main.id\n}\n"));
        put("file_graph", "inventory", &kinded(3, b"[web]\nweb1 ansible_host=10.0.0.11\n[prod:children]\nweb\n"));
        put("file_graph", "tree", &kinded(4, br#"{"name":"CEO","reports":[{"name":"CTO"},{"name":"CFO"}]}"#));
        put("file_graph", "yaml_tree", &kinded(5, b"name: Boss\nreports:\n  - name: A\n  - name: B\n"));
        put("process_table", "steps", b"Step ID,Description,Next Step ID,Connector Label,Shape Type,Function,Phase\n1,Start,2,,Start,Sales,Plan\n2,Check,\"3,4\",Yes|No,Decision,Finance,Plan\n3,Ship,5,,Process,Warehouse,Run\n4,Refuse,5,,Document,Sales,Run\n5,End,,,End,Sales,Run\n");
        {
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
            put("png_doc", "plain.png", &png.into_inner());
            let packed = crate::pngdoc::pack(&crate::model::Document::blank()).unwrap();
            let embedded = crate::export::encode_png_with(&image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255])), 96.0, Some(&packed)).unwrap();
            put("png_doc", "with_drawing.png", &embedded);
        }
        let mut layout = Vec::new();
        layout.extend(300.0f32.to_le_bytes());
        layout.extend([2u8, 1, 10, 20, 0, 0, 5, 1]);
        layout.extend(b"Name\tRole\tSite\nAlice\tAdmin\tHQ\nA long paragraph that has to wrap onto more lines than one\n");
        put("text_layout", "table", &layout);
        put("date_text", "dates", b"2027-01-10 22:30\n10/1/2027 08:00\n9 Nov 2026\n1.2 kW\n350 W\ncore, dmz, needs review\n2028-02-29T06:05\n");
        put("server_inventory", "linux", b"hostnamectl\n   Static hostname: web01\n  Operating System: Ubuntu 22.04 LTS\nip a\n    inet 10.0.5.20/24 brd 10.0.5.255 scope global eth0\nlscpu\nCPU(s):  8\nMem:  15987  3000  10000\n/dev/sda2  100G  40G  55G  43% /\n  nginx.service loaded active running web\nName,IP Address,Num CPU,Memory MB\nweb01.corp.local,10.0.5.20,8,16384\napp07,10.0.5.40,4,8192\nweb01;app;2;4\ndb01;;;storage;;\napp;db01;4;8;16;prod\n");
        put("server_inventory", "windows", b"Host Name: FILESRV02\nOS Name: Microsoft Windows Server 2022\nTotal Physical Memory: 32,767 MB\nNumberOfLogicalProcessors : 12\nIPv4 Address. . . : 10.0.9.30\nStatus Name DisplayName\nRunning Spooler Print Spooler\nname\tip\tcpu\tram\nfilesrv02\t10.0.9.30\t12\t32\nfilesrv02;web01;12;32;\n");
        put("config_text", "csv", b"local,port,remote,remote port\nsw1,Gi1/0/1,sw2,Gi1/0/2\nhostname core\nvlan 10\n name users\n");
        for (i, t) in ["10.1.0.0/24", "10.1.0.0 255.255.255.0", "/24", "255.255.255.0", "10.1.0.1/33", "0.0.0.0/0"].iter().enumerate() {
            put("subnet_input", &format!("s{i}"), t.as_bytes());
        }
        put("route_table", "ios", b"core#show ip route\nS*    0.0.0.0/0 [1/0] via 10.0.0.1\n      10.0.0.0/8 is variably subnetted, 4 subnets, 3 masks\nC        10.1.0.0/24 is directly connected, Vlan10\nL        10.1.0.1/32 is directly connected, Vlan10\nO IA     10.4.0.0/24 [110/30] via 10.1.0.3, 2d03h, GigabitEthernet1/0/1\n      172.16.0.0/24 is subnetted, 2 subnets\nS        172.16.2.0 [1/0] via 10.1.0.9\n");
        put("route_table", "nxos", b"10.1.1.0/24, ubest/mbest: 1/0, attached\n    *via 10.1.1.1, Vlan10, [0/0], 1w, direct\n10.9.0.0/16, ubest/mbest: 1/0\n    *via 10.1.1.254, [1/0], 1w, static\n");
        put("vlan_table", "brief", b"sw1#show vlan brief\n\nVLAN Name                             Status    Ports\n---- -------------------------------- --------- -------------------------------\n1    default                          active    Gi1/0/1, Gi1/0/2\n                                                Gi1/0/4\n10   Users                            active    Gi1/0/5\n20   Voice                            active\n1002 fddi-default                     act/unsup\n");
        put("if_status", "ios", b"core1#show interfaces status\nPort      Name               Status       Vlan       Duplex  Speed Type\nTe1/1/1   to dist1           connected    trunk      full    a-10G SFP-10GBase-SR\nGi1/0/1   to acc a1          connected    trunk      a-full  a-1000 10/100/1000BaseTX\nGi1/0/2                      notconnect   1          auto    auto  10/100/1000BaseTX\nGi1/0/3   spare              err-disabled 1          auto    auto  10/100/1000BaseTX\nsw2#sh int status\nEth1/1        --                 connected 1         full    25G     SFP-H25GB-CU3M\n");
        put("directory", "ad", b"DistinguishedName,ObjectClass,Name\n\"OU=Sales,DC=corp,DC=local\",organizationalUnit,Sales\n\"CN=Smith\\, Ann,OU=Sales,DC=corp,DC=local\",user,Ann Smith\n\"CN=PC-0042,OU=Workstations,OU=Sales,DC=corp,DC=local\",computer,\n\"CN=Admin,CN=Users,DC=corp,DC=local\",user,\n");
        put("diagram_json", "example", serde_json::to_string(&crate::examples::example_network()).unwrap_or_default().as_bytes());
        {
            // A drawing that uses guide lines and a label slid along its line, so changes to those fields start from a real file.
            let mut doc = crate::model::Document::sample();
            if let Some(p) = doc.pages.first_mut() {
                p.ruler_guides = vec![crate::rulerguides::RulerGuide { vertical: true, pos: 240.0 }, crate::rulerguides::RulerGuide { vertical: false, pos: 120.5 }];
                if let Some(c) = p.connectors.first_mut() {
                    c.text = "uplink".into();
                    c.label_at = Some(0.8);
                    c.style.cap = crate::model::LineCap::Round;
                    c.style.join = crate::model::LineJoin::Bevel;
                }
                // A line joined to another line, and a shape with its label at the bottom, turned and with a margin and a middle gradient color.
                if let (Some(first), Some(last)) = (p.connectors.first().map(|c| c.id), p.connectors.last_mut()) {
                    last.to = crate::model::End::Line { conn: first, t: 0.4 };
                }
                if let Some(s) = p.shapes.first_mut() {
                    s.style.valign = crate::model::VAlign::Bottom;
                    s.style.text_dir = crate::model::TextDir::Down;
                    s.style.margin = 6;
                    s.style.fill2 = Some(eframe::egui::Color32::from_rgb(10, 20, 200));
                    s.style.fill_mid = Some(eframe::egui::Color32::from_rgb(250, 250, 0));
                }
            }
            put("diagram_json", "guides", serde_json::to_string(&doc).unwrap_or_default().as_bytes());
        }
        put("diagram_json", "sample", serde_json::to_string(&crate::model::Document::sample()).unwrap_or_default().as_bytes());
        put("msproject", "project", b"<Project xmlns=\"http://schemas.microsoft.com/project\"><Resources><Resource><UID>1</UID><Name>Ann</Name></Resource></Resources><Tasks><Task><UID>1</UID><Name>Survey</Name><Start>2026-01-05T08:00:00</Start><Finish>2026-01-16T17:00:00</Finish></Task><Task><UID>2</UID><Name>Install</Name><Start>2026-01-19T08:00:00</Start><Finish>2026-02-13T17:00:00</Finish><PredecessorLink><PredecessorUID>1</PredecessorUID></PredecessorLink></Task></Tasks><Assignments><Assignment><TaskUID>1</TaskUID><ResourceUID>1</ResourceUID></Assignment></Assignments></Project>");
        put("svg_shapes", "logo", br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50"><rect width="50" height="50" fill="#f00"/><circle cx="75" cy="25" r="20" fill="none" stroke="#00f" stroke-width="4"/><path d="M 10 10 C 20 0 30 0 40 10 Q 25 40 10 10 Z" fill="#0f0" transform="rotate(10)"/><g opacity="0.5"><ellipse cx="20" cy="20" rx="9" ry="4"/></g><linearGradient id="g"><stop offset="0" stop-color="#123"/></linearGradient><rect x="60" width="30" height="30" fill="url(#g)"/></svg>"##);
        put("route_table", "aruba-cx", b"cx1# show ip route\nPrefix              Nexthop          Interface     VRF(egress)       Origin/                    Distance/    Age\n---------------------------------------------------------------------------------------------\n10.1.0.0/24         -                vlan10        -                 C                          [0/0]        00h:05m:06s\n0.0.0.0/0           10.0.0.1         1/1/1         -                 S                          [1/0]        00h:05m:06s\n");
        put("route_table", "juniper", b"admin@r1> show route\ninet.0: 2 destinations, 2 routes (2 active, 0 holddown, 0 hidden)\n+ = Active Route, - = Last Active, * = Both\n0.0.0.0/0          *[Static/5] 1d 02:03:04\n                    > to 10.0.0.1 via ge-0/0/0.0\n10.1.0.0/24        *[Direct/0] 1d 02:03:04\n                    > via ge-0/0/1.0\n");
        put("route_table", "mikrotik", b"[admin@mt1] > /ip route print\n#      DST-ADDRESS        PREF-SRC        GATEWAY            DISTANCE\n0 A S  0.0.0.0/0                          10.0.0.1                  1\n1 ADC  10.1.0.0/24        10.1.0.1        bridge1                   0\n");
        put("vlan_table", "aruba-cx", b"cx1# show vlan\nVLAN  Name           Status   Reason          Reserved       Ports\n1     DEFAULT_VLAN_1 up       ok              static         1/1/1\n10    Users          up       ok              static         1/1/2\n");
        put("vlan_table", "arubaos-switch", b"  VLAN ID Name                             | Status     Voice Jumbo\n  ------- -------------------------------- + ---------- ----- -----\n  1       DEFAULT_VLAN                     | Port-based No    No\n  10      Users                            | Port-based No    No\n");
        put("vlan_table", "juniper", b"admin@sw1> show vlans\nRouting instance        VLAN name             Tag          Interfaces\ndefault-switch          Users                 10\n                                                           ge-0/0/1.0*\n");
        put("if_status", "aruba-cx", b"cx1# show interface brief\nPort      Native  Mode   Type         Enabled Status  Reason                 Speed   Description\n1/1/1     1       access 1GbT         yes     up                             1000    uplink\n1/1/2     1       access --           no      down    Administratively down  --      spare\n");
        put("if_status", "arubaos-switch", b"sw1# show interfaces brief\n  Port  Type      | Alert     Enabled Status Mode       Mode  Ctrl Limit\n  ----- --------- + --------- ------- ------ ---------- ----- ---- ------\n  1     100/1000T | No        Yes     Up     1000FDx    Auto  off  0\n");
        put("if_status", "juniper-terse", b"admin@sw1> show interfaces terse\nInterface               Admin Link Proto    Local                 Remote\nge-0/0/0                up    up\nge-0/0/1                up    down\n");
        put("reachability", "juniper", b"set system host-name jr1\nset interfaces ge-0/0/0 unit 0 family inet address 10.1.0.1/24\nset routing-options static route 10.9.0.0/16 next-hop 10.1.0.254\nset protocols ospf area 0.0.0.0 interface ge-0/0/1.0\n10.1.0.50\n10.9.0.77\n");
        put("reachability", "fortigate", b"config system global\n    set hostname \"fw1\"\nend\nconfig router static\n    edit 1\n        set gateway 10.1.0.254\n    next\nend\n10.1.0.50\n8.8.8.8\n");
        put("reachability", "mikrotik", b"/system identity\nset name=mt1\n/ip route\nadd dst-address=0.0.0.0/0 gateway=10.1.0.254\n10.1.0.50\n8.8.8.8\n");
        put("reachability", "cfg", b"hostname r1\ninterface Gi0/0\n ip address 10.1.0.1 255.255.255.0\n speed 1000\n duplex full\ninterface Gi0/1\n ip address 10.0.0.1 255.255.255.252\nip route 10.2.2.0 255.255.255.0 10.0.0.2\nip route 0.0.0.0 0.0.0.0 10.0.0.2\nrouter ospf 1\nend\n10.1.0.10\n10.2.2.20\n");
        // Text languages.
        put("text_diagram", "sample", crate::textdiagram::SAMPLE.as_bytes());
        put("text_diagram", "styles", b"flowchart LR\nA[[x]] -- hello --> B[(db)] ==> C((o)); C -.-> D{d}\n");
        put("macro_text", "sample", b"select where Status = Down\nset fill red\nbold on\nselect text core\nmove 10 20\n");
        for (i, f) in ["=Width*2", "=IF(Width>100, 1, 2)", "=Sheet.1!PinX+Height/3", "=\"a\"&\"b\"", "=SQRT(ABS(-4))", "=PNT(1,2)"].iter().enumerate() {
            put("formula", &format!("f{i}"), f.as_bytes());
        }
        for (i, u) in ["https://example.com/a?b=c", "ssh://user@host:22", "mailto:a@b.co", "javascript:alert(1)", "telnet://x", "https://user:pw@h/"].iter().enumerate() {
            put("address", &format!("u{i}"), u.as_bytes());
        }
        let _ = std::fs::remove_file(&tmp);
    }
}
