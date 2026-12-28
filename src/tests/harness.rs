// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The test harness that drives the real program frame by frame with simulated mouse and keyboard input (no window needed), and what it records of each
//! frame (all the text painted, words broken across two rows). Used by the tests in `ui.rs` and `ui_hunts.rs` and by tests of other areas.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};

/// All the text in a painted shape (and the shapes inside it).
fn collect_text(shape: &egui::epaint::Shape, out: &mut String) {
    match shape {
        egui::epaint::Shape::Text(t) => {
            out.push_str(t.galley.text());
            out.push('\n');
        }
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_text(s, out)),
        _ => {}
    }
}

/// Every piece of text painted, with where it starts and how big it is (to click on a label found by its words).
fn collect_text_places(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
    match shape {
        egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), Rect::from_min_size(t.pos, t.galley.size()))),
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_text_places(s, out)),
        _ => {}
    }
}

/// Words that a painted text breaks in the middle (a row ends with a letter and the next row starts with one, with no space or line break between).
fn collect_broken_words(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Text(t) => {
            let rows = &t.galley.rows;
            for w in rows.windows(2) {
                let (a, b) = (w[0].text(), w[1].text());
                let ends_alpha = a.chars().last().is_some_and(char::is_alphabetic);
                let starts_alpha = b.chars().next().is_some_and(char::is_alphabetic);
                if ends_alpha && starts_alpha && !w[0].ends_with_newline {
                    out.push(format!("{} / {}", a.trim(), b.trim()));
                }
            }
        }
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_broken_words(s, out)),
        _ => {}
    }
}

pub(crate) struct Harness {
    /// Height of the simulated window (900 unless a test wants room).
    pub(crate) screen_h: f32,
    pub(crate) ctx: egui::Context,
    pub(crate) app: App,
    pub(crate) events: Vec<Event>,
    pub(crate) time: f64,
    pub(crate) pointer: Pos2,
    /// Commands the app sent to the window on the last frame.
    pub(crate) commands: Vec<egui::ViewportCommand>,
    /// Ask for the window to close on the next frame (the red close button).
    pub(crate) close_next: bool,
    /// Modifier keys held down during pointer presses (none unless a test sets them).
    pub(crate) held: Modifiers,
    /// Every piece of text painted on the last frame (to see what a menu shows).
    pub(crate) last_text: String,
    /// Words broken across two rows on the last frame (see `collect_broken_words`).
    pub(crate) broken_words: Vec<String>,
    /// Where each piece of text was painted on the last frame.
    pub(crate) text_places: Vec<(String, Rect)>,
}

impl Harness {
    pub(crate) fn new() -> Self {
        let ctx = egui::Context::default();
        let app = App::with_ctx(&ctx, None, vec![], false);
        let mut h = Harness { screen_h: 900.0, ctx, app, events: Vec::new(), time: 0.0, pointer: Pos2::ZERO, commands: Vec::new(), close_next: false, held: Modifiers::NONE, last_text: String::new(), broken_words: Vec::new(), text_places: Vec::new() };
        for _ in 0..4 {
            h.frame();
        }
        h
    }

    pub(crate) fn frame(&mut self) {
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, self.screen_h))),
            time: Some(self.time),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        if std::mem::take(&mut self.close_next) {
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        }
        self.time += 1.0 / 60.0;
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(raw, |ui| app.draw(ui));
        // Turn the drawing into triangles as the real window does, so a drawing that the painter cannot handle fails here too (no GPU needed).
        let shapes = std::mem::take(&mut out.shapes);
        self.last_text.clear();
        self.broken_words.clear();
        self.text_places.clear();
        for clipped in &shapes {
            collect_text_places(&clipped.shape, &mut self.text_places);
            collect_text(&clipped.shape, &mut self.last_text);
            collect_broken_words(&clipped.shape, &mut self.broken_words);
        }
        let _ = self.ctx.tessellate(shapes, out.pixels_per_point);
        // No GPU here: drop the texture uploads.
        out.textures_delta.clear();
        self.commands = out.viewport_output.values().flat_map(|v| v.commands.clone()).collect();
    }

    pub(crate) fn closing_window(&self) -> bool {
        self.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close))
    }

    /// Page point -> screen point with the app's current view.
    pub(crate) fn screen(&self, p: Pos2) -> Pos2 {
        self.app.canvas_rect.min + self.app.pan + p.to_vec2() * self.app.zoom
    }

    pub(crate) fn move_to(&mut self, p: Pos2) {
        self.pointer = p;
        self.events.push(Event::PointerMoved(p));
        self.frame();
    }

    pub(crate) fn button(&mut self, pressed: bool) {
        self.events.push(Event::PointerButton { pos: self.pointer, button: PointerButton::Primary, pressed, modifiers: self.held });
        self.frame();
    }

    pub(crate) fn click(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(true);
        self.button(false);
        self.frame();
    }

    /// The middle of the first piece of text painted on the last frame that is exactly `words`.
    pub(crate) fn find_text(&self, words: &str) -> Option<Pos2> {
        self.text_places.iter().find(|(t, _)| t == words).map(|(_, r)| r.center())
    }

    /// A right click (press and release of the secondary button).
    pub(crate) fn right_click(&mut self, p: Pos2) {
        self.move_to(p);
        for pressed in [true, false] {
            self.events.push(Event::PointerButton { pos: p, button: PointerButton::Secondary, pressed, modifiers: self.held });
            self.frame();
        }
        self.frame();
    }

    pub(crate) fn double_click(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(true);
        self.button(false);
        self.button(true);
        self.button(false);
        self.frame();
    }

    pub(crate) fn drag(&mut self, from: Pos2, to: Pos2) {
        self.move_to(from);
        self.frame();
        self.button(true);
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            self.move_to(from + (to - from) * t);
        }
        self.button(false);
        self.frame();
        self.frame();
    }

    pub(crate) fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.events.push(Event::ModifiersChanged(modifiers));
        self.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        self.frame();
        self.events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
        self.events.push(Event::ModifiersChanged(Modifiers::NONE));
        self.frame();
    }

    pub(crate) fn type_text(&mut self, s: &str) {
        self.events.push(Event::Text(s.into()));
        self.frame();
    }

    pub(crate) fn shape(&self, id: u64) -> Shape {
        self.app.cur().shape(id).cloned().expect("shape exists")
    }
}
