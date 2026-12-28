// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Presentation mode: View > Present shows the drawing full screen, one page at a time, with no ribbon, panels, grid or handles.
//! Right/Down/Space/Page Down go to the next page, Left/Up/Page Up to the previous one, Home and End to the first and last, and
//! Esc ends it. Nothing can be edited while presenting, so a stray key cannot change the drawing.

use crate::app::App;
use eframe::egui::{self, Key};

/// Where a key takes the show from page `at` of `pages` (None if it is not a presentation key).
pub fn step(key: Key, at: usize, pages: usize) -> Option<usize> {
    let last = pages.saturating_sub(1);
    match key {
        Key::ArrowRight | Key::ArrowDown | Key::Space | Key::PageDown | Key::Enter => Some((at + 1).min(last)),
        Key::ArrowLeft | Key::ArrowUp | Key::PageUp | Key::Backspace => Some(at.saturating_sub(1)),
        Key::Home => Some(0),
        Key::End => Some(last),
        _ => None,
    }
}

impl App {
    /// Start the show from the page on screen, full screen.
    pub fn start_presenting(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        self.selection.clear();
        self.presenting = true;
        self.need_fit = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        self.status = "Presenting: arrow keys or Space turn the pages, Esc ends".into();
    }

    pub fn stop_presenting(&mut self, ctx: &egui::Context) {
        self.presenting = false;
        self.need_fit = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }

    /// The keys of the show. Returns true while presenting (everything else is switched off).
    pub fn presentation_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.presenting {
            return false;
        }
        let keys: Vec<Key> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None }).collect());
        for k in keys {
            if k == Key::Escape {
                self.stop_presenting(ctx);
                return true;
            }
            if let Some(to) = step(k, self.page, self.doc.pages.len())
                && to != self.page
            {
                self.switch_page(to);
                self.selection.clear();
                self.need_fit = true;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_turn_the_pages_and_stop_at_the_ends() {
        assert_eq!(step(Key::ArrowRight, 0, 3), Some(1));
        assert_eq!(step(Key::Space, 2, 3), Some(2), "no page after the last");
        assert_eq!(step(Key::ArrowLeft, 0, 3), Some(0), "no page before the first");
        assert_eq!(step(Key::PageUp, 2, 3), Some(1));
        assert_eq!((step(Key::Home, 2, 3), step(Key::End, 0, 3)), (Some(0), Some(2)));
        assert_eq!(step(Key::A, 1, 3), None);
        assert_eq!(step(Key::ArrowRight, 0, 0), Some(0));
    }

    #[test]
    fn presenting_blocks_editing_keys_and_escape_ends_it() {
        let ctx = egui::Context::default();
        let mut app = App::with_ctx(&ctx, None, vec![], false);
        app.doc.pages.push(crate::model::Page::new("Two".to_string()));
        let before = app.doc.pages[0].shapes.len();
        app.start_presenting(&ctx);
        assert!(app.presenting && app.selection.is_empty());
        let press = |app: &mut App, key: Key| {
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
            ctx.begin_pass(input);
            let handled = app.presentation_keys(&ctx);
            let mut out = ctx.end_pass();
            out.textures_delta.clear();
            handled
        };
        assert!(press(&mut app, Key::ArrowRight));
        assert_eq!(app.page, 1);
        assert!(press(&mut app, Key::Delete));
        assert_eq!(app.doc.pages[0].shapes.len(), before, "Delete does nothing while presenting");
        assert!(press(&mut app, Key::Escape));
        assert!(!app.presenting);
        assert!(!press(&mut app, Key::ArrowLeft), "outside the show the keys are the program's own");
    }
}
