//! The Shapes panel on the left: built-in categories, vendor folders, your own stencils and the Hidden folder.

use super::*;

impl App {
    pub fn shapes_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("shapes")
            .default_size(256.0)
            .size_range(180.0..=380.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(panel_bg()).stroke(Stroke::new(1.0, border())))
            .show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 10, right: 8, top: 8, bottom: 6 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&*crate::locale::t("Shapes")).size(15.0).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new(SYM_CLOSE).size(18.0)).frame(false)).on_hover_text(&*crate::locale::t("Close the Shapes panel")).clicked() {
                                self.show_shapes = false;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.stencil_search)
                            .hint_text(format!("{SYM_SEARCH} {}", crate::locale::t("Search shapes")))
                            .desired_width(f32::INFINITY),
                    );
                });
                let search = self.stencil_search.to_lowercase();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if !search.is_empty() {
                        // Every word typed must be in the stencil's name or the shape's name ("dell r750" finds the R750 in the Dell stencils).
                        let terms: Vec<String> = search.split_whitespace().map(String::from).collect();
                        let mut found: Vec<ShapeKind> = Vec::new();
                        for st in &self.stencils {
                            for k in &st.kinds {
                                if kind_matches_search(*k, &terms) && !found.contains(k) {
                                    found.push(*k);
                                }
                            }
                        }
                        let mut custom: Vec<(usize, usize)> = Vec::new();
                        for (si, st) in self.custom_stencils.iter().enumerate() {
                            for (ii, it) in st.items.iter().enumerate() {
                                if matches_search(&st.name, &it.name, &terms) {
                                    custom.push((si, ii));
                                }
                            }
                        }
                        let total = custom.len();
                        custom.truncate(MAX_SEARCH_RESULTS);
                        stencil_header(ui, &format!("Results ({})", found.len() + total), true);
                        self.stencil_grid(ui, &found, 999);
                        if !custom.is_empty() {
                            self.custom_grid(ui, &custom);
                        }
                        if total > custom.len() {
                            ui.label(RichText::new(crate::locale::tf("Showing the first {} of {}: type more of the name to narrow it down", &[&custom.len(), &total])).size(11.0).color(gray(110)));
                        }
                        return;
                    }
                    // Built-in categories and folders, in the order you chose (hidden ones are under "Hidden").
                    let builtins: Vec<&str> = self.stencils.iter().map(|s| s.name).collect();
                    let order = self.folders.visible_order(&builtins);
                    for key in &order {
                        if let Some(name) = key.strip_prefix("cat:") {
                            let Some(i) = self.stencils.iter().position(|s| s.name == name) else { continue };
                            let pinned = self.folders.is_pinned(key);
                            let (toggle, pin, hide) = category_header(ui, name, self.stencil_open[i], pinned);
                            if toggle {
                                self.stencil_open[i] = !self.stencil_open[i];
                            }
                            if pin {
                                self.folders.set_pinned(key, !pinned);
                                self.folders.save();
                                self.status = if pinned { format!("Unpinned {name}; it is back in alphabetical order") } else { format!("Pinned {name} to the top of the list") };
                                break;
                            }
                            if hide {
                                self.folders.hide(key);
                                self.folders.save();
                                self.status = format!("Hid {name}; it is listed under Hidden (right-click it there to show it again)");
                                break;
                            }
                            if self.stencil_open[i] {
                                if let Some(from) = self.stencils[i].from_stencil {
                                    // Filled from a built-in stencil (the Labeling boxes).
                                    match self.custom_stencils.iter().position(|s| s.name == from) {
                                        Some(si) => {
                                            let items: Vec<(usize, usize)> = (0..self.custom_stencils[si].items.len()).map(|ii| (si, ii)).collect();
                                            self.custom_grid(ui, &items);
                                        }
                                        None => {
                                            ui.label(RichText::new(format!("  {}", crate::locale::t("Loading\u{2026}"))).size(11.0).color(gray(110)));
                                        }
                                    }
                                } else {
                                    let kinds = self.stencils[i].kinds.clone();
                                    self.stencil_grid(ui, &kinds, i);
                                }
                            }
                        } else if let Some(name) = key.strip_prefix("folder:") {
                            let Some(fi) = self.folders.folders.iter().position(|f| f.name == name) else { continue };
                            if self.folder_block(ui, fi) {
                                break; // order, folders or stencils changed; redraw next frame
                            }
                        }
                    }
                    self.my_shapes(ui);
                });
            });
    }

    /// A built-in stencil that is shown as a category (Labeling), so it isn't listed again as a loose stencil.
    fn is_category_stencil(&self, name: &str) -> bool {
        self.stencils.iter().any(|s| s.from_stencil == Some(name))
    }

    /// Stencil folders, then your own unfiled stencils with buttons to import more.
    fn my_shapes(&mut self, ui: &mut egui::Ui) {
        let _heading = |ui: &mut egui::Ui, text: &str| {
            egui::Frame::new().fill(tint()).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(text).size(11.0).strong().color(accent_ink()));
            });
        };
        // Keep the folders in step with the stencils (first-run vendor folders, new stencils).
        if self.bundled_rx.is_none() {
            let list: Vec<(String, bool)> = self.custom_stencils.iter().map(|s| (s.name.clone(), s.bundled || self.once_built_in.contains(&s.name))).collect();
            if self.folders.sync(&list) {
                self.folders.save();
            }
        }
        let mut new_folder = false;
        egui::Frame::new().fill(tint()).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&*crate::locale::t("STENCIL FOLDERS")).size(11.0).strong().color(accent_ink()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(&*crate::locale::t("New folder")).on_hover_text(&*crate::locale::t("Make a folder to group stencils, e.g. Cisco or Palo")).clicked() {
                        new_folder = true;
                    }
                });
            });
        });
        if new_folder {
            let i = self.folders.add("New folder");
            self.folder_rename = Some((i, self.folders.folders[i].name.clone(), false));
            self.folders.save();
        }
        if self.bundled_rx.is_some() && self.custom_stencils.iter().all(|s| !s.bundled) {
            ui.label(RichText::new(format!("  {}", crate::locale::t("Loading vendor stencils\u{2026}"))).size(11.0).color(gray(110)));
        }
        if self.folders.folders.is_empty() && self.bundled_rx.is_none() {
            ui.label(RichText::new(&*crate::locale::t("  No folders yet \u{2014} press New folder.")).size(11.0).color(gray(110)));
        }
        self.hidden_section(ui);
        egui::Frame::new().fill(tint()).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(&*crate::locale::t("MY SHAPES")).size(11.0).strong().color(accent_ink()));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.add(crate::app::primary_button(&*crate::locale::t("Import files\u{2026}"))).on_hover_text(&*crate::locale::t("Add Visio stencils (.vssx) or icon pictures (PNG, JPG, SVG)")).clicked() {
                    self.import_stencil_dialog(false);
                }
                if ui.add(crate::app::primary_button(&*crate::locale::t("Import folder\u{2026}"))).on_hover_text(&*crate::locale::t("Add every stencil and icon in a folder, e.g. a vendor icon pack")).clicked() {
                    self.import_stencil_dialog(true);
                }
            });
            if self.custom_stencils.is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new(&*crate::locale::t("Vendor icon packs (Cisco, Palo Alto, Fortinet...) can be imported here.")).size(11.0).color(gray(110)));
            }
        });
        let loose: Vec<usize> = (0..self.custom_stencils.len()).filter(|i| self.folders.folder_of(&self.custom_stencils[*i].name).is_none() && !self.is_category_stencil(&self.custom_stencils[*i].name)).collect();
        if !loose.is_empty() {
            ui.label(RichText::new(&*crate::locale::t("  Not in a folder")).size(10.5).color(gray(110)));
        }
        for i in loose {
            if self.custom_stencil_section(ui, i, None) {
                break; // indices shifted after a removal or move; redraw next frame
            }
        }
    }

    /// One folder: its header, and (when open) its stencils. Returns true if something changed.
    fn folder_block(&mut self, ui: &mut egui::Ui, fi: usize) -> bool {
        if self.folder_header(ui, fi) {
            return true;
        }
        if !self.folders.folders[fi].open {
            return false;
        }
        let members: Vec<usize> = self.folders.folders[fi].members.iter().filter_map(|m| self.custom_stencils.iter().position(|s| &s.name == m)).collect();
        // The folders inside this one come first, indented.
        let inner = self.folders.children_of(Some(&self.folders.folders[fi].name.clone()));
        let mut changed = false;
        for c in inner {
            ui.indent(("inner-folder", c), |ui| {
                changed |= self.folder_block(ui, c);
            });
            if changed {
                return true;
            }
        }
        if members.is_empty() && self.folders.children_of(Some(&self.folders.folders[fi].name.clone())).is_empty() {
            ui.label(RichText::new(&*crate::locale::t("      Empty \u{2014} right-click a stencil below and choose Move to folder.")).size(10.5).color(gray(120)));
        }
        for i in members {
            if self.custom_stencil_section(ui, i, Some(fi)) {
                return true;
            }
        }
        false
    }

    /// "Hidden": categories and folders you hid. It only exists while something is hidden; right-click an entry to show it.
    fn hidden_section(&mut self, ui: &mut egui::Ui) {
        if self.folders.hidden.is_empty() {
            return;
        }
        let builtins: Vec<&str> = self.stencils.iter().map(|s| s.name).collect();
        let hidden: Vec<String> = self.folders.effective_order(&builtins).into_iter().filter(|k| self.folders.is_hidden(k)).collect();
        if hidden.is_empty() {
            // Everything that was hidden is gone or shown again: the Hidden folder goes away.
            self.folders.hidden = Vec::new();
            self.folders.save();
            return;
        }
        if stencil_header(ui, &format!("Hidden ({})", hidden.len()), self.hidden_open).clicked() {
            self.hidden_open = !self.hidden_open;
        }
        if !self.hidden_open {
            return;
        }
        let mut show: Option<String> = None;
        for key in &hidden {
            let name = key.split_once(':').map(|x| x.1).unwrap_or(key);
            let kind = if key.starts_with("cat:") { "category" } else { "folder" };
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, gray(236));
            }
            ui.painter().text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, name, FontId::proportional(12.0), gray(90));
            ui.painter().text(pos2(rect.max.x - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, kind, FontId::proportional(10.5), gray(130));
            let resp = resp.on_hover_text(&*crate::locale::t("Right-click to show it again"));
            resp.context_menu(|ui| {
                if ui.button(&*crate::locale::t("Show again")).clicked() {
                    show = Some(key.clone());
                    ui.close();
                }
            });
            if resp.double_clicked() {
                show = Some(key.clone());
            }
        }
        if let Some(k) = show {
            self.folders.unhide(&k);
            self.folders.save();
            self.status = format!("Showing {} again", k.split_once(':').map(|x| x.1).unwrap_or(&k));
        }
    }

    /// A folder's header row: click to open, double-click or right-click to rename, arrows to reorder.
    /// Returns true if the folder list changed.
    fn folder_header(&mut self, ui: &mut egui::Ui, fi: usize) -> bool {
        let count = self.folders.folders[fi].members.len();
        let shapes: usize = self.folders.folders[fi].members.iter().filter_map(|m| self.custom_stencils.iter().find(|s| &s.name == m)).map(|s| s.items.len()).sum();
        let open = self.folders.folders[fi].open;
        let builtins: Vec<&str> = self.stencils.iter().map(|s| s.name).collect();
        let key = crate::folders::Folders::folder_key(&self.folders.folders[fi].name);
        // Folders move among themselves only: they always stay below the built-in categories.
        let shown: Vec<String> = self.folders.visible_order(&builtins).into_iter().filter(|k| k.starts_with("folder:")).collect();
        let vpos = shown.iter().position(|k| *k == key).unwrap_or(0);
        // A folder at the top moves among the folders at the top; one inside a folder, among the folders next to it.
        let is_top = self.folders.folders[fi].parent.is_none();
        let (can_up, can_down) = if is_top {
            (vpos > 0, vpos + 1 < shown.len())
        } else {
            let siblings = self.folders.children_of(self.folders.folders[fi].parent.as_deref());
            let at = siblings.iter().position(|s| *s == fi).unwrap_or(0);
            (at > 0, at + 1 < siblings.len())
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
        let hovered = ui.rect_contains_pointer(rect);
        let p = ui.painter();
        p.rect_filled(rect, 0.0, if hovered { Color32::from_rgb(0xE2, 0xEA, 0xF6) } else { Color32::from_rgb(0xE9, 0xEF, 0xF8) });
        p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, border()));
        p.text(rect.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, if open { SYM_OPEN } else { SYM_SHUT }, FontId::proportional(10.0), accent_ink());

        let mut changed = false;
        let mut start_rename = false;
        let renaming = matches!(&self.folder_rename, Some((i, _, _)) if *i == fi);
        if renaming {
            let edit_rect = Rect::from_min_max(rect.min + vec2(26.0, 3.0), pos2(rect.max.x - 8.0, rect.max.y - 3.0));
            let mut commit = false;
            let mut cancel = false;
            if let Some((_, text, focused)) = &mut self.folder_rename {
                let r = ui.put(edit_rect, egui::TextEdit::singleline(text).desired_width(edit_rect.width()).font(FontId::proportional(12.5)));
                if !*focused {
                    r.request_focus();
                    *focused = true;
                }
                if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                } else if r.lost_focus() {
                    commit = true;
                }
            }
            if cancel {
                self.folder_rename = None;
            } else if commit
                && let Some((i, text, _)) = self.folder_rename.take() {
                    self.folders.rename(i, &text);
                    // A folder with nothing in it collects the unfiled stencils named like it.
                    if self.folders.folders[i].members.is_empty() {
                        let all: Vec<String> = self.custom_stencils.iter().map(|s| s.name.clone()).collect();
                        let n = self.folders.gather(i, &all);
                        if n > 0 {
                            self.status = format!("Added {n} stencil{} to the folder {}", if n == 1 { "" } else { "s" }, self.folders.folders[i].name);
                        }
                    }
                    self.folders.folders[i].open = true;
                    self.folders.save();
                }
            return false;
        }

        // Right side: reorder arrows (while hovered) and the size summary.
        let up = Rect::from_center_size(pos2(rect.max.x - 14.0, rect.center().y), vec2(20.0, 22.0));
        let down = Rect::from_center_size(pos2(rect.max.x - 36.0, rect.center().y), vec2(20.0, 22.0));
        let mut text_right = rect.max.x - 10.0;
        if hovered {
            for (r, is_up, enabled) in [(up, true, can_up), (down, false, can_down)] {
                let id = ui.scope_id().with(("folder-arrow", fi, is_up));
                let a = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
                let col = if !enabled { gray(190) } else if a.hovered() { accent_ink() } else { gray(90) };
                if enabled && a.hovered() {
                    ui.painter().rect_filled(r.shrink(1.0), 3.0, Color32::from_rgb(0xD3, 0xDF, 0xF2));
                }
                let c = r.center();
                let tri = if is_up {
                    vec![pos2(c.x - 4.5, c.y + 2.5), pos2(c.x + 4.5, c.y + 2.5), pos2(c.x, c.y - 3.5)]
                } else {
                    vec![pos2(c.x - 4.5, c.y - 2.5), pos2(c.x + 4.5, c.y - 2.5), pos2(c.x, c.y + 3.5)]
                };
                ui.painter().add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
                let step = if is_up { -1 } else { 1 };
                if enabled && a.clicked()
                    && (if is_top { self.folders.move_key(&builtins, &key, step) } else { self.folders.move_among_siblings(fi, step) }) {
                        self.folders.save();
                        self.status = format!("Moved the folder {}", key.trim_start_matches("folder:"));
                        changed = true;
                    }
                a.on_hover_text(if is_up { "Move this folder up" } else { "Move this folder down" });
            }
            text_right = down.min.x - 6.0;
        }
        let p = ui.painter();
        let name = self.folders.folders[fi].name.clone();
        p.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, &name, FontId::proportional(12.5), accent_ink());
        if !hovered {
            let summary = format!("{count} stencil{} {SYM_DOT} {shapes} shapes", if count == 1 { "" } else { "s" });
            p.text(pos2(text_right, rect.center().y), egui::Align2::RIGHT_CENTER, summary, FontId::proportional(10.5), gray(110));
        }
        if changed {
            return true;
        }

        let on_arrows = hovered && ui.input(|i| i.pointer.interact_pos()).is_some_and(|pos| up.contains(pos) || down.contains(pos));
        if resp.clicked() && !on_arrows {
            self.folders.folders[fi].open = !open;
        }
        if resp.double_clicked() && !on_arrows {
            start_rename = true;
        }
        let mut delete = false;
        let mut gather = false;
        let mut move_by: Option<isize> = None;
        let mut hide = false;
        let mut new_inside = false;
        let can_nest = self.folders.depth_of(fi).is_some_and(|d| d < crate::folders::MAX_FOLDER_DEPTH);
        let mut import: Option<bool> = None; // Some(false): choose files, Some(true): choose a folder
        resp.context_menu(|ui| {
            if ui.button(&*crate::locale::t("Import files into this folder\u{2026}")).on_hover_text(&*crate::locale::t("Choose Visio stencils or icon pictures; they go straight into this folder")).clicked() {
                import = Some(false);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Import a folder into this folder\u{2026}")).on_hover_text(&*crate::locale::t("Choose a folder of stencils or icons, such as a vendor icon pack; they go straight into this folder")).clicked() {
                import = Some(true);
                ui.close();
            }
            ui.separator();
            if ui.add_enabled(can_nest, egui::Button::new(&*crate::locale::t("New folder inside this folder"))).on_hover_text(&*crate::locale::t("Makes a folder in this one, to group its stencils further")).clicked() {
                new_inside = true;
                ui.close();
            }
            if ui.button(&*crate::locale::t("Rename folder")).clicked() {
                start_rename = true;
                ui.close();
            }
            if ui.add_enabled(can_up, egui::Button::new(&*crate::locale::t("Move up"))).clicked() {
                move_by = Some(-1);
                ui.close();
            }
            if ui.add_enabled(can_down, egui::Button::new(&*crate::locale::t("Move down"))).clicked() {
                move_by = Some(1);
                ui.close();
            }
            if is_top && ui.button(&*crate::locale::t("Hide folder")).on_hover_text(&*crate::locale::t("Moves it to the Hidden folder at the bottom; right-click it there to show it again")).clicked() {
                hide = true;
                ui.close();
            }
            if ui.button(&*crate::locale::t("Add stencils named like this folder")).on_hover_text(&*crate::locale::t("Moves in every stencil outside a folder whose name starts with the folder's name")).clicked() {
                gather = true;
                ui.close();
            }
            ui.separator();
            if ui.button(&*crate::locale::t("Delete folder (stencils are kept)")).clicked() {
                delete = true;
                ui.close();
            }
        });
        if start_rename {
            self.folder_rename = Some((fi, name.clone(), false));
        }
        if new_inside
            && let Some(c) = self.folders.add_inside(fi, "New folder") {
                self.folders.folders[fi].open = true;
                self.folder_rename = Some((c, self.folders.folders[c].name.clone(), false));
                self.folders.save();
                self.status = format!("Made a new folder inside {name}: type its name");
                return true;
            }
        if let Some(whole_folder) = import {
            self.import_stencil_dialog_into(whole_folder, Some(fi));
            return true;
        }
        if let Some(d) = move_by
            && (if is_top { self.folders.move_key(&builtins, &key, d) } else { self.folders.move_among_siblings(fi, d) }) {
                self.folders.save();
                return true;
            }
        if hide {
            self.folders.hide(&key);
            self.folders.save();
            self.status = format!("Hid the folder {name}; it is listed under Hidden (right-click it there to show it again)");
            return true;
        }
        if gather {
            let all: Vec<String> = self.custom_stencils.iter().map(|s| s.name.clone()).collect();
            let n = self.folders.gather(fi, &all);
            self.status = if n == 0 { format!("No other stencils are named like {name}") } else { format!("Added {n} stencil{} to {name}", if n == 1 { "" } else { "s" }) };
            self.folders.folders[fi].open = true;
            self.folders.save();
            return true;
        }
        if delete {
            self.folders.delete(fi);
            self.folders.save();
            self.status = format!("Deleted the folder {name}; its stencils are now under My Shapes, and any folders inside it moved up");
            return true;
        }
        false
    }

    /// One collapsible stencil. Returns true if the list changed (removed or moved to another folder).
    fn custom_stencil_section(&mut self, ui: &mut egui::Ui, i: usize, in_folder: Option<usize>) -> bool {
        // One open / closed flag per stencil, always (a list that came up short would otherwise be indexed past its end).
        self.custom_open.resize(self.custom_stencils.len(), false);
        let mut remove = None;
        let mut rename = false;
        let mut move_to: Option<Option<usize>> = None;
        let mut new_folder_with = false;
        {
            let st = &self.custom_stencils[i];
            // Inside a folder named after the vendor, the vendor prefix is redundant.
            let folder_name = in_folder.and_then(|f| self.folders.folders.get(f)).map(|f| f.name.as_str());
            let shown = match (st.name.split_once(": "), folder_name) {
                (Some((vendor, rest)), Some(f)) if vendor.eq_ignore_ascii_case(f) => rest,
                _ => st.name.as_str(),
            };
            let name = format!("    {} ({})", shown, st.items.len());
            let h = stencil_header(ui, &name, self.custom_open[i]);
            if h.clicked() {
                self.custom_open[i] = !self.custom_open[i];
            }
            let bundled = st.bundled;
            let folder_names: Vec<String> = (0..self.folders.folders.len()).map(|i| self.folders.path_of(i)).collect();
            h.context_menu(|ui| {
                if bundled {
                    ui.label(&*crate::locale::t("Built into this copy of the app"));
                } else {
                    if ui.button(&*crate::locale::t("Rename stencil\u{2026}")).clicked() {
                        rename = true;
                        ui.close();
                    }
                    if ui.button(&*crate::locale::t("Remove this stencil")).clicked() {
                        remove = Some(i);
                        ui.close();
                    }
                }
                ui.menu_button(&*crate::locale::t("Move to folder"), |ui| {
                    for (fi, n) in folder_names.iter().enumerate() {
                        if ui.add_enabled(in_folder != Some(fi), egui::Button::new(n)).clicked() {
                            move_to = Some(Some(fi));
                            ui.close();
                        }
                    }
                    if !folder_names.is_empty() {
                        ui.separator();
                    }
                    if ui.button(&*crate::locale::t("New folder\u{2026}")).clicked() {
                        new_folder_with = true;
                        ui.close();
                    }
                });
                if in_folder.is_some() && ui.button(&*crate::locale::t("Take out of its folder")).clicked() {
                    move_to = Some(None);
                    ui.close();
                }
            });
            if self.custom_open[i] {
                let items: Vec<(usize, usize)> = (0..self.custom_stencils[i].items.len()).map(|ii| (i, ii)).collect();
                self.custom_grid(ui, &items);
            }
        }
        if let Some(i) = remove {
            self.remove_stencil(i);
            return true;
        }
        if rename {
            self.stencil_rename = Some(crate::stencilrename::StencilRename::new(&self.custom_stencils[i].name));
        }
        if new_folder_with {
            let f = self.folders.add("New folder");
            self.folders.assign(&self.custom_stencils[i].name.clone(), Some(f));
            self.folder_rename = Some((f, self.folders.folders[f].name.clone(), false));
            self.folders.save();
            return true;
        }
        if let Some(target) = move_to {
            let name = self.custom_stencils[i].name.clone();
            self.folders.assign(&name, target);
            if let Some(t) = target {
                self.folders.folders[t].open = true;
                self.status = format!("Moved {name} to the folder {}", self.folders.folders[t].name);
            } else {
                self.status = format!("Took {name} out of its folder");
            }
            self.folders.save();
            return true;
        }
        false
    }

    fn custom_grid(&mut self, ui: &mut egui::Ui, items: &[(usize, usize)]) {
        let width = ui.available_width() - 12.0;
        let cell = vec2(width / 2.0, 44.0);
        let mut add: Option<(usize, usize)> = None;
        let mut rename: Option<(usize, usize)> = None;
        egui::Frame::new().fill(surface()).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for row in items.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for &(si, ii) in row {
                        let renamable = !self.custom_stencils[si].bundled;
                        let item = &self.custom_stencils[si].items[ii];
                        let name = item.name.clone();
                        let id = egui::Id::unique(("custom-stencil", si, ii));
                        let dragged = ui
                            .dnd_drag_source(id, crate::stencils::StencilDrop::Custom(si, ii), |ui| {
                                let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(rect.shrink(1.0), 3.0, accent_wash());
                                }
                                let icon = Rect::from_min_size(rect.min + vec2(4.0, 5.0), vec2(34.0, 34.0));
                                // Kept inside its own cell, whatever size the shape reports.
                                render::draw_shape_preview(&ui.painter().with_clip_rect(rect), icon, &item.shape);
                                let text_rect = Rect::from_min_max(pos2(icon.max.x + 6.0, rect.min.y), rect.max - vec2(2.0, 0.0));
                                let g = ui.painter().layout(name.clone(), FontId::proportional(10.5), gray(40), text_rect.width());
                                let y = text_rect.center().y - g.size().y.min(rect.height()) / 2.0;
                                ui.painter().with_clip_rect(rect).galley(pos2(text_rect.min.x, y), g, gray(40));
                                resp
                            });
                        let resp = dragged.inner;
                        if resp.clicked() {
                            add = Some((si, ii));
                        }
                        if renamable {
                            // The drag-and-drop wrapper is the widget on top of the cell and senses only drags, so a right-click would never reach the cell: a layer above it that
                            // senses clicks takes the right-click (dragging still goes to the wrapper below).
                            let on_top = ui.interact(dragged.response.rect, id.with("menu"), Sense::click());
                            on_top.context_menu(|ui| {
                                if ui.button(&*crate::locale::t("Rename shape\u{2026}")).clicked() {
                                    rename = Some((si, ii));
                                    ui.close();
                                }
                            });
                        }
                        resp.on_hover_text(format!("{name} {SYM_DASH} drag onto the page"));
                    }
                });
            }
        });
        if let Some((si, ii)) = add {
            let size = self.cur().size();
            self.add_custom_item(si, ii, pos2(size.x / 2.0, size.y / 2.0));
        }
        if let Some((si, ii)) = rename {
            self.stencil_rename = Some(crate::stencilrename::StencilRename::for_shape(&self.custom_stencils[si].name, &self.custom_stencils[si].items[ii].name));
        }
    }

    fn stencil_grid(&mut self, ui: &mut egui::Ui, kinds: &[ShapeKind], salt: usize) {
        let width = ui.available_width() - 12.0;
        let cell = vec2(width / 2.0, 40.0);
        egui::Frame::new().fill(surface()).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for row in kinds.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for k in row {
                        let id = egui::Id::unique(("stencil", salt, *k));
                        let resp = ui
                            .dnd_drag_source(id, crate::stencils::StencilDrop::Builtin(*k), |ui| {
                                let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(rect.shrink(1.0), 3.0, accent_wash());
                                }
                                let icon = Rect::from_min_size(rect.min + vec2(4.0, 5.0), vec2(30.0, 30.0));
                                render::draw_stencil_icon(
                                    ui.painter(),
                                    icon,
                                    *k,
                                    Color32::from_rgb(0x5B, 0x9B, 0xD5),
                                    Color32::from_rgb(0x41, 0x71, 0x9C),
                                );
                                let text_rect = Rect::from_min_max(pos2(icon.max.x + 6.0, rect.min.y), rect.max - vec2(2.0, 0.0));
                                let g = ui.painter().layout(k.label().to_string(), FontId::proportional(11.0), gray(40), text_rect.width());
                                let y = text_rect.center().y - g.size().y / 2.0;
                                ui.painter().galley(pos2(text_rect.min.x, y), g, gray(40));
                                resp
                            })
                            .inner;
                        if resp.clicked() {
                            // Clicking a stencil item drops it near the middle of the page.
                            let size = self.cur().size();
                            let n = (self.cur().shapes.len() % 8) as f32;
                            self.add_shape(*k, pos2(size.x / 2.0 + 12.0 * n, size.y / 2.0 + 12.0 * n));
                        }
                        resp.on_hover_text(format!("{} {SYM_DASH} drag onto the page", k.label()));
                    }
                });
            }
        });
    }
}

