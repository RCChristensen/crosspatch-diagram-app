// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Saving over a file that someone else changed: the time a drawing file was last seen on disk is remembered when it is opened or
//! saved, and a plain Save that finds a different time asks before replacing what is there now.

use crate::app::*;
use eframe::egui::{self, Color32, RichText};
use std::path::Path;
use std::time::SystemTime;

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl App {
    /// Remember how the file on disk looks right now (just opened or just saved by this program).
    pub fn remember_disk_state(&mut self, p: &Path) {
        match modified(p) {
            Some(t) => {
                self.disk_stamps.insert(p.to_path_buf(), t);
            }
            None => {
                self.disk_stamps.remove(p);
            }
        }
    }

    /// True when the file was seen before and has been changed (or removed) by something else since.
    pub fn changed_on_disk(&self, p: &Path) -> bool {
        self.disk_stamps.get(p).is_some_and(|seen| modified(p).is_none_or(|now| now != *seen))
    }

    /// The window that appears when Save finds the file changed: replace it, save under another name, or leave it alone.
    pub fn overwrite_confirm_ui(&mut self, ctx: &egui::Context) {
        let Some(p) = self.overwrite_confirm.clone() else { return };
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let (mut replace, mut save_as, mut cancel) = (false, false, false);
        let mut open = true;
        window("This file changed on disk").open(&mut open).collapsible(false).resizable(false).default_width(440.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(&*crate::locale::t("Another program changed this file after you opened it or last saved it. Saving now would replace those changes:"));
            ui.label(RichText::new(&name).monospace().strong());
            ui.label(RichText::new(&*crate::locale::t("Save As keeps both: your drawing goes into a new file and the changed one stays as it is.")).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                if ui.add(primary_button(&*crate::locale::t("Save As"))).clicked() {
                    save_as = true;
                }
                if ui.button(&*crate::locale::t("Replace it")).clicked() {
                    replace = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if replace {
            self.overwrite_confirm = None;
            self.save_over(p);
        } else if save_as {
            self.overwrite_confirm = None;
            self.save(true);
        } else if cancel || !open {
            self.overwrite_confirm = None;
            self.status = "Not saved: the file on disk was changed by another program".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::harness::Harness;
    use std::time::{Duration, SystemTime};

    #[test]
    fn saving_over_a_file_another_program_changed_asks_first_and_an_untouched_file_saves_straight_away() {
        let path = std::env::temp_dir().join("dpp_diskcheck_net.diagram");
        let mut h = Harness::new();
        h.app.save_over(path.clone());
        assert_eq!(h.app.file.as_deref(), Some(path.as_path()), "the first write names the file");
        assert!(!h.app.changed_on_disk(&path), "a file this program just wrote counts as unchanged");
        // Nothing else touched it: Save writes at once, with no question.
        h.app.dirty = true;
        h.app.save(false);
        assert!(h.app.overwrite_confirm.is_none(), "no question for an untouched file");
        assert!(!h.app.dirty, "saved");
        // Another program saves it: its change time moves.
        let other = b"{\"changed\":\"elsewhere\"}";
        std::fs::write(&path, other).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(SystemTime::now() + Duration::from_secs(30)).unwrap();
        assert!(h.app.changed_on_disk(&path));
        h.app.dirty = true;
        h.app.save(false);
        assert_eq!(h.app.overwrite_confirm.as_deref(), Some(path.as_path()), "Save asks before replacing");
        assert_eq!(std::fs::read(&path).unwrap(), other, "the other program's file is still exactly as it left it");
        assert!(h.app.dirty, "and the drawing still counts as unsaved");
        // The window is drawn while it waits, and Cancel closes it without writing.
        h.frame();
        assert!(h.app.overwrite_confirm.is_some());
        // Replace it: the file is written and the question does not come back.
        h.app.overwrite_confirm = None;
        h.app.save_over(path.clone());
        assert_ne!(std::fs::read(&path).unwrap(), other);
        assert!(!h.app.changed_on_disk(&path));
        h.app.dirty = true;
        h.app.save(false);
        assert!(h.app.overwrite_confirm.is_none());
    }

    #[test]
    fn a_file_never_seen_by_this_program_is_not_called_changed() {
        let h = Harness::new();
        assert!(!h.app.changed_on_disk(&std::env::temp_dir().join("dpp_never_seen.diagram")));
    }
}
