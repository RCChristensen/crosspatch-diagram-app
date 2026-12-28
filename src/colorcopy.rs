// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Copying a colour from one swatch and pasting it onto another: right-click a colour swatch in the Format panel for "Copy color", "Paste color" and a box to
//! type or paste a colour as #RRGGBB (or 12, 34, 56). The copied colour is also put on the Mac's clipboard as text (#RRGGBB), so it can be pasted elsewhere.

use eframe::egui::{self, Color32, Response, Ui};

/// A colour as text: `#RRGGBB`, or `#RRGGBBAA` when it is see-through.
pub fn color_text(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") }
}

/// A colour typed or pasted as text: `#RGB`, `#RRGGBB`, `#RRGGBBAA` (the # is optional), or `12, 34, 56` / `rgb(12, 34, 56)` (a fourth number is the see-through,
/// 0 to 255). None if it is not one of those.
pub fn parse_color(text: &str) -> Option<Color32> {
    let t = text.trim().trim_end_matches(';').trim();
    if t.is_empty() || t.len() > 40 {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let body = lower.strip_prefix("rgba").or_else(|| lower.strip_prefix("rgb")).map(|r| r.trim().trim_start_matches('(').trim_end_matches(')').to_string());
    let list = body.as_deref().unwrap_or(&lower);
    if list.contains(',') || (list.contains(' ') && list.split_whitespace().count() >= 3 && !list.starts_with('#')) {
        let nums: Vec<&str> = list.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
        if !(nums.len() == 3 || nums.len() == 4) {
            return None;
        }
        let n: Option<Vec<u8>> = nums.iter().map(|p| p.parse::<u16>().ok().filter(|v| *v <= 255).map(|v| v as u8)).collect();
        let n = n?;
        return Some(Color32::from_rgba_unmultiplied(n[0], n[1], n[2], n.get(3).copied().unwrap_or(255)));
    }
    let hex = lower.trim_start_matches('#');
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match hex.len() {
        3 => {
            let d = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok().map(|v| v * 17);
            Some(Color32::from_rgb(d(0)?, d(1)?, d(2)?))
        }
        6 => Some(Color32::from_rgb(pair(0)?, pair(2)?, pair(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(pair(0)?, pair(2)?, pair(4)?, pair(6)?)),
        _ => None,
    }
}

/// A colour swatch that opens the picker when clicked, and when right-clicked offers to copy its colour, paste the copied one, or take a typed or pasted colour.
/// `clip` is the colour last copied.
pub fn color_button(ui: &mut Ui, clip: &mut Option<Color32>, c: &mut Color32) -> Response {
    let resp = ui.color_edit_button_srgba(c).on_hover_text(&*crate::locale::t("Right-click to copy this color, or paste a color onto it"));
    let id = resp.id.with("typed_color");
    // The right-click menu is its own popup (not `Response::context_menu`, which uses the swatch's own popup id and closes it on every ordinary click, so the
    // colour picker the click opens would shut at once).
    let command = resp.secondary_clicked().then_some(egui::SetOpenCommand::Bool(true));
    egui::Popup::menu(&resp).id(resp.id.with("copy_paste_menu")).open_memory(command).at_pointer().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        if ui.button(format!("{} {}", crate::locale::t("Copy color"), color_text(*c))).clicked() {
            *clip = Some(*c);
            ui.ctx().copy_text(color_text(*c));
            ui.close();
        }
        let paste = match *clip {
            Some(k) => format!("{} {}", crate::locale::t("Paste color"), color_text(k)),
            None => crate::locale::t("Paste color").to_string(),
        };
        if ui.add_enabled(clip.is_some(), egui::Button::new(paste)).clicked() {
            if let Some(k) = *clip {
                *c = k;
            }
            ui.close();
        }
        ui.separator();
        ui.label(egui::RichText::new(&*crate::locale::t("Or type or paste a color: #1A73E8 or 26, 115, 232")).size(11.0));
        let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_default();
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text(color_text(*c)));
        if r.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some(k) = parse_color(&text)
        {
            *c = k;
            text.clear();
            ui.close();
        }
        ui.data_mut(|d| d.insert_temp(id, text));
    });
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draw one swatch, then press and let go of the pointer on it, a frame each; returns whether a popup is open after it.
    fn click_swatch(button: egui::PointerButton) -> bool {
        use egui::{Event, Pos2, RawInput, Rect, vec2};
        let ctx = egui::Context::default();
        let (mut colour, mut clip) = (Color32::from_rgb(200, 30, 30), None);
        let rect = std::cell::Cell::new(Rect::NOTHING);
        let mut run = |events: Vec<Event>| {
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), events, focused: true, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                rect.set(color_button(ui, &mut clip, &mut colour).rect);
            });
            out.textures_delta.clear();
        };
        run(vec![]);
        run(vec![]);
        let at = rect.get().center();
        run(vec![Event::PointerMoved(at)]);
        run(vec![Event::PointerButton { pos: at, button, pressed: true, modifiers: egui::Modifiers::NONE }]);
        run(vec![Event::PointerButton { pos: at, button, pressed: false, modifiers: egui::Modifiers::NONE }]);
        run(vec![]);
        run(vec![]);
        egui::Popup::is_any_open(&ctx)
    }

    #[test]
    fn a_left_click_on_a_colour_swatch_opens_the_picker_and_a_right_click_opens_the_copy_menu() {
        assert!(click_swatch(egui::PointerButton::Primary), "the colour picker stays open after a click");
        assert!(click_swatch(egui::PointerButton::Secondary), "the copy and paste menu opens on a right-click");
    }

    #[test]
    fn colours_are_written_as_hex_and_read_back_from_the_ways_people_write_them() {
        assert_eq!(color_text(Color32::from_rgb(26, 115, 232)), "#1A73E8");
        // A see-through colour is kept premultiplied, so its channels may be a step off after the round trip; the see-through itself is exact.
        let t = color_text(Color32::from_rgba_unmultiplied(26, 115, 232, 128));
        assert!(t.len() == 9 && t.ends_with("80"), "{t}");
        let blue = Color32::from_rgb(26, 115, 232);
        for t in ["#1A73E8", "1a73e8", " #1a73e8 ", "26, 115, 232", "26 115 232", "rgb(26, 115, 232)", "RGB(26,115,232);", "26,115,232,255"] {
            assert_eq!(parse_color(t), Some(blue), "{t:?}");
        }
        assert_eq!(parse_color("#fff"), Some(Color32::WHITE));
        assert_eq!(parse_color("#1A73E880"), Some(Color32::from_rgba_unmultiplied(26, 115, 232, 128)));
        assert_eq!(parse_color("rgba(10, 20, 30, 40)"), Some(Color32::from_rgba_unmultiplied(10, 20, 30, 40)));
        // Anything that is not a colour is refused, never guessed at.
        for t in ["", "blue", "#12", "#12345", "#GGGGGG", "300, 0, 0", "1, 2", "1, 2, 3, 4, 5", "-1, 2, 3", "#1A73E8FFEE", &"9".repeat(100)] {
            assert_eq!(parse_color(t), None, "{t:?}");
        }
        // What is copied can be pasted.
        let c = Color32::from_rgb(1, 2, 3);
        assert_eq!(parse_color(&color_text(c)), Some(c));
    }
}