/// A built-in category's header. Returns (clicked to open/close, pin or unpin asked, hide asked).
pub(super) fn category_header(ui: &mut egui::Ui, name: &str, open: bool, pinned: bool) -> (bool, bool, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if hovered { gray(232) } else { gray(240) });
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, border()));
    p.text(rect.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, if open { SYM_OPEN } else { SYM_SHUT }, FontId::proportional(10.0), gray(90));
    p.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, crate::locale::heading(name), FontId::proportional(12.5), gray(30));
    // Right side: a small Pin / Unpin button while hovered, or a "pinned" note otherwise.
    let button = Rect::from_center_size(pos2(rect.max.x - 28.0, rect.center().y), vec2(46.0, 20.0));
    let mut pin = false;
    if hovered {
        let a = ui.interact(button, ui.scope_id().with(("cat-pin", name)), Sense::click());
        if a.hovered() {
            ui.painter().rect_filled(button, 3.0, Color32::from_rgb(0xD3, 0xDF, 0xF2));
        }
        ui.painter().text(button.center(), egui::Align2::CENTER_CENTER, &*crate::locale::t(if pinned { "Unpin" } else { "Pin" }), FontId::proportional(11.0), if a.hovered() { accent_ink() } else { gray(90) });
        if a.clicked() {
            pin = true;
        }
        a.on_hover_text(if pinned { "Let go of this category: it goes back to its alphabetical place" } else { "Keep this category at the top of the list" });
    } else if pinned {
        ui.painter().text(pos2(rect.max.x - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, &*crate::locale::t("pinned"), FontId::proportional(10.5), gray(110));
    }
    let on_button = hovered && ui.input(|i| i.pointer.interact_pos()).is_some_and(|pos| button.contains(pos));
    let mut hide = false;
    resp.context_menu(|ui| {
        if ui.button(if pinned { "Unpin from the top" } else { "Pin to the top" }).on_hover_text(&*crate::locale::t("Pinned categories stay above the others")).clicked() {
            pin = true;
            ui.close();
        }
        if ui.button(&*crate::locale::t("Hide")).on_hover_text(&*crate::locale::t("Moves it to the Hidden folder at the bottom; right-click it there to show it again")).clicked() {
            hide = true;
            ui.close();
        }
    });
    (resp.clicked() && !on_button && !pin, pin, hide)
}

