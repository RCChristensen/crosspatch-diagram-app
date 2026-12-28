// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Locking a shape's position, size or text, and the Format Painter.

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{Color32, Painter, Stroke, vec2};

/// What the Format Painter is carrying.
#[derive(Clone, Copy, Debug)]
pub enum Brush {
    Shape(Style),
    Conn(Style),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LockPart {
    Position,
    Size,
    Text,
}

impl App {
    /// Pick up the look of the selected shape or line.
    pub fn pick_up_format(&mut self) {
        let brush = match self.selection.first().copied() {
            Some(Sel::Shape(id)) => self.cur().shape(id).map(|s| Brush::Shape(s.style)),
            Some(Sel::Conn(id)) => self.cur().connector(id).map(|c| Brush::Conn(c.style)),
            None => None,
        };
        match brush {
            Some(b) => {
                self.brush = Some(b);
                self.status = "Format Painter: click the shape or line to give it this look (Esc cancels)".into();
            }
            None => self.status = "Select a shape or line first, then press Format Painter".into(),
        }
    }

    fn apply_look(&mut self, brush: Brush, target: Sel) {
        match (brush, target) {
            (Brush::Shape(st), Sel::Shape(id)) => {
                if let Some(s) = self.cur_mut().shape_mut(id) {
                    s.style = st;
                }
            }
            (Brush::Conn(st), Sel::Conn(id)) => {
                if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                    c.style = st;
                }
            }
            // Between a shape and a line only the outline carries over.
            (Brush::Conn(st), Sel::Shape(id)) => {
                if let Some(s) = self.cur_mut().shape_mut(id) {
                    (s.style.line, s.style.line_width, s.style.pattern, s.style.no_line) = (st.line, st.line_width, st.pattern, st.no_line);
                }
            }
            (Brush::Shape(st), Sel::Conn(id)) => {
                if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
                    (c.style.line, c.style.line_width, c.style.pattern) = (st.line, st.line_width, st.pattern);
                }
            }
        }
    }

    /// Put the carried look on a shape or line. One use, then the painter is put down.
    pub fn apply_brush(&mut self, target: Sel) -> bool {
        let Some(brush) = self.brush else { return false };
        self.checkpoint();
        self.apply_look(brush, target);
        self.brush = None;
        self.status = "Applied the format".into();
        true
    }

    /// Put the carried look on everything selected, in one undo step (the keyboard way: Cmd-Option-V).
    pub fn apply_brush_to_selection(&mut self) {
        let Some(brush) = self.brush else {
            self.status = "Pick up a format first: select a shape and press Cmd-Option-C".into();
            return;
        };
        let targets = self.selection.clone();
        if targets.is_empty() {
            return;
        }
        self.checkpoint();
        for t in &targets {
            self.apply_look(brush, *t);
        }
        self.brush = None;
        self.status = format!("Applied the format to {} item(s)", targets.len());
    }

    /// Lock or unlock one aspect of the given shapes.
    pub fn set_lock(&mut self, ids: &[u64], part: LockPart, on: bool) {
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                match part {
                    LockPart::Position => s.lock.pos = on,
                    LockPart::Size => s.lock.size = on,
                    LockPart::Text => s.lock.text = on,
                }
            }
        }
    }

    pub fn unlock_all(&mut self, ids: &[u64]) {
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                s.lock = Lock::default();
            }
        }
    }
}

/// The Lock menu: three switches for what can't change, and a way to undo them all.
pub fn lock_menu(app: &mut App, ui: &mut eframe::egui::Ui) {
    let ids = app.selected_shapes();
    if ids.is_empty() {
        ui.label(&*crate::locale::t("Select a shape to lock it"));
        return;
    }
    let all = |app: &App, f: fn(&Lock) -> bool| ids.iter().all(|id| app.cur().shape(*id).is_some_and(|s| f(&s.lock)));
    let (mut pos, mut size, mut text) = (all(app, |l| l.pos), all(app, |l| l.size), all(app, |l| l.text));
    if ui.checkbox(&mut pos, &*crate::locale::t("Position (can't be moved)")).changed() {
        app.set_lock(&ids, LockPart::Position, pos);
    }
    if ui.checkbox(&mut size, &*crate::locale::t("Size (can't be resized or turned)")).changed() {
        app.set_lock(&ids, LockPart::Size, size);
    }
    if ui.checkbox(&mut text, &*crate::locale::t("Text (can't be edited)")).changed() {
        app.set_lock(&ids, LockPart::Text, text);
    }
    ui.separator();
    if ui.button(&*crate::locale::t("Unlock everything")).clicked() {
        app.unlock_all(&ids);
        ui.close();
    }
}

