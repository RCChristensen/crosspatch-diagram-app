// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Background pages: a page can be marked as a background (a shared border, logo, header or title strip)
//! and other pages can use it. It is drawn underneath each page that uses it, in the app and in every
//! export and print, and it is saved in .vsdx as a real Visio background page. It can't be selected or
//! edited from the pages that use it: go to the background page itself to change it.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Painter, Pos2};

impl App {
    /// The page that serves as the background of page `idx`, if it has a usable one.
    pub fn background_index(&self, idx: usize) -> Option<usize> {
        let page = self.doc.pages.get(idx)?;
        if page.is_background {
            return None;
        }
        let name = page.background_page.as_deref()?;
        self.doc.pages.iter().position(|p| p.is_background && p.name == name)
    }

    /// Mark a page as a background page (or take that away; pages that used it lose it).
    pub fn set_is_background(&mut self, idx: usize, on: bool) {
        if idx >= self.doc.pages.len() || self.doc.pages[idx].is_background == on {
            return;
        }
        self.checkpoint();
        let name = self.doc.pages[idx].name.clone();
        let page = &mut self.doc.pages[idx];
        page.is_background = on;
        if on {
            // A background has no background of its own.
            page.background_page = None;
        } else {
            for p in &mut self.doc.pages {
                if p.background_page.as_deref() == Some(name.as_str()) {
                    p.background_page = None;
                }
            }
        }
        self.status = if on { format!("\"{name}\" is a background page now \u{2014} choose it on other pages (right-click a page tab > Background page)") } else { format!("\"{name}\" is an ordinary page again") };
    }

    /// Choose which background page page `idx` uses (None for no background).
    pub fn set_background_of(&mut self, idx: usize, background: Option<String>) {
        let Some(page) = self.doc.pages.get(idx) else { return };
        if page.is_background || page.background_page == background {
            return;
        }
        if let Some(name) = &background
            && !self.doc.pages.iter().any(|p| p.is_background && &p.name == name) {
                return;
            }
        self.checkpoint();
        self.doc.pages[idx].background_page = background.clone();
        self.status = match background {
            Some(n) => format!("\"{}\" now has the background page \"{n}\"", self.doc.pages[idx].name),
            None => format!("\"{}\" has no background page", self.doc.pages[idx].name),
        };
    }

    /// Right-click > Show on every page: the selected shapes move to a background page called "Every page" (made if
    /// needed) and every page that has no background yet gets it. Edit them once, on that page, and every page shows
    /// the change; {page}, {pages}, {date} and {file} in them fill in for each page.
    pub fn show_on_every_page(&mut self) {
        const NAME: &str = "Every page";
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        if self.cur().is_background {
            self.status = "This is already a background page: what is on it shows on every page that uses it".into();
            return;
        }
        self.checkpoint();
        let from = self.page;
        // The page that carries them.
        let to = match self.doc.pages.iter().position(|p| p.is_background && p.name == NAME) {
            Some(i) => i,
            None => {
                let mut p = Page::new(NAME.into());
                p.is_background = true;
                // Same sheet as the page they come from, so they stay where they were drawn.
                p.custom_size = Some(self.doc.pages[from].size());
                p.landscape = self.doc.pages[from].landscape;
                let mut name = NAME.to_string();
                let mut k = 2;
                while self.doc.pages.iter().any(|o| o.name == name) {
                    name = format!("{NAME} {k}");
                    k += 1;
                }
                p.name = name;
                self.doc.pages.push(p);
                self.doc.pages.len() - 1
            }
        };
        let to_name = self.doc.pages[to].name.clone();
        // Move the shapes. Lines between moved shapes go too; a line with one end on a moved shape keeps that end where it was.
        let ends: Vec<(u64, Pos2, Pos2)> = {
            let page = &self.doc.pages[from];
            page.connectors.iter().map(|c| { let ((a, _), (b, _)) = page.connector_ends(c); (c.id, a, b) }).collect()
        };
        let mut moving_lines: Vec<u64> = Vec::new();
        for c in &mut self.doc.pages[from].connectors {
            let touches = |e: &End| e.glued_shape().is_some_and(|s| ids.contains(&s));
            let (ta, tb) = (touches(&c.from), touches(&c.to));
            if ta && tb {
                moving_lines.push(c.id);
                continue;
            }
            let (_, a, b) = *ends.iter().find(|u| u.0 == c.id).unwrap_or(&(0, Pos2::ZERO, Pos2::ZERO));
            if ta {
                c.from = End::Free(a);
            }
            if tb {
                c.to = End::Free(b);
            }
        }
        let (mut shapes, mut kept): (Vec<Shape>, Vec<Shape>) = (Vec::new(), Vec::new());
        for s in std::mem::take(&mut self.doc.pages[from].shapes) {
            if ids.contains(&s.id) { shapes.push(s) } else { kept.push(s) }
        }
        self.doc.pages[from].shapes = kept;
        let (mut lines, mut kept_lines): (Vec<Connector>, Vec<Connector>) = (Vec::new(), Vec::new());
        for c in std::mem::take(&mut self.doc.pages[from].connectors) {
            if moving_lines.contains(&c.id) { lines.push(c) } else { kept_lines.push(c) }
        }
        self.doc.pages[from].connectors = kept_lines;
        let moved = shapes.len();
        for mut s in shapes {
            s.layer = None;
            self.doc.pages[to].shapes.push(s);
        }
        for mut c in lines {
            c.layer = None;
            self.doc.pages[to].connectors.push(c);
        }
        // Every page without a background of its own gets this one.
        let mut given = 0;
        let mut kept_own = 0;
        for (i, p) in self.doc.pages.iter_mut().enumerate() {
            if i == to || p.is_background {
                continue;
            }
            if p.background_page.is_none() || p.background_page.as_deref() == Some(to_name.as_str()) {
                p.background_page = Some(to_name.clone());
                given += 1;
            } else {
                kept_own += 1;
            }
        }
        self.selection.clear();
        self.status = format!("{moved} shape{} moved to the background page \"{to_name}\": now on {given} page{}{}. Right-click that page's tab and open it to change them once for every page.", if moved == 1 { "" } else { "s" }, if given == 1 { "" } else { "s" }, if kept_own > 0 { format!(" ({kept_own} with another background kept as it is)") } else { String::new() });
    }

