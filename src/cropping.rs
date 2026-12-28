// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Crop Picture: cut the edges off a picture on the page. The picture is cut for real (a new, smaller picture replaces it, and the shape shrinks to
//! match, staying where the kept part was), so every export and a saved Visio file show the cropped picture. Undo brings the whole picture back.

use crate::app::*;
use base64::Engine;
use eframe::egui::{self, pos2, vec2};

/// The most that may be cut from each side, as a percentage; the sides together always leave at least a tenth of the picture each way.
const MAX_SIDE: f32 = 90.0;

impl App {
    /// The id of the one selected shape if it is a picture (a shape holding exactly one picture and no outlines).
    pub fn selected_picture(&self) -> Option<u64> {
        let ids = self.selected_shapes();
        let id = *ids.first().filter(|_| ids.len() == 1 && self.selection.len() == 1)?;
        let s = self.cur().shape(id)?;
        (s.images.len() == 1 && s.paths.is_empty()).then_some(id)
    }

    /// Open the crop window for the selected picture.
    pub fn open_crop(&mut self) {
        if self.selected_picture().is_none() {
            self.status = "Crop Picture: select one picture first".into();
            return;
        }
        self.feat.crop = [0.0; 4];
        self.feat.crop_open = true;
    }

    /// Cut `crop` = [left, top, right, bottom] percent off the selected picture. False (with a message) if it can't be done.
    pub fn crop_picture(&mut self, crop: [f32; 4]) -> bool {
        let Some(id) = self.selected_picture() else {
            self.status = "Crop Picture: select one picture first".into();
            return false;
        };
        let f: Vec<f32> = crop.iter().map(|v| (v / 100.0).clamp(0.0, MAX_SIDE / 100.0)).collect();
        let (l, t, r, b) = (f[0], f[1], f[2], f[3]);
        if l + r > 0.9 || t + b > 0.9 {
            self.status = "Crop Picture: that leaves too little of the picture".into();
            return false;
        }
        if crop.iter().all(|v| *v <= 0.0) {
            return false;
        }
        let shape = self.cur().shape(id).unwrap().clone();
        let key = shape.images[0].key.clone();
        let Some(bytes) = self.doc.images.get(&key).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()) else {
            self.status = "Crop Picture: the picture's data is missing".into();
            return false;
        };
        let Some(img) = crate::limits::decode_picture(&bytes) else {
            self.status = "Crop Picture: this picture can't be read".into();
            return false;
        };
        let (w, h) = (img.width() as f32, img.height() as f32);
        let (x0, y0) = ((l * w).round() as u32, (t * h).round() as u32);
        let (cw, ch) = ((((1.0 - l - r) * w).round() as u32).max(1), (((1.0 - t - b) * h).round() as u32).max(1));
        let cropped = img.crop_imm(x0.min(img.width() - 1), y0.min(img.height() - 1), cw, ch);
        let mut png = std::io::Cursor::new(Vec::new());
        if cropped.write_to(&mut png, image::ImageFormat::Png).is_err() {
            self.status = "Crop Picture: the cut picture couldn't be made".into();
            return false;
        }
        let png = png.into_inner();
        let new_key = crate::vsdx_read::image_key(&png);
        self.checkpoint();
        self.doc.images.insert(new_key.clone(), base64::engine::general_purpose::STANDARD.encode(&png));
        // The kept part stays where it was: the shape shrinks about the middle of what is kept, turned and flipped as the shape is.
        let kept = vec2(1.0 - l - r, 1.0 - t - b);
        let local_mid = pos2(((l + (1.0 - r)) / 2.0 - 0.5) * shape.size.x, ((t + (1.0 - b)) / 2.0 - 0.5) * shape.size.y);
        let new_mid = shape.to_page(local_mid);
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.images[0].key = new_key;
            s.size = vec2((shape.size.x * kept.x).max(2.0), (shape.size.y * kept.y).max(2.0));
            s.center = new_mid;
        }
        // The old picture is dropped from the drawing when nothing else uses it (the undo copy still holds it).
        let used = self.doc.pages.iter().any(|p| p.shapes.iter().any(|s| s.images.iter().any(|i| i.key == key)));
        if !used {
            self.doc.images.remove(&key);
        }
        self.status = format!("Cropped the picture to {}\u{00D7}{} pixels", cropped.width(), cropped.height());
        true
    }

    pub fn crop_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.crop_open;
        let mut apply = false;
        if self.selected_picture().is_none() {
            self.feat.crop_open = false;
            return;
        }
        crate::app::window("Crop Picture").open(&mut open).default_width(300.0).resizable(false).show(ctx, |ui| {
            ui.label(&*crate::locale::t("Cut this much off each side (percent of the picture):"));
            egui::Grid::new("crop_sides").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                for (i, name) in ["Left", "Top", "Right", "Bottom"].iter().enumerate() {
                    ui.label(&*crate::locale::t(name));
                    ui.add(egui::Slider::new(&mut self.feat.crop[i], 0.0..=MAX_SIDE).suffix("%").fixed_decimals(0));
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Crop")).on_hover_text(&*crate::locale::t("Cut the picture (Undo brings it back)")).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Reset")).clicked() {
                    self.feat.crop = [0.0; 4];
                }
            });
        });
        self.feat.crop_open = open;
        if apply {
            let crop = self.feat.crop;
            if self.crop_picture(crop) {
                self.feat.crop_open = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_picture() -> (App, u64) {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        let img = image::RgbaImage::from_fn(40, 20, |x, _| if x < 20 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let id = a.insert_picture("two.png", png.into_inner(), Some(pos2(300.0, 300.0))).unwrap();
        (a, id)
    }

    #[test]
    fn cropping_cuts_the_picture_and_shrinks_the_shape_in_place() {
        let (mut a, id) = app_with_picture();
        let before = a.cur().shape(id).unwrap().clone();
        assert!(a.crop_picture([50.0, 0.0, 0.0, 50.0]));
        let s = a.cur().shape(id).unwrap();
        // Half the width and half the height are left; the kept (blue, bottom right) part stays where it was.
        assert!((s.size.x - before.size.x / 2.0).abs() < 0.5 && (s.size.y - before.size.y / 2.0).abs() < 0.5);
        assert!((s.center.x - (before.center.x + before.size.x / 4.0)).abs() < 0.5);
        assert!((s.center.y - (before.center.y - before.size.y / 4.0)).abs() < 0.5);
        let bytes = base64::engine::general_purpose::STANDARD.decode(a.doc.images.get(&s.images[0].key).unwrap()).unwrap();
        let img = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!((img.width(), img.height()), (20, 10));
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 255, 255], "only the blue half is left");
        // Undo brings the whole picture back.
        a.do_undo();
        let s = a.cur().shape(id).unwrap();
        assert!((s.size.x - before.size.x).abs() < 0.01);
    }

    #[test]
    fn a_crop_that_leaves_too_little_or_a_non_picture_is_refused() {
        let (mut a, _) = app_with_picture();
        assert!(!a.crop_picture([60.0, 0.0, 60.0, 0.0]));
        assert!(a.status.contains("too little"));
        a.selection.clear();
        assert!(!a.crop_picture([10.0, 0.0, 0.0, 0.0]));
        assert!(a.status.contains("select one picture"));
    }
}
