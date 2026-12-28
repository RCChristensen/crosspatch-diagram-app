// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Rules Visio for the web enforces, learned by comparing our files with ones real Visio wrote.

use crate::model::*;
use eframe::egui::pos2;
use crate::vsdx_write::write;
use std::io::Read;

fn part(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> String {
    let mut s = String::new();
    z.by_name(name).unwrap_or_else(|_| panic!("missing part {name}")).read_to_string(&mut s).unwrap();
    s
}

#[test]
fn saved_files_follow_visios_own_layout() {
    let mut doc = crate::tests::ui::network_demo();
    doc.pages.push(Page::new("Second".into()));
    let path = std::env::temp_dir().join("ds_compat.vsdx");
    write(&doc, &path).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    assert_eq!(z.by_index(0).unwrap().name().unwrap(), "[Content_Types].xml", "content types come first");

    // Document frame: full style table, font list, document sheet; windows part wired up.
    let d = part(&mut z, "visio/document.xml");
    let dx = roxmltree::Document::parse(&d).unwrap();
    let top: Vec<&str> = dx.root_element().children().filter(|c| c.is_element()).map(|c| c.tag_name().name()).collect();
    assert_eq!(top, ["DocumentSettings", "Colors", "FaceNames", "StyleSheets", "DocumentSheet"]);
    assert!(d.contains("NameU='Calibri'"), "Calibri is declared before shapes use it");
    let no_style = dx.descendants().find(|n| n.tag_name().name() == "StyleSheet" && n.attribute("ID") == Some("0")).unwrap();
    assert!(no_style.children().filter(|c| c.tag_name().name() == "Cell").count() > 200, "style 0 is complete");
    assert!(!d.contains("{DOC_GUID}"), "document id filled in");
    let ct = part(&mut z, "[Content_Types].xml");
    assert!(ct.contains("/visio/windows.xml") && ct.contains("windows+xml"));
    assert!(part(&mut z, "visio/_rels/document.xml.rels").contains("relationships/windows"));
    part(&mut z, "visio/windows.xml");

    // Pages.
    let p1 = part(&mut z, "visio/pages/page1.xml");
    let px = roxmltree::Document::parse(&p1).unwrap();
    let mut ids = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    for sh in px.descendants().filter(|n| n.tag_name().name() == "Shape") {
        assert!(ids.insert(sh.attribute("ID").unwrap().to_string()), "shape IDs are unique");
        if let Some(nu) = sh.attribute("NameU") {
            assert!(names.insert(nu.to_string()), "shape names are unique: {nu}");
        }
        // Cells first, then sections, then text/shapes.
        let mut seen_other = false;
        for c in sh.children().filter(|c| c.is_element()) {
            if c.tag_name().name() == "Cell" {
                assert!(!seen_other, "cell {:?} after a section", c.attribute("N"));
            } else {
                seen_other = true;
            }
        }
    }
    for row in px.descendants().filter(|n| n.tag_name().name() == "Row") {
        let section = row.parent().unwrap().attribute("N").unwrap_or("");
        let cells: Vec<&str> = row.children().filter(|c| c.tag_name().name() == "Cell").map(|c| c.attribute("N").unwrap()).collect();
        match section {
            "Connection" => {
                assert_eq!(row.attribute("T"), Some("Connection"));
                assert!(cells.contains(&"AutoGen") && cells.contains(&"Prompt"));
            }
            "Property" => assert_eq!(cells.len(), 11, "data rows carry the full cell set: {cells:?}"),
            "User" => assert!(cells.contains(&"Prompt")),
            _ => {}
        }
    }
    for g in px.descendants().filter(|n| n.tag_name().name() == "Section" && n.attribute("N") == Some("Geometry")) {
        let head: Vec<&str> = g.children().filter(|c| c.tag_name().name() == "Cell").map(|c| c.attribute("N").unwrap()).collect();
        assert_eq!(head, ["NoFill", "NoLine", "NoShow", "NoSnap", "NoQuickDrag"]);
    }
    for c in px.descendants().filter(|n| n.tag_name().name() == "Cell") {
        let v = c.attribute("V").expect("every cell has a value");
        assert!(!matches!(v.to_ascii_lowercase().as_str(), "nan" | "inf" | "-inf"), "{v}");
    }
    // The empty second page is still a complete part.
    part(&mut z, "visio/pages/page2.xml");
    // And the same rules, as the app applies them to every saved file.
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
}

#[test]
fn the_check_catches_what_visio_rejects() {
    use std::io::Write;
    let doc = crate::tests::ui::network_demo();
    let good = std::env::temp_dir().join("ds_check_good.vsdx");
    write(&doc, &good).unwrap();
    // Re-pack the file with a wrong shape: a duplicated shape id and a NaN cell.
    let mut z = zip::ZipArchive::new(std::fs::File::open(&good).unwrap()).unwrap();
    let bad = std::env::temp_dir().join("ds_check_bad.vsdx");
    let mut out = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let name = e.name().unwrap().to_string();
        let mut data = Vec::new();
        e.read_to_end(&mut data).unwrap();
        if name == "visio/pages/page1.xml" {
            let t = String::from_utf8(data).unwrap().replacen("<Shape ID=\"2\"", "<Shape ID=\"1\"", 1).replacen("V=\"0\"", "V=\"NaN\"", 1);
            data = t.into_bytes();
        }
        out.start_file(name, opts).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap();
    let problems = crate::vsdx_check::validate(&bad);
    assert!(problems.iter().any(|p| p.contains("used twice")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("NaN")), "{problems:?}");
}

#[test]
fn comments_title_block_legend_and_color_rules_survive_a_visio_save() {
    let mut doc = crate::tests::ui::network_demo();
    let p = &mut doc.pages[0];
    p.show_legend = true;
    p.title_block = Some(TitleBlock { title: "HQ network".into(), site: "Oslo".into(), author: "R. C.".into(), revision: "B".into(), date: "2026-11-03".into() });
    p.comments.push(Comment { id: 900, pos: pos2(100.0, 100.0), text: "Check the uplink".into(), author: "R. C.".into(), date: "2026-11-03".into(), resolved: false });
    p.data_graphics = vec!["Model".into()];
    let rules = p.color_rules.len();
    assert!(rules > 0, "the demo has a color rule");
    let shapes = p.shapes.len();
    let fill_before: Vec<_> = p.shapes.iter().map(|s| s.style.fill).collect();
    let down = p.shapes.iter().position(|s| crate::netdocs::rule_color(p, s).is_some()).unwrap();

    let path = std::env::temp_dir().join("ds_extras.vsdx");
    write(&doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());

    // Visio shows them: ordinary shapes with the text, and the rule's color on the Down switch.
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let page = part(&mut z, "visio/pages/page1.xml");
    for needle in ["Title block", "HQ network", "Legend", "Check the uplink"] {
        assert!(page.contains(needle), "{needle} is drawn in the file");
    }
    let rule_hex = crate::netdocs::rule_color(&doc.pages[0], &doc.pages[0].shapes[down]).map(|c| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())).unwrap();
    assert!(page.contains(&rule_hex), "color rule drawn into the file");

    // Reading it back restores the real settings and doesn't duplicate the drawn copies.
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let b = &back.pages[0];
    assert_eq!(b.shapes.len(), shapes, "generated shapes are skipped");
    assert!(b.show_legend && b.title_block.as_ref().unwrap().site == "Oslo");
    assert_eq!(b.comments.len(), 1);
    assert_eq!(b.comments[0].text, "Check the uplink");
    assert_eq!(b.color_rules.len(), rules);
    assert_eq!(b.data_graphics, ["Model"]);
    assert_eq!(b.shapes[down].style.fill, fill_before[down], "the shape's own fill comes back");
}