    /// Give every page the same background page.
    pub fn use_background_everywhere(&mut self, name: &str) {
        if !self.doc.pages.iter().any(|p| p.is_background && p.name == name) {
            return;
        }
        self.checkpoint();
        for p in &mut self.doc.pages {
            if !p.is_background {
                p.background_page = Some(name.to_string());
            }
        }
        self.status = format!("Every page now has the background page \"{name}\"");
    }
}

/// Draw a background page's shapes and lines (not selectable) under the page's own.
pub fn draw_background(painter: &Painter, view: &crate::render::View, bg: &Page, ctx: &crate::fields::FieldCtx) {
    for s in bg.shapes.iter().filter(|s| !bg.layer_hidden(s.layer)) {
        if crate::fields::has_fields(&s.text) {
            let mut t = s.clone();
            t.text = crate::fields::resolve(&t.text, ctx);
            crate::render::draw_shape(painter, view, &t, false);
        } else {
            crate::render::draw_shape(painter, view, s, false);
        }
    }
    for (id, path) in bg.connector_paths() {
        if let Some(c) = bg.connector(id) {
            crate::render::draw_connector_path(painter, view, &path, c, false);
        }
    }
    crate::fields::draw_header_footer(painter, view, bg, ctx);
}

/// A page as it prints and exports: its background page's shapes and lines underneath its own.
pub fn merged_with_background(page: &Page, background: &Page) -> Page {
    let mut out = page.clone();
    let mut shapes: Vec<Shape> = background.shapes.iter().cloned().map(|mut s| {
        s.layer = None;
        s
    }).collect();
    shapes.append(&mut out.shapes);
    out.shapes = shapes;
    let mut conns: Vec<Connector> = background.connectors.iter().cloned().map(|mut c| {
        c.layer = None;
        c
    }).collect();
    conns.append(&mut out.connectors);
    out.connectors = conns;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Pos2, pos2, vec2};

    fn app() -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app
    }

    fn rect(app: &mut App, page: usize, text: &str, at: Pos2) -> u64 {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, at);
        s.text = text.into();
        s.size = vec2(120.0, 40.0);
        app.doc.pages[page].shapes.push(s);
        id
    }

    fn with_background(app: &mut App) {
        app.doc.pages.push(Page::new("Frame".into()));
        app.doc.pages.push(Page::new("Core".into()));
        rect(app, 1, "Acme Corp \u{2014} sheet {page} of {pages}", pos2(500.0, 40.0));
        rect(app, 0, "Core switches", pos2(300.0, 300.0));
        app.set_is_background(1, true);
        app.set_background_of(0, Some("Frame".into()));
        app.set_background_of(2, Some("Frame".into()));
    }

    #[test]
    fn a_page_uses_a_background_page_and_only_valid_choices_stick() {
        let mut app = app();
        with_background(&mut app);
        assert_eq!(app.background_index(0), Some(1));
        assert_eq!(app.background_index(2), Some(1));
        assert_eq!(app.background_index(1), None, "a background has none of its own");
        // Not a background page: refused. A background page can't take a background.
        app.set_background_of(0, Some("Core".into()));
        assert_eq!(app.doc.pages[0].background_page.as_deref(), Some("Frame"));
        app.set_background_of(1, Some("Frame".into()));
        assert!(app.doc.pages[1].background_page.is_none());
        // Turning the background off lets go of every page that used it; undo brings it back.
        app.set_is_background(1, false);
        assert!(app.doc.pages.iter().all(|p| p.background_page.is_none()));
        app.do_undo();
        assert_eq!(app.background_index(0), Some(1));
        // Everywhere at once.
        app.set_background_of(0, None);
        app.use_background_everywhere("Frame");
        assert!(app.doc.pages[0].background_page.is_some() && app.doc.pages[2].background_page.is_some() && app.doc.pages[1].background_page.is_none());
    }

    #[test]
    fn renaming_and_deleting_the_background_page_keep_the_pages_that_use_it_right() {
        let mut app = app();
        with_background(&mut app);
        app.rename_page(1, "Border");
        assert_eq!(app.doc.pages[0].background_page.as_deref(), Some("Border"));
        assert_eq!(app.background_index(2), Some(1));
        app.delete_page(1);
        assert!(app.doc.pages.iter().all(|p| p.background_page.is_none()), "no page keeps pointing at a page that is gone");
        assert_eq!(app.background_index(0), None);
    }

    #[test]
    fn exports_and_printing_draw_the_background_under_each_page_with_its_own_page_number() {
        let mut app = app();
        with_background(&mut app);
        let out = app.output_doc();
        let texts = |i: usize| out.pages[i].shapes.iter().map(|s| s.text.clone()).collect::<Vec<_>>();
        assert!(texts(0).contains(&"Acme Corp \u{2014} sheet 1 of 2".to_string()), "{:?}", texts(0));
        assert!(texts(2).contains(&"Acme Corp \u{2014} sheet 2 of 2".to_string()), "{:?}", texts(2));
        // Underneath: the background comes first in the drawing order.
        assert!(texts(0).iter().position(|t| t.starts_with("Acme")) < texts(0).iter().position(|t| t == "Core switches"));
        // The drawing itself is untouched.
        assert_eq!(app.doc.pages[0].shapes.len(), 1);
        // A real picture of the page contains both.
        let svg = crate::export::page_to_svg(&out.pages[0], &out.images);
        assert!(svg.contains("Acme Corp") && svg.contains("Core switches"));
    }

    #[test]
    fn background_pages_save_as_real_visio_background_pages_and_reopen() {
        let mut app = app();
        with_background(&mut app);
        let path = std::env::temp_dir().join("ds_background.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut pages_xml = String::new();
        std::io::Read::read_to_string(&mut z.by_name("visio/pages/pages.xml").unwrap(), &mut pages_xml).unwrap();
        assert!(pages_xml.contains("Background=\"1\"") && pages_xml.matches("BackPage=").count() == 2, "{pages_xml}");
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages.len(), 3);
        assert!(back.pages[1].is_background && !back.pages[0].is_background);
        assert_eq!(back.pages[0].background_page.as_deref(), Some("Frame"));
        assert_eq!(back.pages[2].background_page.as_deref(), Some("Frame"));
    }

    #[test]
    fn the_canvas_draws_the_background_and_cannot_select_it_from_another_page() {
        let mut app = app();
        with_background(&mut app);
        let ctx = egui::Context::default();
        app.page = 0;
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() }, |ui| app.draw(ui));
        out.textures_delta.clear();
        // The background's shape is not part of the page being edited.
        assert!(app.cur().hit_shape(pos2(500.0, 40.0)).is_none());
        // The page tab menu actions work: a second background page and a switch.
        app.doc.pages.push(Page::new("Alt".into()));
        app.set_is_background(3, true);
        app.set_background_of(0, Some("Alt".into()));
        assert_eq!(app.background_index(0), Some(3));
    }

    #[test]
    fn show_on_every_page_moves_title_boxes_to_one_shared_page_and_the_numbers_stay_right() {
        let mut app = app();
        app.doc.pages.push(Page::new("Second".into()));
        app.doc.pages.push(Page::new("Third".into()));
        app.file = Some(std::path::PathBuf::from("/tmp/HQ network.vsdx"));
        let device = rect(&mut app, 0, "core-sw1", pos2(300.0, 300.0));
        let by = rect(&mut app, 0, "Drawn by: Alex", pos2(600.0, 700.0));
        let date = rect(&mut app, 0, "Date: {date}", pos2(780.0, 700.0));
        let page = rect(&mut app, 0, "Page {page} of {pages}", pos2(940.0, 700.0));
        // A line between two title boxes goes with them; a line from a title box to the device stays, loose at that end.
        let both = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(both, End::Shape { shape: by }, End::Shape { shape: date }, Routing::Straight));
        let keep = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(keep, End::Shape { shape: device }, End::Shape { shape: page }, Routing::Straight));
        app.selection = vec![Sel::Shape(by), Sel::Shape(date), Sel::Shape(page)];
        app.show_on_every_page();
        // They live on one background page now, which every page uses.
        let bg = app.doc.pages.iter().position(|p| p.is_background && p.name == "Every page").expect("the shared page");
        assert_eq!(app.doc.pages[bg].shapes.len(), 3);
        assert_eq!(app.doc.pages[0].shapes.len(), 1, "only the device is left on the page");
        assert_eq!(app.doc.pages[bg].connectors.len(), 1);
        let kept = app.doc.pages[0].connectors.iter().find(|c| c.id == keep).unwrap();
        assert!(matches!(kept.to, End::Free(_)) && kept.from.glued_shape() == Some(device), "the loose end stays where it was");
        for i in 0..3 {
            assert_eq!(app.background_index(i), Some(bg), "page {i}");
        }
        assert!(app.status.contains("3 shapes moved") && app.status.contains("3 pages"), "{}", app.status);
        // Every page shows them, with its own page number out of the real pages (the shared page isn't counted),
        // today's date and the drawing's file name.
        let out = app.output_doc_foreground();
        assert_eq!(out.pages.len(), 3, "the shared page isn't a page of its own when printed");
        for (i, want) in ["Page 1 of 3", "Page 2 of 3", "Page 3 of 3"].into_iter().enumerate() {
            let texts: Vec<&str> = out.pages[i].shapes.iter().map(|s| s.text.as_str()).collect();
            assert!(texts.contains(&want), "{texts:?}");
            assert!(texts.contains(&"Drawn by: Alex") && texts.iter().any(|t| t.starts_with("Date: 20")), "{texts:?}");
        }
        // Doing it again adds to the same shared page; a page with a different background keeps it.
        app.doc.pages.push(Page::new("Fourth".into()));
        app.doc.pages.push(Page::new("Own frame".into()));
        app.set_is_background(5, true);
        app.doc.pages[4].background_page = Some("Own frame".into());
        let more = rect(&mut app, 1, "Logo", pos2(100.0, 60.0));
        app.page = 1;
        app.selection = vec![Sel::Shape(more)];
        app.show_on_every_page();
        assert_eq!(app.doc.pages.iter().filter(|p| p.name == "Every page").count(), 1);
        assert_eq!(app.doc.pages[bg].shapes.len(), 4);
        assert_eq!(app.doc.pages[4].background_page.as_deref(), Some("Own frame"), "its own background is kept");
        assert!(app.status.contains("kept as it is"), "{}", app.status);
        assert_eq!(app.background_index(1), Some(bg));
        // On a background page itself, or with nothing selected, nothing happens; one Undo puts it all back.
        app.page = bg;
        app.selection = vec![Sel::Shape(by)];
        let n = app.doc.pages.len();
        app.show_on_every_page();
        assert_eq!(app.doc.pages.len(), n);
        app.page = 1;
        app.do_undo();
        assert_eq!(app.doc.pages[bg].shapes.len(), 3);
    }
}
