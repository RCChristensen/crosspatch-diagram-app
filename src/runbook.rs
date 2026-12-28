// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Runbook export: one page per device or server, as a PDF to print or hand over. Each page has the device's name, its details (every shape-data field), the
//! lines that leave it with the neighbour, both port names and the link's own data, and, for servers, what it needs and what needs it.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Color32, pos2, vec2};

/// Most pages one runbook makes (a drawing with more devices than this is exported in parts, by selecting some).
const MAX_PAGES: usize = 500;
const MAX_DETAILS: usize = 28;
const MAX_LINKS: usize = 30;
const MARGIN: f32 = 56.0;

/// A line's own data in one short piece of text: "Speed 10G, VLAN 10".
fn link_text(c: &Connector) -> String {
    let mut parts: Vec<String> = c.data.iter().filter(|d| !d.value.trim().is_empty() && d.label != crate::lineroles::FLOW_FIELD).map(|d| format!("{} {}", d.label, d.value.trim())).collect();
    if !c.text.trim().is_empty() {
        parts.insert(0, c.text.trim().replace('\n', " "));
    }
    parts.join(", ")
}

fn is_device(s: &Shape) -> bool {
    !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Container | ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
        && s.data.iter().all(|d| d.label != crate::crossfunc::PHASE_BAND && d.label != crate::sequencefx::ACTIVATION && d.label != crate::sequencefx::BOUNDARY)
        && !s.data.iter().any(|d| d.label == "Type" && d.value == "Wall")
        && s.data.iter().all(|d| d.label != crate::icons::OPENING)
}

#[allow(clippy::too_many_arguments)] // where it goes, how big, what it says and how it looks: a plain list that belongs together only in this one call
fn text_box(id: u64, at: (f32, f32), size: (f32, f32), text: String, font: f32, bold: bool, color: Color32, tabs: &[f32]) -> Shape {
    let mut s = Shape::new(id, ShapeKind::Text, pos2(at.0 + size.0 / 2.0, at.1 + size.1 / 2.0));
    s.size = vec2(size.0, size.1);
    s.text = text;
    s.style.font_size = font;
    s.style.bold = bold;
    s.style.text_color = color;
    s.style.align = HAlign::Left;
    s.style.valign = VAlign::Top;
    s.style.margin = 0;
    s.tabs = tabs.to_vec();
    s
}

impl App {
    /// The devices a runbook covers: the selected ones, or every device that has shape data or a line on any page.
    fn runbook_devices(&self) -> Vec<(usize, u64)> {
        let selected = self.selected_shapes();
        let mut out = Vec::new();
        for (pi, page) in self.doc.pages.iter().enumerate().filter(|(_, p)| !p.is_background) {
            for s in page.shapes.iter().filter(|s| is_device(s)) {
                let wanted = if !selected.is_empty() { pi == self.page && selected.contains(&s.id) } else { !s.data.is_empty() || page.connectors.iter().any(|c| c.from.glued_shape() == Some(s.id) || c.to.glued_shape() == Some(s.id)) };
                if wanted {
                    out.push((pi, s.id));
                }
            }
        }
        out
    }

