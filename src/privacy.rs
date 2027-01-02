// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! What the app keeps on this Mac, and a way to switch each kind off or delete it all: recovery copies of unsaved work and
//! saved versions (Version History). (Drawings and exports you save yourself are yours and are never touched here.) Also
//! the printing folder, which is emptied when the app starts and when it quits. Everything the app writes here is
//! readable by this account only.

use crate::app::*;
use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn default_grid() -> f32 {
    crate::gridsettings::DEFAULT_GRID
}

fn default_divisions() -> u8 {
    2
}

fn yes() -> bool {
    true
}

/// The folder all the app's own files live in: `Library/Application Support/Crosspatch` under the app's home. Inside the
/// App Sandbox the app's home is its container, so this is inside `~/Library/Containers/io.github.rcchristensen.crosspatch/Data/`.
pub fn app_support_dir() -> PathBuf {
    // Tests that click through every window must never touch the real saved copies, history or settings: under test the folder is a throwaway one.
    #[cfg(test)]
    return std::env::temp_dir().join("crosspatch-test-support").join(std::process::id().to_string());
    #[cfg(not(test))]
    app_support_dir_real()
}

#[cfg(not(test))]
fn app_support_dir_real() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Library/Application Support/Crosspatch")
}

/// Which saved copies the app is allowed to keep.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Privacy {
    /// Copy unsaved work to the recovery folder every 30 seconds (crash recovery). On by default.
    #[serde(default = "yes")]
    pub autosave: bool,
    /// Keep a copy of the drawing every time it is saved (Version History). Off by default; you can still keep a
    /// version by hand with File > Save a Version.
    #[serde(default)]
    pub keep_history: bool,
    /// Distance between grid lines in page pixels, and snap points per grid step (View > Visual Aids > Grid and Snap).
    #[serde(default = "default_grid")]
    pub grid_step: f32,
    #[serde(default = "default_divisions")]
    pub snap_divisions: u8,
    /// Rulers in centimeters instead of inches (View > Visual Aids).
    #[serde(default)]
    pub metric_rulers: bool,
    /// Show the drawing with a hand-drawn look (View > Appearance). Only how it looks on screen: the drawing, its files and its exports are not changed.
    #[serde(default)]
    pub sketch_look: bool,
    /// A red glow on the lines of the selected shape (View > Appearance). Only how it looks on screen.
    #[serde(default = "yes")]
    pub link_glow: bool,
    /// The welcome tour has been shown (it appears by itself only on a first run).
    #[serde(default)]
    pub seen_tour: bool,
    /// Follow the Mac's own light or dark setting (View > Match system). The window library reports that setting with the window; nothing is read
    /// from disk and nothing leaves the Mac.
    #[serde(default = "yes")]
    pub follow_system: bool,
    /// The window's dark appearance (View > Dark appearance).
    #[serde(default)]
    pub dark: bool,
    /// Remember the last drawings opened or saved for File > Open Recent (only their paths, in a small file in the app's own folder). On by default.
    #[serde(default = "yes")]
    pub keep_recent: bool,
    /// The language and spelling (the code of a `locale::Locale`, such as `en-US`, the default).
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(skip)]
    path: Option<PathBuf>,
}

fn default_language() -> String {
    crate::locale::Locale::default().code().to_string()
}

impl Default for Privacy {
    fn default() -> Self {
        Privacy { autosave: true, keep_history: false, keep_recent: true, grid_step: default_grid(), snap_divisions: default_divisions(), metric_rulers: false, sketch_look: false, link_glow: true, seen_tour: false, follow_system: true, dark: false, language: default_language(), path: None }
    }
}

/// How many saved versions of one drawing are kept, and for how long (days). Older copies are removed when the app
/// starts and whenever a version is saved.
pub const HISTORY_KEEP_COUNT: usize = 20;
pub const HISTORY_KEEP_DAYS: u64 = 90;

