// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Picture adjustments (Insert > Adjust): brightness, contrast, a recolor (black and white, sepia or inverted) and transparency for the selected picture.
//! As with Crop Picture the change is made to the picture itself (a new picture replaces the old one), so every export and a saved Visio file show it, and
//! Undo brings the old one back.

use crate::app::*;
use base64::Engine;
use eframe::egui::{self, pos2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Recolor {
    #[default]
    None,
    BlackAndWhite,
    Sepia,
    Invert,
}

impl Recolor {
    pub const ALL: [Recolor; 4] = [Recolor::None, Recolor::BlackAndWhite, Recolor::Sepia, Recolor::Invert];

    pub fn label(self) -> &'static str {
        match self {
            Recolor::None => "As it is",
            Recolor::BlackAndWhite => "Black and white",
            Recolor::Sepia => "Sepia",
            Recolor::Invert => "Inverted",
        }
    }
}

/// What to do to a picture: brightness and contrast from -100 to 100, a recolor, and transparency from 0 to 90 percent.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Adjust {
    pub brightness: f32,
    pub contrast: f32,
    pub recolor: Recolor,
    pub transparency: f32,
}

impl Adjust {
    pub fn is_none(&self) -> bool {
        self.brightness.abs() < 0.5 && self.contrast.abs() < 0.5 && self.recolor == Recolor::None && self.transparency < 0.5
    }
}

/// The picture with the adjustments made.
pub fn adjusted(img: &image::DynamicImage, a: &Adjust) -> image::RgbaImage {
    let mut img = img.clone();
    if a.contrast.abs() >= 0.5 {
        img = img.adjust_contrast(a.contrast.clamp(-100.0, 100.0));
    }
    if a.brightness.abs() >= 0.5 {
        // Brightness is in percent of the full range here; the library wants 0..255 steps.
        img = img.brighten((a.brightness.clamp(-100.0, 100.0) * 2.55) as i32);
    }
    let mut out = img.to_rgba8();
    match a.recolor {
        Recolor::None => {}
        Recolor::BlackAndWhite => {
            for p in out.pixels_mut() {
                let l = ((p[0] as u32 * 30 + p[1] as u32 * 59 + p[2] as u32 * 11) / 100) as u8;
                p[0] = l;
                p[1] = l;
                p[2] = l;
            }
        }
        Recolor::Sepia => {
            for p in out.pixels_mut() {
                let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
                p[0] = (0.393 * r + 0.769 * g + 0.189 * b).min(255.0) as u8;
                p[1] = (0.349 * r + 0.686 * g + 0.168 * b).min(255.0) as u8;
                p[2] = (0.272 * r + 0.534 * g + 0.131 * b).min(255.0) as u8;
            }
        }
        Recolor::Invert => {
            for p in out.pixels_mut() {
                p[0] = 255 - p[0];
                p[1] = 255 - p[1];
                p[2] = 255 - p[2];
            }
        }
    }
    if a.transparency >= 0.5 {
        let keep = 1.0 - a.transparency.clamp(0.0, 90.0) / 100.0;
        for p in out.pixels_mut() {
            p[3] = (p[3] as f32 * keep).round() as u8;
        }
    }
    out
}

impl App {
    /// Open the adjustments window for the selected picture.
    pub fn open_adjust(&mut self) {
        if self.selected_picture().is_none() {
            self.status = "Adjust Picture: select one picture first".into();
            return;
        }
        self.feat.adj = Adjust::default();
        self.feat.adj_open = true;
    }

