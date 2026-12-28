// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Named styles and Replace Shape. A named style keeps a look (fill, line, text) under a name: apply it to the selection in one
//! click, and "Update from selection" restyles every shape that was given it, on every page. Replace Shape swaps the selected
//! shapes for another kind of shape, keeping their text, size, place, formatting and lines. Named styles are saved with the drawing
//! (in Visio files the shapes carry the look itself, and the names are not kept).

use crate::app::{App, Sel};
use crate::model::*;

pub const MAX_STYLES: usize = 60;
pub const MAX_NAME: usize = 40;

/// The look a named style carries: everything of a style but how the text is aligned.
fn look(s: &Style) -> Style {
    Style { align: HAlign::default(), ..*s }
}

fn apply_look(target: &mut Style, from: &Style) {
    let align = target.align;
    *target = Style { align, ..*from };
}

fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect::<String>().trim().to_string()
}

impl App {
    /// The style of the first shape (or line) that is selected.
    fn first_selected_style(&self) -> Option<Style> {
        self.selection.iter().find_map(|s| match s {
            Sel::Shape(id) => self.cur().shape(*id).map(|s| s.style),
            Sel::Conn(id) => self.cur().connector(*id).map(|c| c.style),
        })
    }

    /// Keep the look of the selected shape under this name (a name already used is replaced) and give the shape the name.
    pub fn save_named_style(&mut self, name: &str) {
        let name = clean_name(name);
        let Some(style) = self.first_selected_style() else {
            self.status = "Select a shape with the look you want to keep".into();
            return;
        };
        if name.is_empty() {
            self.status = "Type a name for the style first".into();
            return;
        }
        if self.doc.named_styles.len() >= MAX_STYLES && !self.doc.named_styles.iter().any(|n| n.name == name) {
            self.status = format!("A drawing keeps up to {MAX_STYLES} named styles: delete one first");
            return;
        }
        self.checkpoint();
        let def = NamedStyle { name: name.clone(), style: look(&style) };
        match self.doc.named_styles.iter_mut().find(|n| n.name == name) {
            Some(existing) => *existing = def,
            None => self.doc.named_styles.push(def),
        }
        for id in self.selected_shapes() {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.style_name = Some(name.clone());
            }
        }
        self.status = format!("Style \u{201C}{name}\u{201D} saved");
    }

    /// Give the selected shapes (and lines) the look of a named style.
    pub fn apply_named_style(&mut self, name: &str) {
        let Some(def) = self.doc.named_styles.iter().find(|n| n.name == name).cloned() else { return };
        if self.selection.is_empty() {
            self.status = "Select something to give the style to".into();
            return;
        }
        self.checkpoint();
        let (shapes, conns) = (self.selected_shapes(), self.selected_conns());
        let page = self.cur_mut();
        for s in page.shapes.iter_mut().filter(|s| shapes.contains(&s.id)) {
            apply_look(&mut s.style, &def.style);
            s.style_name = Some(def.name.clone());
        }
        for c in page.connectors.iter_mut().filter(|c| conns.contains(&c.id)) {
            apply_look(&mut c.style, &def.style);
        }
        self.status = format!("Style \u{201C}{name}\u{201D} applied");
    }

    /// Change a named style to the look of the selected shape, and restyle every shape that uses it (all pages).
    pub fn update_named_style(&mut self, name: &str) {
        let Some(style) = self.first_selected_style() else {
            self.status = "Select a shape with the new look first".into();
            return;
        };
        let Some(at) = self.doc.named_styles.iter().position(|n| n.name == name) else { return };
        self.checkpoint();
        self.doc.named_styles[at].style = look(&style);
        let def = self.doc.named_styles[at].style;
        let mut n = 0;
        for p in &mut self.doc.pages {
            for s in p.shapes.iter_mut().filter(|s| s.style_name.as_deref() == Some(name)) {
                apply_look(&mut s.style, &def);
                n += 1;
            }
        }
        self.status = format!("Style \u{201C}{name}\u{201D} updated; {n} shape{} restyled", if n == 1 { "" } else { "s" });
    }

    /// Forget a named style; shapes keep their look but lose the name.
    pub fn delete_named_style(&mut self, name: &str) {
        self.checkpoint();
        self.doc.named_styles.retain(|n| n.name != name);
        for p in &mut self.doc.pages {
            for s in &mut p.shapes {
                if s.style_name.as_deref() == Some(name) {
                    s.style_name = None;
                }
            }
        }
        self.status = format!("Style \u{201C}{name}\u{201D} deleted");
    }

    /// Swap the selected shapes for another kind of shape (text, size, place, formatting and lines stay).
    pub fn replace_shapes(&mut self, kind: ShapeKind) {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.lock.pos && !s.kind.is_container() && s.kind != kind)).collect();
        if kind == ShapeKind::Custom || kind.is_container() {
            return;
        }
        if ids.is_empty() {
            self.status = "Select the shapes to replace first".into();
            return;
        }
        self.checkpoint();
        let page = self.cur_mut();
        for s in page.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.kind = kind;
            // An imported or stencil shape's own outline and pictures are replaced by the new kind's outline.
            s.paths.clear();
            s.images.clear();
            s.custom_points.clear();
            s.custom_point_names.clear();
        }
        self.status = format!("{} shape{} replaced with {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, kind.label().to_lowercase());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Color32, pos2};

    fn app() -> App {
        let mut a = App::with_ctx(&egui::Context::default(), None, vec![], false);
        a.doc = Document::blank();
        for i in 0..3 {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(100.0 + i as f32 * 200.0, 100.0));
            s.text = format!("S{i}");
            a.cur_mut().shapes.push(s);
        }
        a
    }

    #[test]
    fn a_named_style_is_saved_applied_updated_everywhere_and_deleted() {
        let mut a = app();
        let ids: Vec<u64> = a.cur().shapes.iter().map(|s| s.id).collect();
        {
            let s = a.cur_mut().shape_mut(ids[0]).unwrap();
            s.style.fill = Color32::from_rgb(200, 30, 30);
            s.style.line_width = 4.0;
            s.style.bold = true;
        }
        a.selection = vec![Sel::Shape(ids[0])];
        a.save_named_style("  Warning \n");
        assert_eq!(a.doc.named_styles.len(), 1);
        assert_eq!(a.doc.named_styles[0].name, "Warning");
        // Apply it to the other two; their text alignment is their own.
        a.cur_mut().shape_mut(ids[1]).unwrap().style.align = HAlign::Left;
        a.selection = vec![Sel::Shape(ids[1]), Sel::Shape(ids[2])];
        a.apply_named_style("Warning");
        for id in &ids[1..] {
            let s = a.cur().shape(*id).unwrap();
            assert_eq!((s.style.fill, s.style.line_width, s.style.bold), (Color32::from_rgb(200, 30, 30), 4.0, true));
            assert_eq!(s.style_name.as_deref(), Some("Warning"));
        }
        assert_eq!(a.cur().shape(ids[1]).unwrap().style.align, HAlign::Left, "alignment is not part of a style");
        // Change the first shape and update the style: all three follow, on every page.
        a.doc.pages.push(Page::new("Other".to_string()));
        let extra = a.doc.alloc_id();
        let mut other = Shape::new(extra, ShapeKind::Ellipse, pos2(50.0, 50.0));
        other.style_name = Some("Warning".into());
        a.doc.pages[1].shapes.push(other);
        a.cur_mut().shape_mut(ids[0]).unwrap().style.fill = Color32::from_rgb(10, 10, 200);
        a.selection = vec![Sel::Shape(ids[0])];
        a.update_named_style("Warning");
        assert!(ids.iter().all(|id| a.cur().shape(*id).unwrap().style.fill == Color32::from_rgb(10, 10, 200)));
        assert_eq!(a.doc.pages[1].shapes[0].style.fill, Color32::from_rgb(10, 10, 200), "other pages follow too");
        a.do_undo();
        assert_eq!(a.cur().shape(ids[1]).unwrap().style.fill, Color32::from_rgb(200, 30, 30), "one Undo puts the old look back");
        // Delete: shapes keep their look and lose the name.
        a.delete_named_style("Warning");
        assert!(a.doc.named_styles.is_empty() && a.cur().shapes.iter().all(|s| s.style_name.is_none()));
        // Saved with the drawing.
        a.selection = vec![Sel::Shape(ids[0])];
        a.save_named_style("Keep");
        let back: Document = serde_json::from_str(&serde_json::to_string(&a.doc).unwrap()).unwrap();
        assert_eq!(back.named_styles.len(), 1);
        assert_eq!(back.pages[0].shapes[0].style_name.as_deref(), Some("Keep"));
        // Nothing selected, an empty name, too many styles.
        a.selection.clear();
        a.save_named_style("x");
        assert_eq!(a.doc.named_styles.len(), 1);
        a.selection = vec![Sel::Shape(ids[0])];
        a.save_named_style("   ");
        assert_eq!(a.doc.named_styles.len(), 1);
        for i in 0..MAX_STYLES + 5 {
            a.save_named_style(&format!("n{i}"));
        }
        assert_eq!(a.doc.named_styles.len(), MAX_STYLES);
        assert!(clean_name(&"x".repeat(200)).chars().count() == MAX_NAME);
    }

    #[test]
    fn replace_shape_changes_the_kind_and_keeps_everything_else() {
        let mut a = app();
        let ids: Vec<u64> = a.cur().shapes.iter().map(|s| s.id).collect();
        let b = a.doc.alloc_id();
        a.cur_mut().shapes.push(Shape::new(b, ShapeKind::Rectangle, pos2(500.0, 300.0)));
        let c = Connector::new(a.doc.alloc_id(), End::Point { shape: ids[0], idx: 1 }, End::Shape { shape: b }, Routing::Straight);
        a.cur_mut().connectors.push(c);
        let (size, center, fill) = {
            let s = a.cur().shape(ids[0]).unwrap();
            (s.size, s.center, s.style.fill)
        };
        a.selection = vec![Sel::Shape(ids[0]), Sel::Shape(ids[1])];
        a.replace_shapes(ShapeKind::Hexagon);
        for id in &ids[..2] {
            assert_eq!(a.cur().shape(*id).unwrap().kind, ShapeKind::Hexagon);
        }
        assert_eq!(a.cur().shape(ids[2]).unwrap().kind, ShapeKind::Rectangle, "unselected shapes stay");
        let s = a.cur().shape(ids[0]).unwrap();
        assert_eq!((s.size, s.center, s.style.fill, s.text.as_str()), (size, center, fill, "S0"));
        assert_eq!(a.cur().connectors.len(), 1, "the line is still there, still glued");
        assert!(matches!(a.cur().connectors[0].from, End::Point { shape, .. } if shape == ids[0]));
        // A stencil shape loses its own outline for the new kind's.
        let custom = a.cur_mut().shape_mut(ids[2]).unwrap();
        custom.kind = ShapeKind::Custom;
        custom.paths = vec![GeomPath { pts: vec![pos2(-0.5, -0.5), pos2(0.5, 0.5)], closed: false, fill: false, line: true, fill_color: None, line_color: None, line_width: None }];
        a.selection = vec![Sel::Shape(ids[2])];
        a.replace_shapes(ShapeKind::Cloud);
        assert!(a.cur().shape(ids[2]).unwrap().paths.is_empty());
        // Replacing with the same kind, with Custom, or nothing selected does nothing.
        a.selection.clear();
        a.replace_shapes(ShapeKind::Star);
        assert_eq!(a.cur().shape(ids[0]).unwrap().kind, ShapeKind::Hexagon);
        a.selection = vec![Sel::Shape(ids[0])];
        a.replace_shapes(ShapeKind::Custom);
        assert_eq!(a.cur().shape(ids[0]).unwrap().kind, ShapeKind::Hexagon);
    }
}