/// Create a folder only this account can open (and the folders above it that are missing).
pub fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Save a file the person chose so that a failure part-way cannot ruin the copy already there: the new contents are written to a temporary file beside it
/// and moved into place in one step (the old file's permissions are kept). Where the temporary file cannot be made (the macOS sandbox lets the app write the
/// chosen file but not create others next to it), the contents are written straight to the file, as before; the caller has already made all of the
/// contents in memory, so only a full disk or a power cut can leave it short.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.saving-{}", std::process::id()));
    let staged = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        // Flushed to the disk before it replaces the old file, so a power cut cannot leave the new one empty. (Not in the tests: on a Mac that flush is slow
        // and hundreds of tests save files.)
        #[cfg(not(test))]
        f.sync_all()?;
        Ok(())
    });
    match staged {
        Ok(()) => {
            if let Ok(meta) = std::fs::metadata(path) {
                let _ = std::fs::set_permissions(&tmp, meta.permissions());
            }
            std::fs::rename(&tmp, path).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
        }
        Err(_) => {
            let _ = std::fs::remove_file(&tmp);
            std::fs::write(path, bytes)
        }
    }
}

/// Write a file only this account can read.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

impl Privacy {
    pub fn default_path() -> Option<PathBuf> {
        Some(app_support_dir().join("privacy.json"))
    }

    pub fn load() -> Self {
        let path = Self::default_path();
        let mut p: Privacy = path.as_ref().and_then(|p| crate::limits::read_text_capped(p, crate::limits::MAX_SETTINGS_BYTES).ok()).and_then(|t| Self::from_json(&t)).unwrap_or_default();
        p.path = path;
        p
    }

    /// Settings read from their saved text. The light or dark look follows the Mac's own setting unless a choice was made by hand: settings saved before
    /// that choice existed that already say "dark" keep it (it was chosen by hand), the rest follow the Mac.
    pub fn from_json(text: &str) -> Option<Privacy> {
        let mut p: Privacy = serde_json::from_str(text).ok()?;
        let has_choice = serde_json::from_str::<serde_json::Value>(text).ok().is_some_and(|v| v.get("follow_system").is_some());
        if !has_choice && p.dark {
            p.follow_system = false;
        }
        Some(p)
    }

    /// Settings kept in a particular file (tests, so they never touch the real settings).
    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Privacy { path: Some(path), ..Default::default() }
    }

    /// Write the settings to their file. Settings with no file (the tests' own) are not written anywhere.
    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = write_private(path, json.as_bytes());
        }
    }
}

/// Where the PDFs made for printing go: a folder of the app's own, so it can be emptied without touching anything else.
pub fn print_dir() -> PathBuf {
    std::env::temp_dir().join("Crosspatch-print")
}

/// A new, uniquely named PDF in the printing folder, readable by this account only (the file name has nothing from the
/// drawing's title in it).
pub fn new_print_file() -> std::io::Result<PathBuf> {
    new_private_temp("print", "pdf")
}

/// A new, empty, uniquely named file with this extension in the temporary folder the app clears when it starts and quits,
/// readable by this account only. Used for what is handed to another program (your PDF app, Calendar).
pub fn new_private_temp(prefix: &str, ext: &str) -> std::io::Result<PathBuf> {
    let dir = print_dir();
    create_private_dir(&dir)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let path = dir.join(format!("{prefix}-{}-{stamp}.{ext}", std::process::id()));
    write_private(&path, b"")?;
    Ok(path)
}

/// Delete the PDFs made for printing (when the app starts, when it quits, and before the next one is made).
pub fn clean_print_files() {
    clean_dir(&print_dir());
}

fn clean_dir(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// (files, bytes) in a folder and everything under it.
fn size_of(dir: &Path) -> (usize, u64) {
    let (mut files, mut bytes) = (0, 0);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            let (f, b) = size_of(&e.path());
            files += f;
            bytes += b;
        } else {
            files += 1;
            bytes += meta.len();
        }
    }
    (files, bytes)
}

/// Overwrite a pasted text before letting go of it, so it doesn't linger in freed memory as it was typed. (The text is
/// the same length, so it is overwritten in place; this lowers the chance of it being left behind, it can't promise it.)
pub fn wipe(s: &mut String) {
    let n = s.len();
    if n > 0 {
        s.replace_range(.., &"\0".repeat(n));
    }
    s.clear();
    s.shrink_to_fit();
}

/// Make egui forget what it kept about a text box (its undo history holds earlier versions of the text).
pub fn forget_text_state(ctx: &egui::Context, id: egui::Id) {
    egui::text_edit::TextEditState::default().store(ctx, id);
}

