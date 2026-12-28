// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Data-driven visuals: a shape's own data decides a bar, an icon or a badge drawn on it. For example a
//! "CPU" field of 85 fills a bar most of the way and turns it red, a "Status" of Down shows a red cross,
//! and a "VLANs" field shows its value in a small badge on the corner. Set up per page from Data >
//! Data Visuals; they are drawn on screen, in picture and PDF exports, and kept in the .diagram and .vsdx
//! file (Crosspatch restores them; Visio itself does not draw them).

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Stroke, epaint::PathShape, pos2, vec2};
use serde::{Deserialize, Serialize};

pub const GOOD: Color32 = Color32::from_rgb(0x3B, 0xA5, 0x5C);
pub const WARN: Color32 = Color32::from_rgb(0xF0, 0xA5, 0x00);
pub const BAD: Color32 = Color32::from_rgb(0xD9, 0x3B, 0x3B);
const NEUTRAL: Color32 = Color32::from_rgb(0x2B, 0x7C, 0xE0);
/// Most visuals one page can have (each is one row in the window and one mark per shape).
pub const MAX_VISUALS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisualKind {
    /// A bar over the shape that fills from the field's number.
    Bar,
    /// A round traffic light.
    TrafficLight,
    /// A tick, a warning triangle or a cross.
    StatusMark,
    /// A triangle pointing up, along or down.
    Arrow,
    /// The value itself in a small badge on the corner.
    Badge,
}

impl VisualKind {
    pub const ALL: [VisualKind; 5] = [VisualKind::Bar, VisualKind::TrafficLight, VisualKind::StatusMark, VisualKind::Arrow, VisualKind::Badge];

    pub fn label(self) -> &'static str {
        match self {
            VisualKind::Bar => "Data bar",
            VisualKind::TrafficLight => "Traffic light",
            VisualKind::StatusMark => "Tick / warning / cross",
            VisualKind::Arrow => "Up / along / down arrow",
            VisualKind::Badge => "Badge with the value",
        }
    }
}

/// One visual: which field drives it, how it looks, and where the number turns amber and red.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DataVisual {
    pub field: String,
    pub kind: VisualKind,
    /// The numbers a full and an empty bar stand for.
    pub min: f32,
    pub max: f32,
    /// A number at or past `warn` is amber and at or past `crit` red (below them when `higher_is_worse` is off).
    pub warn: f32,
    pub crit: f32,
    pub higher_is_worse: bool,
}

impl DataVisual {
    pub fn new(field: &str, kind: VisualKind) -> Self {
        DataVisual { field: field.into(), kind, min: 0.0, max: 100.0, warn: 70.0, crit: 90.0, higher_is_worse: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Good,
    Warn,
    Bad,
}

impl Level {
    pub fn color(self) -> Color32 {
        match self {
            Level::Good => GOOD,
            Level::Warn => WARN,
            Level::Bad => BAD,
        }
    }
}

/// A field's value as a number ("73", "73%", " 4.5 ").
pub fn number(value: &str) -> Option<f32> {
    let v: f32 = value.trim().trim_end_matches('%').trim().parse().ok()?;
    v.is_finite().then_some(v)
}

/// How good a value is: by the thresholds for a number, by well-known words for text ("Up", "Down", "Maintenance"...).
pub fn level(v: &DataVisual, value: &str) -> Option<Level> {
    if let Some(n) = number(value) {
        let past = |limit: f32| if v.higher_is_worse { n >= limit } else { n <= limit };
        return Some(if past(v.crit) {
            Level::Bad
        } else if past(v.warn) {
            Level::Warn
        } else {
            Level::Good
        });
    }
    let t = value.trim().to_ascii_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| t == *w || t.starts_with(&format!("{w} ")));
    if is(&["up", "ok", "good", "healthy", "active", "online", "yes", "true", "running", "pass", "passed"]) {
        Some(Level::Good)
    } else if is(&["warn", "warning", "maintenance", "degraded", "partial", "unknown", "standby", "pending"]) {
        Some(Level::Warn)
    } else if is(&["down", "fail", "failed", "error", "offline", "no", "false", "critical", "stopped", "alarm"]) {
        Some(Level::Bad)
    } else {
        None
    }
}

/// A drawn piece in page coordinates, the same for the screen, SVG and PDF.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Poly { pts: Vec<Pos2>, closed: bool, fill: Option<Color32>, line: Option<(Color32, f32)> },
    /// Text centered on `at`.
    Text { at: Pos2, text: String, size: f32, color: Color32 },
}

