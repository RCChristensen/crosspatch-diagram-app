// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Drawing scale and dimension lines: "1 in = 4 ft" for a floor plan, and lines that measure
//! themselves in real units as their ends are moved.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText, vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LengthUnit {
    Inches,
    Feet,
    #[serde(rename = "Millimetres")]
    Millimeters,
    #[serde(rename = "Centimetres")]
    Centimeters,
    #[serde(rename = "Metres")]
    Meters,
}

impl LengthUnit {
    pub const ALL: [LengthUnit; 5] = [LengthUnit::Feet, LengthUnit::Inches, LengthUnit::Meters, LengthUnit::Centimeters, LengthUnit::Millimeters];
    pub fn short(self) -> &'static str {
        match self {
            LengthUnit::Inches => "in",
            LengthUnit::Feet => "ft",
            LengthUnit::Millimeters => "mm",
            LengthUnit::Centimeters => "cm",
            LengthUnit::Meters => "m",
        }
    }
    pub fn long(self) -> &'static str {
        match self {
            LengthUnit::Inches => "inches",
            LengthUnit::Feet => "feet",
            LengthUnit::Millimeters => "millimeters",
            LengthUnit::Centimeters => "centimeters",
            LengthUnit::Meters => "meters",
        }
    }
}

/// How much real distance one inch of the printed page stands for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingScale {
    pub real_per_inch: f32,
    pub unit: LengthUnit,
}

pub const PRESETS: [(&str, f32, LengthUnit); 10] = [
    ("1 in = 1 ft", 1.0, LengthUnit::Feet),
    ("1/2 in = 1 ft", 2.0, LengthUnit::Feet),
    ("1/4 in = 1 ft", 4.0, LengthUnit::Feet),
    ("1/8 in = 1 ft", 8.0, LengthUnit::Feet),
    ("1 in = 10 ft", 10.0, LengthUnit::Feet),
    ("1 in = 20 ft", 20.0, LengthUnit::Feet),
    ("1 in = 1 m", 1.0, LengthUnit::Meters),
    ("1 in = 5 m", 5.0, LengthUnit::Meters),
    ("1 in = 10 m", 10.0, LengthUnit::Meters),
    ("1 cm = 1 m", 2.54, LengthUnit::Meters),
];

