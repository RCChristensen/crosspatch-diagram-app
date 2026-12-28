// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The undo list: every step that can be taken back, in words, with a click to go back to just before any of them, and "Back to Saved" to return to the
//! drawing as it was when it was last saved or opened.
//!
//! The steps themselves are the whole-drawing copies `checkpoint` keeps (see `ops.rs`); here they are only described and jumped between.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, RichText, pos2};
use std::collections::HashMap;

/// The newest steps shown in the list (older ones are still undone by Cmd-Z, and by "Back to Saved").
const SHOWN: usize = 40;

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

/// In words, what changed between a drawing as it was (`before`) and as it became (`after`). Only what is cheap to see is named (shapes and lines added,
/// taken out, moved or resized, re-worded; pages added, taken out, renamed); anything else is "Changed formatting or settings".
pub fn describe_change(before: &Document, after: &Document) -> String {
    if after.pages.len() > before.pages.len() {
        return "Added a page".into();
    }
    if after.pages.len() < before.pages.len() {
        return "Removed a page".into();
    }
    if before.pages.iter().zip(&after.pages).any(|(a, b)| a.name != b.name) {
        return "Renamed a page".into();
    }
    let mut parts: Vec<String> = Vec::new();
    for (a, b) in before.pages.iter().zip(&after.pages) {
        let old: HashMap<u64, &Shape> = a.shapes.iter().map(|s| (s.id, s)).collect();
        let new: HashMap<u64, &Shape> = b.shapes.iter().map(|s| (s.id, s)).collect();
        let added = new.keys().filter(|k| !old.contains_key(k)).count();
        let removed = old.keys().filter(|k| !new.contains_key(k)).count();
        let (mut moved, mut reworded) = (0, 0);
        for (id, s) in &new {
            if let Some(o) = old.get(id) {
                if o.center != s.center || o.size != s.size || o.angle != s.angle {
                    moved += 1;
                } else if o.text != s.text {
                    reworded += 1;
                }
            }
        }
        let old_lines: Vec<u64> = a.connectors.iter().map(|c| c.id).collect();
        let new_lines: Vec<u64> = b.connectors.iter().map(|c| c.id).collect();
        let lines_added = new_lines.iter().filter(|i| !old_lines.contains(i)).count();
        let lines_removed = old_lines.iter().filter(|i| !new_lines.contains(i)).count();
        if added > 0 {
            parts.push(format!("Added {}", plural(added, "shape", "shapes")));
        }
        if removed > 0 {
            parts.push(format!("Deleted {}", plural(removed, "shape", "shapes")));
        }
        if moved > 0 {
            parts.push(format!("Moved or resized {}", plural(moved, "shape", "shapes")));
        }
        if reworded > 0 {
            parts.push(format!("Changed the text of {}", plural(reworded, "shape", "shapes")));
        }
        if lines_added > 0 {
            parts.push(format!("Added {}", plural(lines_added, "line", "lines")));
        }
        if lines_removed > 0 {
            parts.push(format!("Deleted {}", plural(lines_removed, "line", "lines")));
        }
        if !parts.is_empty() {
            break;
        }
    }
    if parts.is_empty() {
        return "Changed formatting or settings".into();
    }
    parts.truncate(2);
    parts.join(", ")
}

impl App {
    /// Take back `n` steps at once (as many as there are).
    pub fn undo_steps(&mut self, n: usize) {
        for _ in 0..n {
            if self.undo.is_empty() {
                break;
            }
            self.do_undo();
        }
        self.status = format!("Took back {}", plural(n, "step", "steps"));
    }

    /// Where the drawing is relative to its last save: how many steps back (negative: forward) the saved copy is. None when it can no longer be reached
    /// (the history was trimmed or a new change was made after going back).
    pub fn steps_from_saved(&self) -> Option<isize> {
        self.saved_depth.map(|d| self.undo.len() as isize - d as isize)
    }

