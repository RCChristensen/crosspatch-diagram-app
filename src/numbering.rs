// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Number Shapes: number the selected shapes in reading order (top row first, each row left to right) as 1, 2, 3 or A, B, C or a, b, c, with a prefix and a
//! first number you choose ("SW-", from 1: SW-1, SW-2...). The number goes in a "Number" shape data field and, if you want, in front of the label.
//! Used for labeling network devices, floor-plan rooms and anything else that needs a running number.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, RichText, pos2};

/// The shape data field the number is kept in.
pub const NUMBER_FIELD: &str = "Number";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Digits,
    UpperLetters,
    LowerLetters,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Digits, Style::UpperLetters, Style::LowerLetters];

    pub fn label(self) -> &'static str {
        match self {
            Style::Digits => "1, 2, 3",
            Style::UpperLetters => "A, B, C",
            Style::LowerLetters => "a, b, c",
        }
    }

    /// The `n`th number (counting from 1) in this style: 27 is "AA" in letters, as in a spreadsheet's columns.
    pub fn text(self, n: u64) -> String {
        match self {
            Style::Digits => n.to_string(),
            Style::UpperLetters | Style::LowerLetters => {
                let mut n = n.max(1);
                let mut out = Vec::new();
                while n > 0 {
                    n -= 1;
                    out.push((b'A' + (n % 26) as u8) as char);
                    n /= 26;
                }
                let s: String = out.into_iter().rev().collect();
                if self == Style::LowerLetters { s.to_lowercase() } else { s }
            }
        }
    }
}

/// The shapes' ids in reading order: rows from the top (shapes whose middles are within half a typical shape height of each other share a row), each row
/// left to right.
pub fn reading_order(shapes: &[(u64, eframe::egui::Pos2, f32)]) -> Vec<u64> {
    let mut v: Vec<(u64, eframe::egui::Pos2, f32)> = shapes.to_vec();
    if v.is_empty() {
        return Vec::new();
    }
    v.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    let mut heights: Vec<f32> = v.iter().map(|s| s.2).collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    let band = (heights[heights.len() / 2] * 0.5).max(1.0);
    let mut rows: Vec<Vec<(u64, eframe::egui::Pos2, f32)>> = Vec::new();
    for s in v {
        match rows.last_mut() {
            Some(row) if (s.1.y - row[0].1.y).abs() <= band => row.push(s),
            _ => rows.push(vec![s]),
        }
    }
    rows.into_iter().flat_map(|mut r| {
        r.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        r.into_iter().map(|s| s.0)
    }).collect()
}

/// The text of a label with a number written in front of it ("3 Core switch"), replacing a number this command wrote before.
fn with_number(text: &str, old: Option<&str>, new: &str) -> String {
    let body = match old {
        Some(o) if !o.is_empty() => text.strip_prefix(&format!("{o} ")).or_else(|| text.strip_prefix(o)).unwrap_or(text),
        _ => text,
    };
    if body.is_empty() { new.to_string() } else { format!("{new} {body}") }
}

