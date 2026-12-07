//! Document operations: undo, selection, clipboard, arrange, styles, pages, files, shortcuts.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Pos2, Rect, Vec2, pos2, vec2};
use std::path::PathBuf;

/// Most shapes (and half-counted lines) all the undo steps together may hold.
pub const UNDO_WEIGHT_LIMIT: usize = 250_000;

impl App {
    /// Save an undo point before a change.
    pub fn checkpoint(&mut self) {
        // A change made after going back past the saved copy cuts it off: the redo steps that led to it are about to go.
        if self.saved_depth.is_some_and(|d| self.undo.len() < d) {
            self.saved_depth = None;
        }
        self.feat.undo_serial += 1;
        self.undo.push((self.doc.clone(), self.page));
        if self.undo.len() > 200 {
            self.undo.remove(0);
            self.saved_depth = self.saved_depth.and_then(|d| d.checked_sub(1));
        }
        // Each step is a whole copy of the drawing, so a big drawing keeps fewer steps: at most about 250,000 shapes in all.
        let weight = |d: &Document| d.pages.iter().map(|p| p.shapes.len() + p.connectors.len() / 2 + 1).sum::<usize>();
        let mut total: usize = self.undo.iter().map(|(d, _)| weight(d)).sum();
        while self.undo.len() > 1 && total > UNDO_WEIGHT_LIMIT {
            total -= weight(&self.undo[0].0);
            self.undo.remove(0);
            self.saved_depth = self.saved_depth.and_then(|d| d.checked_sub(1));
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub fn do_undo(&mut self) {
        if let Some((d, p)) = self.undo.pop() {
            self.feat.undo_serial += 1;
            self.redo.push((std::mem::replace(&mut self.doc, d), self.page));
            self.page = p.min(self.doc.pages.len() - 1);
            self.prune_selection();
            self.status = "Undo".into();
        }
    }

    pub fn do_redo(&mut self) {
        if let Some((d, p)) = self.redo.pop() {
            self.feat.undo_serial += 1;
            self.undo.push((std::mem::replace(&mut self.doc, d), self.page));
            self.page = p.min(self.doc.pages.len() - 1);
            self.prune_selection();
            self.status = "Redo".into();
        }
    }

    pub fn prune_selection(&mut self) {
        let page = &self.doc.pages[self.page];
        self.selection.retain(|s| match s {
            Sel::Shape(id) => page.shape(*id).is_some(),
            Sel::Conn(id) => page.connector(*id).is_some(),
        });
    }

    pub fn selected_shapes(&self) -> Vec<u64> {
        self.selection.iter().filter_map(|s| if let Sel::Shape(id) = s { Some(*id) } else { None }).collect()
    }

    pub fn selected_conns(&self) -> Vec<u64> {
        self.selection.iter().filter_map(|s| if let Sel::Conn(id) = s { Some(*id) } else { None }).collect()
    }

    /// Selecting a grouped shape selects the whole group.
    pub fn expand_groups(&self, ids: &[u64]) -> Vec<u64> {
        let page = self.cur();
        let mut out: Vec<u64> = Vec::new();
        for id in ids {
            if let Some(s) = page.shape(*id) {
                if let Some(g) = s.group {
                    for o in page.shapes.iter().filter(|o| o.group == Some(g)) {
                        if !out.contains(&o.id) {
                            out.push(o.id);
                        }
                    }
                } else if !out.contains(id) {
                    out.push(*id);
                }
            }
        }
        out
    }

    pub fn select_shape(&mut self, id: u64, add: bool) {
        let ids = self.expand_groups(&[id]);
        if add {
            let already = self.selection.contains(&Sel::Shape(id));
            for i in ids {
                if already {
                    self.selection.retain(|s| *s != Sel::Shape(i));
                } else if !self.selection.contains(&Sel::Shape(i)) {
                    self.selection.push(Sel::Shape(i));
                }
            }
        } else {
            self.selection = ids.into_iter().map(Sel::Shape).collect();
        }
    }

    pub fn add_shape(&mut self, kind: ShapeKind, center: Pos2) -> u64 {
        self.checkpoint();
        let id = self.doc.alloc_id();
        let mut s = Shape::new(id, kind, center);
        self.theme_new_shape(&mut s);
        if self.snap {
            let r = Rect::from_center_size(center, s.size);
            s.center = snap_pos(r.min, self.snap_step()) + s.size / 2.0;
        }
        if kind == ShapeKind::Swimlane {
            // New lanes line up under the existing ones, same width; the first one fills the page width.
            let lanes: Vec<Rect> = self.cur().shapes.iter().filter(|o| o.kind == ShapeKind::Swimlane).map(|o| o.bounds()).collect();
            match lanes.iter().max_by(|a, b| a.max.y.total_cmp(&b.max.y)) {
                Some(last) => {
                    s.size.x = last.width();
                    s.center = pos2(last.center().x, last.max.y + s.size.y / 2.0);
                }
                None => {
                    let page = self.cur().size();
                    s.size.x = page.x - 96.0;
                    s.center = pos2(page.x / 2.0, 48.0 + s.size.y / 2.0);
                }
            }
            s.text = format!("Lane {}", lanes.len() + 1);
        }
        self.cur_mut().shapes.push(s);
        // Keep containers behind other shapes.
        if kind.is_container() {
            let page = self.cur_mut();
            let s = page.shapes.pop().unwrap();
            page.shapes.insert(0, s);
        }
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Added {}", kind.label().to_lowercase());
        self.cur_mut().fit_containers();
        id
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let shapes = self.selected_shapes();
        let conns = self.selected_conns();
        let page_idx = self.page;
        // Connectors glued to deleted shapes keep their position as free ends.
        let ends: Vec<(u64, Pos2, Pos2)> = {
            let page = &self.doc.pages[page_idx];
            page.connectors
                .iter()
                .map(|c| {
                    let ((a, _), (b, _)) = page.connector_ends(c);
                    (c.id, a, b)
                })
                .collect()
        };
        let page = &mut self.doc.pages[page_idx];
        for c in &mut page.connectors {
            let (_, a, b) = *ends.iter().find(|u| u.0 == c.id).unwrap();
            let glued = |e: &End| e.glued_shape().is_some_and(|s| shapes.contains(&s));
            if glued(&c.from) {
                c.from = End::Free(a);
            }
            if glued(&c.to) {
                c.to = End::Free(b);
            }
        }
        page.shapes.retain(|s| !shapes.contains(&s.id));
        page.connectors.retain(|c| !conns.contains(&c.id));
        self.selection.clear();
        self.status = "Deleted".into();
    }

    pub fn copy_selection(&mut self) {
        let shapes = self.selected_shapes();
        let page = self.cur();
        let ss: Vec<Shape> = page.shapes.iter().filter(|s| shapes.contains(&s.id)).cloned().collect();
        let mut cs: Vec<Connector> = Vec::new();
        for c in &page.connectors {
            let glued_inside = |e: &End| e.glued_shape().is_some_and(|s| shapes.contains(&s));
            let selected = self.selection.contains(&Sel::Conn(c.id));
            if (glued_inside(&c.from) && glued_inside(&c.to)) || selected {
                let mut c = c.clone();
                let ((a, _), (b, _)) = page.connector_ends(&c);
                if !glued_inside(&c.from) {
                    c.from = End::Free(a);
                }
                if !glued_inside(&c.to) {
                    c.to = End::Free(b);
                }
                cs.push(c);
            }
        }
        if ss.is_empty() && cs.is_empty() {
            return;
        }
        self.status = format!("Copied {} item(s)", ss.len() + cs.len());
        self.clipboard = (ss, cs);
        self.paste_count = 0;
    }

    pub fn paste(&mut self) {
        if self.clipboard.0.is_empty() && self.clipboard.1.is_empty() {
            return;
        }
        self.checkpoint();
        self.paste_count += 1;
        let off = vec2(24.0, 24.0) * self.paste_count as f32;
        let (ss, cs) = self.clipboard.clone();
        let mut map = std::collections::HashMap::new();
        let mut group_map = std::collections::HashMap::new();
        let mut new_sel = Vec::new();
        for mut s in ss {
            let id = self.doc.alloc_id();
            map.insert(s.id, id);
            s.id = id;
            s.center += off;
            if let Some(g) = s.group {
                let ng = *group_map.entry(g).or_insert_with(|| self.doc.alloc_id());
                s.group = Some(ng);
            }
            new_sel.push(Sel::Shape(id));
            self.cur_mut().shapes.push(s);
        }
        let mut conn_map = std::collections::HashMap::new();
        for c in &cs {
            conn_map.insert(c.id, self.doc.alloc_id());
        }
        for mut c in cs {
            let id = conn_map[&c.id];
            c.parallel = c.parallel.and_then(|(lead, gap)| conn_map.get(&lead).map(|l| (*l, gap)));
            c.id = id;
            let remap = |e: End| match e {
                End::Point { shape, idx } => End::Point { shape: map[&shape], idx },
                End::Shape { shape } => End::Shape { shape: map[&shape] },
                End::Edge { shape, fx, fy } => End::Edge { shape: map[&shape], fx, fy },
                End::Free(p) => End::Free(p + off),
            };
            c.from = remap(c.from);
            c.to = remap(c.to);
            for w in &mut c.waypoints {
                *w += off;
            }
            new_sel.push(Sel::Conn(id));
            self.cur_mut().connectors.push(c);
        }
        self.selection = new_sel;
        self.status = "Pasted".into();
        self.cur_mut().fit_containers();
    }

    pub fn duplicate(&mut self) {
        let saved = (self.clipboard.clone(), self.paste_count);
        self.copy_selection();
        self.paste();
        self.clipboard = saved.0;
        self.paste_count = saved.1;
    }

    pub fn select_all(&mut self) {
        let page = self.cur();
        self.selection = page
            .shapes
            .iter()
            .map(|s| Sel::Shape(s.id))
            .chain(page.connectors.iter().map(|c| Sel::Conn(c.id)))
            .collect();
    }

    pub fn bring_to_front(&mut self, front: bool) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        let (mut sel, rest): (Vec<Shape>, Vec<Shape>) = page.shapes.drain(..).partition(|s| ids.contains(&s.id));
        if front {
            page.shapes = rest;
            page.shapes.append(&mut sel);
        } else {
            page.shapes = sel;
            page.shapes.extend(rest);
        }
    }

    pub fn group(&mut self) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            return;
        }
        self.checkpoint();
        let g = self.doc.alloc_id();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.group = Some(g);
            }
        }
        self.status = "Grouped".into();
    }

    pub fn ungroup(&mut self) {
        let ids = self.selected_shapes();
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.group = None;
            }
        }
        self.status = "Ungrouped".into();
    }

    pub fn align(&mut self, how: &str) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            self.status = "Select two or more shapes to align".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        let first = page.shape(ids[0]).unwrap().bounds();
        for id in &ids[1..] {
            let s = page.shape_mut(*id).unwrap();
            let b = s.bounds();
            let d = match how {
                "left" => vec2(first.min.x - b.min.x, 0.0),
                "center" => vec2(first.center().x - b.center().x, 0.0),
                "right" => vec2(first.max.x - b.max.x, 0.0),
                "top" => vec2(0.0, first.min.y - b.min.y),
                "middle" => vec2(0.0, first.center().y - b.center().y),
                _ => vec2(0.0, first.max.y - b.max.y),
            };
            s.center += d;
        }
    }

    pub fn distribute(&mut self, horizontal: bool) {
        let ids = self.selected_shapes();
        if ids.len() < 3 {
            self.status = "Select three or more shapes to distribute".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        let mut items: Vec<(u64, f32)> = ids
            .iter()
            .map(|id| {
                let c = page.shape(*id).unwrap().center;
                (*id, if horizontal { c.x } else { c.y })
            })
            .collect();
        items.sort_by(|a, b| a.1.total_cmp(&b.1));
        let lo = items[0].1;
        let hi = items[items.len() - 1].1;
        let n = items.len() - 1;
        for (i, (id, _)) in items.iter().enumerate() {
            let v = lo + (hi - lo) * i as f32 / n as f32;
            let s = page.shape_mut(*id).unwrap();
            if horizontal {
                s.center.x = v;
            } else {
                s.center.y = v;
            }
        }
    }

    pub fn rotate_selection(&mut self, deg: f32) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.angle = (s.angle + deg).rem_euclid(360.0);
            }
        }
    }

    pub fn flip_selection(&mut self, horizontal: bool) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                if horizontal {
                    s.flip_x = !s.flip_x;
                } else {
                    s.flip_y = !s.flip_y;
                }
            }
        }
    }

    /// Apply a change to the style of every selected shape and connector.
    pub fn style_selection(&mut self, f: impl Fn(&mut Style)) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        let shapes = self.selected_shapes();
        let conns = self.selected_conns();
        let page = self.cur_mut();
        for s in page.shapes.iter_mut().filter(|s| shapes.contains(&s.id)) {
            f(&mut s.style);
        }
        for c in page.connectors.iter_mut().filter(|c| conns.contains(&c.id)) {
            f(&mut c.style);
        }
    }

    pub fn set_routing(&mut self, r: Routing) {
        self.default_routing = r;
        let conns = self.selected_conns();
        self.checkpoint();
        let all = conns.is_empty();
        for c in &mut self.cur_mut().connectors {
            if all || conns.contains(&c.id) {
                if c.routing != r {
                    c.waypoints.clear();
                }
                c.routing = r;
            }
        }
    }

    pub fn new_page(&mut self) {
        self.checkpoint();
        let mut k = self.doc.pages.len() + 1;
        let mut name = format!("Page-{k}");
        while self.doc.pages.iter().any(|p| p.name == name) {
            k += 1;
            name = format!("Page-{k}");
        }
        let mut p = Page::new(name);
        p.paper = self.cur().paper;
        p.landscape = self.cur().landscape;
        self.doc.pages.push(p);
        self.page = self.doc.pages.len() - 1;
        self.selection.clear();
        self.need_fit = true;
    }

    /// Move a page to a new place in the order (the page on screen stays the page on screen). Pages are found by name, so links, backgrounds and
    /// generated views are not affected.
    pub fn move_page(&mut self, from: usize, to: usize) {
        let n = self.doc.pages.len();
        if from >= n || to >= n || from == to {
            return;
        }
        self.checkpoint();
        let on_screen = self.doc.pages[self.page.min(n - 1)].name.clone();
        let p = self.doc.pages.remove(from);
        self.doc.pages.insert(to, p);
        if let Some(i) = self.doc.pages.iter().position(|p| p.name == on_screen) {
            self.page = i;
        }
        self.selection.clear();
        self.status = format!("Moved the page to place {} of {n}", to + 1);
    }

    pub fn delete_page(&mut self, idx: usize) {
        if self.doc.pages.len() <= 1 {
            return;
        }
        self.checkpoint();
        let gone = self.doc.pages[idx].name.clone();
        self.doc.pages.remove(idx);
        self.forget_page_links(&gone);
        // Views that were made from the deleted page keep their drawing but become ordinary pages (there is nothing
        // to regenerate them from), and their Back button to the page that is gone is removed.
        let back = format!("\u{2190} Back to {gone}");
        let mut orphaned = 0;
        for p in &mut self.doc.pages {
            if p.generated.as_ref().is_some_and(|g| g.source == gone) {
                p.generated = None;
                orphaned += 1;
            }
            p.shapes.retain(|s| !(s.text == back && s.page_link.is_none()));
        }
        if orphaned > 0 {
            self.status = format!("Deleted {gone}. The {orphaned} view{} made from it {} now an ordinary page{}.", if orphaned == 1 { "" } else { "s" }, if orphaned == 1 { "is" } else { "are" }, if orphaned == 1 { "" } else { "s" });
        }
        self.page = self.page.min(self.doc.pages.len() - 1);
        self.selection.clear();
    }

    pub fn switch_page(&mut self, idx: usize) {
        if idx != self.page {
            self.commit_edit();
            self.page = idx;
            self.selection.clear();
            self.need_fit = true;
        }
    }

    pub fn start_edit(&mut self, sel: Sel, initial: Option<String>) {
        self.commit_edit();
        if let Sel::Shape(id) = sel
            && self.cur().shape(id).is_some_and(|s| s.lock.text) {
                self.status = "This shape's text is locked (right-click > Lock to change that)".into();
                return;
            }
        let text = match sel {
            Sel::Shape(id) => self.cur().shape(id).map(|s| s.text.clone()),
            Sel::Conn(id) => self.cur().connector(id).map(|c| c.text.clone()),
        };
        if let Some(t) = text {
            // Rich text: the label's own styles come along (typing over it with `initial` starts plain).
            self.edit_rich = match (&initial, sel) {
                (None, Sel::Shape(id)) => self.cur().shape(id).map(|s| s.rich.clone()).unwrap_or_default(),
                _ => Vec::new(),
            };
            self.edit_text = initial.unwrap_or(t);
            self.edit_rich_text = self.edit_text.clone();
            self.editing = Some(sel);
            self.edit_focus = true;
        }
    }

    pub fn commit_edit(&mut self) {
        if let Some(sel) = self.editing.take() {
            let text = std::mem::take(&mut self.edit_text);
            let rich = crate::richtext::reconcile(&std::mem::take(&mut self.edit_rich_text), &text, &std::mem::take(&mut self.edit_rich));
            let old = match sel {
                Sel::Shape(id) => self.cur().shape(id).map(|s| s.text.clone()),
                Sel::Conn(id) => self.cur().connector(id).map(|c| c.text.clone()),
            };
            let old_rich = match sel {
                Sel::Shape(id) => self.cur().shape(id).map(|s| s.rich.clone()).unwrap_or_default(),
                Sel::Conn(_) => Vec::new(),
            };
            // (Only a shape's own label keeps rich text; a rich label that is replaced by typing over it starts plain.)
            let rich = if matches!(sel, Sel::Shape(_)) { rich } else { Vec::new() };
            if old.is_none() || (old.as_deref() == Some(text.as_str()) && old_rich == rich) {
                return;
            }
            self.checkpoint();
            let page = self.cur_mut();
            match sel {
                Sel::Shape(id) => {
                    if let Some(s) = page.shape_mut(id) {
                        s.text = text;
                        s.rich = rich;
                        // A UML class box grows and shifts its dividers with what is typed in it.
                        crate::icons::fit_class_to_text(s);
                    }
                }
                Sel::Conn(id) => {
                    if let Some(c) = page.connectors.iter_mut().find(|c| c.id == id) {
                        c.text = text;
                    }
                }
            }
        }
    }

    pub fn new_document(&mut self) {
        self.new_tab();
    }

    fn ext_of(p: &std::path::Path) -> String {
        p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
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
                self.page = 0;
                self.selection.clear();
                self.status = format!("Opened {name}{note}");
                if bad_links > 0 {
                    self.status += &format!(" \u{2014} {bad_links} link{} in the file {} not a valid address and {} removed", if bad_links == 1 { "" } else { "s" }, if bad_links == 1 { "was" } else { "were" }, if bad_links == 1 { "was" } else { "were" });
                }
                // Templates open as new drawings.
                // Templates and old-format drawings open as new drawings (Save asks where to write a .vsdx).
                self.file = if matches!(ext.as_str(), "vstx" | "vstm" | "vsd" | "vdx" | "vtx" | "drawio" | "xml") { None } else { Some(p) };
                self.dirty = false;
                self.need_fit = true;
            }
            Err(e) => self.status = format!("Couldn't open {name}: {e}"),
        }
    }

    /// Read a drawing file of any supported kind: the document and a note about how it was read. Only this step is guarded, so a
    /// reader that panics on a malformed file gives an error message instead of ending the program.
    pub(crate) fn load_file(p: &std::path::Path, ext: &str) -> Result<(Document, String), String> {
        crate::limits::guard_parse(|| if ext == "vdx" || ext == "vtx" {
            std::fs::read(p)
                .map_err(|e| e.to_string())
                .and_then(|b| crate::vdx::to_vsdx(&b))
                .and_then(|z| crate::vsdx_read::read_bytes(&z))
                .map(|v| (v.doc, format!(" {SYM_DASH} read from Visio XML 2003; saving writes a new .vsdx")))
        } else if ext == "vsd" {
            std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| crate::vss_convert::convert(&b)).map(|v| {
                let note = if v.skipped_pictures > 0 { format!(" ({} picture(s) in a format that can't be shown yet)", v.skipped_pictures) } else { String::new() };
                (v.doc, format!("{note} {SYM_DASH} read from the older Visio format; saving writes a new .vsdx"))
            })
        } else if ext == "drawio" || (ext == "xml" && std::fs::read_to_string(p).is_ok_and(|t| crate::drawio::looks_like_drawio(&t))) {
            crate::drawio::read(p).map(|d| (d, format!(" {SYM_DASH} imported from draw.io; saving writes a new .vsdx")))
        } else if matches!(ext, "vsdx" | "vsdm" | "vstx" | "vstm") {
            crate::vsdx_read::read(p).map(|v| {
                let note = if v.skipped_pictures > 0 { format!(" ({} picture(s) in a format that can't be shown yet)", v.skipped_pictures) } else { String::new() };
                (v.doc, note)
            })
        } else {
            std::fs::read_to_string(p)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str::<Document>(&s).map_err(|e| e.to_string()))
                .map(|d| (d, String::new()))
        })
    }

    pub fn open_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("All drawings", &["vsdx", "vsdm", "vstx", "diagram", "vsd", "vdx", "vtx", "vssx", "vss", "vsx", "drawio", "xml"])
            .add_filter("draw.io / diagrams.net", &["drawio", "xml"])
            .add_filter("Visio drawing", &["vsdx", "vsdm", "vstx", "vsd", "vdx", "vtx"])
            .add_filter("DiagramCraft drawing", &["diagram", "json"])
            .pick_file();
        if let Some(p) = picked {
            self.open_path(p);
        }
    }

    fn stem(&self) -> String {
        self.file.as_ref().and_then(|f| f.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Drawing1".into())
    }

    /// Formats offered in the Save As / Export dialog (index order is used below).
    fn save_formats() -> [crate::savepanel::Format; 12] {
        use crate::savepanel::Format;
        [
            Format { label: "Visio Drawing (.vsdx)", ext: "vsdx" },
            Format { label: "DiagramCraft Drawing", ext: "diagram" },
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
            (false, Some("vsdx"), Some(p)) => self.write_to(p, 0, true),
            (false, Some("diagram" | "json"), Some(p)) => self.write_to(p, 1, true),
            _ => {
                let default = if current.as_deref() == Some("diagram") { 1 } else { 0 };
                self.save_dialog("Save As", default, true);
            }
        }
    }

    /// Show the save panel with its File Format menu and write in the chosen format.
    /// `adopt` makes drawing formats become the current file (Save As) rather than a copy (Export).
    fn save_dialog(&mut self, title: &str, default: usize, adopt: bool) {
        let formats = Self::save_formats();
        if let Some((p, idx)) = crate::savepanel::save(title, &self.stem(), &formats, default) {
            self.write_to(p, idx, adopt);
        }
    }

    fn write_to(&mut self, p: PathBuf, idx: usize, adopt: bool) {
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
            4 => crate::pdf::write(&self.output_doc_foreground(), &p),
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
                self.file = Some(p);
                self.dirty = false;
                self.saved_depth = Some(self.undo.len());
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
        let picked: Option<Vec<PathBuf>> = if folder {
            rfd::FileDialog::new().set_title("Choose a folder of icons or stencils").pick_folder().map(|f| vec![f])
        } else {
            rfd::FileDialog::new()
                .set_title("Choose Visio stencils or icon pictures")
                .add_filter("Stencils, icons and ZIP downloads", &["vssx", "vssm", "vss", "vst", "vsx", "vsdx", "zip", "png", "jpg", "jpeg", "svg", "gif", "bmp"])
                .pick_files()
        };
        if let Some(paths) = picked {
            self.import_stencils(paths);
        }
    }

    pub fn import_stencils(&mut self, paths: Vec<PathBuf>) {
        let (new, mut report) = crate::stencils::import(&paths);
        let mut failed: Vec<String> = Vec::new();
        // A stencil that is already built in (same name apart from the vendor) isn't imported a second time: the saved
        // copy would be hidden at the next start anyway.
        let built_in: Vec<String> = self.custom_stencils.iter().filter(|s| s.bundled).map(|s| crate::stencils::plain_name(&s.name)).collect();
        let (dupes, new): (Vec<_>, Vec<_>) = new.into_iter().partition(|st| built_in.contains(&crate::stencils::plain_name(&st.name)));
        if !dupes.is_empty() {
            report.push_str(&format!(". Already built in, so not imported again: {}", dupes.iter().map(|d| d.name.clone()).collect::<Vec<_>>().join(", ")));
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
        self.status = report;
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
        self.checkpoint();
        for (k, v) in it.images {
            self.doc.images.entry(k).or_insert(v);
        }
        let id = self.doc.alloc_id();
        let mut s = it.shape;
        s.id = id;
        s.group = None;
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
                    image::load_from_memory(&b).ok().map(|i| if i.width().max(i.height()) > 1024 { i.thumbnail(1024, 1024) } else { i }.to_rgba8())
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
        if self.dirty { format!("{name} {SYM_DOT}") } else { name }
    }

    /// Lay out shapes on the page in layers following connector direction.
    pub fn relayout(&mut self, top_down: bool) {
        self.checkpoint();
        let page = self.cur_mut();
        let ids: Vec<u64> = page
            .shapes
            .iter()
            .filter(|s| !(matches!(s.kind, ShapeKind::Note | ShapeKind::Text) || s.kind.is_container()))
            .map(|s| s.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let end_shape = |e: &End| e.glued_shape();
        let edges: Vec<(u64, u64)> = page
            .connectors
            .iter()
            .filter_map(|c| Some((end_shape(&c.from)?, end_shape(&c.to)?)))
            .filter(|(a, b)| ids.contains(a) && ids.contains(b) && a != b)
            .collect();
        // Longest-path layering; capped so cycles can't push layers forever.
        let mut layer: std::collections::HashMap<u64, usize> = ids.iter().map(|i| (*i, 0)).collect();
        for _ in 0..ids.len() {
            let mut changed = false;
            for (a, b) in &edges {
                let la = layer[a];
                if layer[b] <= la && la + 1 < ids.len() {
                    layer.insert(*b, la + 1);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let max_layer = *layer.values().max().unwrap_or(&0);
        let size = page.size();
        let mut rows: Vec<Vec<u64>> = vec![Vec::new(); max_layer + 1];
        for id in &ids {
            rows[layer[id]].push(*id);
        }
        let gap = 48.0;
        let mut cursor = 72.0;
        let mut positions = Vec::new();
        for row in rows.iter().filter(|r| !r.is_empty()) {
            let sizes: Vec<Vec2> = row.iter().map(|id| page.shape(*id).unwrap().bounds().size()).collect();
            let thick = sizes.iter().map(|s| if top_down { s.y } else { s.x }).fold(0.0, f32::max);
            let total: f32 = sizes.iter().map(|s| if top_down { s.x } else { s.y }).sum::<f32>() + gap * (row.len() as f32 - 1.0);
            let mut c = (if top_down { size.x } else { size.y } - total) / 2.0;
            for (id, sz) in row.iter().zip(&sizes) {
                let len = if top_down { sz.x } else { sz.y };
                let center = if top_down { pos2(c + len / 2.0, cursor + thick / 2.0) } else { pos2(cursor + thick / 2.0, c + len / 2.0) };
                positions.push((*id, center));
                c += len + gap;
            }
            cursor += thick + gap;
        }
        for (id, c) in positions {
            page.shape_mut(id).unwrap().center = c;
        }
        // Let connectors pick the best side after the move.
        for c in &mut page.connectors {
            if let End::Point { shape, .. } | End::Edge { shape, .. } = c.from
                && ids.contains(&shape) {
                    c.from = End::Shape { shape };
                }
            if let End::Point { shape, .. } | End::Edge { shape, .. } = c.to
                && ids.contains(&shape) {
                    c.to = End::Shape { shape };
                }
        }
        self.need_fit = true;
        self.status = "Re-laid out the page".into();
    }

    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.editing.is_some() || self.presenting {
            return;
        }
        let cmd = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        let mut actions: Vec<&str> = Vec::new();
        let mut typed: Option<String> = None;
        let mut nudge = Vec2::ZERO;
        ctx.input_mut(|i| {
            let table: [(KeyboardShortcut, &'static str); 25] = [
                (cmd(Key::K), "commands"),
                (KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::C), "brushpick"),
                (KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::V), "brushapply"),
                (cmd_shift(Key::C), "copypic"),
                (cmd(Key::P), "print"),
                (cmd(Key::F), "find"),
                (cmd_shift(Key::Z), "redo"),
                (cmd(Key::Z), "undo"),
                (cmd(Key::Y), "redo"),
                (cmd(Key::A), "all"),
                (cmd(Key::D), "dup"),
                (cmd_shift(Key::G), "ungroup"),
                (cmd(Key::G), "group"),
                (cmd(Key::S), "save"),
                (cmd(Key::O), "open"),
                (cmd(Key::N), "new"),
                (cmd(Key::W), "close"),
                (KeyboardShortcut::new(Modifiers::CTRL, Key::Tab), "nexttab"),
                (cmd(Key::Num0), "fit"),
                (cmd(Key::Equals), "zoomin"),
                (cmd(Key::Plus), "zoomin"),
                (cmd(Key::Minus), "zoomout"),
                (cmd(Key::Num1), "tool_pointer"),
                (cmd(Key::Num2), "tool_text"),
                (cmd(Key::Num3), "tool_connector"),
            ];
            for (sc, name) in table {
                if i.consume_shortcut(&sc) {
                    actions.push(name);
                }
            }
            let step = if i.modifiers.shift { 12.0 } else { 1.0 };
            for (k, d) in [
                (Key::ArrowLeft, vec2(-step, 0.0)),
                (Key::ArrowRight, vec2(step, 0.0)),
                (Key::ArrowUp, vec2(0.0, -step)),
                (Key::ArrowDown, vec2(0.0, step)),
            ] {
                if i.key_pressed(k) {
                    nudge += d;
                }
            }
            for e in &i.events {
                match e {
                    egui::Event::Copy => actions.push("copy"),
                    egui::Event::Cut => actions.push("cut"),
                    egui::Event::Paste(_) => actions.push("paste"),
                    // A picture on the clipboard doesn't produce a Paste event, so watch for the key too.
                    egui::Event::Key { key: Key::V, pressed: true, modifiers, .. } if modifiers.command && !modifiers.shift && !modifiers.alt => actions.push("paste"),
                    egui::Event::Key { key: Key::Enter, pressed: true, .. } if self.tool == Tool::Curve && !self.curve_pts.is_empty() => actions.push("curvedone"),
                    // While a curve is being clicked out, Backspace takes back its last point instead of deleting shapes.
                    egui::Event::Key { key: Key::Delete | Key::Backspace, pressed: true, .. } if self.tool == Tool::Curve && !self.curve_pts.is_empty() => actions.push("curveundo"),
                    egui::Event::Key { key: Key::Delete | Key::Backspace, pressed: true, .. } => actions.push("delete"),
                    egui::Event::Key { key: Key::Escape, pressed: true, .. } => actions.push("escape"),
                    egui::Event::Key { key: Key::F2, pressed: true, .. } => actions.push("edit"),
                    egui::Event::Text(t) if !i.modifiers.command => typed = Some(t.clone()),
                    _ => {}
                }
            }
        });
        // Cmd-V arrives as both a key and a paste event, and Cmd-Shift-C may also look like a plain copy.
        let mut seen_paste = false;
        let copy_picture = actions.contains(&"copypic") || actions.contains(&"brushpick");
        let brush_apply = actions.contains(&"brushapply");
        actions.retain(|a| match *a {
            "paste" => !brush_apply && !std::mem::replace(&mut seen_paste, true),
            "copy" => !copy_picture,
            _ => true,
        });
        for a in actions {
            match a {
                "copypic" => self.copy_as_picture(),
                "brushpick" => self.pick_up_format(),
                "brushapply" => self.apply_brush_to_selection(),
                "commands" => self.open_command_search(),
                "undo" => self.do_undo(),
                "redo" => self.do_redo(),
                "all" => self.select_all(),
                "dup" => self.duplicate(),
                "group" => self.group(),
                "ungroup" => self.ungroup(),
                "save" => self.save(false),
                "open" => self.open_dialog(),
                "new" => self.new_document(),
                "close" => self.request_close_tab(self.active_tab),
                "find" => self.feat.find_open = true,
                "print" => self.print(),
                "nexttab" => self.switch_tab((self.active_tab + 1) % self.tabs.len()),
                "fit" => self.need_fit = true,
                "zoomin" => self.zoom_by(1.25),
                "zoomout" => self.zoom_by(1.0 / 1.25),
                "tool_pointer" => self.tool = Tool::Pointer,
                "tool_connector" => self.tool = Tool::Connector,
                "tool_text" => self.tool = Tool::Text,
                "copy" => self.copy_selection(),
                "cut" => {
                    self.copy_selection();
                    self.delete_selection();
                }
                "paste" => self.paste_from_clipboard(),
                "delete" => {
                    if !self.delete_selected_vertex() {
                        self.delete_selection();
                    }
                }
                "curvedone" => self.finish_curve(false),
                "curveundo" => {
                    self.curve_pts.pop();
                }
                "escape" => {
                    self.edit_pts = None;
                    self.curve_pts.clear();
                    self.brush = None;
                    self.selection.clear();
                    self.tool = Tool::Pointer;
                }
                "edit" => {
                    if let Some(s) = self.selection.first().copied() {
                        self.start_edit(s, None);
                    }
                }
                _ => {}
            }
        }
        if nudge != Vec2::ZERO && !self.selection.is_empty() {
            self.checkpoint();
            for id in self.selected_shapes() {
                if let Some(s) = self.cur_mut().shape_mut(id).filter(|s| !s.lock.pos) {
                    s.center += nudge;
                }
            }
        }
        // Typing with one item selected starts editing its text.
        if let Some(t) = typed
            && self.selection.len() == 1 && !t.trim().is_empty() {
                let s = self.selection[0];
                self.start_edit(s, Some(t));
            }
    }
}

#[cfg(test)]
impl App {
    /// Test helper: write in one of the save formats without the save panel.
    pub fn write_to_for_tests(&mut self, p: PathBuf, idx: usize) {
        self.write_to(p, idx, false);
    }
}

#[cfg(test)]
mod move_page_tests {
    use super::*;

    #[test]
    fn pages_move_and_the_one_on_screen_stays_on_screen_and_undo_puts_them_back() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a.new_page();
        a.new_page();
        let names: Vec<String> = a.doc.pages.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names.len(), 3);
        a.page = 2;
        a.move_page(2, 0);
        assert_eq!(a.doc.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), [names[2].clone(), names[0].clone(), names[1].clone()]);
        assert_eq!(a.page, 0, "still looking at the same page");
        a.do_undo();
        assert_eq!(a.doc.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), names);
        // Out-of-range or no-op moves change nothing and make no undo step.
        let undo = a.undo.len();
        a.move_page(1, 1);
        a.move_page(9, 0);
        a.move_page(0, 9);
        assert_eq!(a.undo.len(), undo);
    }
}

