// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Compare two drawings: Review > Compare Drawings picks another file (any format that opens here) and lists what was added to
//! this drawing, what was taken out of it and what changed, page by page. Shapes are matched by number when both files came from
//! the same drawing, else by kind and label. Added and changed shapes are outlined on the page while the list is open. The other
//! file is only read; nothing in either drawing is changed until you choose to take a change over: "Take theirs" on a changed shape copies the
//! other file's version of it here, "Bring in" on a shape that is only in the other file adds it here, and "Take all" does every one of them
//! (one undo step takes them all back). Lines are listed but not merged: bring in the shapes and draw the line.

use crate::app::{App, Sel};
use crate::model::*;
use eframe::egui::{self, Align2, Color32, RichText, Stroke};
use std::collections::HashMap;

/// Most differences listed (the rest are counted).
pub const MAX_ITEMS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Changed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub page: String,
    pub change: Change,
    /// The shape in this drawing it is about (None for something taken out, or a whole page).
    pub shape: Option<u64>,
    pub text: String,
    /// For a shape that changed or is only in the other file: (the other file's page number, its shape's number), so it can be taken over.
    pub theirs: Option<(usize, u64)>,
}

#[derive(Default)]
pub struct CompareState {
    pub open: bool,
    pub other: String,
    pub items: Vec<Item>,
    pub more: usize,
    /// The other drawing, kept while the list is open so its changes can be taken over.
    pub other_doc: Option<Document>,
}

fn name_of(s: &Shape) -> String {
    let t = s.text.lines().next().unwrap_or("").trim();
    // A BPMN element says what it is; any other imported shape is just a shape.
    let what = s.data.iter().find(|d| d.label == crate::icons::BPMN_ELEMENT).map(|d| d.value.clone()).unwrap_or_else(|| if s.kind == ShapeKind::Custom { "Shape".to_string() } else { s.kind.label().to_string() });
    if t.is_empty() { what } else { format!("{what} \u{201C}{t}\u{201D}") }
}

/// What differs between two versions of the same shape, in words (empty if nothing does).
fn shape_changes(a: &Shape, b: &Shape) -> Vec<String> {
    let mut v = Vec::new();
    if a.text != b.text {
        v.push(format!("label was \u{201C}{}\u{201D}", b.text.lines().next().unwrap_or("")));
    }
    if a.center.distance(b.center) > 1.0 {
        v.push("moved".into());
    }
    if (a.size - b.size).abs().max_elem() > 1.0 {
        v.push("resized".into());
    }
    if (a.angle - b.angle).abs() > 0.5 {
        v.push("turned".into());
    }
    let (x, y) = (&a.style, &b.style);
    if x.fill != y.fill || x.line != y.line || x.line_width != y.line_width || x.pattern != y.pattern || x.no_fill != y.no_fill || x.no_line != y.no_line {
        v.push("colors or line changed".into());
    }
    if a.data != b.data {
        v.push("shape data changed".into());
    }
    v
}

/// Pair up the shapes of two versions of a page: by number and kind first, then by kind and label. Returns (this -> other).
fn match_shapes(a: &Page, b: &Page) -> HashMap<u64, u64> {
    let mut map: HashMap<u64, u64> = HashMap::new();
    let mut used: std::collections::HashSet<u64> = std::collections::HashSet::new();
    for s in &a.shapes {
        if let Some(o) = b.shape(s.id).filter(|o| o.kind == s.kind && !used.contains(&o.id)) {
            map.insert(s.id, o.id);
            used.insert(o.id);
        }
    }
    for s in a.shapes.iter().filter(|s| !s.text.trim().is_empty()) {
        if map.contains_key(&s.id) {
            continue;
        }
        if let Some(o) = b.shapes.iter().find(|o| !used.contains(&o.id) && o.kind == s.kind && o.text.trim() == s.text.trim()) {
            map.insert(s.id, o.id);
            used.insert(o.id);
        }
    }
    map
}

fn ends(c: &Connector) -> Option<(u64, u64)> {
    Some((c.from.glued_shape()?, c.to.glued_shape()?))
}