impl App {
    /// Number the selected shapes. Returns how many were numbered.
    pub fn number_shapes(&mut self, start: i64, prefix: &str, style: Style, in_label: bool) -> usize {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            self.status = "Number Shapes: select the shapes to number first".into();
            return 0;
        }
        let page = self.cur();
        let info: Vec<(u64, eframe::egui::Pos2, f32)> = ids.iter().filter_map(|id| page.shape(*id)).filter(|s| !s.lock.text).map(|s| (s.id, s.center, s.size.y)).collect();
        let order = reading_order(&info);
        let prefix: String = prefix.chars().filter(|c| !c.is_control()).take(24).collect();
        self.checkpoint();
        for (k, id) in order.iter().enumerate() {
            let n = (start.max(0) as u64).saturating_add(k as u64);
            let number = format!("{prefix}{}", style.text(n));
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                let old = s.data.iter().find(|d| d.label == NUMBER_FIELD).map(|d| d.value.clone());
                match s.data.iter_mut().find(|d| d.label == NUMBER_FIELD) {
                    Some(d) => d.value = number.clone(),
                    None => s.data.push(DataField { label: NUMBER_FIELD.into(), value: number.clone() }),
                }
                if in_label {
                    let new_text = with_number(&s.text, old.as_deref(), &number);
                    // Formatting kept for the characters after the number (it is added at the front).
                    let added = new_text.chars().count() as isize - s.text.chars().count() as isize;
                    if added > 0 && !s.rich.is_empty() {
                        let lead = s.rich[0];
                        let mut r = vec![lead; added as usize];
                        r.extend(std::mem::take(&mut s.rich));
                        s.rich = r;
                    } else if added != 0 {
                        s.rich.clear();
                    }
                    s.text = new_text;
                }
            }
        }
        self.status = format!("Numbered {} shape{}", order.len(), if order.len() == 1 { "" } else { "s" });
        order.len()
    }

    pub fn number_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.num_open;
        let mut go = false;
        crate::app::window("Number Shapes").open(&mut open).resizable(false).default_width(300.0).default_pos(pos2(500.0, 200.0)).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Numbers the selected shapes in reading order: the top row first, each row left to right.")).size(11.0).weak());
            egui::Grid::new("num_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Prefix"));
                ui.add(egui::TextEdit::singleline(&mut self.feat.num_prefix).desired_width(120.0).hint_text(&*crate::locale::t("SW-")));
                ui.end_row();
                ui.label(&*crate::locale::t("Start at"));
                ui.add(egui::DragValue::new(&mut self.feat.num_start).range(0..=999_999));
                ui.end_row();
                ui.label(&*crate::locale::t("Style"));
                egui::ComboBox::from_id_salt("num_style").selected_text(Style::ALL[self.feat.num_style.min(2) as usize].label()).show_ui(ui, |ui| {
                    for (i, st) in Style::ALL.iter().enumerate() {
                        ui.selectable_value(&mut self.feat.num_style, i as u8, st.label());
                    }
                });
                ui.end_row();
            });
            ui.checkbox(&mut self.feat.num_in_label, &*crate::locale::t("Also write the number in front of each label"));
            if ui.add(crate::app::primary_button(&*crate::locale::t("Number the selected shapes"))).clicked() {
                go = true;
            }
        });
        self.feat.num_open = open;
        if go {
            let (start, prefix, style, label) = (self.feat.num_start, self.feat.num_prefix.clone(), Style::ALL[self.feat.num_style.min(2) as usize], self.feat.num_in_label);
            self.number_shapes(start, &prefix, style, label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn app_with(positions: &[(f32, f32)]) -> (App, Vec<u64>) {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let mut ids = Vec::new();
        for (i, (x, y)) in positions.iter().enumerate() {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(*x, *y));
            s.size = vec2(80.0, 40.0);
            s.text = format!("box{i}");
            a.cur_mut().shapes.push(s);
            ids.push(id);
        }
        a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        (a, ids)
    }

    #[test]
    fn numbers_run_in_reading_order_with_prefix_and_start() {
        // Drawn in a scrambled order: the second row's left box first.
        let (mut a, ids) = app_with(&[(100.0, 300.0), (400.0, 105.0), (100.0, 100.0), (250.0, 98.0), (420.0, 302.0)]);
        assert_eq!(a.number_shapes(5, "SW-", Style::Digits, false), 5);
        let num = |a: &App, id: u64| a.cur().shape(id).unwrap().data.iter().find(|d| d.label == NUMBER_FIELD).unwrap().value.clone();
        // Row one (y near 100): x 100, 250, 400; row two (y near 300): x 100, 420.
        assert_eq!([2, 3, 1, 0, 4].map(|k| num(&a, ids[k])), ["SW-5", "SW-6", "SW-7", "SW-8", "SW-9"]);
        assert_eq!(a.cur().shape(ids[0]).unwrap().text, "box0", "the label is left alone unless asked");
    }

    #[test]
    fn letters_count_like_spreadsheet_columns_and_the_label_can_carry_the_number() {
        assert_eq!((1..=4).map(|n| Style::UpperLetters.text(n)).collect::<Vec<_>>(), ["A", "B", "C", "D"]);
        assert_eq!([26, 27, 28, 52, 53].map(|n| Style::UpperLetters.text(n)), ["Z", "AA", "AB", "AZ", "BA"]);
        assert_eq!(Style::LowerLetters.text(2), "b");
        let (mut a, ids) = app_with(&[(100.0, 100.0), (300.0, 100.0)]);
        a.number_shapes(1, "", Style::Digits, true);
        assert_eq!(a.cur().shape(ids[0]).unwrap().text, "1 box0");
        // Numbering again replaces the number instead of piling a second one on.
        a.number_shapes(10, "", Style::Digits, true);
        assert_eq!(a.cur().shape(ids[0]).unwrap().text, "10 box0");
        assert_eq!(a.cur().shape(ids[1]).unwrap().text, "11 box1");
        a.do_undo();
        assert_eq!(a.cur().shape(ids[0]).unwrap().text, "1 box0");
        // Nothing selected says so; a control character in the prefix is dropped.
        a.selection.clear();
        assert_eq!(a.number_shapes(1, "", Style::Digits, false), 0);
        assert!(a.status.contains("select the shapes"));
    }
}