/// A small padlock in the corner of every locked shape.
pub fn draw_lock_marks(painter: &Painter, view: &View, page: &Page) {
    for s in page.shapes.iter().filter(|s| !s.lock.is_none() && !page.layer_hidden(s.layer)) {
        let c = view.to_screen(s.bounds().left_top()) + vec2(11.0, 11.0);
        let ink = Color32::from_rgb(0x55, 0x55, 0x55);
        painter.rect_filled(eframe::egui::Rect::from_center_size(c + vec2(0.0, 2.0), vec2(9.0, 7.0)), 1.5, ink);
        painter.line_segment([c + vec2(-2.5, -1.5), c + vec2(-2.5, -4.0)], Stroke::new(1.4, ink));
        painter.line_segment([c + vec2(2.5, -1.5), c + vec2(2.5, -4.0)], Stroke::new(1.4, ink));
        painter.line_segment([c + vec2(-2.5, -4.0), c + vec2(2.5, -4.0)], Stroke::new(1.4, ink));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn locked_shapes_stay_put_keep_their_size_and_text() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(200.0, 200.0));
        s.text = "core".into();
        app.cur_mut().shapes.push(s);
        app.set_lock(&[id], LockPart::Text, true);
        app.start_edit(Sel::Shape(id), None);
        assert!(app.editing.is_none(), "locked text can't be edited");
        assert!(app.cur().shape(id).unwrap().lock.text && !app.cur().shape(id).unwrap().lock.pos);
        app.unlock_all(&[id]);
        assert!(app.cur().shape(id).unwrap().lock.is_none());
        app.start_edit(Sel::Shape(id), None);
        assert!(app.editing.is_some());
    }

    #[test]
    fn locks_survive_a_visio_save_and_the_other_export_formats_work() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(300.0, 300.0));
        s.text = "core".into();
        app.cur_mut().shapes.push(s);
        app.set_lock(&[id], LockPart::Position, true);
        app.set_lock(&[id], LockPart::Text, true);
        let path = std::env::temp_dir().join("ds_locks.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let l = back.pages[0].shapes.iter().find(|s| s.text == "core").unwrap().lock;
        assert_eq!((l.pos, l.size, l.text), (true, false, true));
        // JPEG, GIF and TIFF pictures and the web page.
        for (fmt, ext) in [(image::ImageFormat::Jpeg, "jpg"), (image::ImageFormat::Gif, "gif"), (image::ImageFormat::Tiff, "tiff")] {
            let p = std::env::temp_dir().join(format!("ds_export.{ext}"));
            app.png_scale = 1.0;
            app.export_image_as(p.clone(), fmt);
            assert!(app.status.starts_with("Saved"), "{ext}: {}", app.status);
            let img = image::open(&p).unwrap();
            let (w, h) = crate::export::png_size(app.cur(), 1.0);
            assert_eq!((img.width(), img.height()), (w, h), "{ext}");
        }
        app.doc.pages.push(Page::new("Second & <more>".into()));
        let html = crate::pictureio::web_page(&app.doc);
        assert!(html.starts_with("<!doctype html>") && html.matches("<svg").count() == 2 && html.contains("Second &amp; &lt;more&gt;") && html.contains("href=\"#page-2\""));
    }

    #[test]
    fn format_painter_copies_a_look_once() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        let (a, b) = (app.doc.alloc_id(), app.doc.alloc_id());
        let mut s1 = Shape::new(a, ShapeKind::Rectangle, pos2(100.0, 100.0));
        s1.style.fill = Color32::from_rgb(200, 30, 30);
        s1.style.bold = true;
        let s2 = Shape::new(b, ShapeKind::Ellipse, pos2(300.0, 100.0));
        app.cur_mut().shapes.extend([s1, s2]);
        app.selection = vec![Sel::Shape(a)];
        app.pick_up_format();
        assert!(app.brush.is_some());
        assert!(app.apply_brush(Sel::Shape(b)));
        assert_eq!(app.cur().shape(b).unwrap().style.fill, Color32::from_rgb(200, 30, 30));
        assert!(app.cur().shape(b).unwrap().style.bold);
        assert_eq!(app.cur().shape(b).unwrap().kind, ShapeKind::Ellipse, "the shape itself is unchanged");
        assert!(app.brush.is_none() && !app.apply_brush(Sel::Shape(a)), "one use, then it's put down");
        app.do_undo();
        assert_ne!(app.cur().shape(b).unwrap().style.fill, Color32::from_rgb(200, 30, 30));
    }
}
