// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Macros: a saved list of plain commands that repeats a job on the current page, such as "select every
//! device whose Status is Down, make it red and bold". Written in Data > Macros as one command per line and
//! kept between runs. The commands are the app's own and nothing outside is ever loaded or run, so a macro
//! can only do what you could do by hand; add-ins (outside code) are not supported on purpose.
//!
//! Commands (lines starting with # are notes):
//!   select all | select none | select where <field> = <value> | select text <words>
//!   set fill <color> | set line <color> | set text <words> | set width <n> | set height <n>
//!   set size <w> <h> | set data <field> = <value> | font size <n> | bold on | bold off
//!   align left|center|right|top|middle|bottom | distribute horizontally|vertically
//!   move <dx> <dy> | rotate <degrees> | duplicate | delete
//!   union | combine | fragment | intersect | subtract     (shape operations on the selection)
//! Colors are #RRGGBB or red, green, blue, orange, yellow, purple, gray, white, black.

use crate::app::*;
use crate::model::*;
use crate::shapeops::Op;
use eframe::egui::{self, Align2, Color32, RichText, vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_MACROS: usize = 50;
pub const MAX_COMMANDS: usize = 200;
pub const MAX_MACRO_CHARS: usize = 20_000;
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    SelectAll,
    SelectNone,
    SelectWhere(String, String),
    SelectText(String),
    Fill(Color32),
    Line(Color32),
    Text(String),
    Size(Option<f32>, Option<f32>),
    Data(String, String),
    FontSize(f32),
    Bold(bool),
    Align(String),
    Distribute(bool),
    Move(f32, f32),
    Rotate(f32),
    Duplicate,
    Delete,
    Operation(Op),
}

fn number(t: &str, what: &str) -> Result<f32, String> {
    t.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("\"{}\" is not a number for {what}", t.trim()))
}

fn color(t: &str) -> Result<Color32, String> {
    crate::shapesheet::parse_color(t).ok_or_else(|| format!("\"{}\" is not a color (use #RRGGBB or a name like red)", t.trim()))
}

fn parse_line(line: &str) -> Result<Option<Cmd>, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let (word, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(a, b)| (a, b.trim()));
    let w = word.to_ascii_lowercase();
    let rest_l = rest.to_ascii_lowercase();
    let arg = |n: usize| rest.split_whitespace().nth(n).unwrap_or("");
    let cmd = match w.as_str() {
        "select" => match rest_l.split_whitespace().next().unwrap_or("") {
            "all" => Cmd::SelectAll,
            "none" => Cmd::SelectNone,
            "where" => {
                let cond = rest.split_once(char::is_whitespace).map_or("", |(_, b)| b);
                let (f, v) = cond.split_once('=').ok_or("write it as: select where Field = value")?;
                Cmd::SelectWhere(f.trim().to_string(), v.trim().to_string())
            }
            "text" => Cmd::SelectText(rest.split_once(char::is_whitespace).map_or("", |(_, b)| b).trim().to_string()),
            _ => return Err("select what? (all, none, where Field = value, text words)".into()),
        },
        "set" => {
            let what = rest_l.split_whitespace().next().unwrap_or("");
            let value = rest.split_once(char::is_whitespace).map_or("", |(_, b)| b).trim();
            match what {
                "fill" => Cmd::Fill(color(value)?),
                "line" => Cmd::Line(color(value)?),
                "text" => Cmd::Text(value.to_string()),
                "width" => Cmd::Size(Some(number(value, "the width")?), None),
                "height" => Cmd::Size(None, Some(number(value, "the height")?)),
                "size" => Cmd::Size(Some(number(arg(1), "the width")?), Some(number(arg(2), "the height")?)),
                "data" => {
                    let (f, v) = value.split_once('=').ok_or("write it as: set data Field = value")?;
                    if f.trim().is_empty() {
                        return Err("set data needs a field name".into());
                    }
                    Cmd::Data(f.trim().to_string(), v.trim().to_string())
                }
                _ => return Err("set what? (fill, line, text, width, height, size, data)".into()),
            }
        }
        "font" => match rest_l.split_whitespace().next() {
            Some("size") => Cmd::FontSize(number(arg(1), "the font size")?.clamp(4.0, 200.0)),
            _ => return Err("write it as: font size 12".into()),
        },
        "bold" => match rest_l.as_str() {
            "on" => Cmd::Bold(true),
            "off" => Cmd::Bold(false),
            _ => return Err("write it as: bold on  or  bold off".into()),
        },
        "align" => match rest_l.as_str() {
            h @ ("left" | "center" | "right" | "top" | "middle" | "bottom") => Cmd::Align(h.to_string()),
            _ => return Err("align left, center, right, top, middle or bottom".into()),
        },
        "distribute" => match rest_l.as_str() {
            "horizontally" => Cmd::Distribute(true),
            "vertically" => Cmd::Distribute(false),
            _ => return Err("distribute horizontally or vertically".into()),
        },
        "move" => Cmd::Move(number(arg(0), "dx")?, number(arg(1), "dy")?),
        "rotate" => Cmd::Rotate(number(arg(0), "the angle")?),
        "duplicate" => Cmd::Duplicate,
        "delete" => Cmd::Delete,
        "union" => Cmd::Operation(Op::Union),
        "combine" => Cmd::Operation(Op::Combine),
        "fragment" => Cmd::Operation(Op::Fragment),
        "intersect" => Cmd::Operation(Op::Intersect),
        "subtract" => Cmd::Operation(Op::Subtract),
        other => return Err(format!("doesn't know the command \"{other}\"")),
    };
    Ok(Some(cmd))
}

