// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Version history: every time a drawing is saved (and whenever you ask) a copy is kept on this Mac.
//! You can look at what changed since any version, restore it into the drawing you're in
//! (undoable, and the current state is kept first), or open it as a separate drawing.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};

const KEEP: usize = crate::privacy::HISTORY_KEEP_COUNT;

pub fn default_root() -> PathBuf {
    crate::privacy::app_support_dir().join("History")
}

fn fnv(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Where the versions of one file live.
fn folder_for(root: &Path, file: &Path) -> PathBuf {
    let stem: String = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "drawing".into()).chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    root.join(format!("{stem}-{:08x}", fnv(&file.to_string_lossy())))
}

#[derive(Clone, Debug)]
pub struct Version {
    pub id: u64,
    pub saved: String,
    pub note: String,
    pub pages: usize,
    pub shapes: usize,
    hash: u32,
    folder: PathBuf,
}

/// "2026-11-09 14:30" in this Mac's local time, worked out in the app (no other program is run for it).
fn local_stamp() -> String {
    #[cfg(unix)]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
        // SAFETY: `tm` is a plain struct of integers that localtime_r fills in; both pointers are valid for the call.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&secs, &mut tm).is_null() {
                return crate::findlayers::today();
            }
            tm
        };
        return format!("{:04}-{:02}-{:02} {:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min);
    }
    #[allow(unreachable_code)]
    crate::findlayers::today()
}

fn meta_text(v: &Version) -> String {
    serde_json::json!({ "saved": v.saved, "note": v.note, "pages": v.pages, "shapes": v.shapes, "hash": v.hash }).to_string()
}

/// Keep a copy of the drawing. Nothing is written if it's identical to the newest copy.
pub fn snapshot(root: &Path, file: &Path, doc: &Document, note: &str) -> Result<Option<Version>, String> {
    let folder = folder_for(root, file);
    crate::privacy::create_private_dir(&folder).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    let hash = json.iter().fold(0x811C_9DC5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193));
    if list(root, file).first().is_some_and(|v| v.hash == hash) && note.is_empty() {
        return Ok(None);
    }
    let mut id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    while folder.join(format!("v-{id}.z")).exists() {
        id += 1;
    }
    let v = Version { id, saved: local_stamp(), note: note.to_string(), pages: doc.pages.len(), shapes: doc.pages.iter().map(|p| p.shapes.len()).sum(), hash, folder: folder.clone() };
    crate::privacy::write_private(&folder.join(format!("v-{id}.z")), &miniz_oxide::deflate::compress_to_vec(&json, 6)).map_err(|e| e.to_string())?;
    crate::privacy::write_private(&folder.join(format!("v-{id}.meta")), meta_text(&v).as_bytes()).map_err(|e| e.to_string())?;
    // Only the newest, and none that are too old, are kept.
    prune(root, file);
    Ok(Some(v))
}

/// Remove the versions of one drawing beyond the newest few and older than the age limit.
fn prune(root: &Path, file: &Path) {
    let cutoff_ms = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)).saturating_sub(crate::privacy::HISTORY_KEEP_DAYS * 24 * 3600 * 1000);
    for (k, v) in list(root, file).iter().enumerate() {
        // (A version's id is the time it was made, in milliseconds.)
        if k >= KEEP || v.id < cutoff_ms {
            delete(v);
        }
    }
}

/// At start-up: apply the count and age limits to every drawing's versions, and delete folders left empty.
pub fn prune_all(root: &Path) -> usize {
    let cutoff_ms = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)).saturating_sub(crate::privacy::HISTORY_KEEP_DAYS * 24 * 3600 * 1000);
    let mut removed = 0;
    for dir in std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let mut ids: Vec<u64> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_string_lossy().strip_prefix("v-")?.strip_suffix(".meta")?.parse().ok()).collect();
        ids.sort_by(|a, b| b.cmp(a));
        for (k, id) in ids.iter().enumerate() {
            if k >= KEEP || *id < cutoff_ms {
                let _ = std::fs::remove_file(dir.join(format!("v-{id}.z")));
                let _ = std::fs::remove_file(dir.join(format!("v-{id}.meta")));
                removed += 1;
            }
        }
        // A folder with nothing left in it goes too (remove_dir only removes an empty one).
        let _ = std::fs::remove_dir(&dir);
    }
    removed
}

/// Delete every saved version of one drawing. Returns how many there were.
pub fn delete_all_for(root: &Path, file: &Path) -> usize {
    let all = list(root, file);
    for v in &all {
        delete(v);
    }
    let _ = std::fs::remove_dir(folder_for(root, file));
    all.len()
}

