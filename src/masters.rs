// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Shapes that stay linked to their stencil master. A shape dropped from a stencil remembers which stencil and which shape of it it came from; when that
//! stencil is changed (a new version imported, a shape redrawn), Update from Stencil brings the shapes on the page up to date: the outline and pictures
//! follow the master, while each shape keeps its own size, text, data, colors and place. Detach from Stencil forgets the link.

use crate::app::*;
use crate::model::*;

/// What an update did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MasterReport {
    pub updated: usize,
    pub current: usize,
    /// Shapes whose stencil is not loaded, or whose stencil no longer has a shape of that name.
    pub missing: usize,
}

fn same_look(a: &Shape, b: &Shape) -> bool {
    a.kind == b.kind && a.text_below == b.text_below && serde_json::to_string(&a.paths).ok() == serde_json::to_string(&b.paths).ok() && a.images.iter().map(|i| &i.key).eq(b.images.iter().map(|i| &i.key))
}

impl App {
    pub fn selection_has_master(&self) -> bool {
        self.selected_shapes().iter().any(|id| self.cur().shape(*id).is_some_and(|s| s.master.is_some()))
    }

    /// Bring the selected linked shapes (or every linked shape on the page when none is selected) up to date with their stencil.
    pub fn update_from_stencil(&mut self) -> MasterReport {
        // What is selected, if anything is; otherwise every linked shape on the page.
        let picked = self.selected_shapes();
        let targets: Vec<u64> = if picked.is_empty() { self.cur().shapes.iter().filter(|s| s.master.is_some()).map(|s| s.id).collect() } else { picked.into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| s.master.is_some())).collect() };
        let mut report = MasterReport::default();
        if targets.is_empty() {
            self.status = "Update from Stencil: no shape on this page was made from a stencil".into();
            return report;
        }
        let mut checkpointed = false;
        for id in targets {
            let Some(link) = self.cur().shape(id).and_then(|s| s.master.clone()) else { continue };
            // The newest stencil of that name (one imported later is the newer version), and the shape of that name in it.
            let found = self.custom_stencils.iter().rev().find(|st| st.name.eq_ignore_ascii_case(&link.stencil)).and_then(|st| st.items.iter().find(|i| i.name.eq_ignore_ascii_case(&link.item))).cloned();
            let Some(item) = found else {
                report.missing += 1;
                continue;
            };
            let Some(old) = self.cur().shape(id) else { continue };
            if same_look(old, &item.shape) {
                report.current += 1;
                continue;
            }
            if !checkpointed {
                self.checkpoint();
                checkpointed = true;
            }
            for (k, v) in item.images {
                self.doc.images.entry(k).or_insert(v);
            }
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.kind = item.shape.kind;
                s.paths = item.shape.paths;
                s.images = item.shape.images;
                s.text_below = item.shape.text_below;
                // Connection points the stencil gives are taken when the shape has none of its own.
                if s.custom_points.is_empty() {
                    s.custom_points = item.shape.custom_points;
                    s.custom_point_names = item.shape.custom_point_names;
                }
            }
            report.updated += 1;
        }
        self.status = format!("Update from Stencil: {} updated, {} already current, {} whose stencil shape was not found", report.updated, report.current, report.missing);
        report
    }

    /// Forget the stencil shape the selected shapes were made from. Returns how many were linked.
    pub fn detach_from_stencil(&mut self) -> usize {
        let ids: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| s.master.is_some())).collect();
        if ids.is_empty() {
            return 0;
        }
        self.checkpoint();
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.master = None;
        }
        self.status = format!("{} shape{} detached from {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, if ids.len() == 1 { "its stencil" } else { "their stencil" });
        ids.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stencils::CustomStencil;
    use eframe::egui::pos2;

    fn stencil(name: &str, item: &str, wide: f32) -> CustomStencil {
        let mut it = crate::icons::electrical_icons().items.remove(0);
        it.name = item.into();
        // The "new version" differs by one outline.
        it.shape.paths.push(GeomPath { pts: vec![pos2(-wide, -0.1), pos2(wide, 0.1)], closed: false, fill: false, line: true, fill_color: None, line_color: None, line_width: None });
        CustomStencil { name: name.into(), items: vec![it], bundled: false }
    }

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    #[test]
    fn a_dropped_stencil_shape_remembers_its_master_and_follows_it_when_the_stencil_changes() {
        let mut a = app();
        a.custom_stencils = vec![stencil("My Parts", "Widget", 0.2)];
        let id = a.add_custom_item(0, 0, pos2(300.0, 300.0)).unwrap();
        assert_eq!(a.cur().shape(id).unwrap().master, Some(MasterLink { stencil: "My Parts".into(), item: "Widget".into() }));
        // Make it your own: a size, a label, data and a color.
        {
            let s = a.cur_mut().shape_mut(id).unwrap();
            s.size = eframe::egui::vec2(140.0, 90.0);
            s.text = "R7".into();
            s.data.push(DataField { label: "Part".into(), value: "X1".into() });
            s.style.line = eframe::egui::Color32::RED;
        }
        a.selection.clear();
        let centre = a.cur().shape(id).unwrap().center;
        assert_eq!(a.update_from_stencil(), MasterReport { updated: 0, current: 1, missing: 0 }, "nothing has changed yet");
        // A new version of the stencil arrives with the shape drawn differently.
        a.custom_stencils = vec![stencil("My Parts", "Widget", 0.2), stencil("My Parts", "Widget", 0.45)];
        let before = a.cur().shape(id).unwrap().paths.len();
        assert_eq!(a.update_from_stencil(), MasterReport { updated: 1, current: 0, missing: 0 });
        let s = a.cur().shape(id).unwrap();
        assert_eq!(s.paths.len(), before, "the newest stencil of that name was used");
        assert!(s.paths.last().unwrap().pts.iter().any(|p| (p.x.abs() - 0.45).abs() < 1e-4));
        assert_eq!((s.size, s.text.as_str(), s.style.line), (eframe::egui::vec2(140.0, 90.0), "R7", eframe::egui::Color32::RED), "size, text and colors are the shape's own");
        assert!(s.data.iter().any(|d| d.value == "X1") && s.center == centre);
        assert_eq!(a.update_from_stencil().current, 1);
        // One undo takes the update back.
        a.do_undo();
        assert!(!a.cur().shape(id).unwrap().paths.last().unwrap().pts.iter().any(|p| (p.x.abs() - 0.45).abs() < 1e-4));
        // A stencil that is gone, or a shape that is gone from it, is counted.
        a.custom_stencils.clear();
        assert_eq!(a.update_from_stencil().missing, 1);
        a.custom_stencils = vec![stencil("My Parts", "Other", 0.2)];
        assert_eq!(a.update_from_stencil().missing, 1);
    }

    #[test]
    fn the_link_is_saved_copied_and_detached_and_ordinary_shapes_are_left_alone() {
        let mut a = app();
        a.custom_stencils = vec![stencil("Parts", "W", 0.2)];
        let id = a.add_custom_item(0, 0, pos2(200.0, 200.0)).unwrap();
        let plain = a.add_shape(ShapeKind::Rectangle, pos2(500.0, 200.0));
        assert!(a.cur().shape(plain).unwrap().master.is_none());
        // Saved in the .diagram file and in a Visio file.
        let back: Document = serde_json::from_str(&serde_json::to_string(&a.doc).unwrap()).unwrap();
        assert_eq!(back.pages[0].shape(id).unwrap().master, a.cur().shape(id).unwrap().master);
        let path = std::env::temp_dir().join("dpp_master.vsdx");
        crate::vsdx_write::write(&a.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let read = crate::vsdx_read::read(&path).unwrap().doc;
        assert!(read.pages[0].shapes.iter().any(|s| s.master == Some(MasterLink { stencil: "Parts".into(), item: "W".into() })), "the link survives a Visio file");
        // A copy is linked too. Only selected linked shapes are touched when something is selected.
        a.selection = vec![Sel::Shape(id)];
        a.copy_selection();
        a.paste();
        assert_eq!(a.cur().shapes.iter().filter(|s| s.master.is_some()).count(), 2);
        a.selection = vec![Sel::Shape(plain)];
        assert_eq!(a.update_from_stencil(), MasterReport::default(), "the plain rectangle has no master");
        assert!(a.status.contains("Update from Stencil"));
        // Detach.
        a.selection = vec![Sel::Shape(id)];
        assert!(a.selection_has_master());
        assert_eq!(a.detach_from_stencil(), 1);
        assert!(a.cur().shape(id).unwrap().master.is_none() && !a.selection_has_master());
        assert_eq!(a.detach_from_stencil(), 0);
    }
}
