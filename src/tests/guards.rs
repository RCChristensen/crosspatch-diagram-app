// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Every way a file can come into the program runs its reader under the panic guard, so a damaged file gives a message and never ends the program
//! (found by the 2026-12-22 audit: stencil import, Link Data, the database diagram, the infrastructure readers and the picture and EMF decoders
//! had no guard, while File > Open did). The tests force a panic inside the guard (`limits::force_reader_panics`) and check what each way in does.
//! Also here: the size limits added by the same audit (text drawings, the app's own settings files, a picture on the clipboard), and that a
//! linked picture can never pull in the app's own private files.

use crate::app::App;
use crate::limits::{self, force_reader_panics};
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dpp_guards_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn tiny_png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 40, 60, 255])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn reader_failed<T: std::fmt::Debug>(r: Result<T, String>, what: &str) {
    match r {
        Err(e) => assert!(e.contains("the reader failed"), "{what}: wrong message: {e}"),
        Ok(v) => panic!("{what}: a reader panic was not caught ({v:?})"),
    }
}

#[test]
fn every_file_reader_that_returns_an_error_turns_a_panic_into_a_message() {
    let dir = scratch("readers");
    let anywhere = dir.join("nothing.csv");
    {
        let _forced = force_reader_panics();
        reader_failed(crate::datalink::read_table_in(&anywhere, ""), "Link Data (CSV, spreadsheets, Project XML)");
        reader_failed(crate::datalink::read_table_in(&dir.join("x.sqlite"), ""), "Link Data (database)");
        reader_failed(crate::sqlite::read_table(&dir.join("x.sqlite"), None), "database table");
        reader_failed(crate::sqlite::tables(&dir.join("x.sqlite")), "database table list");
        reader_failed(crate::sqlite::erd_tables(&dir.join("x.sqlite")), "database diagram");
        reader_failed(crate::filegraph::read_file(&dir.join("docker-compose.yml")), "infrastructure files");
        for ext in ["vsdx", "vsd", "vdx", "drawio", "xml", "png", "diagram"] {
            reader_failed(App::load_file(&dir.join(format!("a.{ext}")), ext), ext);
        }
    }
    // Without the forced panic the same calls give their ordinary errors, so the tests above prove the guard and not some other failure.
    assert!(crate::datalink::read_table_in(&anywhere, "").is_err_and(|e| !e.contains("the reader failed")));
    assert!(crate::filegraph::read_file(&dir.join("docker-compose.yml")).is_err_and(|e| !e.contains("the reader failed")));
}

#[test]
fn stencil_import_survives_a_reader_that_panics_on_a_file() {
    let dir = scratch("stencils");
    for name in ["a.vssx", "b.vsx", "c.vss"] {
        std::fs::write(dir.join(name), b"not really a stencil").unwrap();
    }
    let report = {
        let _forced = force_reader_panics();
        crate::stencils::import(std::slice::from_ref(&dir)).1
    };
    assert!(report.matches("the reader failed").count() >= 3, "each of the three files is reported, none ends the import: {report}");
    let plain = crate::stencils::import(&[dir]).1;
    assert!(!plain.contains("the reader failed"), "{plain}");
}

#[test]
fn picture_decoding_and_emf_drawing_skip_the_one_picture_when_they_panic() {
    let png = tiny_png();
    assert!(limits::decode_picture(&png).is_some());
    assert!(crate::stencils::picture_item(Path::new("logo.png"), png.clone()).is_some());
    {
        let _forced = force_reader_panics();
        assert!(limits::decode_picture(&png).is_none(), "a picture whose decoder panics is skipped");
        assert!(crate::stencils::picture_item(Path::new("logo.png"), png.clone()).is_none(), "Insert > Picture, drops and linked pictures");
    }
    assert!(limits::decode_picture(&png).is_some(), "the switch is off again after the test");
}

#[test]
fn a_text_drawing_over_64_mb_is_refused_before_it_is_read() {
    let dir = scratch("big");
    let cap = limits::MAX_TEXT_DRAWING_BYTES;
    assert_eq!(cap, 64 * 1024 * 1024);
    for ext in ["diagram", "drawio", "xml", "vdx", "vtx"] {
        let f = std::fs::File::create(dir.join(format!("big.{ext}"))).unwrap();
        f.set_len(cap + 1).unwrap(); // a sparse file: no disk is used
        let r = App::load_file(&dir.join(format!("big.{ext}")), ext);
        assert!(r.as_ref().is_err_and(|e| e.contains("larger than 64 MB")), "{ext}: {r:?}");
    }
    // One at the limit is read (and then found not to be a drawing, which is a different message).
    let f = std::fs::File::create(dir.join("edge.diagram")).unwrap();
    f.set_len(cap).unwrap();
    assert!(App::load_file(&dir.join("edge.diagram"), "diagram").is_err_and(|e| !e.contains("larger than")));
}

