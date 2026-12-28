// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Open Recent: the last few drawings you opened or saved, in File > Open Recent.
//!
//! The list is one small file in the app's own settings folder (`recent.json`, readable by this account only): just the
//! full paths, newest first. Nothing about the drawings' contents is kept and nothing leaves the Mac. It can be switched
//! off and emptied in the Privacy window, and "Delete all saved copies" empties it too.
//!
//! The App Sandbox only lets the app read a file you picked in this run, so after a restart a remembered path cannot be
//! read again without asking: choosing an entry then opens the file panel at that file's folder (one more click on Open).
//! Within the same run, and for a file you saved or opened this run, the entry opens straight away. (Opening it with no
//! question after a restart would need the sandbox's "app-scoped bookmark" permission, which the security audit does not allow.)

use crate::app::*;
use std::path::{Path, PathBuf};

/// How many drawings the list holds.
pub const MAX_RECENT: usize = 10;
/// A list file larger than this is ignored (the real one is under a kilobyte or two).
const MAX_LIST_BYTES: u64 = 64 * 1024;
/// Paths longer than this are not remembered.
const MAX_PATH_BYTES: usize = 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recent {
    pub items: Vec<PathBuf>,
    path: Option<PathBuf>,
}

impl Recent {
    pub fn default_path() -> PathBuf {
        crate::privacy::app_support_dir().join("recent.json")
    }

    pub fn load() -> Self {
        Self::at(Self::default_path())
    }

    pub fn at(path: PathBuf) -> Self {
        let items = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.len() <= MAX_LIST_BYTES)
            .and_then(|_| std::fs::read_to_string(&path).ok())
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .map(|v| v.into_iter().filter(|s| Self::fine(Path::new(s))).take(MAX_RECENT).map(PathBuf::from).collect())
            .unwrap_or_default();
        Recent { items, path: Some(path) }
    }

    fn fine(p: &Path) -> bool {
        p.is_absolute() && p.as_os_str().len() <= MAX_PATH_BYTES && p.file_name().is_some()
    }

    /// Put a drawing at the top of the list (a second entry for the same file is dropped).
    pub fn note(&mut self, p: &Path) {
        if !Self::fine(p) {
            return;
        }
        self.items.retain(|q| q != p);
        self.items.insert(0, p.to_path_buf());
        self.items.truncate(MAX_RECENT);
        self.save();
    }

    pub fn forget(&mut self, p: &Path) {
        self.items.retain(|q| q != p);
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.save();
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if self.items.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = crate::privacy::create_private_dir(dir);
        }
        let names: Vec<String> = self.items.iter().map(|p| p.to_string_lossy().to_string()).collect();
        if let Ok(text) = serde_json::to_string(&names) {
            let _ = crate::privacy::write_private(path, text.as_bytes());
        }
    }
}

impl App {
    /// Remember a drawing that was just opened or saved (when Open Recent is on).
    pub fn note_recent(&mut self, p: &Path) {
        if self.privacy.keep_recent {
            self.recent.note(p);
        }
    }

    /// File > Open Recent > an entry. A file this run may read opens at once; otherwise the file panel opens at its folder.
    pub fn open_recent(&mut self, p: PathBuf) {
        match std::fs::File::open(&p) {
            Ok(_) => self.open_path(p),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                self.recent.forget(&p);
                self.status = format!("{name} is no longer there, so it was taken off the Open Recent list");
            }
            Err(_) => self.open_dialog_in(p.parent().map(Path::to_path_buf)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ds_recent_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_list_keeps_the_newest_ten_without_repeats_and_survives_a_restart() {
        let file = temp("list").join("recent.json");
        let mut r = Recent::at(file.clone());
        assert!(r.items.is_empty());
        for i in 0..14 {
            r.note(Path::new(&format!("/Users/x/drawing{i}.vsdx")));
        }
        r.note(Path::new("/Users/x/drawing9.vsdx"));
        assert_eq!(r.items.len(), MAX_RECENT);
        assert_eq!(r.items[0], Path::new("/Users/x/drawing9.vsdx"));
        assert_eq!(r.items.iter().filter(|p| p.ends_with("drawing9.vsdx")).count(), 1);
        assert_eq!(Recent::at(file.clone()).items, r.items);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "only this account can read it");
        }
        // Emptying it removes the file.
        r.clear();
        assert!(r.items.is_empty() && !file.exists());
    }