const SLOT: f32 = 15.0;
const ICON: f32 = 6.0;
const BAR_H: f32 = 10.0;

fn circle(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..20).map(|i| c + vec2((i as f32 / 20.0 * std::f32::consts::TAU).cos(), (i as f32 / 20.0 * std::f32::consts::TAU).sin()) * r).collect()
}

fn rect_pts(r: Rect) -> Vec<Pos2> {
    vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
}

/// The marks one visual puts on a shape. `slot` is how many corner icons came before it, `bar` how many bars.
pub fn marks_for(v: &DataVisual, s: &Shape, slot: usize, bar: usize) -> Vec<Mark> {
    let Some(value) = s.data.iter().find(|d| d.label == v.field).map(|d| d.value.trim().to_string()).filter(|d| !d.is_empty()) else { return Vec::new() };
    let b = s.bounds();
    let white = Some((Color32::WHITE, 1.2));
    let at = pos2(b.max.x - ICON - slot as f32 * SLOT, b.min.y - 2.0);
    let mut out = Vec::new();
    match v.kind {
        VisualKind::Bar => {
            let Some(n) = number(&value) else { return out };
            let span = (v.max - v.min).abs().max(1e-6);
            let frac = ((n - v.min) / span).clamp(0.0, 1.0);
            let w = b.width().max(40.0);
            let x0 = b.center().x - w / 2.0;
            let y1 = b.min.y - 4.0 - bar as f32 * (BAR_H + 3.0);
            let track = Rect::from_min_max(pos2(x0, y1 - BAR_H), pos2(x0 + w, y1));
            out.push(Mark::Poly { pts: rect_pts(track), closed: true, fill: Some(Color32::from_gray(232)), line: Some((Color32::from_gray(150), 0.75)) });
            if frac > 0.0 {
                let col = level(v, &value).map_or(NEUTRAL, Level::color);
                out.push(Mark::Poly { pts: rect_pts(Rect::from_min_max(track.min, pos2(x0 + w * frac, y1))), closed: true, fill: Some(col), line: None });
            }
            out.push(Mark::Text { at: track.center(), text: value, size: 8.0, color: Color32::from_gray(25) });
        }
        VisualKind::TrafficLight => {
            let Some(l) = level(v, &value) else { return out };
            out.push(Mark::Poly { pts: circle(at, ICON), closed: true, fill: Some(l.color()), line: white });
        }
        VisualKind::StatusMark => {
            let Some(l) = level(v, &value) else { return out };
            match l {
                Level::Good => {
                    out.push(Mark::Poly { pts: circle(at, ICON), closed: true, fill: Some(GOOD), line: white });
                    out.push(Mark::Poly { pts: vec![at + vec2(-3.0, 0.2), at + vec2(-0.8, 2.6), at + vec2(3.4, -2.6)], closed: false, fill: None, line: Some((Color32::WHITE, 1.8)) });
                }
                Level::Warn => {
                    out.push(Mark::Poly { pts: vec![at + vec2(0.0, -ICON - 1.0), at + vec2(ICON + 1.5, ICON), at + vec2(-ICON - 1.5, ICON)], closed: true, fill: Some(WARN), line: white });
                    out.push(Mark::Text { at: at + vec2(0.0, 1.8), text: "!".into(), size: 8.5, color: Color32::WHITE });
                }
                Level::Bad => {
                    out.push(Mark::Poly { pts: circle(at, ICON), closed: true, fill: Some(BAD), line: white });
                    out.push(Mark::Poly { pts: vec![at + vec2(-2.6, -2.6), at + vec2(2.6, 2.6)], closed: false, fill: None, line: Some((Color32::WHITE, 1.8)) });
                    out.push(Mark::Poly { pts: vec![at + vec2(-2.6, 2.6), at + vec2(2.6, -2.6)], closed: false, fill: None, line: Some((Color32::WHITE, 1.8)) });
                }
            }
        }
        VisualKind::Arrow => {
            let Some(l) = level(v, &value) else { return out };
            let r = ICON + 0.5;
            // Good points up, amber points along, red points down.
            let pts = match l {
                Level::Good => vec![at + vec2(0.0, -r), at + vec2(r, r * 0.8), at + vec2(-r, r * 0.8)],
                Level::Warn => vec![at + vec2(r, 0.0), at + vec2(-r * 0.8, r), at + vec2(-r * 0.8, -r)],
                Level::Bad => vec![at + vec2(0.0, r), at + vec2(r, -r * 0.8), at + vec2(-r, -r * 0.8)],
            };
            out.push(Mark::Poly { pts, closed: true, fill: Some(l.color()), line: white });
        }
        VisualKind::Badge => {
            let text: String = value.chars().take(8).collect();
            let w = (text.chars().count() as f32 * 5.4 + 8.0).max(2.0 * ICON);
            let r = Rect::from_center_size(pos2(b.max.x - w / 2.0 + 3.0, b.min.y - 2.0) - vec2(slot as f32 * (w + 3.0), 0.0), vec2(w, 2.0 * ICON));
            let col = level(v, &value).map_or(NEUTRAL, Level::color);
            // A pill: the rectangle with its corners cut.
            let c = 3.5;
            let pts = vec![r.left_top() + vec2(c, 0.0), r.right_top() + vec2(-c, 0.0), r.right_top() + vec2(0.0, c), r.right_bottom() + vec2(0.0, -c), r.right_bottom() + vec2(-c, 0.0), r.left_bottom() + vec2(c, 0.0), r.left_bottom() + vec2(0.0, -c), r.left_top() + vec2(0.0, c)];
            out.push(Mark::Poly { pts, closed: true, fill: Some(col), line: white });
            out.push(Mark::Text { at: r.center(), text, size: 8.5, color: Color32::WHITE });
        }
    }
    out
}

