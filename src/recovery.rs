//! Keeping unsaved drawings safe, separately from the app's window: while a drawing has unsaved
//! changes a copy is written to a recovery folder every half minute (if crash recovery is on); it is removed when the
//! drawing is saved, closed with "Don't Save", or the app quits normally. If the app stops any other way (a crash,
//! a power cut, being force-quit) the next start offers to bring those drawings back. A copy is kept for 14 days.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How often unsaved work is copied, in seconds.
pub const AUTOSAVE_EVERY: f64 = 30.0;

/// How long a recovery copy is kept (seconds): 14 days.
pub const KEEP_FOR: u64 = 14 * 24 * 3600;

#[derive(Serialize, Deserialize)]
struct Snapshot {
    name: String,
    /// The file the drawing came from, if it had one (shown so you know what it was).
    file: Option<String>,
    /// Seconds since 1970 when this copy was written.
    saved_at: u64,
    doc: Document,
}

/// A drawing found in the recovery folder from an earlier run.
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    pub file: Option<String>,
    pub saved_at: u64,
    pub doc: Document,
    /// Older than 14 days: shown with a warning, and deleted when the window closes unless it is recovered.
    pub expired: bool,
}

#[derive(Default)]
pub struct RecoveryState {
    /// The folder copies go to; `None` turns autosave off (tests, screenshots).
    pub dir: Option<PathBuf>,
    /// Names this run's files, so they are never mistaken for an earlier run's.
    pub session: String,
    pub last_save: f64,
    /// Drawings left by an earlier run that haven't been recovered or discarded yet.
    pub found: Vec<Found>,
}

pub fn default_dir() -> Option<PathBuf> {
    Some(crate::privacy::app_support_dir().join("Recovery"))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn is_recovery_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "recovery")
}

/// Copies named `<run>-d<time>.recovery` were made by an earlier version for drawings closed with "Don't Save". That
/// is no longer done, and any still on disk are deleted at start-up.
fn is_legacy_discarded_file(p: &Path) -> bool {
    p.file_stem().is_some_and(|s| s.to_string_lossy().rsplit('-').next().is_some_and(|last| last.starts_with('d')))
}