/// The saved versions of a file, newest first.
pub fn list(root: &Path, file: &Path) -> Vec<Version> {
    let folder = folder_for(root, file);
    let mut out: Vec<Version> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let id: u64 = name.strip_prefix("v-")?.strip_suffix(".meta")?.parse().ok()?;
            let m: serde_json::Value = serde_json::from_str(&crate::limits::read_text_capped(&e.path(), crate::limits::MAX_SETTINGS_BYTES).ok()?).ok()?;
            Some(Version {
                id,
                saved: m["saved"].as_str().unwrap_or("").to_string(),
                note: m["note"].as_str().unwrap_or("").to_string(),
                pages: m["pages"].as_u64().unwrap_or(0) as usize,
                shapes: m["shapes"].as_u64().unwrap_or(0) as usize,
                hash: m["hash"].as_u64().unwrap_or(0) as u32,
                folder: folder.clone(),
            })
        })
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v.id));
    out
}

pub fn load(v: &Version) -> Result<Document, String> {
    let packed = crate::limits::read_file_capped(&v.folder.join(format!("v-{}.z", v.id)), crate::limits::MAX_ARCHIVE_INPUT_BYTES)?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, crate::limits::MAX_PART_BYTES as usize).map_err(|_| "this version is damaged".to_string())?;
    let mut doc: Document = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
    crate::pagelinks::sanitize_links(&mut doc);
    Ok(doc)
}

pub fn delete(v: &Version) {
    // Removing a copy we made ourselves, in our own history folder.
    let _ = std::fs::remove_file(v.folder.join(format!("v-{}.z", v.id)));
    let _ = std::fs::remove_file(v.folder.join(format!("v-{}.meta", v.id)));
}

fn some(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().take(6).map(String::as_str).collect();
    let more = names.len().saturating_sub(6);
    format!("{}{}", shown.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })
}

/// What is different between an older version and the drawing now, in plain sentences.
pub fn changes(old: &Document, new: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for p in &new.pages {
        let Some(o) = old.pages.iter().find(|x| x.name == p.name) else {
            out.push(format!("Page \"{}\" is new ({} shapes)", p.name, p.shapes.len()));
            continue;
        };
        let same = |a: &Shape, b: &Shape| serde_json::to_string(a).ok() == serde_json::to_string(b).ok();
        let added: Vec<String> = p.shapes.iter().filter(|s| !o.shapes.iter().any(|x| x.id == s.id)).map(name_of).collect();
        let removed: Vec<String> = o.shapes.iter().filter(|s| !p.shapes.iter().any(|x| x.id == s.id)).map(name_of).collect();
        let changed: Vec<String> = p.shapes.iter().filter(|s| o.shapes.iter().any(|x| x.id == s.id && !same(x, s))).map(name_of).collect();
        let (la, lr) = (
            p.connectors.iter().filter(|c| !o.connectors.iter().any(|x| x.id == c.id)).count(),
            o.connectors.iter().filter(|c| !p.connectors.iter().any(|x| x.id == c.id)).count(),
        );
        let lc = p.connectors.iter().filter(|c| o.connectors.iter().any(|x| x.id == c.id && serde_json::to_string(x).ok() != serde_json::to_string(*c).ok())).count();
        let mut parts = Vec::new();
        if !added.is_empty() {
            parts.push(format!("{} added ({})", added.len(), some(&added)));
        }
        if !removed.is_empty() {
            parts.push(format!("{} removed ({})", removed.len(), some(&removed)));
        }
        if !changed.is_empty() {
            parts.push(format!("{} changed ({})", changed.len(), some(&changed)));
        }
        if la + lr + lc > 0 {
            parts.push(format!("links: {la} added, {lr} removed, {lc} changed"));
        }
        if !parts.is_empty() {
            out.push(format!("Page \"{}\": {}", p.name, parts.join("; ")));
        }
    }
    for o in &old.pages {
        if !new.pages.iter().any(|p| p.name == o.name) {
            out.push(format!("Page \"{}\" is gone", o.name));
        }
    }
    if out.is_empty() {
        out.push("No differences: the drawing is the same as this version.".into());
    }
    out
}

pub struct HistoryUi {
    pub file: PathBuf,
    pub versions: Vec<Version>,
    pub selected: Option<usize>,
    pub note: String,
    pub summary: Vec<String>,
    pub message: String,
}

impl App {
    pub fn open_history(&mut self) {
        let Some(file) = self.file.clone() else {
            self.status = "Save the drawing first: version history is kept for saved drawings".into();
            return;
        };
        let versions = list(&self.history_root, &file);
        self.history = Some(HistoryUi { file, versions, selected: None, note: String::new(), summary: Vec::new(), message: String::new() });
    }

