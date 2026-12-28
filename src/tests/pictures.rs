// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A permanent picture test: every built-in template and the example network are drawn to a small picture, and a coarse "signature" of each page (the
//! average brightness of a 16 by 10 grid of the picture) is compared with the one saved in `testdata/picture_signatures.txt`. A change that breaks
//! drawing (blank pages, shapes in the wrong place, a missing fill) moves the signature and fails here, while font and anti-aliasing differences between
//! Macs are too small to show in a grid this coarse.
//!
//! After a change that is *meant* to alter how pages look, run the test with `UPDATE_PICTURES=1` set once to save the new signatures, and look at
//! the pictures (`--screenshot`) to be sure they are right before committing the new file.

use crate::export::render_page;
use crate::model::*;

const COLS: u32 = 16;
const ROWS: u32 = 10;
/// A cell may differ by this much (of 0 to 255) from the saved one.
const CELL_TOLERANCE: i32 = 14;
/// How many cells may differ by more than that before the page counts as changed.
const CELLS_ALLOWED_OFF: usize = 6;
const FILE: &str = "src/testdata/picture_signatures.txt";

fn signature(img: &image::RgbaImage) -> Vec<u8> {
    let (w, h) = (img.width().max(1), img.height().max(1));
    let mut out = Vec::new();
    for r in 0..ROWS {
        for c in 0..COLS {
            let (x0, x1) = (c * w / COLS, ((c + 1) * w / COLS).max(c * w / COLS + 1).min(w));
            let (y0, y1) = (r * h / ROWS, ((r + 1) * h / ROWS).max(r * h / ROWS + 1).min(h));
            let (mut sum, mut n) = (0u64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = img.get_pixel(x, y).0;
                    // Transparent counts as white (the page is drawn on white).
                    let a = p[3] as u64;
                    let lum = (p[0] as u64 * 30 + p[1] as u64 * 59 + p[2] as u64 * 11) / 100;
                    sum += (lum * a + 255 * (255 - a)) / 255;
                    n += 1;
                }
            }
            out.push((sum / n.max(1)) as u8);
        }
    }
    out
}

fn drawings() -> Vec<(String, Document)> {
    let mut v: Vec<(String, Document)> = crate::templates::ALL.iter().map(|(t, name, _)| (name.to_string(), crate::templates::build(*t))).collect();
    v.push(("Sample".into(), Document::sample()));
    v
}

fn all_signatures() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for (name, doc) in drawings() {
        for (i, page) in doc.pages.iter().enumerate().filter(|(_, p)| !p.is_background) {
            let img = render_page(page, &doc.images, 0.2).expect("every built-in page can be drawn");
            out.push((format!("{name} / page {}", i + 1), signature(&img)));
        }
    }
    out
}

fn parse(text: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (name, hex) = l.rsplit_once('\t')?;
            let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()).collect();
            Some((name.to_string(), bytes))
        })
        .collect()
}

#[test]
fn every_built_in_page_still_draws_the_way_it_did() {
    let now = all_signatures();
    // No page is blank, and none is a flat wash.
    for (name, sig) in &now {
        let (lo, hi) = (sig.iter().min().unwrap(), sig.iter().max().unwrap());
        assert!(hi > lo || name.contains("Calendar"), "{name} came out as a flat picture");
        assert!(*lo < 250, "{name} came out blank");
    }
    if std::env::var("UPDATE_PICTURES").is_ok() {
        let mut text = String::from("# Coarse picture signatures of the built-in pages (see tests/pictures.rs). Lines: name, a tab, 160 hex bytes.\n");
        for (name, sig) in &now {
            text += &format!("{name}\t{}\n", sig.iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
        std::fs::write(FILE, text).unwrap();
        return;
    }
    let saved = parse(&std::fs::read_to_string(FILE).expect("testdata/picture_signatures.txt is missing: run this test once with UPDATE_PICTURES=1"));
    let mut problems = Vec::new();
    for (name, sig) in &now {
        let Some(was) = saved.get(name) else {
            problems.push(format!("{name}: new page with no saved signature (run with UPDATE_PICTURES=1 after checking it looks right)"));
            continue;
        };
        let off = sig.iter().zip(was).filter(|(a, b)| (**a as i32 - **b as i32).abs() > CELL_TOLERANCE).count();
        if off > CELLS_ALLOWED_OFF || sig.len() != was.len() {
            problems.push(format!("{name}: {off} of {} cells look different from before", sig.len()));
        }
    }
    for name in saved.keys() {
        if !now.iter().any(|(n, _)| n == name) {
            problems.push(format!("{name}: a saved page that no longer exists"));
        }
    }
    assert!(problems.is_empty(), "pages drawn differently:\n{}", problems.join("\n"));
}

#[test]
fn the_signature_notices_a_page_that_lost_much_of_its_content_but_not_a_one_pixel_nudge() {
    let page = {
        let mut p = Page::new("P".into());
        for i in 0..6 {
            let mut s = Shape::new(i + 1, ShapeKind::Rectangle, eframe::egui::pos2(150.0 + 160.0 * i as f32, 300.0));
            s.size = eframe::egui::vec2(150.0, 140.0);
            p.shapes.push(s);
        }
        p
    };
    let sig = |p: &Page| signature(&render_page(p, &Default::default(), 0.2).unwrap());
    let base = sig(&page);
    let mut nudged = page.clone();
    nudged.shapes[2].center.x += 1.0;
    let mut missing = page.clone();
    missing.shapes.truncate(2);
    let off = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| (**x as i32 - **y as i32).abs() > CELL_TOLERANCE).count();
    assert!(off(&base, &sig(&nudged)) <= CELLS_ALLOWED_OFF);
    assert!(off(&base, &sig(&missing)) > CELLS_ALLOWED_OFF, "a page that lost most of its shapes must show");
}