/// The newer Crosspatch-only features (port channel oval and bundled lines, draw order, groups of groups, line groups, the box behind a line's text, slid port
/// names) must never make a saved Visio file invalid, lose a shape or a line, or move anything; they live in the Crosspatch file, which must keep every one.
#[test]
fn the_newer_features_leave_a_visio_save_valid_and_complete_and_a_diagram_save_keeps_them_all() {
    let mut doc = crate::tests::ui::network_demo();
    let cids: Vec<u64> = doc.pages[0].connectors.iter().map(|c| c.id).collect();
    for s in &mut doc.pages[0].shapes[1..3] {
        s.group = Some(900);
        s.outer_group = Some(901);
    }
    doc.pages[0].shapes[0].over_lines = true;
    doc.pages[0].connectors[0].group = Some(900);
    doc.pages[0].connectors[0].label_box = 20;
    doc.pages[0].connectors[0].start_label_at = Some(0.3);
    doc.pages[0].connectors[0].end_label_at = Some(0.7);
    doc.pages[0].connectors[1].bundle_of = Some((cids[0], false));
    let oval_id = doc.alloc_id();
    let mut oval = Shape::new(oval_id, ShapeKind::Ellipse, pos2(400.0, 300.0));
    oval.bundle_of = Some(cids[0]);
    oval.bundle_at = Some(0.4);
    oval.over_lines = true;
    doc.pages[0].shapes.push(oval);

    // A Visio save: follows Visio's rules, and every shape and line is there at the same place.
    let path = std::env::temp_dir().join("ds_newer_features.vsdx");
    write(&doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let (before, after) = (&doc.pages[0], &back.pages[0]);
    assert_eq!(before.shapes.len(), after.shapes.len(), "no shape lost");
    assert_eq!(before.connectors.len(), after.connectors.len(), "no line lost");
    for s in &before.shapes {
        let t = after.shapes.iter().find(|t| (t.center - s.center).length() < 1.0 && t.text == s.text);
        assert!(t.is_some(), "shape {:?} stays where it was", s.text);
    }

    // A Crosspatch save: every one of them comes back.
    let json = serde_json::to_string(&doc).unwrap();
    let again: Document = serde_json::from_str(&json).unwrap();
    let p = &again.pages[0];
    assert!(p.shapes[0].over_lines);
    assert_eq!((p.shapes[1].group, p.shapes[1].outer_group), (Some(900), Some(901)));
    assert_eq!(p.connectors[0].group, Some(900));
    assert_eq!(p.connectors[0].label_box, 20);
    assert_eq!((p.connectors[0].start_label_at, p.connectors[0].end_label_at), (Some(0.3), Some(0.7)));
    assert_eq!(p.connectors[1].bundle_of, Some((cids[0], false)));
    let o = p.shapes.last().unwrap();
    assert_eq!((o.bundle_of, o.bundle_at, o.over_lines), (Some(cids[0]), Some(0.4), true));
}

/// The same for draw.io: the newer Crosspatch-only features never make the saved file invalid or lose a shape or a line, and everything stays where it was
/// relative to everything else (draw.io files are read back with the drawing moved to start near the top left).
#[test]
fn the_newer_features_leave_a_drawio_save_valid_complete_and_in_place() {
    let mut doc = crate::tests::ui::network_demo();
    let cids: Vec<u64> = doc.pages[0].connectors.iter().map(|c| c.id).collect();
    for s in &mut doc.pages[0].shapes[1..3] {
        s.group = Some(900);
        s.outer_group = Some(901);
    }
    doc.pages[0].shapes[0].over_lines = true;
    doc.pages[0].connectors[0].group = Some(900);
    doc.pages[0].connectors[0].label_box = 20;
    doc.pages[0].connectors[0].start_label_at = Some(0.3);
    doc.pages[0].connectors[1].bundle_of = Some((cids[0], false));
    let oval_id = doc.alloc_id();
    let mut oval = Shape::new(oval_id, ShapeKind::Ellipse, pos2(400.0, 300.0));
    oval.bundle_of = Some(cids[0]);
    oval.bundle_at = Some(0.4);
    oval.over_lines = true;
    oval.text = "ring".into();
    doc.pages[0].shapes.push(oval);

    let path = std::env::temp_dir().join("ds_newer_features.drawio");
    crate::drawio_write::write(&doc, &path).unwrap();
    // The check also reads the file back and compares the counts of pages, shapes and lines.
    assert_eq!(crate::drawio_check::validate(&path), Vec::<String>::new());
    let back = crate::drawio::read(&path).unwrap();
    let (before, after) = (&doc.pages[0], &back.pages[0]);
    let find = |page: &Page, text: &str| page.shapes.iter().find(|s| s.text == text).map(|s| (s.center, s.size));
    let (a0, a1) = (find(before, "core-sw1").unwrap(), find(after, "core-sw1").unwrap());
    let shift = a1.0 - a0.0;
    for s in before.shapes.iter().filter(|s| !s.text.is_empty()) {
        let (c, size) = find(after, &s.text).unwrap_or_else(|| panic!("shape {:?} is there", s.text));
        assert!((c - s.center - shift).length() < 1.0, "shape {:?} keeps its place relative to the others", s.text);
        assert!((size - s.size).length() < 1.0, "and its size");
    }
}
