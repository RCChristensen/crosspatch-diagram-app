// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Undo and redo, and what is selected.

use super::*;

impl App {
    /// Save an undo point before a change.
    /// An undo step for a change that arrives as a stream (a colour dragged through the picker, a number dragged, a slider): the first change makes the step, and
    /// the changes that follow within 0.7 seconds on the same selection belong to it, so one undo takes the whole drag back and the 200 steps the program keeps are
    /// not used up by one drag. `now` is the time in seconds.
    pub fn checkpoint_run(&mut self, now: f64) {
        let continuing = self.style_run.as_ref().is_some_and(|(t, sel, serial)| now >= *t && now - *t < 0.7 && *sel == self.selection && *serial == self.feat.undo_serial);
        if !continuing {
            self.checkpoint();
        }
        self.style_run = Some((now, self.selection.clone(), self.feat.undo_serial));
    }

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
        if self.refuse_if_final() {
            return;
        }
        if let Some((d, p)) = self.undo.pop() {
            self.feat.undo_serial += 1;
            self.redo.push((std::mem::replace(&mut self.doc, d), self.page));
            self.page = p.min(self.doc.pages.len() - 1);
            self.prune_selection();
            self.status = "Undo".into();
        }
    }

    pub fn do_redo(&mut self) {
        if self.refuse_if_final() {
            return;
        }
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
                if let Some(g) = s.outer_group {
                    // A group of groups (a stack and its module): all of it.
                    for o in page.shapes.iter().filter(|o| o.outer_group == Some(g)) {
                        if !out.contains(&o.id) {
                            out.push(o.id);
                        }
                    }
                } else if let Some(g) = s.group {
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

    /// The lines that were grouped with the selected shapes join the selection (selecting a group selects all of it).
    pub fn add_group_lines(&mut self) {
        let page = self.cur();
        let groups: Vec<u64> = self.selected_shapes().iter().filter_map(|id| page.shape(*id).and_then(|s| s.group)).collect();
        if groups.is_empty() {
            return;
        }
        let lines: Vec<u64> = page.connectors.iter().filter(|c| c.group.is_some_and(|g| groups.contains(&g))).map(|c| c.id).collect();
        for id in lines {
            if !self.selection.contains(&Sel::Conn(id)) {
                self.selection.push(Sel::Conn(id));
            }
        }
    }

    /// Clicking a line that is part of a group selects the group (its shapes and its other lines).
    pub fn select_group_of_line(&mut self, id: u64) {
        let Some(g) = self.cur().connector(id).and_then(|c| c.group) else { return };
        let mut sel: Vec<Sel> = self.cur().shapes.iter().filter(|s| s.group == Some(g)).map(|s| Sel::Shape(s.id)).collect();
        sel.extend(self.cur().connectors.iter().filter(|c| c.group == Some(g)).map(|c| Sel::Conn(c.id)));
        if !sel.is_empty() {
            self.selection = sel;
        }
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
        self.add_group_lines();
    }
}
