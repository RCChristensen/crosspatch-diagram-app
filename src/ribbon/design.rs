// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the Design tab: themes, page setup, drawing scale and line layout.

use super::*;

pub(super) fn design_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Themes", |ui| {
        let current = app.cur().theme.clone();
        for (i, t) in crate::pagetheme::THEMES.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(54.0, 64.0), Sense::click());
            let p = ui.painter();
            let hov = resp.hovered();
            let on = current.as_ref().is_some_and(|c| c.name == t.name);
            p.rect(r.shrink(2.0), 3.0, t.background, Stroke::new(if hov || on { 2.0 } else { 1.0 }, if hov { Color32::from_rgb(0xF0, 0x8C, 0x00) } else if on { Color32::from_rgb(0x1E, 0x6F, 0xD9) } else { border() }), egui::StrokeKind::Inside);
            let v = current.as_ref().filter(|c| c.name == t.name).map(|c| c.variant as usize).unwrap_or(0);
            let b1 = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(22.0, 14.0));
            let b2 = Rect::from_min_size(r.min + vec2(24.0, 30.0), vec2(22.0, 14.0));
            p.line_segment([b1.center_bottom(), pos2(b1.center().x, b2.center().y)], Stroke::new(1.2, t.connector));
            p.line_segment([pos2(b1.center().x, b2.center().y), b2.left_center()], Stroke::new(1.2, t.connector));
            p.rect(b1, 2.0, t.accents[v], Stroke::new(1.0, crate::render::lerp_color(t.accents[v], Color32::BLACK, 0.3)), egui::StrokeKind::Inside);
            p.rect(b2, 2.0, t.accents[v], Stroke::new(1.0, crate::render::lerp_color(t.accents[v], Color32::BLACK, 0.3)), egui::StrokeKind::Inside);
            p.text(pos2(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, t.name, FontId::proportional(10.0), t.text_on_bg);
            if resp.on_hover_text(format!("Restyle the page with the {} theme (page color, shapes, lines)", t.name)).clicked() {
                app.apply_page_theme(i, 0, app.theme_all_pages);
            }
        }
        column(ui, |ui| {
            ui.label(egui::RichText::new(&*crate::locale::t("Color")).size(11.0));
            let (ti, theme) = current.as_ref().and_then(|c| crate::pagetheme::find(&c.name)).unwrap_or((0, &crate::pagetheme::THEMES[0]));
            let vsel = current.as_ref().map(|c| c.variant as usize).unwrap_or(0);
            ui.horizontal(|ui| {
                for (k, col) in theme.accents.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    ui.painter().rect(r, 3.0, *col, Stroke::new(if k == vsel && current.is_some() { 2.5 } else { 1.0 }, if k == vsel && current.is_some() { Color32::from_rgb(0x1E, 0x6F, 0xD9) } else { border() }), egui::StrokeKind::Inside);
                    if resp.on_hover_text(format!("Color {} of the {} theme", k + 1, theme.name)).clicked() {
                        app.apply_page_theme(ti, k, app.theme_all_pages);
                    }
                }
            });
            ui.checkbox(&mut app.theme_all_pages, &*crate::locale::t("All pages"));
        });
    });
    group(ui, "Drawing Scale", |ui| {
        let label = app.cur().scale.as_ref().map(|s| s.label()).unwrap_or_else(|| "No scale".into());
        if big_button(ui, Icon::Size, "Drawing Scale", app.cur().scale.is_some(), &format!("Set what one inch of the page stands for, for floor plans and dimension lines (now: {label})")).clicked() {
            app.scale_open = !app.scale_open;
        }
        if big_button(ui, Icon::Size, "Dimension Line", false, "Add a line that measures itself in the page's drawing scale").clicked() {
            app.add_dimension();
        }
    });
    group(ui, "Page Setup", |ui| {
        let landscape = app.cur().landscape;
        menu_big(ui, Icon::Orientation, "Orientation", "Portrait or landscape", |ui| {
            for (v, name) in [(false, "Portrait"), (true, "Landscape")] {
                if ui.selectable_label(landscape == v, name).clicked() {
                    app.checkpoint();
                    let pg = app.cur_mut();
                    if pg.landscape != v {
                        pg.custom_size = pg.custom_size.map(|s| vec2(s.y, s.x));
                    }
                    pg.landscape = v;
                    app.need_fit = true;
                    ui.close();
                }
            }
        });
        let paper = app.cur().paper;
        menu_big(ui, Icon::Size, "Size", "Paper size", |ui| {
            for ps in PaperSize::ALL {
                if ui.selectable_label(paper == ps, ps.label()).clicked() {
                    app.checkpoint();
                    app.cur_mut().paper = ps;
                    app.cur_mut().custom_size = None;
                    app.need_fit = true;
                    ui.close();
                }
            }
        });
        menu_big(ui, Icon::Size, "Custom Size", "Type a page size in inches, or fit the page to the drawing", |ui| {
            let id = ui.scope_id().with("custom_page_size");
            let (mut w, mut h) = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || (8.5_f32, 11.0_f32)));
            ui.horizontal(|ui| {
                ui.label(&*crate::locale::t("Width"));
                ui.add(egui::DragValue::new(&mut w).range(crate::pagesetup::MIN_INCHES..=crate::pagesetup::MAX_INCHES).speed(0.1).suffix(" in"));
                ui.label(&*crate::locale::t("Height"));
                ui.add(egui::DragValue::new(&mut h).range(crate::pagesetup::MIN_INCHES..=crate::pagesetup::MAX_INCHES).speed(0.1).suffix(" in"));
            });
            ui.data_mut(|d| d.insert_temp(id, (w, h)));
            if ui.button(&*crate::locale::t("Use this size")).clicked() {
                app.set_custom_page_size(w, h);
                ui.close();
            }
            ui.separator();
            if ui.button(&*crate::locale::t("Fit Page to Drawing")).on_hover_text(&*crate::locale::t("Move everything to the top-left and make the page just big enough, with a half-inch margin")).clicked() {
                app.fit_page_to_drawing();
                ui.close();
            }
        });
        menu_big(ui, Icon::Background, "Watermark", "Big pale text slanting across this page, behind everything: DRAFT, CONFIDENTIAL...", |ui| {
            for word in crate::watermark::PRESETS {
                if ui.selectable_label(app.cur().watermark == word, word).clicked() {
                    app.set_watermark(word);
                    ui.close();
                }
            }
            ui.separator();
            let id = ui.scope_id().with("watermark_text");
            let mut text: String = ui.data_mut(|d| d.get_temp_mut_or_insert_with(id, String::new).clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut text).hint_text(&*crate::locale::t("Your own words")).desired_width(150.0).char_limit(crate::watermark::MAX_CHARS));
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
            if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.button(&*crate::locale::t("Use these words")).clicked() {
                app.set_watermark(&text);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Remove watermark")).clicked() {
                app.set_watermark("");
                ui.close();
            }
        });
        menu_big(ui, Icon::Background, "Background", "Page background color", |ui| {
            color_palette(ui, |c| {
                app.checkpoint();
                app.cur_mut().background = c;
            });
        });
    });
    group(ui, "Layout", |ui| {
        menu_big(ui, Icon::Layout, "Re-Layout Page", "Arrange connected shapes automatically, with the shapes in each row ordered so that fewer lines cross and old line bends reset", |ui| {
            if ui.button(&*crate::locale::t("Flowchart: Top to Bottom")).clicked() {
                app.relayout(true);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Flowchart: Left to Right")).clicked() {
                app.relayout(false);
                ui.close();
            }
            ui.separator();
            if ui.button(&*crate::locale::t("Re-route Lines")).on_hover_text(&*crate::locale::t("Put lines back on their own automatic routes, dropping the bends made for places the shapes have left (the selected lines, or the lines between the selected shapes, or every line)")).clicked() {
                app.reroute_lines();
                ui.close();
            }
        });
        // (Two columns: five rows in one were taller than the ribbon and ran out of its bottom edge.)
        column(ui, |ui| {
            let mut avoid = !app.cur().no_smart_routing;
            if ui.checkbox(&mut avoid, &*crate::locale::t("Route around shapes")).on_hover_text(&*crate::locale::t("Right-angle connectors find a way around shapes in the way")).changed() {
                app.checkpoint();
                app.cur_mut().no_smart_routing = !avoid;
            }
            let mut jumps = !app.cur().no_line_jumps;
            if ui.checkbox(&mut jumps, &*crate::locale::t("Line jumps")).on_hover_text(&*crate::locale::t("Draw a small hop where connectors cross")).changed() {
                app.checkpoint();
                app.cur_mut().no_line_jumps = !jumps;
            }
        });
        column(ui, |ui| {
            for (r, name) in [(Routing::RightAngle, "Right-Angle"), (Routing::Straight, "Straight"), (Routing::Curved, "Curved")] {
                if small_button(ui, Icon::Connector, name, app.default_routing == r).on_hover_text(format!("{name} connectors (selected, or all on the page)")).clicked() {
                    app.set_routing(r);
                }
            }
        });
    });
}
