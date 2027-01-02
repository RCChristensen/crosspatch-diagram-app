// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Files: new, open, save, export, stencils and pictures' textures.

use super::*;

impl App {
    pub fn new_document(&mut self) {
        self.new_tab();
    }

    pub(super) fn ext_of(p: &std::path::Path) -> String {
        p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
    }

    /// File > Default App: ask the Mac to open Visio drawings with Crosspatch (it may ask you to confirm), or say why that can't be done.
    pub fn make_visio_default_app(&mut self, now: f64) {
        self.visio_default = (crate::macwin::visio_default_state(), now);
        self.status = if self.visio_default.0 == crate::macwin::DefaultApp::Yes {
            "Crosspatch already opens Visio drawings".into()
        } else if cfg!(not(target_os = "macos")) {
            "Choosing which app opens a file type is done in the operating system, not here".into()
        } else if crate::macwin::make_visio_default() {
            "Asked the Mac to open Visio drawings with Crosspatch (it may ask you to confirm)".into()
        } else {
            "This copy is not running as an installed app, so it can't be made the default: install it in Applications first".into()
        };
        // Look again in a moment: the system answers after it has been asked (and after you have confirmed).
        self.visio_default.1 = now - 4.0;
    }

    pub fn open_path(&mut self, p: PathBuf) {
        let ext = Self::ext_of(&p);
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        // A file far larger than any drawing is not read into memory at all.
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > crate::limits::MAX_ARCHIVE_INPUT_BYTES) {
            self.status = format!("Couldn't open {name}: it is larger than {} MB, which no drawing is", crate::limits::MAX_ARCHIVE_INPUT_BYTES / (1024 * 1024));
            return;
        }
        if matches!(ext.as_str(), "vssx" | "vssm" | "vss" | "vst" | "vsx") {
            self.import_stencils(vec![p]);
            return;
        }
        crate::limits::take_nesting_cut();
        // Only the step that reads the file is guarded: a reader that panics on a malformed file gives an error message here.
        let loaded = Self::load_file(&p, &ext);
        match loaded {
            Ok((d, note)) => {
                // A drawing with an absurd number of shapes is not opened (it would use many gigabytes); a big one opens with a warning.
                let size_note = match crate::limits::size_verdict(&d) {
                    crate::limits::SizeVerdict::TooBig(n) => {
                        self.status = format!("Couldn't open {name}: it has {n} shapes and lines, more than the {} this program opens", crate::limits::MAX_OPEN_ITEMS);
                        return;
                    }
                    crate::limits::SizeVerdict::Big(n) => format!(" \u{2014} a very big drawing ({n} shapes and lines): it may be slow and use a lot of memory"),
                    crate::limits::SizeVerdict::Fine => String::new(),
                };
                let note = format!("{note}{size_note}");
                // Groups nested deeper than any real drawing were left out: say so.
                let note = if crate::limits::take_nesting_cut() { format!("{note} \u{2014} some nested groups were not loaded (they are nested deeper than any real drawing)") } else { note };
                // Already open? Just show that tab.
                let same = |f: &Option<PathBuf>| f.as_ref().is_some_and(|f| f == &p);
                if let Some(i) = (0..self.tabs.len()).find(|i| if *i == self.active_tab { same(&self.file) } else { self.tabs[*i].as_ref().is_some_and(|t| same(&t.file)) }) {
                    self.switch_tab(i);
                    self.status = format!("{name} is already open");
                    return;
                }
                // Each opened file gets its own tab, unless this one is still an untouched blank.
                if !self.is_pristine() {
                    self.new_tab();
                }
                self.undo.clear();
                self.redo.clear();
                self.saved_depth = Some(0);
                self.feat.undo_serial += 1;
                let mut d = d;
                let bad_links = crate::pagelinks::sanitize_links(&mut d);
                self.doc = d;
                // A copy of the drawing as it was opened is kept from the start, so a change that is made without an undo step (a title block edit, a checkbox) and then put back
                // is recognised too.
                self.saved_doc = Some(self.doc.clone());
                self.page = 0;
                self.selection.clear();
                self.status = format!("Opened {name}{note}");
                if bad_links > 0 {
                    self.status += &format!(" \u{2014} {bad_links} link{} in the file {} not a valid address and {} removed", if bad_links == 1 { "" } else { "s" }, if bad_links == 1 { "was" } else { "were" }, if bad_links == 1 { "was" } else { "were" });
                }
                // Templates open as new drawings.
                // Templates and old-format drawings open as new drawings (Save asks where to write a .vsdx).
                self.remember_disk_state(&p);
                self.file = if matches!(ext.as_str(), "vstx" | "vstm" | "vsd" | "vdx" | "vtx" | "drawio" | "xml" | "png") { None } else { Some(p.clone()) };
                // Templates and old formats open as new drawings, but they were still opened from there: they are on the list too.
                self.note_recent(&p);
                self.dirty = false;
                self.need_fit = true;
            }
            Err(e) => self.status = format!("Couldn't open {name}: {e}"),
        }
    }

    /// Read a drawing file of any supported kind: the document and a note about how it was read. Only this step is guarded, so a
    /// reader that panics on a malformed file gives an error message instead of ending the program.
    pub(crate) fn load_file(p: &std::path::Path, ext: &str) -> Result<(Document, String), String> {
        crate::limits::guard_parse(|| {
            // The text formats (.diagram, .drawio, .xml, .vdx, .vtx) are read whole and then built into a tree several times their size, so they have a
            // lower limit (`MAX_TEXT_DRAWING_BYTES`) than the packed formats. A .xml file is read once: the same text is checked for draw.io and then read.
            let xml_text = if ext == "xml" { crate::limits::read_text_capped(p, crate::limits::MAX_TEXT_DRAWING_BYTES).ok() } else { None };
            if ext == "vdx" || ext == "vtx" {
                crate::limits::read_file_capped(p, crate::limits::MAX_TEXT_DRAWING_BYTES)
                    .and_then(|b| crate::vdx::to_vsdx(&b))
                    .and_then(|z| crate::vsdx_read::read_bytes(&z))
                    .map(|v| (v.doc, format!(" {SYM_DASH} read from Visio XML 2003; saving writes a new .vsdx")))
            } else if ext == "vsd" {
                std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| crate::vss_convert::convert(&b)).map(|v| {
                    let note = if v.skipped_pictures > 0 { format!(" ({} picture(s) in a format that can't be shown yet)", v.skipped_pictures) } else { String::new() };
                    (v.doc, format!("{note} {SYM_DASH} read from the older Visio format; saving writes a new .vsdx"))
                })
            } else if ext == "drawio" || xml_text.as_deref().is_some_and(crate::drawio::looks_like_drawio) {
                match &xml_text {
                    Some(text) => crate::drawio::read_text(text),
                    None => crate::drawio::read(p),
                }
                .map(|d| (d, format!(" {SYM_DASH} imported from draw.io; saving writes a new .vsdx")))
            } else if ext == "png" {
                // A picture exported with "Include the drawing in the PNG": the drawing comes back out of it.
                std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| crate::pngdoc::unpack(&b)).map(|d| (d, format!(" {SYM_DASH} the drawing was inside this picture; saving asks where to write it")))
            } else if matches!(ext, "vsdx" | "vsdm" | "vstx" | "vstm") {
                crate::vsdx_read::read(p).map(|v| {
                    let note = if v.skipped_pictures > 0 { format!(" ({} picture(s) in a format that can't be shown yet)", v.skipped_pictures) } else { String::new() };
                    (v.doc, note)
                })
            } else {
                crate::limits::read_text_capped(p, crate::limits::MAX_TEXT_DRAWING_BYTES)
                    .and_then(|s| serde_json::from_str::<Document>(&s).map_err(|e| e.to_string()))
                    .map(|d| (d, String::new()))
            }
        })
    }

    pub fn open_dialog(&mut self) {
        self.open_dialog_in(None);
    }

    /// The Open panel, starting in `dir` when one is given (Open Recent uses this for a file this run may no longer read).
    pub fn open_dialog_in(&mut self, dir: Option<PathBuf>) {
        let mut dialog = crate::dialog::FileDialog::new();
        if let Some(d) = dir {
            dialog = dialog.set_directory(d);
        }
        let picked = dialog
            .add_filter("All drawings", &["vsdx", "vsdm", "vstx", "diagram", "vsd", "vdx", "vtx", "vssx", "vss", "vsx", "drawio", "xml", "png"])
            .add_filter("Picture with the drawing inside (.png)", &["png"])
            .add_filter("draw.io / diagrams.net", &["drawio", "xml"])
            .add_filter("Visio drawing", &["vsdx", "vsdm", "vstx", "vsd", "vdx", "vtx"])
            .add_filter("Crosspatch drawing", &["diagram", "json"])
            .pick_file();
        if let Some(p) = picked {
            self.open_path(p);
        }
    }

    pub(super) fn stem(&self) -> String {
        self.file.as_ref().and_then(|f| f.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Drawing1".into())
    }

    /// Formats offered in the Save As / Export dialog (index order is used below).
    pub(super) fn save_formats() -> [crate::savepanel::Format; 12] {
        use crate::savepanel::Format;
        [
            Format { label: "Visio Drawing (.vsdx)", ext: "vsdx" },
            Format { label: "Crosspatch Drawing", ext: "diagram" },
            Format { label: "PNG Image", ext: "png" },
            Format { label: "SVG Drawing", ext: "svg" },
            Format { label: "PDF Document (all pages)", ext: "pdf" },
            Format { label: "JPEG Image", ext: "jpg" },
            Format { label: "GIF Image", ext: "gif" },
            Format { label: "TIFF Image", ext: "tiff" },
            Format { label: "Web Page (all pages)", ext: "html" },
            Format { label: "draw.io Diagram (.drawio)", ext: "drawio" },
            Format { label: "AutoCAD DXF (this page)", ext: "dxf" },
            Format { label: "Calendar file (.ics, this calendar page)", ext: "ics" },
        ]
    }

    pub fn save(&mut self, save_as: bool) {
        let current = self.file.as_ref().map(|f| Self::ext_of(f));
        match (save_as, current.as_deref(), self.file.clone()) {
            // A file that another program changed since it was opened or last saved is not replaced without asking.
            (false, Some("vsdx" | "diagram" | "json"), Some(p)) if self.changed_on_disk(&p) => self.overwrite_confirm = Some(p),
            (false, Some("vsdx"), Some(p)) => self.write_to(p, 0, true),
            (false, Some("diagram" | "json"), Some(p)) => self.write_to(p, 1, true),
            _ => {
                let default = if current.as_deref() == Some("diagram") { 1 } else { 0 };
                self.save_dialog("Save As", default, true);
            }
        }
    }

    /// Export in one of the save formats without the save panel and without taking the drawing over (the command line uses this; the answer is in `status`).
    pub(crate) fn export_headless(&mut self, p: PathBuf, idx: usize) {
        self.write_to(p, idx, false);
    }

    /// Write to the file it came from, in the format its name says (after the person chose to replace changes made by another program).
    pub(crate) fn save_over(&mut self, p: PathBuf) {
        let idx = if matches!(Self::ext_of(&p).as_str(), "diagram" | "json") { 1 } else { 0 };
        self.write_to(p, idx, true);
    }

    /// Show the save panel with its File Format menu and write in the chosen format.
    /// `adopt` makes drawing formats become the current file (Save As) rather than a copy (Export).
    pub(super) fn save_dialog(&mut self, title: &str, default: usize, adopt: bool) {
        let formats = Self::save_formats();
        if let Some((p, idx)) = crate::savepanel::save(title, &self.stem(), &formats, default) {
            self.write_to(p, idx, adopt);
        }
    }

    pub(super) fn write_to(&mut self, p: PathBuf, idx: usize, adopt: bool) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if matches!(idx, 0 | 1 | 4 | 9) {
            self.stamp_title_blocks();
        }
        let res = match idx {
            0 => crate::vsdx_write::write(&self.doc, &p),
            1 => {
                // The copy that is saved leaves out pictures that were deleted from the page.
                let mut d = self.doc.clone();
                d.prune_unused_images();
                serde_json::to_string_pretty(&d).map_err(|e| e.to_string()).and_then(|s| crate::privacy::write_replacing(&p, s.as_bytes()).map_err(|e| e.to_string()))
            }
            2 => {
                self.export_png_to(p);
                return;
            }
            4 => crate::pdf::write(&self.output_doc_foreground_for_paper(), &p),
            5..=7 => {
                self.export_image_as(p, [image::ImageFormat::Jpeg, image::ImageFormat::Gif, image::ImageFormat::Tiff][idx - 5]);
                return;
            }
            8 => std::fs::write(&p, crate::pictureio::web_page(&self.output_doc_foreground())).map_err(|e| e.to_string()),
            // Fields filled in and background pages underneath, as for every export.
            9 => crate::drawio_write::write(&self.output_doc_foreground(), &p),
            10 => {
                let out = self.output_doc_foreground();
                let dxf = crate::dxf::page_to_dxf(&out.pages[self.page.min(out.pages.len() - 1)]);
                std::fs::write(&p, dxf).map_err(|e| e.to_string())
            }
            11 => crate::ics::page_to_ics(self.cur()).and_then(|t| std::fs::write(&p, t).map_err(|e| e.to_string())),
            _ => {
                let out = self.output_doc();
                std::fs::write(&p, crate::export::page_to_svg(&out.pages[self.page], &out.images)).map_err(|e| e.to_string())
            }
        };
        // Every Visio file is re-opened and checked against the rules Visio enforces.
        let check = match idx {
            0 if res.is_ok() => crate::vsdx_check::validate(&p),
            // Every draw.io file is re-read and checked against what draw.io needs, and must open again here.
            9 if res.is_ok() => crate::drawio_check::validate(&p),
            10 if res.is_ok() => std::fs::read_to_string(&p).map(|t| crate::dxf::validate(&t)).unwrap_or_else(|e| vec![e.to_string()]),
            _ => Vec::new(),
        };
        let verdict = match (idx, check.first()) {
            (0, None) if res.is_ok() => " \u{2014} checked: follows Visio's file rules".to_string(),
            (9, None) if res.is_ok() => " \u{2014} checked: meets draw.io's file requirements and opens again here".to_string(),
            (11, _) if res.is_ok() => " \u{2014} open it in Calendar, which asks which calendar to add the events to".to_string(),
            (10, None) if res.is_ok() => " \u{2014} outlines, lines and text of this page (fills and pictures are not exported); checked: well-formed DXF".to_string(),
            (0 | 9 | 10, Some(first)) => format!(" \u{2014} WARNING: the file check found {} problem(s), e.g. {first}", check.len()),
            _ => String::new(),
        };
        match res {
            Ok(()) if adopt && idx <= 1 => {
                // With Version History switched on, every save keeps a copy you can come back to.
                if self.privacy.keep_history {
                    let _ = crate::history::snapshot(&self.history_root, &p, &self.doc, "");
                }
                self.status = format!("Saved {name}{verdict}");
                self.remember_disk_state(&p);
                self.note_recent(&p);
                self.file = Some(p);
                self.dirty = false;
                self.saved_depth = Some(self.undo.len());
                self.saved_doc = Some(self.doc.clone());
                // Saved: its recovery copy is no longer needed and goes now.
                self.autosave_now();
            }
            Ok(()) => self.status = format!("Exported {name}{verdict}"),
            Err(e) => self.status = format!("Couldn't save {name}: {e}"),
        }
    }

    /// Save a Visio copy without changing the current file.
    pub fn export_vsdx(&mut self) {
        self.save_dialog("Export", 0, false);
    }

    /// Save the current page for CAD programs (DXF).
    pub fn save_dialog_dxf(&mut self) {
        self.save_dialog("Export for AutoCAD (DXF)", 10, false);
    }

    /// Save the notes on this calendar page as events in an .ics file.
    pub fn save_dialog_ics(&mut self) {
        self.save_dialog("Export calendar notes (.ics)", 11, false);
    }

    /// Save a copy for draw.io / diagrams.net (the save panel opens with that format chosen).
    pub fn export_drawio(&mut self) {
        self.save_dialog("Export for draw.io", 9, false);
    }

    pub fn import_stencil_dialog(&mut self, folder: bool) {
        self.import_stencil_dialog_into(folder, None);
    }

    /// The same, for a stencil folder's right-click menu: what is imported goes straight into folder number `target` (no question about where).
    pub fn import_stencil_dialog_into(&mut self, folder: bool, target: Option<usize>) {
        let picked: Option<Vec<PathBuf>> = if folder {
            crate::dialog::FileDialog::new().set_title("Choose a folder of icons or stencils").pick_folder().map(|f| vec![f])
        } else {
            crate::dialog::FileDialog::new()
                .set_title("Choose Visio stencils or icon pictures")
                .add_filter("Stencils, icons and ZIP downloads", &["vssx", "vssm", "vss", "vst", "vsx", "vsdx", "zip", "png", "jpg", "jpeg", "svg", "gif", "bmp"])
                .pick_files()
        };
        if let Some(paths) = picked {
            self.import_stencils_into(paths, target);
        }
    }

    pub fn import_stencils(&mut self, paths: Vec<PathBuf>) {
        self.import_stencils_into(paths, None);
    }

    /// Import stencils and icons. With `target` (a folder's place in the list) they are put in that folder at once, opened for you, and nothing is asked;
    /// without one, the question "which folder?" follows for the ones that did not land in a vendor folder by their name.
    pub fn import_stencils_into(&mut self, paths: Vec<PathBuf>, target: Option<usize>) {
        let (new, mut report) = crate::stencils::import(&paths);
        let mut failed: Vec<String> = Vec::new();
        // What to tell the person in the result window: the report's own problems first (files that could not be read), then what was added and what was not.
        let mut notice: Vec<String> = report.split(&format!(" {SYM_DASH} ")).skip(1).map(|p| p.to_string()).collect();
        // A stencil that is already built in (same name apart from the vendor) isn't imported a second time: the saved
        // copy would be hidden at the next start anyway. With a folder chosen it is moved into that folder instead, so the choice is not lost.
        // (A stencil already there under a name that differs only by its vendor ("Cisco: Switches" and "Switches") counts as the same one.)
        let (dupes, new): (Vec<_>, Vec<_>) = new.into_iter().partition(|st| self.custom_stencils.iter().any(|s| crate::stencils::plain_name(&s.name) == crate::stencils::plain_name(&st.name) && (s.bundled || s.name != st.name)));
        // A new stencil whose saved file would be another stencil's (names that differ only in capitals or punctuation, "Cisco/Switches" and
        // "Cisco_Switches") gets a number after its name, so saving it can't overwrite the other one.
        let mut taken: Vec<String> = self.custom_stencils.iter().map(|s| s.name.clone()).collect();
        let new: Vec<crate::stencils::CustomStencil> = new
            .into_iter()
            .map(|mut st| {
                st.name = crate::stencils::name_with_own_file(&st.name, &taken);
                taken.push(st.name.clone());
                st
            })
            .collect();
        let target_folder = target.filter(|fi| *fi < self.folders.folders.len());
        for d in &dupes {
            let existing_stencil = self.custom_stencils.iter().find(|s| (s.bundled || s.name != d.name) && crate::stencils::plain_name(&s.name) == crate::stencils::plain_name(&d.name));
            let how = if existing_stencil.is_some_and(|s| s.bundled) { "already built in" } else { "already in your stencils" };
            let existing = existing_stencil.map(|s| s.name.clone()).unwrap_or_else(|| d.name.clone());
            match target_folder {
                Some(fi) => {
                    self.folders.assign(&existing, Some(fi));
                    notice.push(format!("{existing} is {how}, so it was moved into the folder {}", self.folders.path_of(fi)));
                }
                None => match self.folders.folder_of(&existing) {
                    Some(f) => notice.push(format!("{existing} is {how} (it is in the folder {}), so it was not added again", self.folders.path_of(f))),
                    None => notice.push(format!("{existing} is {how} (it is under My Shapes, not in a folder), so it was not added again")),
                },
            }
        }
        if !dupes.is_empty() {
            if target_folder.is_some() {
                self.folders.folders[target_folder.unwrap_or(0)].open = true;
                self.folders.save();
            } else {
                notice.push("To put one in a folder, right-click that folder and choose Import files into this folder, or right-click the stencil and choose Move to folder.".into());
            }
            report.push_str(&format!(". Already there: {}", dupes.iter().map(|d| d.name.clone()).collect::<Vec<_>>().join(", ")));
        }
        let new_names: Vec<String> = new.iter().map(|s| s.name.clone()).collect();
        if !new_names.is_empty() {
            let shown: Vec<&str> = new_names.iter().take(6).map(|s| s.as_str()).collect();
            let more = new_names.len().saturating_sub(6);
            notice.insert(0, format!("Added {} stencil{}: {}{}", new_names.len(), if new_names.len() == 1 { "" } else { "s" }, shown.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }));
        }
        for st in new {
            if let Err(e) = crate::stencils::save(&st) {
                failed.push(format!("{} ({e})", st.name));
            }
            match self.custom_stencils.iter().position(|s| s.name == st.name) {
                Some(i) => {
                    self.custom_stencils[i] = st;
                    self.custom_open[i] = true;
                }
                None => {
                    self.custom_stencils.push(st);
                    self.custom_open.push(true);
                }
            }
        }
        self.show_shapes = true;
        if !failed.is_empty() {
            report.push_str(&format!(". They are in the panel now but could NOT be saved for next time: {}", failed.join("; ")));
        }
        if !failed.is_empty() {
            notice.push(format!("Could not be saved for next time: {}", failed.join("; ")));
        }
        let would_ask = target_folder.is_none() && !new_names.is_empty();
        if target_folder.is_some() || !would_ask || !dupes.is_empty() || notice.len() > 1 {
            if notice.is_empty() {
                notice.push("Nothing was found to import in what you chose (stencils, icon pictures, or ZIP files of them).".into());
            }
            self.import_notice = notice;
        }
        if let Some(fi) = target_folder {
            for n in &new_names {
                self.folders.assign(n, Some(fi));
            }
            self.folders.folders[fi].open = true;
            self.folders.save();
            if !new_names.is_empty() {
                report.push_str(&format!(". Put {} in the folder {}", if new_names.len() == 1 { "it".to_string() } else { format!("all {}", new_names.len()) }, self.folders.folders[fi].name));
                self.import_notice.push(format!("Put {} in the folder {}", if new_names.len() == 1 { "it".to_string() } else { format!("all {}", new_names.len()) }, self.folders.path_of(fi)));
            }
            self.status = report;
            return;
        }
        self.status = report;
        // Which folder should they go in? (Asked only about the ones that did not land in a vendor folder by their name.)
        self.ask_import_folder(new_names);
    }

    pub fn remove_stencil(&mut self, i: usize) {
        if i < self.custom_stencils.len() && !self.custom_stencils[i].bundled {
            crate::stencils::remove(&self.custom_stencils[i].name);
            self.folders.forget(&self.custom_stencils[i].name);
            self.folders.save();
            self.custom_stencils.remove(i);
            self.custom_open.remove(i);
        }
    }

    /// Drop a shape from one of your own stencils onto the page.
    pub fn add_custom_item(&mut self, stencil: usize, item: usize, center: Pos2) -> Option<u64> {
        let it = self.custom_stencils.get(stencil)?.items.get(item)?.clone();
        let link = MasterLink { stencil: self.custom_stencils[stencil].name.clone(), item: it.name.clone() };
        self.checkpoint();
        for (k, v) in it.images {
            self.doc.images.entry(k).or_insert(v);
        }
        let id = self.doc.alloc_id();
        let mut s = it.shape;
        s.id = id;
        s.group = None;
        s.master = Some(link);
        s.center = center;
        // Big stencil shapes arrive page-sized, not mile-wide.
        s.size = crate::stencils::dropped_size(s.size);
        if self.snap {
            let r = Rect::from_center_size(center, s.size);
            s.center = snap_pos(r.min, self.snap_step()) + s.size / 2.0;
        }
        self.cur_mut().shapes.push(s);
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Added {}", it.name);
        self.cur_mut().fit_containers();
        self.snap_openings(&[id]);
        Some(id)
    }

    /// Load pictures into GPU textures, only the ones actually drawn, a few per frame.
    pub fn ensure_textures(&mut self, ctx: &egui::Context) {
        use base64::Engine;
        let wanted: Vec<String> = crate::render::take_wanted()
            .into_iter()
            .filter(|k| !self.textures.contains_key(k) && !self.failed_textures.contains(k))
            .collect();
        let start = std::time::Instant::now();
        let mut changed = false;
        let mut pending = false;
        for k in wanted {
            if start.elapsed().as_millis() > 25 {
                pending = true;
                break;
            }
            let data = self
                .doc
                .images
                .get(&k)
                .or_else(|| self.custom_stencils.iter().flat_map(|s| s.items.iter()).find_map(|i| i.images.get(&k)))
                .and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok());
            let img = data.and_then(|b| {
                if crate::emf::is_emf(&b) {
                    crate::emf::render(&b, 512)
                } else {
                    crate::limits::decode_picture(&b).map(|i| if i.width().max(i.height()) > 1024 { i.thumbnail(1024, 1024) } else { i }.to_rgba8())
                }
            });
            match img {
                Some(rgba) => {
                    let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
                    let tex = ctx.load_texture(k.clone(), ci, egui::TextureOptions::LINEAR);
                    self.textures.insert(k, tex);
                }
                None => {
                    crate::render::mark_failed(&k);
                    self.failed_textures.insert(k);
                }
            }
            changed = true;
        }
        if changed {
            crate::render::set_textures(self.textures.iter().map(|(k, t)| (k.clone(), t.id())).collect());
            ctx.request_repaint();
        }
        if pending {
            ctx.request_repaint();
        }
    }

    /// Export in one of the extra formats (JPEG, GIF, TIFF, web page): the Save panel's format number.
    pub fn export_format(&mut self, idx: usize) {
        self.save_dialog("Export", idx, false);
    }

    pub fn export_pdf(&mut self) {
        self.save_dialog("Export", 4, false);
    }

    pub fn export_svg(&mut self) {
        self.save_dialog("Export", 3, false);
    }

    pub fn export_png(&mut self) {
        self.save_dialog("Export", 2, false);
    }

    pub fn doc_title(&self) -> String {
        let name = self
            .file
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.doc_name.clone());
        if self.dirty { format!("{SYM_DOT} {name}") } else { name }
    }
}