/// The drawings an earlier run left behind (this run's own copies are skipped). Unreadable files, and the copies an
/// earlier version kept for "Don't Save", are removed.
pub fn scan(dir: &Path, session: &str) -> Vec<Found> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Found> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if !is_recovery_file(&p) || p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(session)) {
            continue;
        }
        if is_legacy_discarded_file(&p) {
            let _ = std::fs::remove_file(&p);
            continue;
        }
        match crate::limits::read_file_capped(&p, crate::limits::MAX_ARCHIVE_INPUT_BYTES).ok().and_then(|b| serde_json::from_slice::<Snapshot>(&b).ok()) {
            Some(s) => {
                // Past 14 days a copy is not deleted silently: it is shown with a warning, so there is still a chance
                // to recover it.
                let expired = now_secs().saturating_sub(s.saved_at) > KEEP_FOR;
                out.push(Found { path: p, name: s.name, file: s.file, saved_at: s.saved_at, doc: s.doc, expired });
            }
            None => {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    out.sort_by_key(|f| (f.saved_at, f.name.clone()));
    out
}

/// Whole days a recovery copy will still be kept (counted from when it was written), 0 if it goes today.
pub fn days_left(saved_at: u64, now: u64) -> u64 {
    KEEP_FOR.saturating_sub(now.saturating_sub(saved_at)).div_ceil(24 * 3600)
}

impl App {
    /// Every drawing with unsaved changes: its name, original file and contents.
    fn dirty_drawings(&self) -> Vec<(String, Option<PathBuf>, &Document)> {
        let mut out = Vec::new();
        if self.dirty {
            out.push((self.doc_name.clone(), self.file.clone(), &self.doc));
        }
        for t in self.tabs.iter().flatten().filter(|t| t.dirty) {
            out.push((t.name.clone(), t.file.clone(), &t.doc));
        }
        out
    }

    pub fn any_unsaved(&self) -> bool {
        self.dirty || self.tabs.iter().flatten().any(|t| t.dirty)
    }

    /// Remove this run's recovery copies.
    pub fn clear_session_recovery(&self) {
        let Some(dir) = &self.recov.dir else { return };
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if is_recovery_file(&p) && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&self.recov.session)) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// Copy every unsaved drawing to the recovery folder, and remove the copies of drawings that are saved or closed now.
    /// With crash recovery switched off nothing is written and this run's copies are removed.
    pub fn autosave_now(&mut self) {
        let Some(dir) = self.recov.dir.clone() else { return };
        let drawings: Vec<(String, Option<PathBuf>, Document)> = self.dirty_drawings().into_iter().map(|(n, f, d)| (n, f, d.clone())).collect();
        self.clear_session_recovery();
        if !self.privacy.autosave || drawings.is_empty() || crate::privacy::create_private_dir(&dir).is_err() {
            return;
        }
        for (n, (name, file, doc)) in drawings.into_iter().enumerate() {
            let snap = Snapshot { name, file: file.map(|f| f.display().to_string()), saved_at: now_secs(), doc };
            let Ok(bytes) = serde_json::to_vec(&snap) else { continue };
            let target = dir.join(format!("{}-{n}.recovery", self.recov.session));
            // Written whole or not at all (a half-written copy never replaces a good one), readable by this account only.
            let tmp = dir.join(format!("{}-{n}.partial", self.recov.session));
            if crate::privacy::write_private(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &target).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }

    /// Called every frame: copies unsaved work now and then.
    pub fn autosave_tick(&mut self, ctx: &egui::Context) {
        if self.recov.dir.is_none() {
            return;
        }
        let t = ctx.input(|i| i.time);
        if t - self.recov.last_save >= AUTOSAVE_EVERY {
            self.recov.last_save = t;
            self.autosave_now();
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(10));
    }

    /// Open a recovered drawing in its own tab, unsaved, so Save asks where to keep it.
    fn open_recovered(&mut self, f: Found) {
        if !self.is_pristine() {
            self.new_tab();
        }
        self.doc = f.doc;
        crate::pagelinks::sanitize_links(&mut self.doc);
        self.page = 0;
        self.undo.clear();
        self.redo.clear();
        self.saved_depth = None;
        self.feat.undo_serial += 1;
        self.selection.clear();
        self.file = None;
        self.doc_name = format!("{} (recovered)", f.name);
        self.dirty = true;
        self.need_fit = true;
    }

    /// Recover: the old copies are removed, and crash recovery protects the drawings as ordinary unsaved work.
    pub fn recover_all(&mut self) {
        let found = std::mem::take(&mut self.recov.found);
        let n = found.len();
        for f in found {
            let _ = std::fs::remove_file(&f.path);
            self.open_recovered(f);
        }
        // They are unsaved again as far as this run is concerned: copy them straight away (if recovery is on).
        self.autosave_now();
        self.status = format!("Recovered {n} unsaved drawing{} \u{2014} save {} to keep {}", if n == 1 { "" } else { "s" }, if n == 1 { "it" } else { "each" }, if n == 1 { "it" } else { "them" });
    }

    pub fn discard_recovered(&mut self) {
        for f in std::mem::take(&mut self.recov.found) {
            let _ = std::fs::remove_file(&f.path);
        }
        self.status = "Discarded the unsaved drawings from the last run".into();
    }

    /// At start: offer drawings the last run didn't get to save.
    pub fn recovery_prompt(&mut self, ctx: &egui::Context) {
        if self.recov.found.is_empty() {
            return;
        }
        let now = now_secs();
        let any_expired = self.recov.found.iter().any(|f| f.expired);
        let mut choice: Option<u8> = None;
        let modal = egui::Modal::new(egui::Id::unique("recovery-prompt")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new(&*crate::locale::t("Crosspatch closed before some drawings were saved")).size(15.0).strong());
            ui.add_space(4.0);
            ui.label(&*crate::locale::t("These unsaved drawings were kept safe. Bring them back? Copies are kept for 14 days after they were last written, in the app's own private folder (File > Saved Copies shows where), readable by your account only."));
            ui.add_space(6.0);
            for f in &self.recov.found {
                let mins = now.saturating_sub(f.saved_at) / 60;
                let age = match mins {
                    0 => "just now".to_string(),
                    1..=59 => format!("{mins} min ago"),
                    60..=2879 => format!("{} h ago", mins / 60),
                    _ => format!("{} days ago", mins / 1440),
                };
                let from = f.file.as_deref().map(|p| format!(" \u{2014} from {p}")).unwrap_or_default();
                let keep = if f.expired {
                    String::new()
                } else {
                    match days_left(f.saved_at, now) {
                        0 => " \u{2014} deleted automatically today".to_string(),
                        1 => " \u{2014} kept 1 more day".to_string(),
                        d => format!(" \u{2014} kept {d} more days"),
                    }
                };
                ui.label(format!("\u{2022} {} (last kept {age}){from}{keep}", f.name));
                if f.expired {
                    ui.label(RichText::new(&*crate::locale::t("   Past its 14 days, so this is the last chance: press Recover to keep it, or it is deleted.")).color(Color32::from_rgb(0xC6, 0x28, 0x28)).size(11.5));
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Discard")).on_hover_text(&*crate::locale::t("Delete these copies (the app's own files; it can't erase copies a backup or the system may hold)")).clicked() {
                    choice = Some(0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(primary_button(&*crate::locale::t("Recover"))).clicked() {
                        choice = Some(2);
                    }
                    // With a drawing past its 14 days there is no next time: it has to be recovered or discarded now.
                    if !any_expired && ui.button(&*crate::locale::t("Ask me next time")).on_hover_text(&*crate::locale::t("Keeps these copies, until they are 14 days old; you will be asked again the next time the app starts")).clicked() {
                        choice = Some(1);
                    }
                });
            });
        });
        // Escape or a click outside counts as "Ask me next time", except when something is past its 14 days: that
        // can't wait, so the window stays until Recover or Discard is pressed.
        if modal.should_close() && choice.is_none() && !any_expired {
            choice = Some(1);
        }
        if let Some(c) = choice {
            self.apply_recovery_choice(c);
        }
    }

    /// What the recovery window's buttons do: 0 Discard, 2 Recover, anything else "Ask me next time" (the copies stay
    /// for the next start, except ones already past their two weeks, which go now, as the window said).
    pub fn apply_recovery_choice(&mut self, choice: u8) {
        match choice {
            0 => self.discard_recovered(),
            2 => self.recover_all(),
            _ => {
                for f in std::mem::take(&mut self.recov.found) {
                    if f.expired {
                        let _ = std::fs::remove_file(&f.path);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ds_recovery_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn app_with(dir: &Path, session: &str) -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app.recov.dir = Some(dir.to_path_buf());
        app.recov.session = session.into();
        app
    }

    fn add_switch(app: &mut App, name: &str) {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(100.0, 100.0));
        s.text = name.into();
        app.cur_mut().shapes.push(s);
        app.dirty = true;
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn unsaved_work_is_copied_and_the_copy_goes_when_it_is_saved_or_closed() {
        let dir = temp_dir("copy");
        let mut app = app_with(&dir, "s1");
        app.autosave_now();
        assert!(files(&dir).is_empty(), "nothing unsaved, nothing kept");
        add_switch(&mut app, "core-sw1");
        app.autosave_now();
        assert_eq!(files(&dir), vec!["s1-0.recovery"]);
        // Another tab with unsaved work: both are kept.
        app.new_tab();
        add_switch(&mut app, "edge-sw9");
        app.autosave_now();
        assert_eq!(files(&dir), vec!["s1-0.recovery", "s1-1.recovery"]);
        // Saving (not dirty any more) removes that drawing's copy.
        app.dirty = false;
        app.autosave_now();
        assert_eq!(files(&dir).len(), 1);
        // A normal quit removes the rest.
        app.clear_session_recovery();
        assert!(files(&dir).is_empty());
    }

    #[test]
    fn the_copies_are_readable_by_this_account_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("perms");
        let mut app = app_with(&dir, "s1");
        add_switch(&mut app, "x");
        app.autosave_now();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700, "the folder");
        assert_eq!(mode(&dir.join("s1-0.recovery")), 0o600, "the copy");
    }

    #[test]
    fn dont_save_removes_the_drawings_copy_and_keeps_no_other_and_cancel_keeps_it() {
        let dir = temp_dir("dontsave");
        let mut app = app_with(&dir, "runA");
        add_switch(&mut app, "marker-10.9.8.7 core-uplink");
        app.doc_name = "Campus".into();
        app.autosave_now();
        assert_eq!(files(&dir), vec!["runA-0.recovery"]);
        // Cancel leaves the drawing and its recovery copy alone.
        app.apply_close_choice(app.active_tab, 1);
        assert!(app.dirty && files(&dir) == vec!["runA-0.recovery"]);
        // Don't Save: the copy is gone at once, and nothing else is written.
        app.apply_close_choice(app.active_tab, 0);
        assert!(files(&dir).is_empty(), "{:?}", files(&dir));
        app.clear_session_recovery();
        // A relaunch finds nothing to offer.
        assert!(scan(&dir, "runB").is_empty());
        // Crash recovery still works when the app simply stops: the copy is there for the next start.
        let mut crashed = app_with(&dir, "runC");
        add_switch(&mut crashed, "kept-after-crash");
        crashed.autosave_now();
        let found = scan(&dir, "runD");
        assert_eq!(found.len(), 1);
        assert!(found[0].doc.pages[0].shapes.iter().any(|s| s.text == "kept-after-crash") && !found[0].expired);
    }

    #[test]
    fn an_earlier_runs_drawings_are_offered_and_can_be_recovered_or_discarded() {
        let dir = temp_dir("offer");
        let mut old = app_with(&dir, "old");
        add_switch(&mut old, "lost-sw");
        old.doc_name = "Campus".into();
        old.autosave_now();
        // The new run doesn't see its own copies, but does see the old run's.
        let mut app = app_with(&dir, "new");
        add_switch(&mut app, "mine");
        app.autosave_now();
        app.recov.found = scan(&dir, "new");
        assert_eq!(app.recov.found.len(), 1);
        assert_eq!(app.recov.found[0].name, "Campus");
        // Recover: it opens in its own tab, unsaved, with its contents, and the old copy is gone.
        app.recover_all();
        assert!(app.recov.found.is_empty());
        assert!(app.doc_name.contains("Campus") && app.dirty && app.file.is_none());
        assert!(app.cur().shapes.iter().any(|s| s.text == "lost-sw"));
        assert!(!files(&dir).iter().any(|f| f.starts_with("old")), "{:?}", files(&dir));
        assert!(files(&dir).iter().filter(|f| f.starts_with("new")).count() >= 2, "both drawings are kept safe again straight away");
        // Discard throws them away.
        let mut other = app_with(&dir, "old2");
        add_switch(&mut other, "x");
        other.autosave_now();
        app.recov.found = scan(&dir, "new");
        assert_eq!(app.recov.found.len(), 1);
        app.discard_recovered();
        assert!(!files(&dir).iter().any(|f| f.starts_with("old2")));
    }

    #[test]
    fn copies_an_earlier_version_kept_for_dont_save_are_deleted_not_offered() {
        let dir = temp_dir("legacy");
        std::fs::create_dir_all(&dir).unwrap();
        let snap = Snapshot { name: "old discard".into(), file: None, saved_at: now_secs(), doc: Document::blank() };
        std::fs::write(dir.join("runX-d1700000000000.recovery"), serde_json::to_vec(&snap).unwrap()).unwrap();
        assert!(scan(&dir, "runY").is_empty());
        assert!(files(&dir).is_empty(), "{:?}", files(&dir));
    }

    #[test]
    fn a_copy_is_kept_for_two_weeks_then_shown_with_a_warning_and_says_how_long_is_left() {
        let dir = temp_dir("expiry");
        std::fs::create_dir_all(&dir).unwrap();
        let now = now_secs();
        let day = 24 * 3600;
        let write = |n: usize, name: &str, age_days: u64| {
            let snap = Snapshot { name: name.into(), file: None, saved_at: now - age_days * day, doc: Document::blank() };
            std::fs::write(dir.join(format!("old-{n}.recovery")), serde_json::to_vec(&snap).unwrap()).unwrap();
        };
        write(0, "fresh", 3);
        write(1, "stale", 15);
        let found = scan(&dir, "new");
        let mut names: Vec<(String, bool)> = found.iter().map(|f| (f.name.clone(), f.expired)).collect();
        names.sort();
        assert_eq!(names, [("fresh".to_string(), false), ("stale".to_string(), true)]);
        // "Ask me next time" keeps the one still in date and deletes the expired one, as the window said.
        let mut app = app_with(&dir, "new");
        app.recov.found = found;
        app.apply_recovery_choice(1);
        assert_eq!(files(&dir), vec!["old-0.recovery"]);
        // Pressing Recover on an expired one brings it back instead.
        write(1, "stale", 15);
        app.recov.found = scan(&dir, "new").into_iter().filter(|f| f.expired).collect();
        assert_eq!(app.recov.found.len(), 1);
        app.apply_recovery_choice(2);
        assert!(app.doc_name.contains("stale"), "{}", app.doc_name);
        assert_eq!(days_left(now - 3 * day, now), 11);
        assert_eq!(days_left(now - 13 * day - 3600, now), 1, "part of a day counts as a day");
        assert_eq!(days_left(now, now), 14);
        assert_eq!(days_left(now - 20 * day, now), 0);
    }

    #[test]
    fn a_drawing_past_its_two_weeks_cannot_be_put_off_and_the_window_stays_until_you_choose() {
        let dir = temp_dir("noask");
        let mut app = app_with(&dir, "new");
        let doc = Document::blank();
        let found = |name: &str, expired: bool| Found { path: dir.join(format!("{name}.recovery")), name: name.into(), file: None, saved_at: now_secs(), doc: doc.clone(), expired };
        let ctx = egui::Context::default();
        // With an expired drawing listed, nothing is decided for you: the window waits for Recover or Discard.
        app.recov.found = vec![found("old", true), found("new", false)];
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.recovery_prompt(ui.ctx()));
            out.textures_delta.clear();
        }
        assert_eq!(app.recov.found.len(), 2, "still waiting for Recover or Discard");
    }

    #[test]
    fn damaged_or_foreign_files_in_the_folder_never_crash_the_scan() {
        let dir = temp_dir("junk");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a-0.recovery"), b"not json at all").unwrap();
        std::fs::write(dir.join("b-0.recovery"), b"").unwrap();
        std::fs::write(dir.join("c-0.recovery"), "{\"name\":1}").unwrap();
        std::fs::write(dir.join("notes.txt"), b"keep me").unwrap();
        std::fs::write(dir.join("d-0.partial"), b"half").unwrap();
        assert!(scan(&dir, "zzz").is_empty());
        assert!(scan(&dir.join("missing"), "zzz").is_empty());
        let left = files(&dir);
        assert!(left.contains(&"notes.txt".to_string()) && !left.iter().any(|f| f.ends_with(".recovery")), "{left:?}");
        // With autosave switched off nothing is written anywhere.
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        add_switch(&mut app, "q");
        app.autosave_now();
        app.clear_session_recovery();
    }
}