/// Every mark for one shape: bars stack upwards over it, corner icons and badges run leftwards from its top-right corner.
pub fn shape_marks(page: &Page, s: &Shape) -> Vec<Mark> {
    let (mut slot, mut bar) = (0, 0);
    let mut out = Vec::new();
    for v in &page.data_visuals {
        let m = marks_for(v, s, slot, bar);
        if m.is_empty() {
            continue;
        }
        if v.kind == VisualKind::Bar {
            bar += 1;
        } else {
            slot += 1;
        }
        out.extend(m);
    }
    out
}

/// Shapes that carry visuals (not hidden, not containers' own frames).
pub fn visible_shapes(page: &Page) -> impl Iterator<Item = &Shape> {
    page.shapes.iter().filter(move |s| !page.layer_hidden(s.layer) && !s.kind.is_container())
}

pub fn draw_data_visuals(app: &App, painter: &Painter, view: &View) {
    let page = app.cur();
    if page.data_visuals.is_empty() {
        return;
    }
    for s in visible_shapes(page) {
        for m in shape_marks(page, s) {
            match m {
                Mark::Poly { pts, closed, fill, line } => {
                    let v: Vec<Pos2> = pts.iter().map(|p| view.to_screen(*p)).collect();
                    let stroke = line.map_or(Stroke::NONE, |(c, w)| Stroke::new((w * view.zoom).max(0.6), c));
                    match (fill, closed) {
                        (Some(f), true) => {
                            painter.add(PathShape::convex_polygon(v, f, stroke));
                        }
                        (_, true) => {
                            painter.add(PathShape::closed_line(v, stroke));
                        }
                        _ => {
                            painter.add(PathShape::line(v, stroke));
                        }
                    }
                }
                Mark::Text { at, text, size, color } => {
                    let font = FontId::proportional((size * view.zoom).max(4.0));
                    painter.text(view.to_screen(at), Align2::CENTER_CENTER, text, font, color);
                }
            }
        }
    }
}

