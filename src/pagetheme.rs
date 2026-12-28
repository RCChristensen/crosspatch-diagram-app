// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Themes: a background, a set of four accent colors and matching text and line colors that
//! restyle a whole page at once. Each theme has four color variants (which accent shapes use),
//! and shapes added afterwards pick the theme up too.

use crate::app::*;
use crate::model::*;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

pub struct PageTheme {
    pub name: &'static str,
    pub background: Color32,
    /// The four color variants.
    pub accents: [Color32; 4],
    /// Text and lines that sit directly on the page.
    pub text_on_bg: Color32,
    pub connector: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const THEMES: [PageTheme; 6] = [
    PageTheme { name: "Office", background: rgb(255, 255, 255), accents: [rgb(0x44, 0x72, 0xC4), rgb(0xED, 0x7D, 0x31), rgb(0x70, 0xAD, 0x47), rgb(0x7F, 0x7F, 0x7F)], text_on_bg: rgb(0x26, 0x26, 0x26), connector: rgb(0x44, 0x54, 0x6A) },
    PageTheme { name: "Slate", background: rgb(0xF4, 0xF6, 0xF8), accents: [rgb(0x3B, 0x5B, 0x7A), rgb(0x6B, 0x8B, 0xA4), rgb(0x2F, 0x7F, 0x86), rgb(0x8A, 0x6F, 0xA8)], text_on_bg: rgb(0x22, 0x2B, 0x36), connector: rgb(0x55, 0x65, 0x75) },
    PageTheme { name: "Forest", background: rgb(0xF6, 0xFA, 0xF4), accents: [rgb(0x2E, 0x7D, 0x32), rgb(0x68, 0x9F, 0x38), rgb(0x00, 0x79, 0x6B), rgb(0x8D, 0x6E, 0x63)], text_on_bg: rgb(0x1B, 0x2E, 0x1C), connector: rgb(0x4E, 0x63, 0x4E) },
    PageTheme { name: "Sunset", background: rgb(0xFF, 0xF8, 0xF0), accents: [rgb(0xE6, 0x51, 0x00), rgb(0xF9, 0xA8, 0x25), rgb(0xC6, 0x28, 0x28), rgb(0x6D, 0x4C, 0x41)], text_on_bg: rgb(0x3E, 0x27, 0x23), connector: rgb(0x79, 0x55, 0x48) },
    PageTheme { name: "Midnight", background: rgb(0x1E, 0x23, 0x30), accents: [rgb(0x4C, 0x8D, 0xFF), rgb(0x2E, 0xC4, 0xB6), rgb(0xFF, 0xB7, 0x03), rgb(0xFF, 0x6B, 0x6B)], text_on_bg: rgb(0xE6, 0xEA, 0xF2), connector: rgb(0xAE, 0xB8, 0xCC) },
    PageTheme { name: "Print", background: rgb(255, 255, 255), accents: [rgb(0xD9, 0xD9, 0xD9), rgb(0xBF, 0xBF, 0xBF), rgb(0x99, 0x99, 0x99), rgb(0xF2, 0xF2, 0xF2)], text_on_bg: rgb(0, 0, 0), connector: rgb(0x40, 0x40, 0x40) },
];

/// Which theme and color variant a page uses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeChoice {
    pub name: String,
    pub variant: u8,
}

pub fn find(name: &str) -> Option<(usize, &'static PageTheme)> {
    THEMES.iter().enumerate().find(|(_, t)| t.name == name)
}

fn is_dark(c: Color32) -> bool {
    crate::access::contrast(c, Color32::BLACK) < crate::access::contrast(c, Color32::WHITE)
}

fn readable_on(bg: Color32) -> Color32 {
    if crate::access::contrast(bg, Color32::WHITE) >= crate::access::contrast(bg, Color32::BLACK) { Color32::WHITE } else { Color32::BLACK }
}

fn with_alpha_of(c: Color32, old: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), old.a())
}

/// Dress one shape in the theme. Pictures and sticky notes keep their own look.
pub fn restyle_shape(t: &PageTheme, variant: usize, s: &mut Shape) {
    if matches!(s.kind, ShapeKind::Custom | ShapeKind::Note) {
        return;
    }
    let accent = t.accents[variant % 4];
    let dark_page = is_dark(t.background);
    let st = &mut s.style;
    match s.kind {
        ShapeKind::Text => st.text_color = t.text_on_bg,
        ShapeKind::Container | ShapeKind::Swimlane => {
            st.fill = with_alpha_of(crate::render::lerp_color(accent, t.background, if dark_page { 0.78 } else { 0.88 }), st.fill);
            st.line = accent;
            st.text_color = if dark_page { t.text_on_bg } else { crate::render::lerp_color(accent, Color32::BLACK, 0.5) };
            st.fill2 = None;
            st.fill_pattern = 0;
        }
        _ => {
            st.fill = with_alpha_of(accent, st.fill);
            st.line = crate::render::lerp_color(accent, Color32::BLACK, 0.3);
            // Names under an icon sit on the page; text inside a shape sits on the shape.
            st.text_color = if s.text_below || s.kind.label_below() { t.text_on_bg } else { readable_on(accent) };
            st.fill2 = None;
            st.fill_pattern = 0;
        }
    }
}

