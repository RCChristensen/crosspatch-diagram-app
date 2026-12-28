// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The list of basic fonts a label can use, and how each is licensed.
//!
//! **Nothing is copied.** Crosspatch adds no font file of its own to the app, to drawings or to exports:
//! * *Default* and *Monospace* are the two fonts that come inside the egui toolkit (Ubuntu Light, under the Ubuntu Font
//!   License 1.0, and Hack, under the MIT and Bitstream Vera licenses), already covered by the notice in the installer
//!   read-me. (egui's emoji fonts are under the SIL Open Font License 1.1.)
//! * The others (Arial, Times New Roman, Courier New, Georgia, Verdana, Trebuchet MS, Tahoma, Helvetica, Menlo) are
//!   **read from your Mac's own system font folders while the app runs**, only when your Mac has them, and only to show
//!   text on your screen. They are licensed to you with macOS; the app does not bundle, copy, install or embed them.
//! * Drawings and exports name a font (`Georgia`) and never contain its data: SVG, draw.io and Visio files carry the
//!   name, and the PDF uses the PDF standard fonts (Helvetica) that every PDF viewer already has, with no font embedded.
//!   PNG, JPEG and similar pictures are pictures of the text, which the font licenses above allow.
//!
//! The list only grows at the end and ids never change, because drawings keep the id.

use eframe::egui::{self, FontFamily};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// One of the fonts inside the egui toolkit.
    Bundled,
    /// Read from the Mac's own font folders when it is there.
    System,
}

pub struct Entry {
    pub id: u8,
    pub name: &'static str,
    /// The CSS family list written into SVG pictures.
    pub css: &'static str,
    pub source: Source,
    /// Where the Mac keeps the font: (path, which face in a collection).
    pub files: &'static [(&'static str, u32)],
    /// Who the font belongs to and under what license it is used here.
    pub license: &'static str,
}

pub const CATALOG: [Entry; 11] = [
    Entry { id: 0, name: "Default", css: "Helvetica, Arial, sans-serif", source: Source::Bundled, files: &[], license: "Ubuntu Light, inside egui: Ubuntu Font License 1.0" },
    Entry { id: 1, name: "Monospace", css: "Menlo, 'Courier New', monospace", source: Source::Bundled, files: &[], license: "Hack, inside egui: MIT and Bitstream Vera licenses" },
    Entry { id: 2, name: "Arial", css: "Arial, Helvetica, sans-serif", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Arial.ttf", 0)], license: "Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 3, name: "Times New Roman", css: "'Times New Roman', Times, serif", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Times New Roman.ttf", 0)], license: "Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 4, name: "Courier New", css: "'Courier New', Courier, monospace", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Courier New.ttf", 0)], license: "Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 5, name: "Georgia", css: "Georgia, 'Times New Roman', serif", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Georgia.ttf", 0)], license: "Microsoft/Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 6, name: "Verdana", css: "Verdana, Geneva, sans-serif", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Verdana.ttf", 0)], license: "Microsoft/Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 7, name: "Trebuchet MS", css: "'Trebuchet MS', Helvetica, sans-serif", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf", 0)], license: "Microsoft/Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 8, name: "Tahoma", css: "Tahoma, Geneva, sans-serif", source: Source::System, files: &[("/System/Library/Fonts/Supplemental/Tahoma.ttf", 0)], license: "Microsoft/Monotype; supplied with macOS, read from the system, not copied" },
    Entry { id: 9, name: "Helvetica", css: "Helvetica, Arial, sans-serif", source: Source::System, files: &[("/System/Library/Fonts/Helvetica.ttc", 0)], license: "Linotype/Apple; supplied with macOS, read from the system, not copied" },
    Entry { id: 10, name: "Menlo", css: "Menlo, Monaco, 'Courier New', monospace", source: Source::System, files: &[("/System/Library/Fonts/Menlo.ttc", 0)], license: "Apple/Bitstream Vera-based; supplied with macOS, read from the system, not copied" },
];

