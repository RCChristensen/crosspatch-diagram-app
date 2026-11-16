//! Entry points for the fuzz targets in `fuzz/`: each takes arbitrary bytes and runs one reader on them, without the panic guard the
//! real program puts around file reading, so that a panic, a hang or a runaway use of memory shows up as a find. Nothing here is
//! called by the program.

use crate::model::*;

/// A scratch file for readers that only take a path (one per process; the fuzzer runs one input at a time).
fn scratch(ext: &str, data: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("diagramcraft-fuzz-{}.{ext}", std::process::id()));
    let _ = std::fs::write(&path, data);
    path
}

/// The parts of a small valid .vsdx (made once), so that fuzzing can change one part and keep the zip around it valid.
fn template_parts() -> &'static Vec<(String, Vec<u8>)> {
    static PARTS: std::sync::OnceLock<Vec<(String, Vec<u8>)>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| {
        let doc = crate::templates::build(crate::templates::Template::Network);
        let path = std::env::temp_dir().join(format!("diagramcraft-fuzz-template-{}.vsdx", std::process::id()));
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
}

/// A pasted table (CSV).
pub fn csv(data: &[u8]) {
    let _ = crate::features2::parse_csv(&String::from_utf8_lossy(data));
}

/// An Excel workbook, through the third-party reader.
pub fn workbook(data: &[u8]) {
    let path = scratch("xlsx", data);
    let _ = crate::features2::read_table_in(&path, "");
}

/// A downloaded stencil ZIP (or a single stencil file).
pub fn stencil(data: &[u8]) {
    let path = scratch("zip", data);
    let _ = crate::stencils::import(&[path]);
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

/// A web, ssh or mail address from a drawing (what the app will open after asking).
pub fn address(data: &[u8]) {
    let _ = crate::pagelinks::allowed_url(&String::from_utf8_lossy(data));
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