/// The commands of a macro, or the first mistake with its line number (nothing is run if there is one).
pub fn parse(text: &str) -> Result<Vec<Cmd>, String> {
    if text.chars().count() > MAX_MACRO_CHARS {
        return Err(format!("The macro is longer than {MAX_MACRO_CHARS} characters"));
    }
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        match parse_line(line) {
            Ok(Some(c)) => out.push(c),
            Ok(None) => {}
            Err(e) => return Err(format!("Line {}: {e}", i + 1)),
        }
        if out.len() > MAX_COMMANDS {
            return Err(format!("A macro can have up to {MAX_COMMANDS} commands"));
        }
    }
    if out.is_empty() {
        return Err("The macro has no commands".into());
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub body: String,
}

#[derive(Default)]
pub struct MacroState {
    pub open: bool,
    pub macros: Vec<Macro>,
    pub loaded: bool,
    pub current: usize,
    pub message: String,
}

fn file() -> PathBuf {
    crate::privacy::app_support_dir().join("macros.json")
}

/// The saved macros (an unreadable, oversized or damaged file gives none, and is left alone).
pub fn load_from(path: &Path) -> Vec<Macro> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let mut v: Vec<Macro> = serde_json::from_str(&text).unwrap_or_default();
    v.truncate(MAX_MACROS);
    for m in &mut v {
        m.name = m.name.chars().take(60).collect();
        m.body = m.body.chars().take(MAX_MACRO_CHARS).collect();
    }
    v
}