fn trim(v: f32, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

impl DrawingScale {
    pub fn label(&self) -> String {
        if let Some((name, ..)) = PRESETS.iter().find(|(_, r, u)| (*r - self.real_per_inch).abs() < 0.001 && *u == self.unit) {
            return name.to_string();
        }
        format!("1 in = {} {}", trim(self.real_per_inch, 3), self.unit.short())
    }

    /// A length on the page, in real units: feet as 12' 6", the rest as a number and a unit.
    pub fn length_text(&self, page_px: f32) -> String {
        let real = page_px / PX_PER_INCH * self.real_per_inch;
        match self.unit {
            LengthUnit::Feet => {
                let total_in = (real * 12.0).round().max(0.0) as i64;
                let (ft, inch) = (total_in / 12, total_in % 12);
                match (ft, inch) {
                    (0, i) => format!("{i}\""),
                    (f, 0) => format!("{f}'"),
                    (f, i) => format!("{f}' {i}\""),
                }
            }
            LengthUnit::Millimeters => format!("{} mm", real.round()),
            u => format!("{} {}", trim(real, 2), u.short()),
        }
    }
}

/// A length in real units for a page with (or without) a scale; without one it's inches on the page.
pub fn length_text(scale: Option<&DrawingScale>, page_px: f32) -> String {
    match scale {
        Some(s) => s.length_text(page_px),
        None => DrawingScale { real_per_inch: 1.0, unit: LengthUnit::Inches }.length_text(page_px),
    }
}

impl Page {
    /// Dimension lines show their own length in the page's real units.
    pub fn refresh_dimensions(&mut self) {
        let updates: Vec<(u64, String)> = self
            .connectors
            .iter()
            .filter(|c| c.dimension)
            .map(|c| {
                let ((a, _), (b, _)) = self.connector_ends(c);
                (c.id, length_text(self.scale.as_ref(), a.distance(b)))
            })
            .collect();
        for (id, text) in updates {
            if let Some(c) = self.connectors.iter_mut().find(|c| c.id == id)
                && c.text != text {
                    c.text = text;
                }
        }
    }
}

impl App {
    /// A dimension line in the middle of the view: drag its ends to what you want to measure.
    pub fn add_dimension(&mut self) {
        self.checkpoint();
        let at = self.view_center_page();
        let id = self.doc.alloc_id();
        let mut c = Connector::new(id, End::Free(at - vec2(100.0, 0.0)), End::Free(at + vec2(100.0, 0.0)), Routing::Straight);
        c.start_arrow = ArrowHead::Filled;
        c.end_arrow = ArrowHead::Filled;
        c.style.line = Color32::from_gray(60);
        c.style.line_width = 1.0;
        c.style.font_size = 11.0;
        c.style.text_color = Color32::from_gray(20);
        c.dimension = true;
        self.cur_mut().connectors.push(c);
        self.cur_mut().refresh_dimensions();
        self.selection = vec![Sel::Conn(id)];
        self.status = "Dimension line added \u{2014} drag its ends to measure; it reads in the page's drawing scale".into();
    }

    pub fn set_scale(&mut self, scale: Option<DrawingScale>, all_pages: bool) {
        self.checkpoint();
        if all_pages {
            for p in &mut self.doc.pages {
                p.scale = scale.clone();
            }
        } else {
            self.cur_mut().scale = scale.clone();
        }
        for p in &mut self.doc.pages {
            p.refresh_dimensions();
        }
        self.status = match &scale {
            Some(s) => format!("Drawing scale: {}", s.label()),
            None => "Drawing scale removed".into(),
        };
    }

    pub fn scale_window(&mut self, ctx: &egui::Context) {
        if !self.scale_open {
            return;
        }
        let mut open = true;
        let current = self.cur().scale.clone();
        let mut chosen: Option<Option<DrawingScale>> = None;
        let mut custom = self.scale_draft.clone();
        let mut all = self.scale_all_pages;
        crate::app::window("Drawing scale").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("How much real distance one inch of the printed page stands for. Dimension lines and {scale} follow it.")).size(11.0).color(Color32::from_gray(100)));
            ui.label(match current.as_ref() {
                Some(s) => format!("{} {}", crate::locale::t("This page:"), s.label()),
                None => crate::locale::t("This page: no scale (dimensions read in inches on the page)").into_owned(),
            });
            ui.horizontal_wrapped(|ui| {
                for (name, r, u) in PRESETS {
                    let on = current.as_ref().is_some_and(|c| (c.real_per_inch - r).abs() < 0.001 && c.unit == u);
                    if ui.selectable_label(on, name).clicked() {
                        chosen = Some(Some(DrawingScale { real_per_inch: r, unit: u }));
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("1 inch on the page ="));
                ui.add(egui::DragValue::new(&mut custom.real_per_inch).speed(0.1).range(0.01..=100_000.0));
                egui::ComboBox::from_id_salt("scale-unit").selected_text(custom.unit.long()).show_ui(ui, |ui| {
                    for u in LengthUnit::ALL {
                        ui.selectable_value(&mut custom.unit, u, u.long());
                    }
                });
                if ui.add(crate::app::primary_button(&*crate::locale::t("Use"))).clicked() {
                    chosen = Some(Some(custom.clone()));
                }
            });
            ui.checkbox(&mut all, &*crate::locale::t("Apply to every page"));
            if ui.button(&*crate::locale::t("Remove the scale")).clicked() {
                chosen = Some(None);
            }
        });
        self.scale_draft = custom;
        self.scale_all_pages = all;
        if let Some(c) = chosen {
            self.set_scale(c, all);
        }
        if !open {
            self.scale_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn lengths_read_in_real_units() {
        let ft = DrawingScale { real_per_inch: 4.0, unit: LengthUnit::Feet };
        // 3 inches of page at 1 in = 4 ft is 12 ft; 3.125 in is 12' 6".
        assert_eq!(ft.length_text(3.0 * 96.0), "12'");
        assert_eq!(ft.length_text(3.125 * 96.0), "12' 6\"");
        assert_eq!(ft.length_text(0.125 * 96.0), "6\"");
        assert_eq!(DrawingScale { real_per_inch: 5.0, unit: LengthUnit::Meters }.length_text(96.0 * 2.5), "12.5 m");
        assert_eq!(DrawingScale { real_per_inch: 100.0, unit: LengthUnit::Millimeters }.length_text(96.0), "100 mm");
        assert_eq!(length_text(None, 192.0), "2 in", "no scale: inches on the page");
        assert_eq!(ft.label(), "1/4 in = 1 ft");
        assert_eq!(DrawingScale { real_per_inch: 3.0, unit: LengthUnit::Meters }.label(), "1 in = 3 m");
    }

    #[test]
    fn dimension_lines_measure_themselves_and_follow_the_scale() {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app.add_dimension();
        let id = app.cur().connectors[0].id;
        assert!(app.cur().connectors[0].dimension);
        assert_eq!(app.cur().connectors[0].text, "2.08 in", "200 px with no scale");
        app.set_scale(Some(DrawingScale { real_per_inch: 4.0, unit: LengthUnit::Feet }), false);
        assert_eq!(app.cur().connector(id).unwrap().text, "8' 4\"");
        // Moving an end changes the reading.
        app.cur_mut().connectors[0].to = End::Free(pos2(400.0, 300.0) + vec2(100.0, 0.0));
        app.cur_mut().refresh_dimensions();
        assert_ne!(app.cur().connector(id).unwrap().text, "8' 4\"");
        // A scale applies to the page, or to every page.
        app.doc.pages.push(Page::new("Second".into()));
        assert!(app.doc.pages[1].scale.is_none());
        app.set_scale(Some(DrawingScale { real_per_inch: 1.0, unit: LengthUnit::Meters }), true);
        assert!(app.doc.pages[1].scale.is_some());
        // The {scale} field says it.
        assert_eq!(crate::fields::resolve("Scale: {scale}", &app.field_ctx(0)), "Scale: 1 in = 1 m");
        // It's saved in the drawing and in a Visio file, and the dimension line stays a dimension line.
        let path = std::env::temp_dir().join("ds_scale.vsdx");
        crate::vsdx_write::write(&app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[0].scale, Some(DrawingScale { real_per_inch: 1.0, unit: LengthUnit::Meters }));
        assert!(back.pages[0].connectors.iter().any(|c| c.dimension));
    }
}
