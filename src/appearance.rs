// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! How the window looks and how it is read: the light and dark appearance (View tab, Cmd-K, or the Light / Dark / System button at the bottom right),
//! the colors the window's own drawing uses in each, and the names and keyboard outline that hand-drawn buttons give a screen reader. The drawing's own
//! colors (the page, the shapes) never change with the appearance.

use crate::app::*;
use eframe::egui::{self, Color32, Stroke};

static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the window is drawn in the dark appearance (View > Dark appearance). The drawing's own colors (the page, the shapes) never change.
pub fn is_dark() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_dark(on: bool) {
    DARK.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Make a button that is drawn by hand readable by a screen reader (VoiceOver says its name and whether it is chosen) and visible when it has the
/// keyboard focus (Tab moves between buttons; Space or Enter presses the one with the outline).
pub fn a11y_button(ui: &egui::Ui, resp: &egui::Response, label: &str, selected: Option<bool>) {
    let label = label.to_string();
    resp.widget_info(|| match selected {
        Some(on) => egui::WidgetInfo::selected(egui::Role::Button, true, on, label.clone()),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()),
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(resp.rect.expand(1.0), 3.0, Stroke::new(2.0, SELECT), egui::StrokeKind::Outside);
    }
}

/// A gray for the window's own drawing: the number as written in the light appearance, turned over (dark becomes light) in the dark one.
pub fn gray(n: u8) -> Color32 {
    gray_in(is_dark(), n)
}

fn gray_in(dark: bool, n: u8) -> Color32 {
    if dark { Color32::from_gray((10.0 + (255.0 - n as f32) * 0.8) as u8) } else { Color32::from_gray(n) }
}

fn pick(light: Color32, dark: Color32) -> Color32 {
    if is_dark() { dark } else { light }
}

/// The dark blue used for headings and the chosen tab's name: a light blue in the dark appearance, so it can be read.
pub fn accent_ink() -> Color32 {
    pick(ACCENT_DARK, Color32::from_rgb(0x9D, 0xB8, 0xF0))
}
/// The pale blue behind a chosen or hovered button.
pub fn accent_wash() -> Color32 {
    pick(ACCENT_LIGHT, Color32::from_rgb(0x3A, 0x4A, 0x6B))
}
/// A tab that is not the current one.
pub fn pick_tab() -> Color32 {
    pick(Color32::from_rgb(0xDD, 0xE0, 0xE5), Color32::from_rgb(0x30, 0x30, 0x35))
}
pub fn panel_bg() -> Color32 {
    pick(Color32::from_rgb(0xF6, 0xF6, 0xF6), Color32::from_rgb(0x2B, 0x2B, 0x2F))
}
pub fn border() -> Color32 {
    pick(Color32::from_rgb(0xD6, 0xD6, 0xD6), Color32::from_rgb(0x4A, 0x4A, 0x50))
}
pub fn canvas_bg() -> Color32 {
    pick(Color32::from_rgb(0xE4, 0xE4, 0xE4), Color32::from_rgb(0x1B, 0x1B, 0x1E))
}
/// White in the light appearance: the ribbon band, white cards, the active tab.
pub fn surface() -> Color32 {
    pick(Color32::WHITE, Color32::from_rgb(0x34, 0x34, 0x39))
}
/// The slightly tinted bars (the tab strip, the status bar).
pub fn band() -> Color32 {
    pick(Color32::from_rgb(0xEE, 0xEE, 0xEE), Color32::from_rgb(0x26, 0x26, 0x2A))
}
/// The pale blue wash behind headings in the Shapes panel.
pub fn tint() -> Color32 {
    pick(Color32::from_rgb(0xEE, 0xF3, 0xFA), Color32::from_rgb(0x2A, 0x32, 0x42))
}

impl App {
    /// With Match system on, take the Mac's light or dark setting (None when the window has not reported one yet: nothing changes).
    pub fn follow_system_theme(&mut self, system: Option<egui::Theme>) {
        if self.privacy.follow_system
            && let Some(t) = system
        {
            self.privacy.dark = t == egui::Theme::Dark;
        }
    }

    /// Choose the appearance: light, dark, or follow the Mac. Keeps the choice.
    pub fn set_appearance(&mut self, follow_system: bool, dark: bool) {
        self.privacy.follow_system = follow_system;
        if !follow_system {
            self.privacy.dark = dark;
        }
        self.privacy.save();
        self.status = if follow_system { "Appearance: matches the Mac's light or dark setting".into() } else if dark { "Dark appearance".into() } else { "Light appearance".into() };
    }

    /// The bottom-bar button: Light, then Dark, then Match system, then Light again.
    pub fn cycle_appearance(&mut self) {
        match (self.privacy.follow_system, self.privacy.dark) {
            (false, false) => self.set_appearance(false, true),
            (false, true) => self.set_appearance(true, self.privacy.dark),
            (true, _) => self.set_appearance(false, false),
        }
    }

    /// Switch the window between the light and the dark appearance, and keep the choice (this turns Match system off).
    pub fn toggle_dark(&mut self) {
        self.privacy.follow_system = false;
        self.privacy.dark = !self.privacy.dark;
        self.privacy.save();
        self.status = if self.privacy.dark { "Dark appearance".into() } else { "Light appearance".into() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Help window's text was a fixed dark gray (60), which is nearly invisible on the dark window. The window's own text takes its gray through
    /// `gray(n)`, which lightens it in the dark appearance; a very dark fixed gray on a label can not be read there.
    #[test]
    fn window_text_is_never_a_fixed_dark_gray_the_dark_appearance_can_not_read() {
        let mut found = Vec::new();
        for (path, text) in crate::tests::locale_files::sources() {
            for (i, line) in text.lines().enumerate() {
                for marker in [".color(Color32::from_gray(", ".color(egui::Color32::from_gray("] {
                    let mut from = 0;
                    while let Some(at) = line[from..].find(marker) {
                        let start = from + at + marker.len();
                        let digits: String = line[start..].chars().take_while(|c| c.is_ascii_digit()).collect();
                        if digits.parse::<u32>().is_ok_and(|n| n < 85) {
                            found.push(format!("{path}:{}: gray {digits}", i + 1));
                        }
                        from = start;
                    }
                }
            }
        }
        assert!(found.is_empty(), "use appearance::gray(n) for window text, so the dark appearance lightens it: {found:?}");
    }

    #[test]
    fn the_window_grays_turn_light_in_the_dark_appearance_and_stay_as_written_in_the_light_one() {
        let dark_panel = Color32::from_rgb(0x33, 0x33, 0x37);
        assert_eq!(gray_in(false, 60), Color32::from_gray(60));
        let readable = crate::access::contrast(gray_in(true, 60), dark_panel);
        assert!(readable >= 4.5, "gray(60) on the dark window has contrast {readable}");
    }

    #[test]
    fn match_system_follows_the_macs_setting_and_a_manual_choice_turns_it_off() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.set_appearance(true, false);
        a.follow_system_theme(Some(egui::Theme::Dark));
        assert!(a.privacy.dark, "the Mac went dark");
        a.follow_system_theme(Some(egui::Theme::Light));
        assert!(!a.privacy.dark, "the Mac went light again");
        a.follow_system_theme(None);
        assert!(!a.privacy.dark, "no report from the window: nothing changes");
        // Not following: the Mac's setting is ignored.
        a.set_appearance(false, true);
        a.follow_system_theme(Some(egui::Theme::Light));
        assert!(a.privacy.dark);
        // The bottom-bar button goes Light, Dark, System, Light.
        a.set_appearance(false, false);
        a.cycle_appearance();
        assert_eq!((a.privacy.follow_system, a.privacy.dark), (false, true));
        a.cycle_appearance();
        assert!(a.privacy.follow_system);
        a.cycle_appearance();
        assert_eq!((a.privacy.follow_system, a.privacy.dark), (false, false));
        // Choosing by hand while following turns following off.
        a.set_appearance(true, false);
        a.toggle_dark();
        assert!(!a.privacy.follow_system);
    }

    /// The buttons drawn by hand tell a screen reader their names (VoiceOver would otherwise find a row of nameless boxes).
    #[test]
    fn hand_drawn_ribbon_buttons_are_named_for_a_screen_reader() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::with_ctx(&ctx, None, vec![], false);
        let mut last = String::new();
        for i in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))), time: Some(i as f64 / 60.0), focused: true, ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| app.draw(ui));
            // (No GPU here: the texture uploads are dropped, as in the other UI tests.)
            out.textures_delta.clear();
            last = format!("{:?}", out.platform_output.accesskit_update);
        }
        for name in ["Paste", "Duplicate", "Home tab", "Network tab", "Undo (", "Page Page-1"] {
            assert!(last.contains(name), "a screen reader would not find \"{name}\"");
        }
    }

    #[test]
    fn the_look_follows_the_mac_by_default_and_a_hand_made_choice_is_kept() {
        // Nothing saved yet, or settings from before the choice existed: follow the Mac.
        assert!(crate::privacy::Privacy::default().follow_system);
        assert!(crate::privacy::Privacy::from_json("{\"autosave\":true}").unwrap().follow_system);
        // An old setting that already said dark was chosen by hand: it stays dark.
        let old_dark = crate::privacy::Privacy::from_json("{\"autosave\":true,\"dark\":true}").unwrap();
        assert!(!old_dark.follow_system && old_dark.dark);
        // A saved choice is respected either way.
        assert!(!crate::privacy::Privacy::from_json("{\"follow_system\":false,\"dark\":false}").unwrap().follow_system);
        assert!(crate::privacy::Privacy::from_json("{\"follow_system\":true,\"dark\":true}").unwrap().follow_system);
    }
}