/// The differences between this page and the other file's version of it.
fn compare_pages(a: &Page, b: &Page, b_index: usize, out: &mut Vec<Item>) {
    let map = match_shapes(a, b);
    let back: HashMap<u64, u64> = map.iter().map(|(k, v)| (*v, *k)).collect();
    let page = a.name.clone();
    let mut push = |change, shape, text: String, theirs: Option<(usize, u64)>| out.push(Item { page: page.clone(), change, shape, text, theirs });
    for s in &a.shapes {
        match map.get(&s.id).and_then(|o| b.shape(*o)) {
            None => push(Change::Added, Some(s.id), format!("{} was added", name_of(s)), None),
            Some(o) => {
                let what = shape_changes(s, o);
                if !what.is_empty() {
                    push(Change::Changed, Some(s.id), format!("{}: {}", name_of(s), what.join(", ")), Some((b_index, o.id)));
                }
            }
        }
    }
    for o in &b.shapes {
        if !back.contains_key(&o.id) {
            push(Change::Removed, None, format!("{} was taken out", name_of(o)), Some((b_index, o.id)));
        }
    }
    // Lines between shapes, matched by the pair of shapes they join (in either direction).
    let mut used: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let label = |p: &Page, id: u64| p.shape(id).map(name_of).unwrap_or_default();
    for c in &a.connectors {
        let Some((f, t)) = ends(c) else { continue };
        let theirs = match (map.get(&f), map.get(&t)) {
            (Some(of), Some(ot)) => b.connectors.iter().find(|o| !used.contains(&o.id) && ends(o).is_some_and(|(x, y)| (x, y) == (*of, *ot) || (y, x) == (*of, *ot))),
            _ => None,
        };
        match theirs {
            None => push(Change::Added, Some(f), format!("A line from {} to {} was added", label(a, f), label(a, t)), None),
            Some(o) => {
                used.insert(o.id);
                let mut what = Vec::new();
                if c.text != o.text {
                    what.push("its label changed");
                }
                if c.style.line != o.style.line || c.style.pattern != o.style.pattern || c.style.line_width != o.style.line_width {
                    what.push("its look changed");
                }
                if c.end_arrow != o.end_arrow || c.start_arrow != o.start_arrow {
                    what.push("its arrow ends changed");
                }
                if !what.is_empty() {
                    push(Change::Changed, Some(f), format!("The line from {} to {}: {}", label(a, f), label(a, t), what.join(", ")), None);
                }
            }
        }
    }
    for o in &b.connectors {
        let Some((f, t)) = ends(o) else { continue };
        if !used.contains(&o.id) && back.contains_key(&f) && back.contains_key(&t) {
            push(Change::Removed, None, format!("The line from {} to {} was taken out", label(b, f), label(b, t)), None);
        }
    }
}

/// Every difference between this drawing and the other one, and how many more there were than are listed.
pub fn compare(this: &Document, other: &Document) -> (Vec<Item>, usize) {
    let mut all: Vec<Item> = Vec::new();
    let mut paired: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for (i, p) in this.pages.iter().enumerate() {
        let twin = other.pages.iter().position(|o| o.name == p.name).or_else(|| (i < other.pages.len() && !this.pages.iter().any(|q| q.name == other.pages[i].name)).then_some(i));
        match twin {
            Some(j) if !paired.contains(&j) => {
                paired.insert(j);
                compare_pages(p, &other.pages[j], j, &mut all);
            }
            _ => all.push(Item { page: p.name.clone(), change: Change::Added, shape: None, text: format!("Page \u{201C}{}\u{201D} is only in this drawing", p.name), theirs: None }),
        }
    }
    for (j, o) in other.pages.iter().enumerate() {
        if !paired.contains(&j) {
            all.push(Item { page: o.name.clone(), change: Change::Removed, shape: None, text: format!("Page \u{201C}{}\u{201D} is only in the other file", o.name), theirs: None });
        }
    }
    let more = all.len().saturating_sub(MAX_ITEMS);
    all.truncate(MAX_ITEMS);
    (all, more)
}

impl App {
    /// Review > Compare Drawings: choose another file and list the differences.
    pub fn compare_dialog(&mut self) {
        let picked = crate::dialog::FileDialog::new()
            .set_title("Choose the drawing to compare this one with")
            .add_filter("Drawings", &["vsdx", "vsdm", "vstx", "diagram", "json", "vsd", "vdx", "drawio", "xml"])
            .pick_file();
        if let Some(p) = picked {
            self.compare_with(&p);
        }
    }