    /// Keep a version of the drawing as it is now.
    pub fn save_version(&mut self, note: &str) {
        let Some(file) = self.file.clone() else {
            self.status = "Save the drawing first: version history is kept for saved drawings".into();
            return;
        };
        self.stamp_title_blocks();
        match snapshot(&self.history_root, &file, &self.doc, note) {
            Ok(Some(_)) => self.status = "Saved a version".into(),
            Ok(None) => self.status = "That's the same as the newest version already kept".into(),
            Err(e) => self.status = format!("Couldn't keep a version: {e}"),
        }
        self.refresh_history();
    }

    fn refresh_history(&mut self) {
        if let Some(h) = &mut self.history {
            h.versions = list(&self.history_root, &h.file);
            h.selected = None;
            h.summary.clear();
        }
    }

    /// Bring a version back into this drawing. The drawing as it is now is kept as a version first,
    /// and the restore can be undone.
    pub fn restore_version(&mut self, v: &Version) {
        let Some(file) = self.file.clone() else { return };
        match load(v) {
            Ok(doc) => {
                let _ = snapshot(&self.history_root, &file, &self.doc, &format!("Before going back to {}", v.saved));
                self.checkpoint();
                self.doc = doc;
                self.page = self.page.min(self.doc.pages.len().saturating_sub(1));
                self.selection.clear();
                self.dirty = true;
                self.need_fit = true;
                self.status = format!("Restored the version from {} (undo brings back what you had)", v.saved);
            }
            Err(e) => self.status = format!("Couldn't restore: {e}"),
        }
        self.refresh_history();
    }

    /// Open a version as a separate drawing, leaving this one alone.
    pub fn open_version_as_new(&mut self, v: &Version) {
        match load(v) {
            Ok(doc) => {
                self.new_tab();
                self.doc = doc;
                self.doc_name = format!("{} ({})", self.history.as_ref().and_then(|h| h.file.file_stem().map(|s| s.to_string_lossy().to_string())).unwrap_or_else(|| "Drawing".into()), v.saved);
                self.dirty = false;
                self.need_fit = true;
                self.status = format!("Opened the version from {} as a new drawing", v.saved);
            }
            Err(e) => self.status = format!("Couldn't open: {e}"),
        }
    }