pub fn save_to(path: &Path, macros: &[Macro]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(macros).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

impl App {
    /// Run commands on the current page. One Undo undoes the whole macro.
    pub fn run_macro(&mut self, cmds: &[Cmd]) -> usize {
        self.checkpoint();
        let keep = self.undo.len();
        let mut done = 0;
        for c in cmds {
            match c {
                Cmd::SelectAll => self.selection = self.cur().shapes.iter().filter(|s| !self.cur().layer_blocked(s.layer)).map(|s| Sel::Shape(s.id)).collect(),
                Cmd::SelectNone => self.selection.clear(),
                Cmd::SelectWhere(f, v) => {
                    self.selection = self.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label.eq_ignore_ascii_case(f) && d.value.trim().eq_ignore_ascii_case(v))).map(|s| Sel::Shape(s.id)).collect();
                }
                Cmd::SelectText(t) => {
                    let t = t.to_lowercase();
                    self.selection = self.cur().shapes.iter().filter(|s| s.text.to_lowercase().contains(&t)).map(|s| Sel::Shape(s.id)).collect();
                }
                Cmd::Align(how) => self.align(how),
                Cmd::Distribute(h) => self.distribute(*h),
                Cmd::Rotate(d) => self.rotate_selection(*d),
                Cmd::Duplicate => self.duplicate(),
                Cmd::Delete => self.delete_selection(),
                Cmd::Operation(op) => self.shape_operation(*op),
                other => {
                    let ids = self.selected_shapes();
                    for id in ids {
                        let Some(s) = self.cur_mut().shape_mut(id) else { continue };
                        if s.lock.pos && matches!(other, Cmd::Move(..)) || s.lock.size && matches!(other, Cmd::Size(..)) || s.lock.text && matches!(other, Cmd::Text(_)) {
                            continue;
                        }
                        match other {
                            Cmd::Fill(c) => {
                                s.style.fill = *c;
                                s.style.no_fill = false;
                            }
                            Cmd::Line(c) => {
                                s.style.line = *c;
                                s.style.no_line = false;
                            }
                            Cmd::Text(t) => {
                                s.text = t.clone();
                                s.rich.clear();
                            }
                            Cmd::Size(w, h) => {
                                if let Some(w) = w {
                                    s.size.x = w.clamp(4.0, 5000.0);
                                }
                                if let Some(h) = h {
                                    s.size.y = h.clamp(4.0, 5000.0);
                                }
                            }
                            Cmd::Data(f, v) => match s.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(f)) {
                                Some(d) => d.value = v.clone(),
                                None => s.data.push(DataField { label: f.clone(), value: v.clone() }),
                            },
                            Cmd::FontSize(n) => s.style.font_size = *n,
                            Cmd::Bold(b) => s.style.bold = *b,
                            Cmd::Move(dx, dy) => s.center += vec2(*dx, *dy),
                            _ => {}
                        }
                    }
                }
            }
            done += 1;
        }
        self.undo.truncate(keep.max(1));
        self.feat.undo_serial += 1;
        self.status = format!("Macro ran: {done} command{}", if done == 1 { "" } else { "s" });
        done
    }

    pub fn macros_window(&mut self, ctx: &egui::Context) {
        if !self.macros.open {
            return;
        }
        if !self.macros.loaded {
            self.macros.macros = load_from(&file());
            self.macros.loaded = true;
        }
        let mut open = true;
        let (mut run, mut save, mut new, mut delete) = (false, false, false, false);
        crate::app::window("Macros").open(&mut open).resizable(true).default_width(560.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(format!("{}\n  select where Status = Down\n  set fill red\n  bold on", crate::locale::t("A macro is a list of commands, one per line, run on the current page. Example:"))).size(11.0).color(Color32::from_gray(110)));
            ui.horizontal(|ui| {
                let names: Vec<String> = self.macros.macros.iter().map(|m| m.name.clone()).collect();
                egui::ComboBox::from_id_salt("macro_pick").selected_text(names.get(self.macros.current).cloned().unwrap_or_else(|| crate::locale::t("(no macros yet)").into_owned())).width(220.0).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.macros.current, i, n);
                    }
                });
                new = ui.button(&*crate::locale::t("New")).clicked();
                delete = ui.add_enabled(!self.macros.macros.is_empty(), egui::Button::new(&*crate::locale::t("Delete"))).clicked();
            });
            if let Some(m) = self.macros.macros.get_mut(self.macros.current) {
                ui.add(egui::TextEdit::singleline(&mut m.name).hint_text(&*crate::locale::t("Name")).desired_width(300.0));
                ui.add(egui::TextEdit::multiline(&mut m.body).font(egui::TextStyle::Monospace).desired_rows(9).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("select all\nset fill #D93B3B")));
                ui.horizontal(|ui| {
                    run = ui.add(crate::app::primary_button(&*crate::locale::t("Run"))).clicked();
                    save = ui.button(&*crate::locale::t("Save")).clicked();
                });
            }
            if !self.macros.message.is_empty() {
                ui.label(RichText::new(&self.macros.message).size(11.0).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
            }
            ui.collapsing(&*crate::locale::t("Commands"), |ui| {
                ui.label(RichText::new(&*crate::locale::t("select all | none | where Field = value | text words\nset fill / line <color> | text <words> | width / height <n> | size <w> <h> | data Field = value\nfont size <n> | bold on|off | move <dx> <dy> | rotate <deg>\nalign left|center|right|top|middle|bottom | distribute horizontally|vertically\nduplicate | delete | union | combine | fragment | intersect | subtract")).size(11.0).monospace());
            });
        });
        if new && self.macros.macros.len() < MAX_MACROS {
            self.macros.macros.push(Macro { name: format!("Macro {}", self.macros.macros.len() + 1), body: String::new() });
            self.macros.current = self.macros.macros.len() - 1;
        }
        if delete && self.macros.current < self.macros.macros.len() {
            self.macros.macros.remove(self.macros.current);
            self.macros.current = self.macros.current.saturating_sub(1);
            let _ = save_to(&file(), &self.macros.macros);
        }
        if run {
            let body = self.macros.macros.get(self.macros.current).map(|m| m.body.clone()).unwrap_or_default();
            match parse(&body) {
                Ok(cmds) => {
                    self.macros.message.clear();
                    self.run_macro(&cmds);
                }
                Err(e) => self.macros.message = e,
            }
        }
        if save {
            self.macros.message = match save_to(&file(), &self.macros.macros) {
                Ok(()) => String::new(),
                Err(e) => format!("Couldn't save the macros: {e}"),
            };
        }
        self.macros.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn world() -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        for (n, status, x) in [("a", "Down", 100.0), ("b", "Up", 300.0), ("c", "down", 500.0)] {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, 200.0));
            s.text = n.into();
            s.data = vec![DataField { label: "Status".into(), value: status.into() }];
            app.cur_mut().shapes.push(s);
        }
        app
    }

    #[test]
    fn a_macro_selects_changes_and_undoes_in_one_step() {
        let mut app = world();
        let cmds = parse("# color the broken ones\nselect where status = down\nset fill red\nbold on\nset data Owner = NetOps\nmove 0 40").unwrap();
        assert_eq!(cmds.len(), 5);
        app.run_macro(&cmds);
        let p = app.cur();
        assert_eq!(p.shapes[0].style.fill, crate::shapesheet::parse_color("red").unwrap());
        assert_eq!(p.shapes[2].style.fill, crate::shapesheet::parse_color("red").unwrap());
        assert_ne!(p.shapes[1].style.fill, crate::shapesheet::parse_color("red").unwrap());
        assert!(p.shapes[0].style.bold && !p.shapes[1].style.bold);
        assert_eq!(p.shapes[0].data.iter().find(|d| d.label == "Owner").map(|d| d.value.as_str()), Some("NetOps"));
        assert_eq!(p.shapes[0].center.y, 240.0);
        assert_eq!(app.selected_shapes().len(), 2);
        app.do_undo();
        assert_eq!(app.cur().shapes[0].center.y, 200.0, "one Undo undoes the whole macro");
        assert!(!app.cur().shapes[0].style.bold);
    }

    #[test]
    fn layout_duplicate_delete_and_shape_operations_work_from_a_macro() {
        let mut app = world();
        app.run_macro(&parse("select all\nalign top\ndistribute horizontally").unwrap());
        app.run_macro(&parse("select text b\nduplicate").unwrap());
        assert_eq!(app.cur().shapes.len(), 4);
        app.run_macro(&parse("select where Status = Up\ndelete").unwrap());
        assert_eq!(app.cur().shapes.len(), 2, "both Up shapes (b and its copy) are gone");
        let mut a = world();
        a.cur_mut().shapes[1].center = pos2(150.0, 200.0);
        a.run_macro(&parse("select text a\nselect all\nunion").unwrap());
        assert!(a.cur().shapes.iter().any(|s| s.kind == ShapeKind::Custom));
    }

    #[test]
    fn mistakes_are_caught_with_their_line_before_anything_runs() {
        for (text, needle) in [
            ("select all\nfrobnicate", "Line 2"),
            ("set fill chartreuse", "not a color"),
            ("set width wide", "not a number"),
            ("select where Status", "Field = value"),
            ("align sideways", "align left"),
            ("# only a note", "no commands"),
            ("", "no commands"),
            ("font size", "not a number"),
        ] {
            assert!(parse(text).err().is_some_and(|e| e.contains(needle)), "{text:?}: {:?}", parse(text));
        }
        let long = "select all\n".repeat(MAX_COMMANDS + 1);
        assert!(parse(&long).err().is_some_and(|e| e.contains("up to")));
        assert!(parse(&"x".repeat(MAX_MACRO_CHARS + 1)).is_err());
    }

    #[test]
    fn macros_are_saved_between_runs_and_a_bad_file_is_harmless() {
        let dir = std::env::temp_dir().join(format!("ds_macros_{}", std::process::id()));
        let path = dir.join("macros.json");
        let m = vec![Macro { name: "Red".into(), body: "select all\nset fill red".into() }];
        save_to(&path, &m).unwrap();
        assert_eq!(load_from(&path), m);
        std::fs::write(&path, "not json").unwrap();
        assert!(load_from(&path).is_empty());
        assert!(load_from(&dir.join("missing.json")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn locked_shapes_are_left_alone() {
        let mut app = world();
        app.cur_mut().shapes[0].lock.pos = true;
        app.run_macro(&parse("select all\nmove 10 0").unwrap());
        assert_eq!(app.cur().shapes[0].center.x, 100.0);
        assert_eq!(app.cur().shapes[1].center.x, 310.0);
    }
}