    /// The runbook as a drawing of its own: one page for each device.
    pub fn runbook_document(&self) -> Document {
        let mut doc = Document::blank();
        doc.pages.clear();
        let devices = self.runbook_devices();
        for (pi, id) in devices.into_iter().take(MAX_PAGES) {
            let page = &self.doc.pages[pi];
            let Some(s) = page.shape(id) else { continue };
            let name = crate::model::name_of(s);
            let mut p = Page::new(name.chars().take(60).collect());
            let width = p.size().x - 2.0 * MARGIN;
            let mut next_id = 1u64;
            let add = |p: &mut Page, shape: Shape| p.shapes.push(shape);
            let mut y = MARGIN;
            let mut take_id = || {
                next_id += 1;
                next_id - 1
            };
            add(&mut p, text_box(take_id(), (MARGIN, y), (width, 34.0), name.clone(), 24.0, true, Color32::from_rgb(0x1F, 0x3A, 0x5F), &[]));
            y += 36.0;
            let sub = format!("{} \u{00B7} page {}", s.kind.label(), page.name);
            add(&mut p, text_box(take_id(), (MARGIN, y), (width, 18.0), sub, 12.0, false, Color32::from_gray(110), &[]));
            y += 34.0;
            // Details.
            let details: Vec<&DataField> = s.data.iter().filter(|d| !d.value.trim().is_empty()).collect();
            if !details.is_empty() {
                add(&mut p, text_box(take_id(), (MARGIN, y), (width, 20.0), "Details".into(), 14.0, true, Color32::from_gray(40), &[]));
                y += 24.0;
                let mut lines: Vec<String> = details.iter().take(MAX_DETAILS).map(|d| format!("{}\t{}", d.label.trim(), d.value.trim().replace('\n', " "))).collect();
                if details.len() > MAX_DETAILS {
                    lines.push(format!("\t+{} more", details.len() - MAX_DETAILS));
                }
                let h = lines.len() as f32 * 18.0 + 6.0;
                add(&mut p, text_box(take_id(), (MARGIN, y), (width, h), lines.join("\n"), 12.0, false, Color32::from_gray(30), &[170.0]));
                y += h + 14.0;
            }
            // Lines.
            let mut rows: Vec<String> = Vec::new();
            let mut needs: Vec<String> = Vec::new();
            let mut needed_by: Vec<String> = Vec::new();
            for c in &page.connectors {
                let (from, to) = (c.from.glued_shape(), c.to.glued_shape());
                let other_id = if from == Some(id) { to } else if to == Some(id) { from } else { continue };
                let other = other_id.and_then(|o| page.shape(o)).map(crate::model::name_of).unwrap_or_else(|| "(not joined)".into());
                let is_dep = c.data.iter().any(|d| d.label == crate::lineroles::FLOW_FIELD && d.value == crate::servers::DEPENDS_FLOW);
                if is_dep {
                    if from == Some(id) { needs.push(other) } else { needed_by.push(other) }
                    continue;
                }
                let (mine, theirs) = if from == Some(id) { (&c.start_label, &c.end_label) } else { (&c.end_label, &c.start_label) };
                rows.push(format!("{other}\t{}\t{}\t{}", mine.trim(), theirs.trim(), link_text(c)));
            }
            if !rows.is_empty() {
                add(&mut p, text_box(take_id(), (MARGIN, y), (width, 20.0), format!("Connections ({})", rows.len()), 14.0, true, Color32::from_gray(40), &[]));
                y += 24.0;
                let mut lines = vec!["Neighbour\tThis port\tTheir port\tLink".to_string()];
                lines.extend(rows.iter().take(MAX_LINKS).cloned());
                if rows.len() > MAX_LINKS {
                    lines.push(format!("+{} more", rows.len() - MAX_LINKS));
                }
                let h = lines.len() as f32 * 18.0 + 6.0;
                add(&mut p, text_box(take_id(), (MARGIN, y), (width, h), lines.join("\n"), 12.0, false, Color32::from_gray(30), &[190.0, 280.0, 370.0]));
                y += h + 14.0;
            }
            for (title, list) in [("Needs", &needs), ("Needed by", &needed_by)] {
                if !list.is_empty() {
                    add(&mut p, text_box(take_id(), (MARGIN, y), (width, 20.0), title.into(), 14.0, true, Color32::from_gray(40), &[]));
                    y += 24.0;
                    let h = 22.0;
                    add(&mut p, text_box(take_id(), (MARGIN, y), (width, h), list.join(", "), 12.0, false, Color32::from_gray(30), &[]));
                    y += h + 14.0;
                }
            }
            let _ = y;
            doc.next_id = doc.next_id.max(next_id + 1);
            doc.pages.push(p);
        }
        if doc.pages.is_empty() {
            doc.pages.push(Page::new("Runbook".into()));
        }
        doc
    }

    pub fn export_runbook_dialog(&mut self) {
        let picked = crate::dialog::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name("runbook.pdf").save_file();
        if let Some(p) = picked {
            self.export_runbook(&p);
        }
    }

