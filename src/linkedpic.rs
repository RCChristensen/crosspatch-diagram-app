// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Linked pictures: a picture that remembers the file it came from, so it can be brought up to date when that file changes (a logo, a floor plan, a photo of a
//! rack). The picture is still stored in the drawing, so the drawing opens and prints anywhere; what is added is the remembered file name and its date.
//!
//! A drawing never reads a file on its own when it is opened: the file name comes from the drawing, which may be someone else's. Updating is something the
//! person asks for (Update Linked Pictures), and only reads ordinary picture files of a sensible size.

use crate::app::*;
use crate::model::*;
use std::path::Path;

/// The shape-data fields of a linked picture.
pub const LINK_FIELD: &str = "Linked file";
pub const LINK_DATE: &str = "Linked file date";
const MAX_PATH_CHARS: usize = 1024;

fn field<'a>(s: &'a Shape, label: &str) -> Option<&'a str> {
    s.data.iter().find(|d| d.label == label).map(|d| d.value.as_str())
}

fn set_field(s: &mut Shape, label: &str, value: String) {
    match s.data.iter_mut().find(|d| d.label == label) {
        Some(d) => d.value = value,
        None => s.data.push(DataField { label: label.into(), value }),
    }
}

/// When a file was last changed, in seconds (0 when that can't be told).
fn file_stamp(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// What an update did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkReport {
    pub updated: usize,
    pub current: usize,
    pub missing: usize,
}

impl App {
    pub fn is_linked_picture(s: &Shape) -> bool {
        field(s, LINK_FIELD).is_some_and(|p| !p.trim().is_empty())
    }

    pub fn selection_has_linked_picture(&self) -> bool {
        self.selected_shapes().iter().any(|id| self.cur().shape(*id).is_some_and(Self::is_linked_picture))
    }

    pub fn insert_linked_picture_dialog(&mut self) {
        let Some(p) = crate::dialog::FileDialog::new().set_title("Choose a picture to link").add_filter("Pictures", &crate::pictureio::PICTURE_EXTS).pick_file() else { return };
        self.insert_linked_picture(&p);
    }

