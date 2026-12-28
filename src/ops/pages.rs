// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Pages, and starting and finishing the editing of a label.

use super::*;

impl App {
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
}
