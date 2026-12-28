// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tags and hover tips.
//!
//! A tag is a word you put on shapes to find them again ("core", "dmz", "end of life", "needs review"). Tags are kept as an ordinary shape-data field named
//! "Tags", comma separated, so they are saved in Visio files with the rest of the shape data, travel with copy and paste, show in exports and are found by Find.
//! The Tags window adds or removes a tag on everything selected, and lists the tags on the page: a click selects every shape that has one.
//!
//! The hover tip is what shows when the pointer rests on a shape that has shape data: its name and its fields (address, VLAN, tags...), so a detail can be
//! read without selecting the shape and opening the Format panel.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};

/// The shape-data field that holds a shape's tags.
pub const TAGS_LABEL: &str = "Tags";
const MAX_TAG_CHARS: usize = 40;
const MAX_TAGS_PER_SHAPE: usize = 30;
/// Rows a hover tip shows before it says how many more there are.
const TIP_ROWS: usize = 8;
const TIP_VALUE_CHARS: usize = 60;

fn is_tags_field(d: &DataField) -> bool {
    d.label.trim().eq_ignore_ascii_case(TAGS_LABEL)
}

/// Words typed or stored as "a, b; c" as a list of tags: trimmed, no empties, no repeats (capital letters don't matter), each kept to a sensible length.
pub fn parse_tags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split([',', ';', '\n']) {
        let t: String = raw.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TAG_CHARS).collect();
        if !t.is_empty() && !out.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out.truncate(MAX_TAGS_PER_SHAPE);
    out
}

/// The tags on a shape.
pub fn tags_of(s: &Shape) -> Vec<String> {
    s.data.iter().filter(|d| is_tags_field(d)).flat_map(|d| parse_tags(&d.value)).fold(Vec::new(), |mut acc, t| {
        if !acc.iter().any(|x: &String| x.to_lowercase() == t.to_lowercase()) {
            acc.push(t);
        }
        acc
    })
}

/// Give a shape exactly these tags (the field is made when there are some and taken away when there are none).
pub fn set_tags(s: &mut Shape, tags: &[String]) {
    let value = tags.join(", ");
    s.data.retain(|d| !(is_tags_field(d) && d.value.trim().is_empty()));
    match s.data.iter().position(is_tags_field) {
        Some(i) if tags.is_empty() => {
            s.data.remove(i);
            s.data.retain(|d| !is_tags_field(d));
        }
        Some(i) => {
            s.data[i].value = value;
            // A second Tags field would only disagree with the first.
            let mut seen = false;
            s.data.retain(|d| !is_tags_field(d) || !std::mem::replace(&mut seen, true));
        }
        None if tags.is_empty() => {}
        None => s.data.push(DataField { label: TAGS_LABEL.into(), value }),
    }
}

fn shorten(text: &str, chars: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= chars { flat } else { format!("{}\u{2026}", flat.chars().take(chars).collect::<String>().trim_end()) }
}

/// What the hover tip of a shape says: its name (first line of its text), then its shape-data fields. None when the shape has no data to show.
pub fn hover_tip(s: &Shape) -> Option<(String, Vec<(String, String)>)> {
    let rows: Vec<(String, String)> = s.data.iter().filter(|d| !d.value.trim().is_empty()).map(|d| (shorten(&d.label, 30), shorten(&d.value, TIP_VALUE_CHARS))).collect();
    if rows.is_empty() {
        return None;
    }
    let title = shorten(s.text.lines().find(|l| !l.trim().is_empty()).unwrap_or(""), 60);
    let mut shown: Vec<(String, String)> = rows.iter().take(TIP_ROWS).cloned().collect();
    if rows.len() > TIP_ROWS {
        shown.push((String::new(), format!("+{} more", rows.len() - TIP_ROWS)));
    }
    Some((title, shown))
}