/// A system font file bigger than this is not loaded.
const MAX_FONT_BYTES: u64 = 24 * 1024 * 1024;

/// The ids of system fonts loaded into the toolkit this run.
static INSTALLED: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn entry(id: u8) -> &'static Entry {
    CATALOG.iter().find(|e| e.id == id).unwrap_or(&CATALOG[0])
}

pub fn id_of(name: &str) -> Option<u8> {
    CATALOG.iter().find(|e| e.name.eq_ignore_ascii_case(name.trim())).map(|e| e.id)
}

fn key(e: &Entry) -> String {
    format!("ds-font-{}", e.id)
}

/// Load the system fonts the Mac has, so labels can use them. Nothing is written anywhere.
pub fn install(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let base: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut loaded = Vec::new();
    for e in CATALOG.iter().filter(|e| e.source == Source::System) {
        let Some((path, face)) = e.files.iter().find(|(p, _)| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_FONT_BYTES)) else { continue };
        let Ok(bytes) = std::fs::read(path) else { continue };
        let mut data = egui::FontData::from_owned(bytes);
        data.index = *face;
        defs.font_data.insert(key(e), std::sync::Arc::new(data));
        // The font first, then the toolkit's own fonts for any character it lacks.
        let mut list = vec![key(e)];
        list.extend(base.iter().cloned());
        defs.families.insert(FontFamily::Name(key(e).into()), list);
        loaded.push(e.id);
    }
    ctx.set_fonts(defs);
    if let Ok(mut g) = INSTALLED.lock() {
        *g = loaded;
    }
}

/// Is this font usable on this Mac right now?
pub fn available(id: u8) -> bool {
    let Some(e) = CATALOG.iter().find(|e| e.id == id) else { return false };
    e.source == Source::Bundled || INSTALLED.lock().is_ok_and(|g| g.contains(&id))
}

/// The fonts to offer: the bundled two and the system ones this Mac has.
pub fn offered() -> Vec<&'static Entry> {
    CATALOG.iter().filter(|e| available(e.id)).collect()
}

/// The toolkit family for a font id. A font this Mac doesn't have (a drawing from another computer) shows in the default.
pub fn family(id: u8) -> FontFamily {
    match id {
        0 => FontFamily::Proportional,
        1 => FontFamily::Monospace,
        _ if available(id) => FontFamily::Name(key(entry(id)).into()),
        _ => FontFamily::Proportional,
    }
}