    /// Make the adjustments to the selected picture. False (with a message) if it can't be done.
    pub fn adjust_picture(&mut self, a: &Adjust) -> bool {
        let Some(id) = self.selected_picture() else {
            self.status = "Adjust Picture: select one picture first".into();
            return false;
        };
        if a.is_none() {
            return false;
        }
        let key = self.cur().shape(id).unwrap().images[0].key.clone();
        let Some(bytes) = self.doc.images.get(&key).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()) else {
            self.status = "Adjust Picture: the picture's data is missing".into();
            return false;
        };
        let Some(img) = crate::limits::decode_picture(&bytes) else {
            self.status = "Adjust Picture: this picture can't be read".into();
            return false;
        };
        let out = adjusted(&img, a);
        let mut png = std::io::Cursor::new(Vec::new());
        if out.write_to(&mut png, image::ImageFormat::Png).is_err() {
            self.status = "Adjust Picture: the new picture couldn't be made".into();
            return false;
        }
        let png = png.into_inner();
        let new_key = crate::vsdx_read::image_key(&png);
        self.checkpoint();
        self.doc.images.insert(new_key.clone(), base64::engine::general_purpose::STANDARD.encode(&png));
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.images[0].key = new_key;
        }
        let used = self.doc.pages.iter().any(|p| p.shapes.iter().any(|s| s.images.iter().any(|i| i.key == key)));
        if !used {
            self.doc.images.remove(&key);
        }
        self.status = "Adjusted the picture".into();
        true
    }

    pub fn adjust_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.adj_open;
        let mut apply = false;
        if self.selected_picture().is_none() {
            self.feat.adj_open = false;
            return;
        }
        crate::app::window("Adjust Picture").open(&mut open).resizable(false).default_width(320.0).default_pos(pos2(520.0, 200.0)).show(ctx, |ui| {
            egui::Grid::new("adjust_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Brightness"));
                ui.add(egui::Slider::new(&mut self.feat.adj.brightness, -100.0..=100.0).fixed_decimals(0));
                ui.end_row();
                ui.label(&*crate::locale::t("Contrast"));
                ui.add(egui::Slider::new(&mut self.feat.adj.contrast, -100.0..=100.0).fixed_decimals(0));
                ui.end_row();
                ui.label(&*crate::locale::t("Color"));
                egui::ComboBox::from_id_salt("adj_color").selected_text(self.feat.adj.recolor.label()).show_ui(ui, |ui| {
                    for r in Recolor::ALL {
                        ui.selectable_value(&mut self.feat.adj.recolor, r, r.label());
                    }
                });
                ui.end_row();
                ui.label(&*crate::locale::t("Transparency"));
                ui.add(egui::Slider::new(&mut self.feat.adj.transparency, 0.0..=90.0).suffix("%").fixed_decimals(0));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Apply")).on_hover_text(&*crate::locale::t("Change the picture (Undo brings the old one back)")).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Reset")).clicked() {
                    self.feat.adj = Adjust::default();
                }
            });
        });
        self.feat.adj_open = open;
        if apply {
            let a = self.feat.adj;
            if self.adjust_picture(&a) {
                self.feat.adj_open = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(color: [u8; 4]) -> (App, u64) {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba(color));
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let id = a.insert_picture("one.png", png.into_inner(), Some(pos2(300.0, 300.0))).unwrap();
        (a, id)
    }

    fn pixel(a: &App, id: u64) -> [u8; 4] {
        let key = &a.cur().shape(id).unwrap().images[0].key;
        let bytes = base64::engine::general_purpose::STANDARD.decode(a.doc.images.get(key).unwrap()).unwrap();
        image::load_from_memory(&bytes).unwrap().to_rgba8().get_pixel(0, 0).0
    }

    #[test]
    fn each_adjustment_changes_the_picture_and_undo_brings_it_back() {
        let (mut a, id) = picture([200, 100, 50, 255]);
        let adj = |f: &dyn Fn(&mut Adjust)| {
            let mut x = Adjust::default();
            f(&mut x);
            x
        };
        // Black and white: equal red, green and blue.
        assert!(a.adjust_picture(&adj(&|x| x.recolor = Recolor::BlackAndWhite)));
        let p = pixel(&a, id);
        assert!(p[0] == p[1] && p[1] == p[2] && p[3] == 255, "{p:?}");
        a.do_undo();
        assert_eq!(pixel(&a, id), [200, 100, 50, 255]);
        // Invert, brightness (up and down), transparency.
        assert!(a.adjust_picture(&adj(&|x| x.recolor = Recolor::Invert)));
        assert_eq!(pixel(&a, id), [55, 155, 205, 255]);
        a.do_undo();
        assert!(a.adjust_picture(&adj(&|x| x.brightness = 20.0)));
        assert!(pixel(&a, id)[0] > 200);
        a.do_undo();
        assert!(a.adjust_picture(&adj(&|x| x.brightness = -20.0)));
        assert!(pixel(&a, id)[0] < 200);
        a.do_undo();
        assert!(a.adjust_picture(&adj(&|x| x.transparency = 50.0)));
        assert!((pixel(&a, id)[3] as i32 - 128).abs() <= 1);
        a.do_undo();
        // Sepia leaves the red strongest; contrast moves the middle grays apart.
        assert!(a.adjust_picture(&adj(&|x| x.recolor = Recolor::Sepia)));
        let s = pixel(&a, id);
        assert!(s[0] >= s[1] && s[1] >= s[2], "{s:?}");
        a.do_undo();
        let (mut g, gid) = picture([140, 140, 140, 255]);
        assert!(g.adjust_picture(&adj(&|x| x.contrast = 50.0)));
        assert!(pixel(&g, gid)[0] > 140);
    }

    #[test]
    fn nothing_to_do_nothing_selected_and_a_picture_that_is_not_one_are_refused() {
        let (mut a, _) = picture([10, 20, 30, 255]);
        let undo = a.undo.len();
        assert!(!a.adjust_picture(&Adjust::default()), "no change asked for");
        assert_eq!(a.undo.len(), undo, "and no undo step made");
        a.selection.clear();
        assert!(!a.adjust_picture(&Adjust { brightness: 10.0, ..Adjust::default() }));
        assert!(a.status.contains("select one picture"));
        a.open_adjust();
        assert!(!a.feat.adj_open);
    }
}
