// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The old spreadsheet formats (.xls, .xlsb, .ods), read again since the spreadsheet reader (calamine) was updated to 0.40.0, the release that fixes
//! RUSTSEC-2026-0628 (crafted files made those parsers panic or ask for unlimited memory). These tests build small real files and crafted bad ones.
//! Also the source of the starting files for the `legacy_sheets` fuzz target.

use std::io::Write;

fn le16(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}

/// One BIFF record: id, length, body.
fn rec(id: u16, body: &[u8]) -> Vec<u8> {
    let mut r = le16(id).to_vec();
    r.extend(le16(body.len() as u16));
    r.extend(body);
    r
}

fn bof(kind: u16) -> Vec<u8> {
    let mut b = le16(0x0600).to_vec();
    b.extend(le16(kind));
    b.extend([0u8; 12]);
    rec(0x0809, &b)
}

/// A Workbook stream with one sheet named "S" whose only cell (row 0, column 0) holds a number; `sheet_pos` overrides where the sheet is said to start.
fn workbook_stream(value: f64, sheet_pos: Option<u32>) -> Vec<u8> {
    let globals = |pos: u32| {
        let mut g = bof(0x0005);
        g.extend(rec(0x0042, &le16(1252)));
        let mut bs = pos.to_le_bytes().to_vec();
        bs.extend([0, 0, 1, 0, b'S']);
        g.extend(rec(0x0085, &bs));
        g.extend(rec(0x000A, &[]));
        g
    };
    let real = globals(0).len() as u32;
    let mut out = globals(sheet_pos.unwrap_or(real));
    out.extend(bof(0x0010));
    let mut n = vec![0u8; 6];
    n.extend(value.to_le_bytes());
    out.extend(rec(0x0203, &n));
    out.extend(rec(0x000A, &[]));
    out
}

/// A compound file (the container of old Excel and Visio files) holding one stream.
fn compound(stream_name: &str, data: &[u8]) -> Vec<u8> {
    let mut c = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
    let mut s = c.create_stream(stream_name).unwrap();
    s.write_all(data).unwrap();
    drop(s);
    c.into_inner().into_inner()
}

/// A small valid .xls: one number, 42.
pub(crate) fn minimal_xls() -> Vec<u8> {
    compound("/Workbook", &workbook_stream(42.0, None))
}

/// A zip with the given parts, stored.
fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn ods_with(rows: &str) -> Vec<u8> {
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\">\
         <office:body><office:spreadsheet><table:table table:name=\"Sheet1\">{rows}</table:table></office:spreadsheet></office:body></office:document-content>"
    );
    let manifest = "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"/>";
    zip_of(&[("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"), ("META-INF/manifest.xml", manifest.as_bytes()), ("content.xml", content.as_bytes())])
}

/// A small valid .ods: a header row (name, ip) and one device.
pub(crate) fn minimal_ods() -> Vec<u8> {
    let cell = |t: &str| format!("<table:table-cell office:value-type=\"string\"><text:p>{t}</text:p></table:table-cell>");
    ods_with(&format!("<table:table-row>{}{}</table:table-row><table:table-row>{}{}</table:table-row>", cell("name"), cell("ip"), cell("core-sw1"), cell("10.0.0.1")))
}