impl App {
    /// Put these tags on every selected shape. Returns how many shapes were given at least one new tag.
    pub fn add_tags(&mut self, input: &str) -> usize {
        let new = parse_tags(input);
        let ids = self.selected_shapes();
        if new.is_empty() || ids.is_empty() {
            return 0;
        }
        self.checkpoint();
        let mut changed = 0;
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            let mut have = tags_of(s);
            let before = have.len();
            for t in &new {
                if !have.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                    have.push(t.clone());
                }
            }
            have.truncate(MAX_TAGS_PER_SHAPE);
            if have.len() != before {
                set_tags(s, &have);
                changed += 1;
            }
        }
        if changed == 0 {
            self.undo.pop();
        }
        changed
    }

    /// Take these tags off every selected shape. Returns how many shapes lost at least one.
    pub fn remove_tags(&mut self, input: &str) -> usize {
        let gone: Vec<String> = parse_tags(input).iter().map(|t| t.to_lowercase()).collect();
        let ids = self.selected_shapes();
        if gone.is_empty() || ids.is_empty() {
            return 0;
        }
        self.checkpoint();
        let mut changed = 0;
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            let have = tags_of(s);
            let keep: Vec<String> = have.iter().filter(|t| !gone.contains(&t.to_lowercase())).cloned().collect();
            if keep.len() != have.len() {
                set_tags(s, &keep);
                changed += 1;
            }
        }
        if changed == 0 {
            self.undo.pop();
        }
        changed
    }

    /// Every tag on this page with the number of shapes that have it, in alphabetical order (capital letters don't matter; the first spelling found is shown).
    pub fn tag_counts(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for s in &self.cur().shapes {
            for t in tags_of(s) {
                match out.iter_mut().find(|(x, _)| x.to_lowercase() == t.to_lowercase()) {
                    Some((_, n)) => *n += 1,
                    None => out.push((t, 1)),
                }
            }
        }
        out.sort_by_key(|(t, _)| t.to_lowercase());
        out
    }

    /// Select every shape on this page that has the tag.
    pub fn select_by_tag(&mut self, tag: &str) -> usize {
        let want = tag.trim().to_lowercase();
        let page = self.cur();
        let ids: Vec<u64> = page.shapes.iter().filter(|s| !page.layer_blocked(s.layer) && tags_of(s).iter().any(|t| t.to_lowercase() == want)).map(|s| s.id).collect();
        self.selection = ids.iter().map(|id| Sel::Shape(*id)).collect();
        let n = ids.len();
        self.status = if n == 0 { "No shape on this page has that tag".into() } else { format!("Selected {n} shape{} tagged {tag}", if n == 1 { "" } else { "s" }) };
        n
    }

    pub fn tags_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.tags_open;
        let (mut add, mut remove, mut pick) = (false, false, None::<String>);
        let counts = self.tag_counts();
        let selected = self.selected_shapes().len();
        window("Tags").open(&mut open).collapsible(false).resizable(false).default_width(360.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("A tag is a word you put on shapes to find them again: core, dmz, needs review. Separate several with commas.")).size(11.0).color(Color32::from_gray(100)));
            ui.add_space(4.0);
            let r = ui.add(egui::TextEdit::singleline(&mut self.feat.tag_input).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("core, dmz")));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                ui.add_enabled_ui(selected > 0 && !self.feat.tag_input.trim().is_empty(), |ui| {
                    if ui.add(primary_button(&*crate::locale::t("Add to selected shapes"))).clicked() || (enter && selected > 0) {
                        add = true;
                    }
                    if ui.button(&*crate::locale::t("Remove from selected shapes")).clicked() {
                        remove = true;
                    }
                });
            });
            if selected == 0 {
                ui.label(RichText::new(&*crate::locale::t("Select one or more shapes first to add or remove tags.")).size(11.0).color(Color32::from_gray(110)));
            }
            ui.separator();
            ui.label(RichText::new(&*crate::locale::t("Tags on this page (click one to select its shapes)")).size(11.0).color(Color32::from_gray(110)));
            if counts.is_empty() {
                ui.label(&*crate::locale::t("No shape on this page has a tag yet."));
            }
            ui.horizontal_wrapped(|ui| {
                for (t, n) in &counts {
                    if ui.button(format!("{t} ({n})")).clicked() {
                        pick = Some(t.clone());
                    }
                }
            });
        });
        let input = self.feat.tag_input.clone();
        if add {
            let n = self.add_tags(&input);
            self.status = if n == 0 { "Those tags were already on the selected shapes".into() } else { format!("Tagged {n} shape{}", if n == 1 { "" } else { "s" }) };
        } else if remove {
            let n = self.remove_tags(&input);
            self.status = if n == 0 { "None of the selected shapes had those tags".into() } else { format!("Took the tags off {n} shape{}", if n == 1 { "" } else { "s" }) };
        }
        if let Some(t) = pick {
            self.select_by_tag(&t);
        }
        self.feat.tags_open = open;
    }
}