    pub fn compare_with(&mut self, p: &std::path::Path) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if std::fs::metadata(p).is_ok_and(|m| m.len() > crate::limits::MAX_ARCHIVE_INPUT_BYTES) {
            self.status = format!("Couldn't compare with {name}: the file is too large");
            return;
        }
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match Self::load_file(p, &ext) {
            Ok((other, _)) => {
                if let crate::limits::SizeVerdict::TooBig(n) = crate::limits::size_verdict(&other) {
                    self.status = format!("Couldn't compare with {name}: it has {n} shapes and lines, more than {}", crate::limits::MAX_OPEN_ITEMS);
                    return;
                }
                let (items, more) = compare(&self.doc, &other);
                self.status = if items.is_empty() { format!("No differences from {name}") } else { format!("{} difference{} from {name}", items.len() + more, if items.len() + more == 1 { "" } else { "s" }) };
                self.compare = CompareState { open: true, other: name, items, more, other_doc: Some(other) };
            }
            Err(e) => self.status = format!("Couldn't compare with {name}: {e}"),
        }
    }

    /// Take one change over from the other drawing (a changed shape's other version, or a shape only the other file has). False if it can't be done.
    fn take_theirs(&mut self, item: &Item) -> bool {
        let Some((pj, sid)) = item.theirs else { return false };
        let Some(other) = self.compare.other_doc.as_ref() else { return false };
        let Some(theirs) = other.pages.get(pj).and_then(|p| p.shape(sid)).cloned() else { return false };
        let pictures: Vec<(String, String)> = theirs.images.iter().filter_map(|i| other.images.get(&i.key).map(|d| (i.key.clone(), d.clone()))).collect();
        let Some(ix) = self.doc.pages.iter().position(|p| p.name == item.page) else { return false };
        for (k, d) in pictures {
            self.doc.images.entry(k).or_insert(d);
        }
        match (item.change, item.shape) {
            (Change::Changed, Some(mine)) => {
                let Some(old) = self.doc.pages[ix].shape(mine).cloned() else { return false };
                let mut n = theirs;
                // It stays the same shape here: its number, its group and its layer, so the lines on it and the page's structure are untouched.
                n.id = old.id;
                n.group = old.group;
                n.layer = old.layer;
                if let Some(s) = self.doc.pages[ix].shape_mut(mine) {
                    *s = n;
                }
                true
            }
            (Change::Removed, _) => {
                let mut n = theirs;
                n.id = self.doc.alloc_id();
                n.group = None;
                n.layer = None;
                self.doc.pages[ix].shapes.push(n);
                true
            }
            _ => false,
        }
    }

    /// Take over the change at `index` in the list, then compare again.
    pub fn merge_one(&mut self, index: usize) {
        let Some(item) = self.compare.items.get(index).cloned() else { return };
        self.checkpoint();
        if self.take_theirs(&item) {
            self.status = format!("Took over: {}", item.text);
            self.recompare();
        } else {
            self.undo.pop();
        }
    }

    /// Take over every shape change (changed shapes and shapes only in the other file) in one step.
    pub fn merge_all(&mut self) {
        let items: Vec<Item> = self.compare.items.iter().filter(|i| i.theirs.is_some()).cloned().collect();
        if items.is_empty() {
            self.status = "Nothing to take over".into();
            return;
        }
        self.checkpoint();
        let mut done = 0;
        for i in &items {
            if self.take_theirs(i) {
                done += 1;
            }
        }
        self.status = format!("Took over {done} change{} from {}", if done == 1 { "" } else { "s" }, self.compare.other);
        self.recompare();
    }

    fn recompare(&mut self) {
        if let Some(other) = self.compare.other_doc.take() {
            let (items, more) = compare(&self.doc, &other);
            self.compare.items = items;
            self.compare.more = more;
            self.compare.other_doc = Some(other);
        }
    }

    /// Outlines on this page's added (green) and changed (amber) shapes while the comparison is showing.
    pub fn draw_compare_marks(&self, painter: &egui::Painter, view: &crate::render::View) {
        if !self.compare.open {
            return;
        }
        let here = &self.cur().name;
        for i in self.compare.items.iter().filter(|i| &i.page == here) {
            let color = match i.change {
                Change::Added => Color32::from_rgb(0x2E, 0x9E, 0x5B),
                Change::Changed => Color32::from_rgb(0xE0, 0x9A, 0x1B),
                Change::Removed => continue,
            };
            if let Some(s) = i.shape.and_then(|id| self.cur().shape(id)) {
                painter.rect_stroke(view.rect_to_screen(s.bounds()).expand(4.0), 4.0, Stroke::new(2.5, color), egui::StrokeKind::Outside);
            }
        }
    }

    pub fn compare_window(&mut self, ctx: &egui::Context) {
        if !self.compare.open {
            return;
        }
        let mut open = true;
        let mut pick: Option<(String, u64)> = None;
        let mut take: Option<usize> = None;
        let mut take_all = false;
        crate::app::window("Compare Drawings").open(&mut open).resizable(true).default_width(520.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(format!("This drawing compared with {}", self.compare.other)).size(11.5).color(Color32::from_gray(90)));
            ui.label(RichText::new(&*crate::locale::t("Green outline: added here. Amber: changed. Click an entry to go to it.")).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(4.0);
            if self.compare.items.is_empty() {
                ui.label(RichText::new(&*crate::locale::t("\u{2713} No differences found.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
            }
            let mergeable = self.compare.items.iter().filter(|i| i.theirs.is_some()).count();
            if mergeable > 0 {
                ui.horizontal(|ui| {
                    if ui.button(format!("Take all ({mergeable})")).on_hover_text(&*crate::locale::t("Copy every changed shape from the other file, and bring in every shape only it has. One Undo takes them all back")).clicked() {
                        take_all = true;
                    }
                    ui.label(RichText::new(&*crate::locale::t("or choose one below")).size(11.0).color(Color32::from_gray(110)));
                });
            }
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for (n, i) in self.compare.items.iter().enumerate() {
                    let (mark, color) = match i.change {
                        Change::Added => ("+", Color32::from_rgb(0x2E, 0x7D, 0x32)),
                        Change::Removed => ("\u{2212}", Color32::from_rgb(0xC6, 0x28, 0x28)),
                        Change::Changed => ("~", Color32::from_rgb(0xB2, 0x6A, 0x00)),
                    };
                    let text = format!("{mark}  {}  ({})", i.text, i.page);
                    ui.horizontal(|ui| {
                        if i.theirs.is_some() {
                            let label = if i.change == Change::Removed { "Bring in" } else { "Take theirs" };
                            if ui.small_button(label).on_hover_text(&*crate::locale::t("Copy the other file's version here")).clicked() {
                                take = Some(n);
                            }
                        }
                        let resp = ui.add(egui::Button::new(RichText::new(text).color(color)).frame(false));
                        if resp.clicked()
                            && let Some(id) = i.shape
                        {
                            pick = Some((i.page.clone(), id));
                        }
                    });
                }
                if self.compare.more > 0 {
                    ui.label(format!("... and {} more", self.compare.more));
                }
            });
        });
        if take_all {
            self.merge_all();
        } else if let Some(n) = take {
            self.merge_one(n);
        }
        if let Some((page, id)) = pick
            && let Some(ix) = self.doc.pages.iter().position(|p| p.name == page)
        {
            self.page = ix;
            self.selection = vec![Sel::Shape(id)];
        }
        self.compare.open = open;
        if !open {
            // The other drawing is not kept once the list is closed.
            self.compare.other_doc = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn base() -> Document {
        crate::templates::build(crate::templates::Template::Bpmn)
    }

    #[test]
    fn a_drawing_compared_with_itself_has_no_differences() {
        let d = base();
        assert_eq!(compare(&d, &d.clone()), (Vec::new(), 0));
    }

    #[test]
    fn added_removed_and_changed_shapes_and_lines_are_listed() {
        let old = base();
        let mut new = old.clone();
        let p = &mut new.pages[0];
        // Changed: a label and a position. Added: a shape and a line to it. Removed: a shape (with its line).
        p.shapes.iter_mut().find(|s| s.text == "Review request").unwrap().text = "Check request".into();
        p.shapes.iter_mut().find(|s| s.text == "Done").unwrap().center += eframe::egui::vec2(50.0, 0.0);
        let closed = p.shapes.iter().find(|s| s.text == "Closed").unwrap().id;
        p.shapes.retain(|s| s.id != closed);
        p.connectors.retain(|c| c.to.glued_shape() != Some(closed));
        // A line between two shapes that both stay is taken out as well.
        let (review, gate) = (p.shapes.iter().find(|s| s.text == "Check request").unwrap().id, p.shapes.iter().find(|s| s.text == "Approved?").unwrap().id);
        p.connectors.retain(|c| ends(c) != Some((review, gate)));
        let task = p.shapes.iter().find(|s| s.text == "Check request").unwrap().id;
        let extra = 9000;
        p.shapes.push(Shape::new(extra, ShapeKind::Rectangle, pos2(300.0, 500.0)));
        p.connectors.push(Connector::new(9001, End::Shape { shape: task }, End::Shape { shape: extra }, Routing::Straight));
        let (items, more) = compare(&new, &old);
        assert_eq!(more, 0);
        let has = |c: Change, words: &[&str]| items.iter().any(|i| i.change == c && words.iter().all(|w| i.text.contains(w)));
        assert!(has(Change::Changed, &["Check request", "label was", "Review request"]), "{items:?}");
        assert!(has(Change::Changed, &["Done", "moved"]), "{items:?}");
        assert!(has(Change::Added, &["Rectangle", "was added"]), "{items:?}");
        assert!(has(Change::Added, &["A line from", "Check request"]), "{items:?}");
        assert!(has(Change::Removed, &["Closed", "taken out"]), "{items:?}");
        assert!(has(Change::Removed, &["The line from", "Review request", "Approved?", "taken out"]), "{items:?}");
        assert!(items.iter().filter(|i| i.change == Change::Added).all(|i| i.shape.is_some()), "added things can be clicked on");
    }

    #[test]
    fn shapes_are_matched_by_kind_and_label_when_the_numbers_differ_and_pages_by_name() {
        let old = base();
        let mut new = old.clone();
        // A different numbering (as in a drawing rebuilt from the same plan) changes nothing.
        for s in &mut new.pages[0].shapes {
            s.id += 1000;
        }
        for c in &mut new.pages[0].connectors {
            c.id += 1000;
            for e in [&mut c.from, &mut c.to] {
                if let End::Shape { shape } | End::Point { shape, .. } = e {
                    *shape += 1000;
                }
            }
        }
        assert_eq!(compare(&new, &old).0, Vec::new());
        new.pages[0].name = "Other name".into();
        let (items, _) = compare(&new, &old);
        assert!(items.is_empty(), "a single renamed page is still paired with its twin by position: {items:?}");
        let mut more_pages = old.clone();
        more_pages.pages.push(Page::new("Extra".to_string()));
        let (items, _) = compare(&more_pages, &old);
        assert!(items.iter().any(|i| i.change == Change::Added && i.text.contains("only in this drawing")));
    }

    #[test]
    fn changes_can_be_taken_over_from_the_other_drawing_one_at_a_time_or_all_at_once() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = base();
        let mut other = a.doc.clone();
        // The other file changed one shape's label, moved another, and has one more shape; this drawing is the older one.
        let ids: Vec<u64> = other.pages[0].shapes.iter().map(|s| s.id).collect();
        other.pages[0].shapes[0].text = "Renamed over there".into();
        other.pages[0].shapes[1].center.x += 50.0;
        let new_id = other.alloc_id();
        let mut extra = other.pages[0].shapes[0].clone();
        extra.id = new_id;
        extra.text = "Only over there".into();
        other.pages[0].shapes.push(extra);
        let n = a.doc.pages[0].shapes.len();
        let (items, more) = compare(&a.doc, &other);
        a.compare = CompareState { open: true, other: "other.vsdx".into(), items, more, other_doc: Some(other) };
        assert!(a.compare.items.iter().filter(|i| i.theirs.is_some()).count() >= 3);
        // One at a time: the renamed shape takes the other file's label, keeping its number.
        let first = a.compare.items.iter().position(|i| i.change == Change::Changed && i.text.contains("Renamed") || i.text.contains("label")).unwrap();
        let mine = a.compare.items[first].shape.unwrap();
        a.merge_one(first);
        assert_eq!(a.doc.pages[0].shape(mine).unwrap().text, "Renamed over there");
        assert_eq!(a.doc.pages[0].shapes.len(), n);
        // All at once: the rest come over, including the shape only the other file has, and nothing is left to take.
        a.merge_all();
        assert_eq!(a.doc.pages[0].shapes.len(), n + 1);
        assert!(a.doc.pages[0].shapes.iter().any(|s| s.text == "Only over there"));
        assert!(a.compare.items.iter().all(|i| i.theirs.is_none()), "{:?}", a.compare.items);
        assert_eq!(a.doc.pages[0].shapes.iter().map(|s| s.id).collect::<std::collections::HashSet<_>>().len(), n + 1, "numbers stay unique");
        let _ = ids;
        // One Undo takes the take-all back.
        a.do_undo();
        assert_eq!(a.doc.pages[0].shapes.len(), n);
    }
}

