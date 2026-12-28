// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Keyboard shortcuts.

use super::*;

impl App {
    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.editing.is_some() || self.presenting {
            return;
        }
        let cmd = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k: Key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        let mut actions: Vec<&str> = Vec::new();
        let mut typed: Option<String> = None;
        let mut nudge = Vec2::ZERO;
        ctx.input_mut(|i| {
            let table: [(KeyboardShortcut, &'static str); 33] = [
                (cmd(Key::K), "commands"),
                (KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::C), "brushpick"),
                (KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::V), "brushapply"),
                (cmd_shift(Key::C), "copypic"),
                (cmd(Key::P), "print"),
                (cmd(Key::F), "find"),
                (cmd_shift(Key::Z), "redo"),
                (cmd(Key::Z), "undo"),
                (cmd(Key::Y), "redo"),
                (cmd(Key::A), "all"),
                (cmd(Key::D), "dup"),
                (cmd_shift(Key::G), "ungroup"),
                (cmd(Key::G), "group"),
                (cmd(Key::S), "save"),
                (cmd(Key::O), "open"),
                (cmd(Key::N), "new"),
                (cmd(Key::W), "close"),
                (KeyboardShortcut::new(Modifiers::CTRL, Key::Tab), "nexttab"),
                (cmd(Key::Num0), "fit"),
                (cmd_shift(Key::Num0), "fitwidth"),
                (cmd(Key::Equals), "zoomin"),
                (cmd(Key::Plus), "zoomin"),
                (cmd(Key::Minus), "zoomout"),
                (cmd(Key::Num1), "tool_pointer"),
                (cmd(Key::Num2), "tool_text"),
                (cmd(Key::Num3), "tool_connector"),
                // (the ones with Shift come first: a shortcut without Shift would otherwise also catch them)
                (cmd_shift(Key::CloseBracket), "tofront"),
                (cmd_shift(Key::OpenBracket), "toback"),
                (cmd(Key::CloseBracket), "forward"),
                (cmd(Key::OpenBracket), "backward"),
                (cmd_shift(Key::V), "pasteplace"),
                (KeyboardShortcut::new(Modifiers::ALT | Modifiers::SHIFT, Key::Tab), "prevshape"),
                (KeyboardShortcut::new(Modifiers::ALT, Key::Tab), "nextshape"),
            ];
            for (sc, name) in table {
                if i.consume_shortcut(&sc) {
                    actions.push(name);
                }
            }
            let step = if i.modifiers.shift { 12.0 } else { 1.0 };
            for (k, d) in [
                (Key::ArrowLeft, vec2(-step, 0.0)),
                (Key::ArrowRight, vec2(step, 0.0)),
                (Key::ArrowUp, vec2(0.0, -step)),
                (Key::ArrowDown, vec2(0.0, step)),
            ] {
                if i.key_pressed(k) {
                    nudge += d;
                }
            }
            for e in &i.events {
                match e {
                    egui::Event::Copy => actions.push("copy"),
                    egui::Event::Cut => actions.push("cut"),
                    egui::Event::Paste(_) => actions.push("paste"),
                    // A picture on the clipboard: the toolkit reports it as its own event (and no key press), so it counts as a paste too.
                    egui::Event::PasteImage(_) => actions.push("paste"),
                    // A picture on the clipboard doesn't produce a Paste event, so watch for the key too.
                    egui::Event::Key { key: Key::V, pressed: true, modifiers, .. } if modifiers.command && !modifiers.shift && !modifiers.alt => actions.push("paste"),
                    egui::Event::Key { key: Key::Enter, pressed: true, .. } if self.tool == Tool::Curve && !self.curve_pts.is_empty() => actions.push("curvedone"),
                    // While a curve is being clicked out, Backspace takes back its last point instead of deleting shapes.
                    egui::Event::Key { key: Key::Delete | Key::Backspace, pressed: true, .. } if self.tool == Tool::Curve && !self.curve_pts.is_empty() => actions.push("curveundo"),
                    egui::Event::Key { key: Key::Delete | Key::Backspace, pressed: true, .. } => actions.push("delete"),
                    egui::Event::Key { key: Key::Escape, pressed: true, .. } => actions.push("escape"),
                    egui::Event::Key { key: Key::F2, pressed: true, .. } => actions.push("edit"),
                    egui::Event::Text(t) if !i.modifiers.command => typed = Some(t.clone()),
                    _ => {}
                }
            }
        });
        // Cmd-V arrives as a paste event (text on the clipboard) or a picture-paste event, only: the key press itself is not passed on. A key and a paste may
        // both arrive from other sources, so only one paste is done per frame. Cmd-Shift-C may also look like a plain copy.
        let mut seen_paste = false;
        let copy_picture = actions.contains(&"copypic") || actions.contains(&"brushpick");
        let brush_apply = actions.contains(&"brushapply");
        let place = actions.contains(&"pasteplace");
        actions.retain(|a| match *a {
            // (Command-Shift-V also arrives as an ordinary paste: only the paste in place is done then.)
            "paste" => !brush_apply && !place && !std::mem::replace(&mut seen_paste, true),
            "copy" => !copy_picture,
            _ => true,
        });
        for a in actions {
            match a {
                "copypic" => self.copy_as_picture(),
                "brushpick" => self.pick_up_format(),
                "brushapply" => self.apply_brush_to_selection(),
                "commands" => self.open_command_search(),
                "undo" => self.do_undo(),
                "redo" => self.do_redo(),
                "all" => self.select_all(),
                "dup" => self.duplicate(),
                "group" => self.group(),
                "ungroup" => self.ungroup(),
                "save" => self.save(false),
                "open" => self.open_dialog(),
                "new" => self.new_document(),
                "close" => self.request_close_tab(self.active_tab),
                "find" => self.feat.find_open = true,
                "print" => self.print(),
                "nexttab" => self.switch_tab((self.active_tab + 1) % self.tabs.len()),
                "fit" => self.need_fit = true,
                "fitwidth" => {
                    self.fit_width = true;
                    self.need_fit = true;
                }
                "zoomin" => self.zoom_by(1.25),
                "zoomout" => self.zoom_by(1.0 / 1.25),
                "tool_pointer" => self.tool = Tool::Pointer,
                "tool_connector" => self.tool = Tool::Connector,
                "tool_text" => self.tool = Tool::Text,
                "copy" => self.copy_selection(),
                "cut" => {
                    self.copy_selection();
                    self.delete_selection();
                }
                "paste" => self.paste_from_clipboard(),
                "pasteplace" => self.paste_in_place(),
                "forward" => self.step_order(true),
                "backward" => self.step_order(false),
                "tofront" => self.bring_to_front(true),
                "toback" => self.bring_to_front(false),
                "nextshape" => self.step_selection(true),
                "prevshape" => self.step_selection(false),
                "delete" => {
                    if !self.delete_selected_vertex() {
                        self.delete_selection();
                    }
                }
                "curvedone" => self.finish_curve(false),
                "curveundo" => {
                    self.curve_pts.pop();
                }
                "escape" => {
                    self.edit_pts = None;
                    self.curve_pts.clear();
                    self.brush = None;
                    self.zoom_area_armed = false;
                    self.draw_role = None;
                    self.selection.clear();
                    self.tool = Tool::Pointer;
                }
                "edit" => {
                    if let Some(s) = self.selection.first().copied() {
                        self.start_edit(s, None);
                    }
                }
                _ => {}
            }
        }
        if nudge != Vec2::ZERO && !self.selection.is_empty() {
            self.checkpoint();
            for id in self.selected_shapes() {
                if let Some(s) = self.cur_mut().shape_mut(id).filter(|s| !s.lock.pos) {
                    s.center += nudge;
                }
            }
        }
        // Typing with one item selected starts editing its text.
        if let Some(t) = typed
            && self.selection.len() == 1 && !t.trim().is_empty() {
                let s = self.selection[0];
                self.start_edit(s, Some(t));
            }
    }
}