    #[test]
    fn a_damaged_huge_or_odd_list_file_is_ignored_or_trimmed() {
        let dir = temp("odd");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("recent.json");
        std::fs::write(&f, "not json").unwrap();
        assert!(Recent::at(f.clone()).items.is_empty());
        std::fs::write(&f, vec![b' '; (MAX_LIST_BYTES + 1) as usize]).unwrap();
        assert!(Recent::at(f.clone()).items.is_empty());
        let many: Vec<String> = (0..50).map(|i| format!("/a/{i}.vsdx")).chain(["relative.vsdx".into(), "/".into(), format!("/{}", "x".repeat(2000))]).collect();
        std::fs::write(&f, serde_json::to_string(&many).unwrap()).unwrap();
        let r = Recent::at(f);
        assert_eq!(r.items.len(), MAX_RECENT);
        assert!(r.items.iter().all(|p| p.is_absolute() && p.file_name().is_some()));
    }

    #[test]
    fn opening_and_saving_add_to_the_list_it_can_be_switched_off_and_a_missing_file_is_dropped() {
        let dir = temp("app");
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.recent = Recent::at(dir.join("recent.json"));
        // A drawing saved by the program, then opened again from the list.
        let p = dir.join("net.diagram");
        std::fs::write(&p, serde_json::to_string(&crate::model::Document::blank()).unwrap()).unwrap();
        app.open_path(p.clone());
        assert_eq!(app.recent.items, vec![p.clone()], "{}", app.status);
        app.recent.clear();
        app.file = None;
        app.open_recent(p.clone());
        assert_eq!(app.recent.items, vec![p.clone()], "{}", app.status);
        // Switched off: nothing new is remembered.
        app.privacy.keep_recent = false;
        app.recent.clear();
        app.file = None;
        app.open_path(p.clone());
        assert!(app.recent.items.is_empty());
        // A file that has been deleted comes off the list with a message.
        app.privacy.keep_recent = true;
        let gone = dir.join("gone.diagram");
        app.recent.note(&gone);
        app.open_recent(gone.clone());
        assert!(app.recent.items.is_empty() && app.status.contains("no longer there"), "{}", app.status);
    }
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;

    #[test]
    fn text_copied_elsewhere_becomes_a_text_box_but_the_apps_own_copy_is_not_taken_for_outside_text() {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = crate::model::Document::blank();
        assert!(!app.paste_outside_text("   "), "empty text is not pasted");
        app.clip_text_ours = Some("core-sw1".into());
        assert!(!app.paste_outside_text("core-sw1"), "the words the app put there itself are not outside text");
        let before = app.cur().shapes.len();
        assert!(app.paste_outside_text("hello\nworld"));
        assert_eq!(app.cur().shapes.len(), before + 1);
        let s = app.cur().shapes.last().unwrap();
        assert!(s.kind == crate::model::ShapeKind::Text && s.text == "hello\nworld");
        assert_eq!(app.selection.len(), 1);
        // Never-ending text is cut.
        app.paste_outside_text(&"x".repeat(20_000));
        assert_eq!(app.cur().shapes.last().unwrap().text.chars().count(), 5000);
        // Under test the launch counter is unset, so nothing counts as "older than the run".
        assert!(!app.clipboard_predates_launch());
        #[cfg(target_os = "macos")]
        assert!(crate::macwin::clipboard_change_count().is_some(), "the clipboard's change counter can be read");
        app.clip_count_at_launch = Some(-1);
        #[cfg(target_os = "macos")]
        assert!(!app.clipboard_predates_launch(), "a different counter means the clipboard changed since launch");
    }
}