/// A zip shaped like an .xlsb (the parts are there, the records inside are junk): a start for the fuzzer.
pub(crate) fn minimal_xlsb() -> Vec<u8> {
    zip_of(&[
        ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>"),
        ("xl/workbook.bin", &[0x83, 0x01, 0x00, 0x9C, 0x01, 0x00, 0x9D, 0x01, 0x00]),
        ("xl/_rels/workbook.bin.rels", b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>"),
    ])
}

fn read(name: &str, bytes: &[u8]) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let dir = std::env::temp_dir().join(format!("ds_legacy_sheets_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    crate::datalink::read_table_in(&path, "")
}

#[test]
fn real_old_format_files_open() {
    let (h, _) = read("a.xls", &minimal_xls()).expect("the small .xls opens");
    assert_eq!(h, vec!["42".to_string()]);
    let (h, r) = read("a.ods", &minimal_ods()).expect("the small .ods opens");
    assert_eq!((h, r), (vec!["name".to_string(), "ip".to_string()], vec![vec!["core-sw1".to_string(), "10.0.0.1".to_string()]]));
    // The extension in capitals, and an old template, are the same formats.
    assert!(read("A.XLS", &minimal_xls()).is_ok());
    assert!(read("a.xlt", &minimal_xls()).is_ok());
}

/// The crafted files of RUSTSEC-2026-0628 and the like: every one must end as a message or an empty answer, never a crash or a runaway use of memory
/// (the memory guard of `./memguard.sh` stops a test that grows past its limit, which would show as a failure here).
#[test]
fn crafted_old_format_files_are_answered_without_a_crash() {
    // The advisory's own case: a sheet that is said to start far past the end of the stream.
    for pos in [0x7fff_ffffu32, u32::MAX, 0x0000_ffff, 1_000_000] {
        let bytes = compound("/Workbook", &workbook_stream(1.0, Some(pos)));
        let _ = read("pos.xls", &bytes);
    }
    // Records that are shorter than their kind needs (the "read a number from too few bytes" sites): the code page, the date mode, the start, the sheet list,
    // the sheet-name table, the cell kinds.
    for id in [0x0042u16, 0x0022, 0x0809, 0x0085, 0x0017, 0x002F, 0x00FC, 0x0203, 0x027E, 0x00FD, 0x0006, 0x00E5, 0x0018, 0x0031, 0x01B6] {
        for body_len in [0usize, 1, 2, 3] {
            let mut stream = bof(0x0005);
            stream.extend(rec(id, &vec![0xFF; body_len]));
            stream.extend(rec(0x000A, &[]));
            let _ = read("short.xls", &compound("/Workbook", &stream));
        }
    }
    // A string table that promises a million strings in a few bytes, and a file that is only a compound-file header.
    let mut stream = bof(0x0005);
    stream.extend(rec(0x00FC, &[0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF, 0xFF, 0x7F]));
    stream.extend(rec(0x000A, &[]));
    let _ = read("sst.xls", &compound("/Workbook", &stream));
    let _ = read("header.xls", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1");
    // OpenDocument: a cell, a row and a space repeated a billion times (the allocation bug), and rows nested without end.
    let _ = read("repeat.ods", &ods_with("<table:table-row table:number-rows-repeated=\"1000000000\"><table:table-cell table:number-columns-repeated=\"1000000000\" office:value-type=\"string\"><text:p>x</text:p></table:table-cell></table:table-row>"));
    let _ = read("space.ods", &ods_with("<table:table-row><table:table-cell office:value-type=\"string\"><text:p>a<text:s text:c=\"2000000000\"/>b</text:p></table:table-cell></table:table-row>"));
    // .xlsb: a zip of junk records, and one whose record sizes lie.
    let _ = read("junk.xlsb", &minimal_xlsb());
    let _ = read("lie.xlsb", &zip_of(&[("xl/workbook.bin", &[0x83, 0xFF, 0xFF, 0xFF, 0x7F, 0, 0, 0])]));
    // A file of each kind that is plainly not that kind.
    for name in ["not.xls", "not.xlsb", "not.ods"] {
        assert!(read(name, b"this is not a spreadsheet").is_err(), "{name}");
        assert!(read(name, b"").is_err(), "{name} (empty)");
    }
}

/// The size limits still apply to the old formats: a file past 64 MB is refused by size alone, and a zip-based one that unpacks to far too much is stopped
/// while it unpacks.
#[test]
fn old_formats_keep_the_size_limits() {
    let dir = std::env::temp_dir().join(format!("ds_legacy_big_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("huge.xls");
    std::fs::File::create(&big).unwrap().set_len(crate::datalink::MAX_TABLE_FILE_BYTES + 1).unwrap();
    assert!(crate::datalink::read_table_in(&big, "").unwrap_err().contains("larger than"));
    let bomb = dir.join("bomb.ods");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bomb).unwrap());
        z.start_file("content.xml", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..300 {
            z.write_all(&chunk).unwrap();
        }
        z.finish().unwrap();
    }
    assert!(crate::datalink::read_table_in(&bomb, "").is_err());
}