/// The font name to write into draw.io files (none for the default).
pub fn export_name(id: u8) -> Option<&'static str> {
    match id {
        0 => None,
        1 => Some("Courier New"),
        n => Some(entry(n).name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The installed list is shared by the whole program, so the tests that touch it run one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[test]
    fn ids_are_stable_names_are_unique_and_every_font_says_where_it_comes_from() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        for (i, e) in CATALOG.iter().enumerate() {
            assert_eq!(e.id as usize, i, "ids run in order and never change: drawings keep them");
            assert!(!e.license.is_empty() && !e.css.is_empty());
            // A system font is only ever read from the Mac's own font folders.
            for (p, _) in e.files {
                assert!(p.starts_with("/System/Library/Fonts/") || p.starts_with("/Library/Fonts/"), "{p}");
            }
            assert_eq!(e.source == Source::Bundled, e.files.is_empty());
        }
        let names: std::collections::HashSet<&str> = CATALOG.iter().map(|e| e.name).collect();
        assert_eq!(names.len(), CATALOG.len());
        assert_eq!(id_of("georgia"), Some(5));
        assert_eq!(id_of("Wingdings"), None);
        assert_eq!(entry(200).id, 0, "an unknown id is the default");
        assert!(CATALOG.iter().filter(|e| e.source == Source::System).all(|e| e.license.contains("not copied")));
    }

    #[test]
    fn a_font_this_mac_lacks_falls_back_instead_of_crashing_the_toolkit() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        // Nothing is installed in this test, so every system font must map to a family the toolkit has.
        if let Ok(mut g) = INSTALLED.lock() {
            g.clear();
        }
        assert_eq!(family(5), FontFamily::Proportional);
        assert_eq!(family(1), FontFamily::Monospace);
        assert_eq!(family(0), FontFamily::Proportional);
        assert_eq!(family(99), FontFamily::Proportional);
        assert!(offered().iter().any(|e| e.id == 0) && offered().iter().any(|e| e.id == 1));
    }

    #[test]
    fn every_font_this_mac_has_loads_and_draws_text() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        install(&ctx);
        let have: Vec<&Entry> = offered();
        for e in &have {
            let mut width = 0.0;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let galley = ui.painter().layout_no_wrap(format!("{} Hello, wörld 123", e.name), egui::FontId::new(14.0, family(e.id)), egui::Color32::BLACK);
                width = galley.size().x;
            });
            // (No graphics card here: drop the texture uploads.)
            out.textures_delta.clear();
            assert!(width > 20.0, "{} drew nothing", e.name);
        }
        // The system fonts that exist on this Mac were really loaded (a Mac without one just offers fewer).
        for e in CATALOG.iter().filter(|e| e.source == Source::System) {
            let there = e.files.iter().any(|(p, _)| std::path::Path::new(p).is_file());
            assert_eq!(have.iter().any(|h| h.id == e.id), there, "{}", e.name);
        }
        // Put the test's own state back: other tests expect no system fonts.
        if let Ok(mut g) = INSTALLED.lock() {
            g.clear();
        }
    }

    #[test]
    fn a_chosen_font_is_named_in_exports_and_never_embedded() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        use crate::model::*;
        let mut doc = Document::blank();
        let mut a = Shape::new(1, ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        a.text = "Serif label".into();
        a.style.font = 5;
        let mut b = Shape::new(2, ShapeKind::Rectangle, eframe::egui::pos2(600.0, 200.0));
        b.text = "Plain label".into();
        doc.pages[0].shapes = vec![a, b];
        // SVG (and so PNG): the font's name and a generic fallback, no font data.
        let svg = crate::export::page_to_svg(&doc.pages[0], &Default::default());
        assert!(svg.contains("font-family=\"Georgia, 'Times New Roman', serif\""), "{svg}");
        assert!(svg.contains("font-family=\"Helvetica, Arial, sans-serif\""), "the default is as before");
        assert!(!svg.contains("@font-face") && !svg.contains("font/ttf") && !svg.contains("application/font"), "no font file inside the picture");
        // draw.io names the font.
        let dpath = std::env::temp_dir().join("ds_fonts.drawio");
        crate::drawio_write::write(&doc, &dpath).unwrap();
        let x = std::fs::read_to_string(&dpath).unwrap();
        assert!(x.contains("fontFamily=Georgia"));
        // PDF uses the standard fonts every viewer has: nothing embedded.
        let ppath = std::env::temp_dir().join("ds_fonts.pdf");
        crate::pdf::write(&doc, &ppath).unwrap();
        let pdf = std::fs::read(&ppath).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("/FontFile") && !text.contains("/FontDescriptor"), "no font program in the PDF");
        // The .diagram file keeps the choice as a number, the .vsdx file as a name, neither holds font data.
        let json = serde_json::to_string(&doc).unwrap();
        assert!(json.contains("\"font\":5") && !json.contains("glyf"));
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pages[0].shapes[0].style.font, 5);
        let vpath = std::env::temp_dir().join("ds_fonts.vsdx");
        crate::vsdx_write::write(&doc, &vpath).unwrap();
        assert_eq!(crate::vsdx_check::validate(&vpath), Vec::<String>::new());
        let again = crate::vsdx_read::read(&vpath).unwrap().doc;
        assert_eq!(again.pages[0].shapes[0].style.font, 5);
        assert_eq!(again.pages[0].shapes[1].style.font, 0);
        // An old drawing with no font setting opens in the default.
        let old: Style = serde_json::from_str(&serde_json::to_string(&Style::default()).unwrap().replace(",\"font\":0", "")).unwrap();
        assert_eq!(old.font, 0);
    }
}