    pub fn history_window(&mut self, ctx: &egui::Context) {
        if self.history.is_none() {
            return;
        }
        let mut open = true;
        #[allow(clippy::type_complexity)] // a one-off tuple, only read next to where it is made; a named type would add noise
        let (mut save_note, mut restore, mut as_new, mut delete_sel, mut pick): (Option<String>, Option<usize>, Option<usize>, Option<usize>, Option<usize>) = (None, None, None, None, None);
        let current = self.doc.clone();
        crate::app::window("Version history").open(&mut open).default_width(560.0).default_height(420.0).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let Some(h) = &mut self.history else { return };
            ui.label(RichText::new(&*crate::locale::t("A copy is kept every time you save. Pick a version to see what changed since it, bring it back, or open it as its own drawing.")).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut h.note).desired_width(260.0).hint_text(&*crate::locale::t("Note for this version (optional)")));
                if ui.add(crate::app::primary_button(&*crate::locale::t("Save a version now"))).clicked() {
                    save_note = Some(h.note.trim().to_string());
                }
            });
            ui.separator();
            if h.versions.is_empty() {
                ui.label(&*crate::locale::t("No versions yet: save the drawing and the first one appears here."));
            }
            egui::ScrollArea::vertical().id_salt("history-list").max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, v) in h.versions.iter().enumerate() {
                    let label = format!("{}   {}   ({} page{}, {} shapes)", v.saved, if v.note.is_empty() { "Saved" } else { &v.note }, v.pages, if v.pages == 1 { "" } else { "s" }, v.shapes);
                    if ui.selectable_label(h.selected == Some(i), label).clicked() {
                        pick = Some(i);
                    }
                }
            });
            if let Some(i) = h.selected {
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add(crate::app::primary_button(&*crate::locale::t("Restore into this drawing"))).on_hover_text(&*crate::locale::t("Replaces what's on screen; what you have now is kept as a version and undo brings it back")).clicked() {
                        restore = Some(i);
                    }
                    if ui.add(crate::app::primary_button(&*crate::locale::t("Open as a new drawing"))).clicked() {
                        as_new = Some(i);
                    }
                    if ui.button(&*crate::locale::t("Delete this version")).clicked() {
                        delete_sel = Some(i);
                    }
                });
                ui.label(RichText::new(&*crate::locale::t("Changed since that version:")).strong().size(12.0));
                egui::ScrollArea::vertical().id_salt("history-diff").max_height(120.0).auto_shrink([false, true]).show(ui, |ui| {
                    for line in &h.summary {
                        ui.label(RichText::new(format!("\u{2022} {line}")).size(11.5));
                    }
                });
            }
            if !h.message.is_empty() {
                ui.label(RichText::new(&h.message).size(11.0).color(Color32::from_gray(100)));
            }
        });
        if let Some(i) = pick
            && let Some(h) = &mut self.history {
                h.selected = Some(i);
                h.summary = match load(&h.versions[i]) {
                    Ok(old) => changes(&old, &current),
                    Err(e) => vec![format!("Couldn't read this version: {e}")],
                };
            }
        if let Some(note) = save_note {
            self.save_version(&note);
            if let Some(h) = &mut self.history {
                h.note.clear();
            }
        }
        let version = |app: &App, i: usize| app.history.as_ref().and_then(|h| h.versions.get(i).cloned());
        if let Some(v) = restore.and_then(|i| version(self, i)) {
            self.restore_version(&v);
        }
        if let Some(v) = as_new.and_then(|i| version(self, i)) {
            self.open_version_as_new(&v);
        }
        if let Some(v) = delete_sel.and_then(|i| version(self, i)) {
            delete(&v);
            self.refresh_history();
        }
        if !open {
            self.history = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn root(name: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("ds_history_{name}"));
        let _ = std::fs::remove_dir_all(&r);
        r
    }

    #[test]
    fn versions_are_kept_listed_compared_and_restored() {
        let root = root("unit");
        let file = Path::new("/Users/someone/Documents/core site.vsdx");
        let mut doc = Document::blank();
        let id = doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(200.0, 200.0));
        s.text = "core-sw1".into();
        doc.pages[0].shapes.push(s);
        let v1 = snapshot(&root, file, &doc, "").unwrap().expect("first version");
        assert!(snapshot(&root, file, &doc, "").unwrap().is_none(), "an identical save isn't kept twice");
        // A change: another switch, and the first one renamed.
        let id2 = doc.alloc_id();
        let mut s2 = Shape::new(id2, ShapeKind::Switch, pos2(400.0, 200.0));
        s2.text = "dist-sw1".into();
        doc.pages[0].shapes.push(s2);
        doc.pages[0].shapes[0].text = "core-sw-1".into();
        let v2 = snapshot(&root, file, &doc, "added the distribution switch").unwrap().unwrap();
        let all = list(&root, file);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, v2.id, "newest first");
        assert_eq!((all[0].note.as_str(), all[0].shapes, all[1].shapes), ("added the distribution switch", 2, 1));
        // Another file has its own history.
        assert!(list(&root, Path::new("/Users/someone/Documents/other.vsdx")).is_empty());
        // What changed since version 1, in words.
        let old = load(&v1).unwrap();
        assert_eq!(old.pages[0].shapes.len(), 1);
        let lines = changes(&old, &doc);
        assert!(lines.iter().any(|l| l.contains("1 added (dist-sw1)") && l.contains("1 changed (core-sw-1)")), "{lines:?}");
        assert_eq!(changes(&doc, &doc), vec!["No differences: the drawing is the same as this version."]);
        // Deleting one version leaves the other.
        delete(&v1);
        assert_eq!(list(&root, file).len(), 1);
    }

    #[test]
    fn restoring_is_undoable_and_keeps_what_you_had() {
        let root = root("app");
        let dir = std::env::temp_dir().join("ds_history_file_dir");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("site.vsdx");
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.history_root = root.clone();
        app.file = Some(file.clone());
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Router, pos2(100.0, 100.0));
        s.text = "edge-rtr".into();
        app.cur_mut().shapes.push(s);
        app.save_version("with the router");
        let v = list(&root, &file).remove(0);
        // Carry on editing: the router goes away and a switch appears.
        app.cur_mut().shapes.clear();
        let id2 = app.doc.alloc_id();
        let mut s2 = Shape::new(id2, ShapeKind::Switch, pos2(300.0, 100.0));
        s2.text = "new-sw".into();
        app.cur_mut().shapes.push(s2);
        app.restore_version(&v);
        assert!(app.cur().shapes.iter().any(|s| s.text == "edge-rtr") && !app.cur().shapes.iter().any(|s| s.text == "new-sw"), "the old version is back");
        assert!(list(&root, &file).iter().any(|x| x.note.starts_with("Before going back")), "what was there before was kept");
        app.do_undo();
        assert!(app.cur().shapes.iter().any(|s| s.text == "new-sw"), "undo brings back what was on screen");
        // A version opens as its own drawing, leaving the current one alone.
        let tabs = app.tabs.len();
        app.history = Some(HistoryUi { file: file.clone(), versions: list(&root, &file), selected: None, note: String::new(), summary: vec![], message: String::new() });
        app.open_version_as_new(&v);
        assert_eq!(app.tabs.len(), tabs + 1);
        assert!(app.cur().shapes.iter().any(|s| s.text == "edge-rtr"));
    }
}