    /// Go back (or forward) to the drawing as it was when last saved or opened.
    pub fn back_to_saved(&mut self) {
        match self.steps_from_saved() {
            None => self.status = "The saved copy can't be reached by undo any more (too many changes since, or a change was made after going back). Version History or Open brings back the file".into(),
            Some(0) => self.status = "Nothing has changed since the last save".into(),
            Some(n) if n > 0 => {
                for _ in 0..n {
                    self.do_undo();
                }
                self.status = format!("Back to the saved drawing ({} taken back)", plural(n as usize, "step", "steps"));
            }
            Some(n) => {
                for _ in 0..(-n) {
                    self.do_redo();
                }
                self.status = "Forward to the saved drawing".into();
            }
        }
    }

    /// The text of each step in the undo list, newest first (at most `SHOWN`): the step that created the state `undo[i + 1]` (or the drawing now) from
    /// `undo[i]`. Kept until the history changes.
    fn undo_descriptions(&mut self) -> &[String] {
        // (Checked against the history's real length too: a step taken off the end by some other part of the program must not leave a list that is too long.)
        if self.feat.undo_cache_serial != self.feat.undo_serial || self.feat.undo_cache_len != self.undo.len() || (self.feat.undo_cache.is_empty() && !self.undo.is_empty()) {
            let n = self.undo.len();
            let first = n.saturating_sub(SHOWN);
            let mut out = Vec::new();
            for i in (first..n).rev() {
                let after = if i + 1 < n { &self.undo[i + 1].0 } else { &self.doc };
                out.push(describe_change(&self.undo[i].0, after));
            }
            self.feat.undo_cache = out;
            self.feat.undo_cache_len = n;
            self.feat.undo_cache_serial = self.feat.undo_serial;
        }
        &self.feat.undo_cache
    }