impl App {
    /// (files, bytes) the app is keeping: recovery copies, saved versions and the printing folder.
    pub fn saved_copies_summary(&self) -> (usize, u64) {
        let mut total = (0, 0);
        let mut add = |dir: &Path| {
            let (f, b) = size_of(dir);
            total = (total.0 + f, total.1 + b);
        };
        if let Some(d) = &self.recov.dir {
            add(d);
        }
        add(&self.history_root);
        add(&print_dir());
        total
    }

    /// Delete every recovery copy, saved version and printing file. Returns how many files went. Drawings you saved
    /// yourself are not touched.
    pub fn purge_saved_copies(&mut self) -> usize {
        let (files, _) = self.saved_copies_summary();
        let wipe_folder = |dir: &Path| {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
        };
        if let Some(d) = self.recov.dir.clone() {
            wipe_folder(&d);
        }
        wipe_folder(&self.history_root.clone());
        clean_print_files();
        self.recent.clear();
        self.recov.found.clear();
        self.history = None;
        self.status = format!("Deleted {files} saved cop{} (recovery copies, saved versions and printing files)", if files == 1 { "y" } else { "ies" });
        files
    }

    pub fn privacy_window(&mut self, ctx: &egui::Context) {
        if !self.privacy_open {
            self.privacy_confirm = false;
            return;
        }
        let mut open = true;
        let before = self.privacy.clone();
        let (files, bytes) = self.saved_copies_summary();
        let mut purge = false;
        let mut purge_one = false;
        let mut confirm = self.privacy_confirm;
        crate::app::window("Saved copies on this Mac").open(&mut open).collapsible(false).resizable(false).default_width(480.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Crosspatch can keep copies so work can be recovered. They are ordinary files readable by your account only, and they hold your drawings' contents (device names, addresses, VLANs, port descriptions). Deleting them removes the app's own files; it can't erase copies that a backup or the system may hold.")).size(11.0).color(Color32::from_gray(100)));
            ui.add_space(4.0);
            ui.checkbox(&mut self.privacy.autosave, &*crate::locale::t("Crash recovery: copy unsaved work every 30 seconds"));
            ui.label(RichText::new(format!("   Kept until you save, choose Don't Save, or quit normally (and removed after 14 days). Folder: {}", self.recov.dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default())).size(10.5).color(Color32::from_gray(110)));
            ui.checkbox(&mut self.privacy.keep_history, &*crate::locale::t("Version History: keep a copy each time I save"));
            ui.label(RichText::new(format!("   Off unless you turn it on. Up to {HISTORY_KEEP_COUNT} versions of a drawing, none older than {HISTORY_KEEP_DAYS} days. Folder: {}", self.history_root.display())).size(10.5).color(Color32::from_gray(110)));
            ui.checkbox(&mut self.privacy.keep_recent, &*crate::locale::t("Open Recent: remember the last 10 drawings I opened or saved"));
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("   Only the file paths, in {}. After a restart the Mac asks you to pick the file again (one click on Open).", crate::recent::Recent::default_path().display())).size(10.5).color(Color32::from_gray(110)));
            });
            if ui.add_enabled(!self.recent.items.is_empty(), egui::Button::new(&*crate::locale::t("Clear the Open Recent list"))).clicked() {
                self.recent.clear();
            }
            ui.label(RichText::new(format!("Printing: a temporary PDF in {} is removed when the app starts and quits.", print_dir().display())).size(10.5).color(Color32::from_gray(110)));
            ui.add_space(6.0);
            ui.label(format!("Kept now: {files} file{} ({:.1} MB)", if files == 1 { "" } else { "s" }, bytes as f64 / 1_048_576.0));
            ui.horizontal(|ui| {
                if !confirm {
                    if ui.add_enabled(files > 0, egui::Button::new(&*crate::locale::t("Delete all saved copies now..."))).clicked() {
                        confirm = true;
                    }
                    if ui.add_enabled(self.file.is_some(), egui::Button::new(&*crate::locale::t("Delete saved versions of this drawing"))).on_hover_text(&*crate::locale::t("Removes the Version History copies of the drawing on screen")).clicked() {
                        purge_one = true;
                    }
                } else {
                    ui.label(RichText::new(&*crate::locale::t("Delete them for good? Your own saved drawings are not touched.")).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
                    if ui.add(primary_button(&*crate::locale::t("Delete"))).clicked() {
                        purge = true;
                    }
                    if ui.button(&*crate::locale::t("Cancel")).clicked() {
                        confirm = false;
                    }
                }
            });
        });
        self.privacy_confirm = confirm;
        if purge_one
            && let Some(f) = self.file.clone() {
                let n = crate::history::delete_all_for(&self.history_root, &f);
                self.status = format!("Deleted {n} saved version{} of this drawing", if n == 1 { "" } else { "s" });
            }
        if purge {
            self.purge_saved_copies();
            self.privacy_confirm = false;
        }
        if self.privacy != before {
            self.privacy.save();
            // Switching recovery copies off removes the ones already there for this run.
            if !self.privacy.autosave {
                self.clear_session_recovery();
            }
            // Switching Open Recent off forgets the list.
            if !self.privacy.keep_recent {
                self.recent.clear();
            }
        }
        if !open {
            self.privacy_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ds_privacy_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_choices_are_kept_recovery_defaults_on_and_version_history_off() {
        let path = temp("settings").join("privacy.json");
        let mut p = Privacy::at(path.clone());
        assert!(p.autosave && !p.keep_history, "crash recovery on, Version History off");
        p.autosave = false;
        p.keep_history = true;
        p.save();
        let back: Privacy = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(!back.autosave && back.keep_history);
        // An old or partial file still reads (an old "keep_discarded" choice is ignored); a missing choice takes its default.
        std::fs::write(&path, "{\"keep_discarded\": true}").unwrap();
        let partial: Privacy = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(partial.autosave && !partial.keep_history);
    }

    #[test]
    fn switching_a_kind_off_stops_it_being_written_and_purge_deletes_only_the_apps_copies() {
        use crate::model::*;
        use eframe::egui::pos2;
        let base = temp("purge");
        let (rec, hist) = (base.join("Recovery"), base.join("History"));
        let mine = base.join("my drawing.vsdx");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(&mine, b"my own saved drawing").unwrap();
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app.recov.dir = Some(rec.clone());
        app.recov.session = "s1".into();
        app.history_root = hist.clone();
        let id = app.doc.alloc_id();
        app.cur_mut().shapes.push(Shape::new(id, ShapeKind::Switch, pos2(100.0, 100.0)));
        app.dirty = true;
        assert!(app.privacy.autosave && !app.privacy.keep_history, "recovery on, Version History off by default");
        app.autosave_now();
        crate::history::snapshot(&hist, &mine, &app.doc, "").unwrap();
        let (files, bytes) = app.saved_copies_summary();
        assert!(files >= 2 && bytes > 0, "{files} files");
        // Switched off: nothing new is written, and this run's recovery copy is removed.
        app.privacy.autosave = false;
        app.autosave_now();
        assert!(std::fs::read_dir(&rec).unwrap().flatten().next().is_none(), "recovery copy removed when recovery is off");
        // One drawing's versions can be deleted without touching another's.
        let other = base.join("other.vsdx");
        crate::history::snapshot(&hist, &other, &app.doc, "keep me").unwrap();
        assert_eq!(crate::history::delete_all_for(&hist, &mine), 1);
        assert_eq!(crate::history::list(&hist, &other).len(), 1);
        // Purge removes every copy the app made and leaves a drawing the person saved.
        let gone = app.purge_saved_copies();
        assert!(gone >= 1);
        assert_eq!(app.saved_copies_summary().0, 0);
        assert!(mine.exists(), "the person's own file is untouched");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_wiped_text_is_empty_and_the_printing_folder_is_emptied() {
        let mut s = String::from("enable secret 5 $1$abcd$xyz");
        wipe(&mut s);
        assert!(s.is_empty() && s.capacity() == 0);
        let mut empty = String::new();
        wipe(&mut empty);
        // A print file is uniquely named (nothing from the drawing's title) and private to this account.
        let f1 = new_print_file().unwrap();
        let f2 = new_print_file().unwrap();
        assert_ne!(f1, f2);
        assert!(!f1.file_name().unwrap().to_string_lossy().contains("Campus"));
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&f1).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(print_dir()).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let _ = (std::fs::remove_file(&f1), std::fs::remove_file(&f2));
        let d = temp("print");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("x (print).pdf"), b"%PDF").unwrap();
        clean_dir(&d);
        assert!(!d.exists());
        clean_dir(&d);
        assert!(print_dir().ends_with("Crosspatch-print"));
    }
}