impl App {
    /// Restyle the current page (or every page) with a theme and color variant.
    pub fn apply_page_theme(&mut self, theme: usize, variant: usize, all_pages: bool) {
        let Some(t) = THEMES.get(theme) else { return };
        self.checkpoint();
        let pages: Vec<usize> = if all_pages { (0..self.doc.pages.len()).collect() } else { vec![self.page] };
        for pi in pages {
            let p = &mut self.doc.pages[pi];
            p.background = t.background;
            for s in &mut p.shapes {
                restyle_shape(t, variant, s);
            }
            for c in &mut p.connectors {
                if c.link_type.is_none() {
                    c.style.line = t.connector;
                }
            }
            p.theme = Some(ThemeChoice { name: t.name.to_string(), variant: variant as u8 });
        }
        self.status = format!("{} theme, color {}", t.name, variant + 1);
    }

    /// A new shape takes the page's theme, if it has one.
    pub fn theme_new_shape(&self, s: &mut Shape) {
        if let Some((variant, t)) = self.cur().theme.as_ref().and_then(|c| find(&c.name).map(|f| (c.variant as usize, f.1))) {
            restyle_shape(t, variant, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn a_theme_restyles_the_page_and_its_variants_change_the_accent() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let mk = |app: &mut App, kind: ShapeKind, at: f32| {
            let id = app.doc.alloc_id();
            let s = Shape::new(id, kind, pos2(at, 200.0));
            app.cur_mut().shapes.push(s);
            id
        };
        let (rect, cont, pic, text, sw) = (mk(&mut app, ShapeKind::Rectangle, 100.0), mk(&mut app, ShapeKind::Container, 300.0), mk(&mut app, ShapeKind::Custom, 500.0), mk(&mut app, ShapeKind::Text, 700.0), mk(&mut app, ShapeKind::Switch, 900.0));
        let pic_before = app.cur().shape(pic).unwrap().style;
        let link = app.doc.alloc_id();
        let mut c = Connector::new(link, End::Shape { shape: rect }, End::Shape { shape: sw }, Routing::Straight);
        c.link_type = None;
        app.cur_mut().connectors.push(c);
        let i = THEMES.iter().position(|t| t.name == "Forest").unwrap();
        app.apply_page_theme(i, 1, false);
        let t = &THEMES[i];
        assert_eq!(app.cur().background, t.background);
        let r = app.cur().shape(rect).unwrap();
        assert_eq!(r.style.fill, t.accents[1], "variant 2 uses the second accent");
        assert_ne!(app.cur().shape(cont).unwrap().style.fill, t.accents[1], "containers get a soft tint, not the solid accent");
        assert_eq!(app.cur().shape(cont).unwrap().style.line, t.accents[1]);
        assert_eq!(app.cur().shape(pic).unwrap().style, pic_before, "pictures keep their own look");
        assert_eq!(app.cur().shape(text).unwrap().style.text_color, t.text_on_bg);
        assert_eq!(app.cur().connectors[0].style.line, t.connector);
        assert_eq!(app.cur().theme, Some(ThemeChoice { name: "Forest".into(), variant: 1 }));
        // Text inside a shape is readable against it, in every theme and variant.
        for (ti, th) in THEMES.iter().enumerate() {
            for v in 0..4 {
                app.apply_page_theme(ti, v, false);
                let s = app.cur().shape(rect).unwrap();
                assert!(crate::access::contrast(s.style.text_color, s.style.fill) >= 3.0, "{} variant {v}", th.name);
            }
        }
        // A dark theme makes light text for names on the page and dark-page containers.
        let dark = THEMES.iter().position(|t| t.name == "Midnight").unwrap();
        app.apply_page_theme(dark, 0, false);
        assert!(crate::access::contrast(app.cur().shape(sw).unwrap().style.text_color, app.cur().background) >= 4.5);
        // New shapes pick the theme up; Undo puts the old look back.
        let mut fresh = Shape::new(999, ShapeKind::Rectangle, pos2(50.0, 50.0));
        app.theme_new_shape(&mut fresh);
        assert_eq!(fresh.style.fill, THEMES[dark].accents[0]);
        app.do_undo();
        assert_eq!(app.cur().theme.as_ref().map(|c| c.name.as_str()), Some("Print"), "undo goes back one theme");
        // Saved in a Visio file with the page's other settings.
        app.apply_page_theme(i, 2, true);
        let path = std::env::temp_dir().join("ds_theme.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[0].theme, Some(ThemeChoice { name: "Forest".into(), variant: 2 }));
    }

    #[test]
    fn the_grid_stays_faint_on_a_dark_page_and_a_light_one() {
        use crate::canvas::draw::grid_colors;
        let midnight = THEMES.iter().find(|t| t.name == "Midnight").unwrap().background;
        let (minor, major) = grid_colors(midnight);
        for c in [minor, major] {
            assert!(c.r() < 0x60 && c.g() < 0x60 && c.b() < 0x70, "a dark page gets dark grid lines, not white ones: {c:?}");
            assert!(c != midnight, "but they can still be seen");
        }
        assert!(major.r() > minor.r(), "the major lines are a little brighter");
        let (minor, major) = grid_colors(eframe::egui::Color32::WHITE);
        assert!(minor.r() > 0xE0 && major.r() > 0xD0 && minor.r() < 0xFF, "a white page keeps its light gray grid");
    }
}