    pub fn undo_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.undo_open;
        let mut go_back: Option<usize> = None;
        let mut forward = false;
        let mut saved = false;
        let descs: Vec<String> = self.undo_descriptions().to_vec();
        let total = self.undo.len();
        let redo = self.redo.len();
        let saved_at = self.saved_depth;
        crate::app::window("Undo List").open(&mut open).default_width(340.0).default_height(380.0).default_pos(pos2(940.0, 160.0)).show(ctx, |ui| {
            ui.label(&*crate::locale::t("Click a step to go back to just before it."));
            ui.horizontal(|ui| {
                if ui.add_enabled(self.steps_from_saved().is_some_and(|n| n != 0), egui::Button::new(&*crate::locale::t("Back to Saved"))).on_hover_text(&*crate::locale::t("Return to the drawing as it was when you last saved or opened it")).clicked() {
                    saved = true;
                }
                if ui.add_enabled(redo > 0, egui::Button::new(format!("Redo all ({redo})"))).clicked() {
                    forward = true;
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if descs.is_empty() {
                    ui.label(RichText::new(&*crate::locale::t("Nothing to undo yet.")).weak());
                }
                for (k, d) in descs.iter().enumerate() {
                    // k = 0 is the newest step; it sits at index total - 1 - k in the undo stack.
                    let idx = total.saturating_sub(1 + k);
                    let mark = if saved_at == Some(idx + 1) { "   \u{2190} saved here" } else { "" };
                    let r = ui.add(egui::Button::new(format!("{}.  {d}{mark}", idx + 1)).frame(false).min_size(egui::vec2(ui.available_width(), 22.0)));
                    if r.on_hover_text(&*crate::locale::t("Go back to just before this step")).clicked() {
                        go_back = Some(k + 1);
                    }
                }
                if total > descs.len() {
                    ui.label(RichText::new(format!("{} older steps not listed (Cmd-Z still takes them back).", total - descs.len())).weak());
                }
            });
        });
        self.feat.undo_open = open;
        if let Some(n) = go_back {
            self.undo_steps(n);
        }
        if forward {
            let n = self.redo.len();
            for _ in 0..n {
                self.do_redo();
            }
        }
        if saved {
            self.back_to_saved();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::with_ctx(&egui::Context::default(), None, Vec::new(), false)
    }

    #[test]
    fn steps_are_described_in_words() {
        let mut a = app();
        let before = a.doc.clone();
        a.checkpoint();
        let mut s = a.doc.pages[0].shapes[0].clone();
        s.id = 99_001;
        a.doc.pages[0].shapes.push(s);
        assert_eq!(describe_change(&before, &a.doc), "Added 1 shape");
        let b2 = a.doc.clone();
        a.doc.pages[0].shapes[0].center.x += 40.0;
        assert_eq!(describe_change(&b2, &a.doc), "Moved or resized 1 shape");
        let b3 = a.doc.clone();
        a.doc.pages[0].shapes[0].text = "renamed".into();
        assert_eq!(describe_change(&b3, &a.doc), "Changed the text of 1 shape");
        let b4 = a.doc.clone();
        a.doc.pages[0].shapes[0].style.fill = eframe::egui::Color32::RED;
        assert_eq!(describe_change(&b4, &a.doc), "Changed formatting or settings");
        let b5 = a.doc.clone();
        a.doc.pages[0].shapes.pop();
        assert_eq!(describe_change(&b5, &a.doc), "Deleted 1 shape");
    }

    #[test]
    fn going_back_to_the_saved_drawing_and_a_step_in_the_list() {
        let mut a = app();
        let n0 = a.doc.pages[0].shapes.len();
        a.saved_depth = Some(a.undo.len());
        for i in 0..3 {
            a.checkpoint();
            let mut s = a.doc.pages[0].shapes[0].clone();
            s.id = 99_100 + i;
            a.doc.pages[0].shapes.push(s);
        }
        assert_eq!(a.steps_from_saved(), Some(3));
        // The list names the newest step first.
        assert_eq!(a.undo_descriptions().len(), 3);
        a.undo_steps(1);
        assert_eq!(a.doc.pages[0].shapes.len(), n0 + 2);
        a.back_to_saved();
        assert_eq!(a.doc.pages[0].shapes.len(), n0);
        assert_eq!(a.steps_from_saved(), Some(0));
        // Going forward again reaches the same drawing; a new change after going back makes the saved copy unreachable.
        a.checkpoint();
        a.doc.pages[0].shapes.pop();
        assert_eq!(a.steps_from_saved(), Some(1));
        a.do_undo();
        a.do_undo();
        assert_eq!(a.undo.len(), 0);
        a.saved_depth = Some(2);
        a.checkpoint();
        assert_eq!(a.saved_depth, None, "the history diverged from the saved copy");
        a.back_to_saved();
        assert!(a.status.contains("can't be reached"));
    }

    #[test]
    fn the_undo_list_survives_a_step_being_taken_off_the_history_behind_its_back() {
        // Some commands that turn out to change nothing take the step they just made off the history again. The list's saved wording must not outlive that
        // (it once did, and the window crashed on a subtraction).
        let ctx = eframe::egui::Context::default();
        let mut a = App::with_ctx(&ctx, None, Vec::new(), false);
        a.doc = Document::blank();
        for i in 0..3 {
            a.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(100.0 + i as f32 * 100.0, 100.0));
        }
        a.feat.undo_open = true;
        let run = |a: &mut App| {
            let raw = eframe::egui::RawInput { screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(1000.0, 700.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| a.undo_window(ui.ctx()));
            out.textures_delta.clear();
        };
        run(&mut a);
        assert_eq!(a.undo_descriptions().len(), 3);
        a.undo.pop();
        a.undo.pop();
        run(&mut a);
        assert_eq!(a.undo_descriptions().len(), 1, "the list follows the real history");
        a.undo.clear();
        run(&mut a);
        assert!(a.undo_descriptions().is_empty());
    }
}