pub(super) fn stencil_header(ui: &mut egui::Ui, name: &str, open: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if resp.hovered() { gray(232) } else { gray(240) });
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, border()));
    let arrow = if open { SYM_OPEN } else { SYM_SHUT };
    p.text(rect.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, arrow, FontId::proportional(10.0), gray(90));
    p.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, crate::locale::heading(name), FontId::proportional(12.5), gray(30));
    resp
}

/// The most search results drawn at once (a search for a vendor's name can match hundreds of shapes).
const MAX_SEARCH_RESULTS: usize = 150;

/// Whether a built-in shape is a search result: every word typed (lower case) is in its name or in the other words people know it by ("if" finds the decision diamond).
pub fn kind_matches_search(kind: ShapeKind, terms: &[String]) -> bool {
    let hay = format!("{} {}", kind.label().to_lowercase(), kind.search_words());
    !terms.is_empty() && terms.iter().all(|t| hay.contains(t.as_str()))
}

/// Whether a shape is a search result: every word typed (lower case) is somewhere in the stencil's name or the shape's name.
pub fn matches_search(stencil: &str, item: &str, terms: &[String]) -> bool {
    let hay = format!("{} {}", stencil.to_lowercase(), item.to_lowercase());
    terms.iter().all(|t| hay.contains(t.as_str()))
}

#[cfg(test)]
mod search_tests {
    use super::*;

    #[test]
    fn a_search_finds_shapes_by_the_words_in_their_stencil_name_and_their_own() {
        let t = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert!(matches_search("Dell PowerEdge RackServers", "R750 Front", &t("dell")));
        assert!(matches_search("Dell PowerEdge RackServers", "R750 Front", &t("poweredge r750")));
        assert!(matches_search("Dell PowerEdge RackServers", "R750 Front", &t("r750 front")));
        assert!(matches_search("Dell PowerEdge RackServers", "R750 Front", &t("front dell")), "any order");
        assert!(!matches_search("Dell PowerEdge RackServers", "R750 Front", &t("dell r760")));
        assert!(!matches_search("Dell EMC", "DD140 Front", &t("poweredge")));
        assert!(matches_search("Anything", "Anything", &[]), "no words matches all (the caller never asks with none)");
    }
}