/// The tip for the shape under the pointer, shown after the usual pause. Nothing for a shape with no data, or while something is being dragged or typed.
pub fn show_hover_tip(app: &App, resp: &egui::Response, pointer_page: Option<egui::Pos2>) {
    if !app.hover_tips || app.presenting || app.editing.is_some() || !matches!(app.drag, Drag::None) {
        return;
    }
    let Some(pp) = pointer_page else { return };
    let page = app.cur();
    let Some(s) = page.hit_shape(pp).and_then(|id| page.shape(id)) else { return };
    // A line or handle under the pointer has its own meaning; the tip is for resting on a shape.
    let Some((title, rows)) = hover_tip(s) else { return };
    resp.clone().on_hover_ui_at_pointer(|ui| {
        ui.set_max_width(320.0);
        if !title.is_empty() {
            ui.label(RichText::new(title).strong());
        }
        egui::Grid::new("hover_tip").num_columns(2).spacing([8.0, 2.0]).show(ui, |ui| {
            for (label, value) in rows {
                if label.is_empty() {
                    ui.label(RichText::new(value).color(Color32::from_gray(110)));
                    ui.label("");
                } else {
                    ui.label(RichText::new(label).color(Color32::from_gray(110)));
                    ui.label(value);
                }
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn shape() -> Shape {
        Shape::new(1, ShapeKind::Rectangle, pos2(0.0, 0.0))
    }

    #[test]
    fn tags_are_parsed_cleaned_and_kept_to_a_sensible_size() {
        assert_eq!(parse_tags(" core , DMZ;core\n end   of life ,, "), ["core", "DMZ", "end of life"]);
        assert!(parse_tags("   ,;; ").is_empty());
        assert_eq!(parse_tags(&"x".repeat(500))[0].chars().count(), MAX_TAG_CHARS);
        let many = (0..100).map(|i| format!("t{i}")).collect::<Vec<_>>().join(",");
        assert_eq!(parse_tags(&many).len(), MAX_TAGS_PER_SHAPE);
    }

    #[test]
    fn tags_live_in_a_shape_data_field_that_is_made_and_removed_as_needed() {
        let mut s = shape();
        s.data.push(DataField { label: "IP".into(), value: "10.0.0.1".into() });
        set_tags(&mut s, &["core".into(), "dmz".into()]);
        assert_eq!(s.data.len(), 2);
        assert_eq!(s.data[1].label, "Tags");
        assert_eq!(s.data[1].value, "core, dmz");
        assert_eq!(tags_of(&s), ["core", "dmz"]);
        // A field typed by hand ("tags", other capitals, a duplicate) is read the same way and not doubled.
        s.data.push(DataField { label: " tags ".into(), value: "DMZ, edge".into() });
        assert_eq!(tags_of(&s), ["core", "dmz", "edge"]);
        set_tags(&mut s, &["only".into()]);
        assert_eq!(s.data.iter().filter(|d| d.label.trim().eq_ignore_ascii_case("tags")).count(), 1);
        set_tags(&mut s, &[]);
        assert_eq!(s.data.len(), 1, "no tags, no field");
        assert_eq!(s.data[0].label, "IP");
    }

    #[test]
    fn a_hover_tip_shows_name_and_filled_fields_only_and_says_how_many_more() {
        let mut s = shape();
        s.text = "core-sw1\nsecond line".into();
        assert!(hover_tip(&s).is_none(), "no data, no tip");
        s.data.push(DataField { label: "Empty".into(), value: "  ".into() });
        assert!(hover_tip(&s).is_none(), "empty fields don't count");
        s.data.push(DataField { label: "IP".into(), value: "10.0.0.1".into() });
        let (title, rows) = hover_tip(&s).unwrap();
        assert_eq!(title, "core-sw1");
        assert_eq!(rows, [("IP".to_string(), "10.0.0.1".to_string())]);
        for i in 0..12 {
            s.data.push(DataField { label: format!("F{i}"), value: "v".repeat(200) });
        }
        let (_, rows) = hover_tip(&s).unwrap();
        assert_eq!(rows.len(), TIP_ROWS + 1);
        assert!(rows.last().unwrap().1.starts_with("+5 more"), "{:?}", rows.last());
        assert!(rows[2].1.chars().count() <= TIP_VALUE_CHARS + 1, "long values are cut");
    }
}