    pub fn export_runbook(&mut self, path: &std::path::Path) -> usize {
        let devices = self.runbook_devices().len();
        if devices == 0 {
            self.status = "Runbook: no device has data or a line yet (or select the devices to include)".into();
            return 0;
        }
        let doc = self.runbook_document();
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        match crate::pdf::write(&doc, path) {
            Ok(()) => {
                let n = doc.pages.len();
                self.status = format!("Saved {name}: a runbook of {n} page{}{}", if n == 1 { "" } else { "s" }, if devices > MAX_PAGES { format!(" (the first {MAX_PAGES} of {devices} devices; select some to choose which)") } else { String::new() });
                n
            }
            Err(e) => {
                self.status = format!("Couldn't save {name}: {e}");
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn device(a: &mut App, name: &str, at: (f32, f32), data: &[(&str, &str)]) -> u64 {
        let id = a.add_shape(ShapeKind::Switch, pos2(at.0, at.1));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.text = name.into();
        for (l, v) in data {
            s.data.push(DataField { label: (*l).into(), value: (*v).into() });
        }
        id
    }

    #[test]
    fn a_runbook_has_one_page_per_device_with_its_details_connections_and_needs() {
        let mut a = app();
        let core = device(&mut a, "core-sw1", (200.0, 200.0), &[("IP address", "10.0.0.1"), ("Model", "C9500"), ("Empty", "  ")]);
        let acc = device(&mut a, "acc-sw2", (500.0, 200.0), &[("IP address", "10.0.0.2")]);
        let srv = device(&mut a, "app01", (500.0, 400.0), &[("Role", "web")]);
        device(&mut a, "orphan", (800.0, 400.0), &[]);
        let id = a.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: core }, End::Shape { shape: acc }, Routing::RightAngle);
        c.start_label = "Gi1/0/1".into();
        c.end_label = "Gi1/0/48".into();
        c.data.push(DataField { label: "Speed".into(), value: "10G".into() });
        a.cur_mut().connectors.push(c);
        let id2 = a.doc.alloc_id();
        let mut dep = Connector::new(id2, End::Shape { shape: srv }, End::Shape { shape: acc }, Routing::RightAngle);
        crate::lineroles::Role::DependsOn.apply(&mut dep);
        a.cur_mut().connectors.push(dep);
        a.selection.clear();
        let doc = a.runbook_document();
        assert_eq!(doc.pages.len(), 3, "the orphan has no data and no line, so no page");
        let text_of = |p: &Page| p.shapes.iter().map(|s| s.text.clone()).collect::<Vec<_>>().join("\n");
        let core_page = doc.pages.iter().find(|p| p.name == "core-sw1").unwrap();
        let t = text_of(core_page);
        assert!(t.contains("IP address\t10.0.0.1") && t.contains("Model\tC9500"), "{t}");
        assert!(!t.contains("Empty"), "empty fields are left out");
        assert!(t.contains("acc-sw2\tGi1/0/1\tGi1/0/48\tSpeed 10G"), "this port, their port and the link: {t}");
        let acc_t = text_of(doc.pages.iter().find(|p| p.name == "acc-sw2").unwrap());
        assert!(acc_t.contains("core-sw1\tGi1/0/48\tGi1/0/1"), "seen from the other end the ports swap: {acc_t}");
        assert!(acc_t.contains("Needed by") && acc_t.contains("app01"));
        assert!(text_of(doc.pages.iter().find(|p| p.name == "app01").unwrap()).contains("Needs"));
        // Selected devices only.
        a.selection = vec![Sel::Shape(srv)];
        assert_eq!(a.runbook_document().pages.len(), 1);
        // The PDF is written, one page each.
        a.selection.clear();
        let path = std::env::temp_dir().join("dpp_runbook.pdf");
        assert_eq!(a.export_runbook(&path), 3);
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        assert!(a.status.contains("runbook of 3 pages"), "{}", a.status);
        // Nothing to write.
        let mut empty = app();
        assert_eq!(empty.export_runbook(&path), 0);
        assert!(empty.status.contains("no device"));
    }

    #[test]
    #[ignore = "writes a picture to the temporary folder"]
    fn preview_a_runbook_page() {
        let mut a = app();
        let core = device(&mut a, "core-sw1", (200.0, 200.0), &[("IP address", "10.0.0.1"), ("Model", "C9500"), ("Location", "HQ rack 4")]);
        let acc = device(&mut a, "acc-sw2", (500.0, 200.0), &[]);
        let id = a.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: core }, End::Shape { shape: acc }, Routing::RightAngle);
        c.start_label = "Gi1/0/1".into();
        c.end_label = "Gi1/0/48".into();
        c.data.push(DataField { label: "Speed".into(), value: "10G".into() });
        a.cur_mut().connectors.push(c);
        a.selection.clear();
        let doc = a.runbook_document();
        let img = crate::export::render_page(&doc.pages[0], &doc.images, 1.0).unwrap();
        img.save(std::env::temp_dir().join("dpp_runbook_preview.png")).unwrap();
    }

    #[test]
    fn walls_notes_and_lanes_are_not_devices_and_a_long_device_page_is_held_to_one_page() {
        let mut a = app();
        let lane = a.add_shape(ShapeKind::Swimlane, pos2(400.0, 200.0));
        a.cur_mut().shape_mut(lane).unwrap().data.push(DataField { label: "x".into(), value: "y".into() });
        let n = a.add_shape(ShapeKind::Note, pos2(100.0, 100.0));
        a.cur_mut().shape_mut(n).unwrap().data.push(DataField { label: "x".into(), value: "y".into() });
        a.selection.clear();
        assert_eq!(a.runbook_devices().len(), 0);
        let many: Vec<(String, String)> = (0..100).map(|i| (format!("Field {i}"), "v".into())).collect();
        let d = device(&mut a, "big", (300.0, 300.0), &[]);
        for (l, v) in many {
            a.cur_mut().shape_mut(d).unwrap().data.push(DataField { label: l, value: v });
        }
        a.selection.clear();
        let doc = a.runbook_document();
        assert_eq!(doc.pages.len(), 1);
        let t = doc.pages[0].shapes.iter().map(|s| s.text.clone()).collect::<Vec<_>>().join("\n");
        assert!(t.contains("+72 more"), "{t}");
        let lowest = doc.pages[0].shapes.iter().map(|s| s.bounds().max.y).fold(0.0, f32::max);
        assert!(lowest <= doc.pages[0].size().y, "it fits the page: {lowest} of {}", doc.pages[0].size().y);
    }
}