#[test]
fn a_draw_io_file_with_the_xml_extension_is_read_once_and_still_opens() {
    let dir = scratch("xml");
    let p = dir.join("net.xml");
    std::fs::write(&p, r##"<mxfile><diagram name="A" id="a"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="2" value="sw1" style="rounded=1;" vertex="1" parent="1"><mxGeometry x="10" y="10" width="80" height="40" as="geometry"/></mxCell></root></mxGraphModel></diagram></mxfile>"##).unwrap();
    let (doc, note) = App::load_file(&p, "xml").unwrap();
    assert!(note.contains("draw.io") && doc.pages[0].shapes.iter().any(|s| s.text == "sw1"));
}

#[test]
fn the_apps_own_settings_files_are_ignored_when_they_are_absurdly_large() {
    let dir = scratch("settings");
    let big = dir.join("privacy.json");
    let f = std::fs::File::create(&big).unwrap();
    f.set_len(limits::MAX_SETTINGS_BYTES + 1).unwrap();
    assert!(limits::read_text_capped(&big, limits::MAX_SETTINGS_BYTES).is_err_and(|e| e.contains("larger than 8 MB")));
    // A normal one is read.
    let ok = dir.join("ok.json");
    std::fs::write(&ok, "{\"dark\":true}").unwrap();
    assert_eq!(limits::read_text_capped(&ok, limits::MAX_SETTINGS_BYTES).unwrap(), "{\"dark\":true}");
    // A file that is not text is an error, not a panic.
    std::fs::write(dir.join("bin.json"), [0xff, 0xfe, 0x00]).unwrap();
    assert!(limits::read_text_capped(&dir.join("bin.json"), limits::MAX_SETTINGS_BYTES).is_err());
    // The recent-drawings list, which already had its own cap, and a stencil-folders file go back to their defaults.
    assert!(crate::recent::Recent::at(big.clone()).items.is_empty());
}

#[test]
fn a_picture_on_the_clipboard_with_tens_of_millions_of_pixels_is_not_pasted() {
    assert!(!limits::clipboard_picture_too_big(7680, 4320), "an 8K screen is 33 million pixels and is fine");
    assert!(!limits::clipboard_picture_too_big(8000, 8000), "64 million is the limit itself");
    assert!(limits::clipboard_picture_too_big(8001, 8000));
    assert!(limits::clipboard_picture_too_big(100_000, 100_000));
    assert!(limits::clipboard_picture_too_big(usize::MAX, usize::MAX), "nothing overflows");
}

#[test]
fn a_linked_picture_cannot_pull_in_the_apps_own_files() {
    let dir = scratch("linked");
    let pic = dir.join("logo.png");
    std::fs::write(&pic, tiny_png()).unwrap();
    let mut app = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
    app.doc = crate::model::Document::blank();
    let id = app.insert_linked_picture(&pic).expect("inserted");
    let images_before = app.doc.images.len();
    // A drawing from someone else may point the link at any file: the recent list, a recovery copy, the settings.
    for target in ["recent.json", "privacy.json", "recovery.json", "history.meta"] {
        let secret = dir.join(target);
        std::fs::write(&secret, "{\"paths\":[\"/Users/someone/private.vsdx\"]}").unwrap();
        let shape = app.cur_mut().shape_mut(id).unwrap();
        for d in shape.data.iter_mut() {
            if d.label == crate::linkedpic::LINK_FIELD {
                d.value = secret.to_string_lossy().to_string();
            }
            if d.label == crate::linkedpic::LINK_DATE {
                d.value = "1".into(); // a different stamp, so the file is looked at
            }
        }
        let report = app.update_linked_pictures();
        assert_eq!(report.updated, 0, "{target}: nothing from a file that is not a picture is added");
        assert_eq!(report.missing, 1, "{target}");
        assert_eq!(app.doc.images.len(), images_before, "{target}: no new data in the drawing");
        assert!(!app.doc.images.values().any(|v| v.contains("private")), "{target}");
    }
    // The same for a link to something that is not a file at all.
    let shape = app.cur_mut().shape_mut(id).unwrap();
    for d in shape.data.iter_mut() {
        if d.label == crate::linkedpic::LINK_FIELD {
            d.value = dir.to_string_lossy().to_string();
        }
    }
    assert_eq!(app.update_linked_pictures().missing, 1);
}