    /// Insert a picture from a file and remember the file, so it can be updated later.
    pub fn insert_linked_picture(&mut self, path: &Path) -> Option<u64> {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let text = path.to_string_lossy().to_string();
        if text.chars().count() > MAX_PATH_CHARS {
            self.status = format!("The file name of {name} is too long to link");
            return None;
        }
        if std::fs::metadata(path).is_ok_and(|m| m.len() > crate::limits::MAX_PART_BYTES) {
            self.status = format!("{name} is too large to insert");
            return None;
        }
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("Couldn't read {name}: {e}");
                return None;
            }
        };
        let id = self.insert_picture(&name, bytes, None)?;
        let stamp = file_stamp(path);
        if let Some(s) = self.cur_mut().shape_mut(id) {
            set_field(s, LINK_FIELD, text);
            set_field(s, LINK_DATE, stamp.to_string());
        }
        self.status = format!("Added the linked picture {name}: Update Linked Pictures brings it up to date when the file changes");
        Some(id)
    }

    /// Bring linked pictures up to date from their files: the selected ones, or every one on the page when none is selected.
    pub fn update_linked_pictures(&mut self) -> LinkReport {
        let selected: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(Self::is_linked_picture)).collect();
        let targets: Vec<u64> = if selected.is_empty() { self.cur().shapes.iter().filter(|s| Self::is_linked_picture(s)).map(|s| s.id).collect() } else { selected };
        let mut report = LinkReport::default();
        if targets.is_empty() {
            self.status = "Update Linked Pictures: no picture on this page is linked to a file".into();
            return report;
        }
        let mut checkpointed = false;
        for id in targets {
            let Some(s) = self.cur().shape(id) else { continue };
            let path = std::path::PathBuf::from(field(s, LINK_FIELD).unwrap_or(""));
            let seen: u64 = field(s, LINK_DATE).and_then(|v| v.parse().ok()).unwrap_or(0);
            let meta = std::fs::metadata(&path);
            let ok_file = meta.as_ref().is_ok_and(|m| m.is_file() && m.len() <= crate::limits::MAX_PART_BYTES);
            if !ok_file {
                report.missing += 1;
                continue;
            }
            let stamp = file_stamp(&path);
            if stamp == seen && seen != 0 {
                report.current += 1;
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                report.missing += 1;
                continue;
            };
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let Some(item) = crate::stencils::picture_item(&path, bytes) else {
                report.missing += 1;
                self.status = format!("Couldn't read the picture {name}");
                continue;
            };
            if !checkpointed {
                self.checkpoint();
                checkpointed = true;
            }
            for (k, v) in item.images {
                self.doc.images.entry(k).or_insert(v);
            }
            if let Some(s) = self.cur_mut().shape_mut(id) {
                // The new picture fills the same width; its height follows its own proportions.
                let ratio = item.shape.size.x / item.shape.size.y.max(1.0);
                s.images = item.shape.images;
                s.paths = item.shape.paths;
                s.size.y = (s.size.x / ratio.max(0.01)).clamp(8.0, 4000.0);
                set_field(s, LINK_DATE, stamp.to_string());
            }
            report.updated += 1;
        }
        self.status = format!("Linked pictures: {} updated, {} already current, {} file{} missing or unreadable", report.updated, report.current, report.missing, if report.missing == 1 { "" } else { "s" });
        report
    }

    /// Forget the file the selected pictures were linked to (they stay in the drawing).
    pub fn break_picture_links(&mut self) -> usize {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(Self::is_linked_picture)).collect();
        if ids.is_empty() {
            return 0;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.data.retain(|d| d.label != LINK_FIELD && d.label != LINK_DATE);
        }
        self.status = format!("Link removed from {} picture{}", ids.len(), if ids.len() == 1 { "" } else { "s" });
        ids.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(path: &Path, w: u32, h: u32, shade: u8) {
        image::RgbaImage::from_pixel(w, h, image::Rgba([shade, 40, 60, 255])).save(path).unwrap();
    }

    #[test]
    fn a_linked_picture_is_updated_when_its_file_changes_and_never_on_its_own() {
        let path = std::env::temp_dir().join("dpp_linked_logo.png");
        png(&path, 100, 50, 10);
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let id = a.insert_linked_picture(&path).expect("inserted");
        let key_of = |a: &App| a.cur().shape(id).unwrap().images[0].key.clone();
        let first = key_of(&a);
        assert!(a.cur().shape(id).unwrap().data.iter().any(|d| d.label == LINK_FIELD));
        // Nothing changed: it is current.
        assert_eq!(a.update_linked_pictures(), LinkReport { updated: 0, current: 1, missing: 0 });
        // The file is replaced by a taller picture with a later date.
        png(&path, 100, 100, 200);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
        let w = a.cur().shape(id).unwrap().size.x;
        assert_eq!(a.update_linked_pictures(), LinkReport { updated: 1, current: 0, missing: 0 });
        assert_ne!(key_of(&a), first, "the picture is the new one");
        let s = a.cur().shape(id).unwrap();
        assert_eq!(s.size.x, w, "same width");
        assert!((s.size.y - s.size.x).abs() < 1.0, "the new picture is square, so the shape is: {:?}", s.size);
        a.do_undo();
        assert_eq!(key_of(&a), first, "undo brings the old picture back");
        // A link whose file is gone is counted, and a drawing that names some other file is never read until asked.
        a.cur_mut().shape_mut(id).unwrap().data.iter_mut().find(|d| d.label == LINK_FIELD).unwrap().value = "/no/such/file.png".into();
        assert_eq!(a.update_linked_pictures().missing, 1);
        a.cur_mut().shape_mut(id).unwrap().data.iter_mut().find(|d| d.label == LINK_FIELD).unwrap().value = std::env::temp_dir().to_string_lossy().to_string();
        assert_eq!(a.update_linked_pictures().missing, 1, "a folder is not a picture");
        // Breaking the link keeps the picture.
        a.selection = vec![Sel::Shape(id)];
        assert!(a.selection_has_linked_picture());
        assert_eq!(a.break_picture_links(), 1);
        assert!(!a.selection_has_linked_picture() && !a.cur().shape(id).unwrap().images.is_empty());
        assert!(a.update_linked_pictures().missing == 0 && a.status.contains("no picture"));
    }
}