impl App {
    /// The "Data Visuals" window: one row per visual.
    pub fn visuals_window(&mut self, ctx: &egui::Context) {
        if !self.net.visuals_open {
            return;
        }
        let mut open = true;
        let labels = self.data_labels();
        let mut list = self.cur().data_visuals.clone();
        let before = list.clone();
        crate::app::window("Data Visuals").open(&mut open).resizable(false).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("A shape's data draws a bar, icon or badge on it: a number is judged by the limits below, words like Up / Down / Maintenance by their meaning.")).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(4.0);
            let mut remove = None;
            for (i, v) in list.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(("visfield", i)).selected_text(&v.field).width(110.0).show_ui(ui, |ui| {
                        for l in &labels {
                            ui.selectable_value(&mut v.field, l.clone(), l);
                        }
                    });
                    egui::ComboBox::from_id_salt(("viskind", i)).selected_text(v.kind.label()).width(170.0).show_ui(ui, |ui| {
                        for k in VisualKind::ALL {
                            ui.selectable_value(&mut v.kind, k, k.label());
                        }
                    });
                    if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Remove this visual")).clicked() {
                        remove = Some(i);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    if v.kind == VisualKind::Bar {
                        ui.label(&*crate::locale::t("empty at"));
                        ui.add(egui::DragValue::new(&mut v.min).speed(1.0));
                        ui.label(&*crate::locale::t("full at"));
                        ui.add(egui::DragValue::new(&mut v.max).speed(1.0));
                    }
                    ui.label(if v.higher_is_worse { "amber from" } else { "amber down to" });
                    ui.add(egui::DragValue::new(&mut v.warn).speed(1.0));
                    ui.label(if v.higher_is_worse { "red from" } else { "red down to" });
                    ui.add(egui::DragValue::new(&mut v.crit).speed(1.0));
                    ui.checkbox(&mut v.higher_is_worse, &*crate::locale::t("high is bad")).on_hover_text(&*crate::locale::t("On: a big number is bad (CPU load). Off: a small number is bad (free space, signal)."));
                });
                ui.separator();
            }
            if let Some(i) = remove {
                list.remove(i);
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(list.len() < MAX_VISUALS, crate::app::primary_button(&*crate::locale::t("+ Add visual"))).clicked() {
                    let field = labels.iter().find(|l| l.eq_ignore_ascii_case("Status")).or(labels.first()).cloned().unwrap_or_else(|| "Status".into());
                    let kind = if labels.is_empty() || field.eq_ignore_ascii_case("Status") { VisualKind::StatusMark } else { VisualKind::Bar };
                    list.push(DataVisual::new(&field, kind));
                }
                if !list.is_empty() && ui.button(&*crate::locale::t("Remove all")).clicked() {
                    list.clear();
                }
            });
            if labels.is_empty() {
                ui.label(RichText::new(&*crate::locale::t("No shape data on this page yet: add some with right-click > Edit Data, or link a spreadsheet.")).size(11.0).color(Color32::from_gray(110)));
            }
        });
        if list != before {
            self.checkpoint();
            self.cur_mut().data_visuals = list;
        }
        self.net.visuals_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(field: &str, value: &str) -> Shape {
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
        s.data.push(DataField { label: field.into(), value: value.into() });
        s
    }

    #[test]
    fn numbers_are_judged_by_the_limits_and_words_by_their_meaning() {
        let mut v = DataVisual::new("CPU", VisualKind::Bar);
        assert_eq!(level(&v, "40"), Some(Level::Good));
        assert_eq!(level(&v, "75%"), Some(Level::Warn));
        assert_eq!(level(&v, "90"), Some(Level::Bad));
        // Free space: low is bad.
        v.higher_is_worse = false;
        v.warn = 30.0;
        v.crit = 10.0;
        assert_eq!(level(&v, "80"), Some(Level::Good));
        assert_eq!(level(&v, "25"), Some(Level::Warn));
        assert_eq!(level(&v, "5"), Some(Level::Bad));
        assert_eq!(level(&v, "Up"), Some(Level::Good));
        assert_eq!(level(&v, "maintenance window"), Some(Level::Warn));
        assert_eq!(level(&v, "DOWN"), Some(Level::Bad));
        assert_eq!(level(&v, "banana"), None);
        assert_eq!(number("n/a"), None);
        assert_eq!(number("inf"), None, "an infinite number is no number");
    }

    #[test]
    fn a_bar_fills_in_proportion_and_takes_the_color_of_its_level() {
        let v = DataVisual::new("CPU", VisualKind::Bar);
        let s = device("CPU", "95");
        let m = marks_for(&v, &s, 0, 0);
        assert_eq!(m.len(), 3, "track, fill, value");
        let Mark::Poly { pts: track, .. } = &m[0] else { panic!() };
        let Mark::Poly { pts: fill, fill: Some(col), .. } = &m[1] else { panic!() };
        assert_eq!(*col, BAD);
        let (tw, fw) = (track[1].x - track[0].x, fill[1].x - fill[0].x);
        assert!((fw / tw - 0.95).abs() < 0.01, "{fw} of {tw}");
        // A word, or an empty value, draws no bar; a second bar stacks above the first.
        assert!(marks_for(&v, &device("CPU", "Up"), 0, 0).is_empty() && marks_for(&v, &device("CPU", ""), 0, 0).is_empty());
        let (Mark::Poly { pts: a, .. }, Mark::Poly { pts: b, .. }) = (&marks_for(&v, &s, 0, 0)[0], &marks_for(&v, &s, 0, 1)[0]) else { panic!() };
        assert!(b[0].y < a[0].y);
    }

    #[test]
    fn icons_follow_the_status_and_badges_show_the_value() {
        let sm = DataVisual::new("Status", VisualKind::StatusMark);
        assert!(marks_for(&sm, &device("Status", "Down"), 0, 0).iter().any(|m| matches!(m, Mark::Poly { fill: Some(c), .. } if *c == BAD)));
        assert!(marks_for(&sm, &device("Status", "Up"), 0, 0).iter().any(|m| matches!(m, Mark::Poly { fill: Some(c), .. } if *c == GOOD)));
        assert!(marks_for(&sm, &device("Status", "Maintenance"), 0, 0).iter().any(|m| matches!(m, Mark::Poly { fill: Some(c), .. } if *c == WARN)));
        assert!(marks_for(&sm, &device("Status", "who knows"), 0, 0).is_empty(), "an unknown word shows nothing rather than a guess");
        let badge = DataVisual::new("VLANs", VisualKind::Badge);
        let m = marks_for(&badge, &device("VLANs", "10,20,30"), 0, 0);
        assert!(m.iter().any(|m| matches!(m, Mark::Text { text, .. } if text == "10,20,30")));
        // A long value is cut short so the badge stays a badge.
        let long = marks_for(&badge, &device("VLANs", "1,2,3,4,5,6,7,8,9,10,11"), 0, 0);
        assert!(long.iter().any(|m| matches!(m, Mark::Text { text, .. } if text.chars().count() == 8)));
    }

    #[test]
    fn several_visuals_on_one_shape_do_not_sit_on_top_of_each_other() {
        let mut p = Page::new("P".into());
        let mut s = device("Status", "Down");
        s.data.push(DataField { label: "CPU".into(), value: "50".into() });
        s.data.push(DataField { label: "Ports".into(), value: "48".into() });
        p.shapes.push(s.clone());
        p.data_visuals = vec![DataVisual::new("Status", VisualKind::TrafficLight), DataVisual::new("Ports", VisualKind::Badge), DataVisual::new("CPU", VisualKind::Bar)];
        let first = marks_for(&p.data_visuals[0], &s, 0, 0);
        let second = marks_for(&p.data_visuals[1], &s, 1, 0);
        let (Mark::Poly { pts: a, .. }, Mark::Poly { pts: b, .. }) = (&first[0], &second[0]) else { panic!() };
        let (ca, cb) = (a.iter().map(|p| p.x).sum::<f32>() / a.len() as f32, b.iter().map(|p| p.x).sum::<f32>() / b.len() as f32);
        assert!(ca - cb > 8.0, "the badge sits to the left of the light: {ca} {cb}");
        assert_eq!(shape_marks(&p, &s).len(), first.len() + second.len() + marks_for(&p.data_visuals[2], &s, 2, 0).len());
        assert!(shape_marks(&Page::new("Q".into()), &s).is_empty());
    }

    #[test]
    fn visuals_reach_the_picture_and_pdf_exports_and_survive_saving() {
        let mut doc = Document::blank();
        let mut s = device("CPU", "88");
        s.data.push(DataField { label: "Status".into(), value: "Down".into() });
        doc.pages[0].shapes.push(s);
        doc.pages[0].data_visuals = vec![DataVisual::new("CPU", VisualKind::Bar), DataVisual::new("Status", VisualKind::StatusMark)];
        let svg = crate::export::page_to_svg(&doc.pages[0], &Default::default());
        assert!(svg.contains("#d93b3b") && svg.contains(">88<"), "the bar and its value are in the picture");
        let plain = crate::export::page_to_svg(&Document::blank().pages[0], &Default::default());
        assert!(!plain.contains(">88<"));
        // The .diagram format keeps them.
        let json = serde_json::to_string(&doc).unwrap();
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pages[0].data_visuals, doc.pages[0].data_visuals);
        // So does a Visio file when Crosspatch reads it back.
        let path = std::env::temp_dir().join("ds_visuals.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let again = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(again.pages[0].data_visuals, doc.pages[0].data_visuals);
        assert_eq!(again.pages[0].shapes.len(), 1);
    }
}
