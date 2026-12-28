// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The Format panel on the right: page settings, or the look and data of whatever is selected.

use super::*;

impl App {
    pub fn format_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("format")
            .default_size(250.0)
            .size_range(200.0..=360.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(panel_bg()).stroke(Stroke::new(1.0, border())).inner_margin(Margin::symmetric(10, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let title = match (self.selected_shapes().len(), self.selected_conns().len()) {
                        (0, 0) => "Format Page",
                        (0, _) => "Format Connector",
                        _ => "Format Shape",
                    };
                    ui.label(RichText::new(&*crate::locale::t(title)).size(15.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(SYM_CLOSE).size(18.0)).frame(false)).on_hover_text(&*crate::locale::t("Close the Format panel")).clicked() {
                            self.show_format = false;
                        }
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.selection.is_empty() {
                        self.page_format(ui);
                    } else {
                        self.selection_format(ui);
                    }
                });
            });
    }

    fn page_format(&mut self, ui: &mut egui::Ui) {
        section(ui, &crate::locale::t("Page Setup"));
        let mut paper = self.cur().paper;
        let mut landscape = self.cur().landscape;
        let mut bg = self.cur().background;
        egui::Grid::new("pg").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(&*crate::locale::t("Size"));
            egui::ComboBox::from_id_salt("paper").selected_text(&*crate::locale::t(paper.label())).width(150.0).show_ui(ui, |ui| {
                for p in PaperSize::ALL {
                    ui.selectable_value(&mut paper, p, &*crate::locale::t(p.label()));
                }
            });
            ui.end_row();
            ui.label(&*crate::locale::t("Orientation"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut landscape, false, &*crate::locale::t("Portrait"));
                ui.selectable_value(&mut landscape, true, &*crate::locale::t("Landscape"));
            });
            ui.end_row();
            ui.label(&*crate::locale::t("Background"));
            crate::colorcopy::color_button(ui, &mut self.color_clip, &mut bg);
            ui.end_row();
        });
        if paper != self.cur().paper || landscape != self.cur().landscape || bg != self.cur().background {
            self.checkpoint();
            let p = self.cur_mut();
            if p.paper != paper {
                p.custom_size = None;
            }
            if p.landscape != landscape {
                p.custom_size = p.custom_size.map(|s| vec2(s.y, s.x));
            }
            p.paper = paper;
            p.landscape = landscape;
            p.background = bg;
            self.need_fit = true;
        }
        ui.add_space(8.0);
        section(ui, &crate::locale::t("Title Block"));
        self.title_block_ui(ui);
        ui.add_space(8.0);
        section(ui, &crate::locale::t("Drawing"));
        let page = self.cur();
        ui.label(crate::locale::tf("{} shapes, {} connectors", &[&page.shapes.len(), &page.connectors.len()]));
        ui.label(crate::locale::tf("{} page(s) in this drawing", &[&self.doc.pages.len()]));
        ui.add_space(8.0);
        ui.label(
            RichText::new(&*crate::locale::t("Tip: select a shape to change its fill, line, text and size here."))
                .color(gray(110))
                .size(11.5),
        );
    }

    fn selection_format(&mut self, ui: &mut egui::Ui) {
        // Show the first selected item's style.
        let first = self.selection[0];
        let (mut st, is_conn) = match first {
            Sel::Shape(id) => match self.cur().shape(id) {
                Some(s) => (s.style, false),
                None => return,
            },
            Sel::Conn(id) => match self.cur().connector(id) {
                Some(c) => (c.style, true),
                None => return,
            },
        };
        let before = st;

        if !is_conn {
            section(ui, &crate::locale::t("Fill"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.no_fill, true, &*crate::locale::t("No fill"));
                ui.radio_value(&mut st.no_fill, false, &*crate::locale::t("Solid fill"));
            });
            if !st.no_fill {
                egui::Grid::new("fill").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(&*crate::locale::t("Color"));
                    crate::colorcopy::color_button(ui, &mut self.color_clip, &mut st.fill);
                    ui.end_row();
                    ui.label(&*crate::locale::t("Gradient"));
                    let mut grad = st.fill2.is_some();
                    if ui.checkbox(&mut grad, &*crate::locale::t("Two colors")).changed() {
                        st.fill2 = grad.then(|| crate::render::lerp_color(st.fill, Color32::BLACK, 0.35));
                    }
                    ui.end_row();
                    if let Some(c2) = &mut st.fill2 {
                        ui.label(&*crate::locale::t("Second color"));
                        crate::colorcopy::color_button(ui, &mut self.color_clip, c2);
                        ui.end_row();
                        ui.label(&*crate::locale::t("Middle color"));
                        ui.horizontal(|ui| {
                            let mut on = st.fill_mid.is_some();
                            if ui.checkbox(&mut on, &*crate::locale::t("Add")).on_hover_text(&*crate::locale::t("A third color halfway between the first and the second")).changed() {
                                st.fill_mid = on.then(|| crate::render::lerp_color(st.fill, *c2, 0.5));
                            }
                            if let Some(m) = &mut st.fill_mid {
                                crate::colorcopy::color_button(ui, &mut self.color_clip, m);
                            }
                        });
                        ui.end_row();
                        ui.label(&*crate::locale::t("Direction"));
                        egui::ComboBox::from_id_salt("graddir").selected_text(&*crate::locale::t(if st.grad_vertical { "Top to bottom" } else { "Left to right" })).show_ui(ui, |ui| {
                            ui.selectable_value(&mut st.grad_vertical, true, &*crate::locale::t("Top to bottom"));
                            ui.selectable_value(&mut st.grad_vertical, false, &*crate::locale::t("Left to right"));
                        });
                        ui.end_row();
                    }
                    ui.label(&*crate::locale::t("Pattern"));
                    egui::ComboBox::from_id_salt("fillpattern").selected_text(&*crate::locale::t(FILL_PATTERNS[st.fill_pattern.min(7) as usize])).show_ui(ui, |ui| {
                        for (i, n) in FILL_PATTERNS.iter().enumerate() {
                            ui.selectable_value(&mut st.fill_pattern, i as u8, crate::locale::t(n).as_ref());
                        }
                    });
                    ui.end_row();
                    ui.label(&*crate::locale::t("Transparency"));
                    let mut tr = (100.0 - st.fill.a() as f32 / 2.55).round();
                    if ui.add(egui::Slider::new(&mut tr, 0.0..=100.0).suffix("%").integer()).changed() {
                        let a = ((100.0 - tr) * 2.55) as u8;
                        let [r, g, b, _] = st.fill.to_srgba_unmultiplied();
                        st.fill = Color32::from_rgba_unmultiplied(r, g, b, a);
                    }
                    ui.end_row();
                });
            }
            ui.checkbox(&mut st.shadow, &*crate::locale::t("Shadow"));
            if st.shadow {
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Shadow size"));
                    egui::ComboBox::from_id_salt("shadowsize").selected_text(&*crate::locale::t(["Small", "Medium", "Large"][st.shadow_size.min(2) as usize])).show_ui(ui, |ui| {
                        for (i, n) in ["Small", "Medium", "Large"].iter().enumerate() {
                            ui.selectable_value(&mut st.shadow_size, i as u8, crate::locale::t(n).as_ref());
                        }
                    });
                });
            }
            // Effects.
            ui.add_space(4.0);
            ui.label(RichText::new(&*crate::locale::t("Effects")).size(11.0).color(gray(110)));
            egui::Grid::new("effects").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for (label, id, value) in [("Glow", "fxglow", &mut st.glow), ("Soft edges", "fxsoft", &mut st.soft_edge), ("Bevel", "fxbevel", &mut st.bevel), ("3-D depth", "fxdepth", &mut st.depth)] {
                    ui.label(&*crate::locale::t(label));
                    egui::ComboBox::from_id_salt(id).selected_text(&*crate::locale::t(crate::effects::SIZES[(*value).min(3) as usize])).width(90.0).show_ui(ui, |ui| {
                        for (i, n) in crate::effects::SIZES.iter().enumerate() {
                            ui.selectable_value(value, i as u8, crate::locale::t(n).as_ref());
                        }
                    });
                    ui.end_row();
                }
            });
            ui.checkbox(&mut st.reflection, &*crate::locale::t("Reflection"));
            ui.add_space(6.0);
        }

        section(ui, &crate::locale::t("Line"));
        if !is_conn {
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.no_line, true, &*crate::locale::t("No line"));
                ui.radio_value(&mut st.no_line, false, &*crate::locale::t("Solid line"));
            });
        }
        egui::Grid::new("line").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(&*crate::locale::t("Color"));
            crate::colorcopy::color_button(ui, &mut self.color_clip, &mut st.line);
            ui.end_row();
            ui.label(&*crate::locale::t("Width"));
            ui.add(egui::Slider::new(&mut st.line_width, 0.25..=8.0).suffix(" pt").step_by(0.25));
            ui.end_row();
            ui.label(&*crate::locale::t("Dash type"));
            egui::ComboBox::from_id_salt("dash").selected_text(&*crate::locale::t(st.pattern.label())).show_ui(ui, |ui| {
                for p in LinePattern::ALL {
                    ui.selectable_value(&mut st.pattern, p, &*crate::locale::t(p.label()));
                }
            });
            ui.end_row();
            ui.label(&*crate::locale::t("Line ends"));
            egui::ComboBox::from_id_salt("linecap").selected_text(&*crate::locale::t(match st.cap { LineCap::Flat => "Flat", LineCap::Round => "Round", LineCap::Square => "Square" })).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.cap, LineCap::Flat, &*crate::locale::t("Flat"));
                ui.selectable_value(&mut st.cap, LineCap::Round, &*crate::locale::t("Round"));
                ui.selectable_value(&mut st.cap, LineCap::Square, &*crate::locale::t("Square (sticks out half a line width)"));
            });
            ui.end_row();
            ui.label(&*crate::locale::t("Corners"));
            egui::ComboBox::from_id_salt("linejoin").selected_text(&*crate::locale::t(match st.join { LineJoin::Sharp => "Sharp", LineJoin::Round => "Round", LineJoin::Bevel => "Cut off" })).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.join, LineJoin::Sharp, &*crate::locale::t("Sharp"));
                ui.selectable_value(&mut st.join, LineJoin::Round, &*crate::locale::t("Round"));
                ui.selectable_value(&mut st.join, LineJoin::Bevel, &*crate::locale::t("Cut off (shown sharp on screen, exact in PDF and pictures)"));
            });
            ui.end_row();
        });

        if let (true, Sel::Conn(id)) = (is_conn, first) {
            let c = self.cur().connector(id).unwrap().clone();
            let mut routing = c.routing;
            let mut sa = c.start_arrow;
            let mut ea = c.end_arrow;
            let mut rounded = c.rounded;
            let mut arrow_size = c.arrow_size.min(3);
            let mut label_box = c.label_box.min(100);
            egui::Grid::new("conn").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Routing"));
                egui::ComboBox::from_id_salt("route").selected_text(&*crate::locale::t(routing_label(routing))).show_ui(ui, |ui| {
                    ui.selectable_value(&mut routing, Routing::RightAngle, &*crate::locale::t("Right-angle"));
                    ui.selectable_value(&mut routing, Routing::Straight, &*crate::locale::t("Straight"));
                    ui.selectable_value(&mut routing, Routing::Curved, &*crate::locale::t("Curved"));
                });
                ui.end_row();
                ui.label(&*crate::locale::t("Corners"));
                ui.checkbox(&mut rounded, &*crate::locale::t("Rounded")).on_hover_text(&*crate::locale::t("Draw the bends of this line with rounded corners"));
                ui.end_row();
                for (label, v) in [("Begin arrow", &mut sa), ("End arrow", &mut ea)] {
                    ui.label(&*crate::locale::t(label));
                    egui::ComboBox::from_id_salt(label).selected_text(&*crate::locale::t(v.label())).show_ui(ui, |ui| {
                        for a in ArrowHead::ALL {
                            ui.selectable_value(v, a, &*crate::locale::t(a.label()));
                        }
                    });
                    ui.end_row();
                }
                ui.label(&*crate::locale::t("Arrow size"));
                egui::ComboBox::from_id_salt("arrow_size").selected_text(&*crate::locale::t(ARROW_SIZE_NAMES[arrow_size as usize])).show_ui(ui, |ui| {
                    for (i, name) in ARROW_SIZE_NAMES.iter().enumerate() {
                        ui.selectable_value(&mut arrow_size, i as u8, crate::locale::t(name).as_ref());
                    }
                });
                ui.end_row();
                ui.label(&*crate::locale::t("Label box"));
                ui.add(egui::Slider::new(&mut label_box, 0..=100).suffix(" %")).on_hover_text(&*crate::locale::t("How solid the white box behind this line's text and port names is: 100 % hides what is under it, 0 % shows it through"));
                ui.end_row();
            });
            if routing != c.routing || sa != c.start_arrow || ea != c.end_arrow || rounded != c.rounded || arrow_size != c.arrow_size.min(3) || label_box != c.label_box.min(100) {
                self.checkpoint_run(ui.input(|i| i.time));
                let conns = self.selected_conns();
                for c in self.cur_mut().connectors.iter_mut().filter(|c| conns.contains(&c.id)) {
                    if c.routing != routing {
                        c.waypoints.clear();
                    }
                    c.routing = routing;
                    c.start_arrow = sa;
                    c.end_arrow = ea;
                    c.rounded = rounded;
                    c.arrow_size = arrow_size;
                    c.label_box = label_box;
                }
            }
        }
        ui.add_space(6.0);
        if let (true, Sel::Conn(id)) = (is_conn, first) {
            section(ui, &crate::locale::t("Link"));
            self.link_ui(ui, id);
            ui.add_space(6.0);
        }

        section(ui, &crate::locale::t("Text"));
        egui::Grid::new("text").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(&*crate::locale::t("Size"));
            ui.add(egui::DragValue::new(&mut st.font_size).range(4.0..=72.0).suffix(" pt").speed(0.2));
            ui.end_row();
            ui.label(&*crate::locale::t("Color"));
            crate::colorcopy::color_button(ui, &mut self.color_clip, &mut st.text_color);
            ui.end_row();
            ui.label(&*crate::locale::t("Style"));
            ui.horizontal(|ui| {
                ui.toggle_value(&mut st.bold, RichText::new(&*crate::locale::t("B")).strong());
                ui.toggle_value(&mut st.italic, RichText::new(&*crate::locale::t("I")).italics());
            });
            ui.end_row();
            ui.label(&*crate::locale::t("Align"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.align, HAlign::Left, &*crate::locale::t("Left"));
                ui.selectable_value(&mut st.align, HAlign::Center, &*crate::locale::t("Center"));
                ui.selectable_value(&mut st.align, HAlign::Right, &*crate::locale::t("Right"));
            });
            ui.end_row();
            if !is_conn {
                ui.label(&*crate::locale::t("Up and down"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut st.valign, VAlign::Top, &*crate::locale::t("Top"));
                    ui.selectable_value(&mut st.valign, VAlign::Middle, &*crate::locale::t("Middle"));
                    ui.selectable_value(&mut st.valign, VAlign::Bottom, &*crate::locale::t("Bottom"));
                });
                ui.end_row();
                ui.label(&*crate::locale::t("Direction"));
                egui::ComboBox::from_id_salt("textdir").selected_text(&*crate::locale::t(match st.text_dir { TextDir::Across => "Across", TextDir::Down => "Down", TextDir::Up => "Up" })).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.text_dir, TextDir::Across, &*crate::locale::t("Across"));
                    ui.selectable_value(&mut st.text_dir, TextDir::Down, &*crate::locale::t("Down (turned a quarter, clockwise)"));
                    ui.selectable_value(&mut st.text_dir, TextDir::Up, &*crate::locale::t("Up (turned a quarter, anticlockwise)"));
                });
                ui.end_row();
                ui.label(&*crate::locale::t("Margin"));
                ui.add(egui::DragValue::new(&mut st.margin).range(0..=60).suffix(" pt").speed(0.3)).on_hover_text(&*crate::locale::t("Space kept clear between the text and the edge of the shape"));
                ui.end_row();
            }
        });
        ui.add_space(6.0);

        if st != before {
            // Apply only the fields that changed so a multi-selection keeps its other differences.
            self.style_selection_run(ui.input(|i| i.time), move |s| {
                macro_rules! upd {
                    ($($f:ident),*) => { $( if st.$f != before.$f { s.$f = st.$f; } )* };
                }
                upd!(fill, line, line_width, pattern, text_color, font_size, bold, italic, align, shadow, no_fill, no_line, fill2, grad_vertical, shadow_size, fill_pattern, glow, soft_edge, bevel, depth, reflection, valign, text_dir, margin, cap, join, fill_mid);
            });
        }

        if let Sel::Shape(id) = first {
            let s = self.cur().shape(id).unwrap().clone();
            section(ui, &crate::locale::t("Shape Data"));
            self.shape_data_ui(ui, id);
            ui.add_space(6.0);
            section(ui, &crate::locale::t("Size & Position"));
            let mut x = s.center.x / PX_PER_INCH;
            let mut y = s.center.y / PX_PER_INCH;
            let mut w = s.size.x / PX_PER_INCH;
            let mut h = s.size.y / PX_PER_INCH;
            let mut a = s.angle;
            egui::Grid::new("geom").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("X"));
                ui.add(egui::DragValue::new(&mut x).speed(0.01).suffix(" in").max_decimals(2));
                ui.label(&*crate::locale::t("Y"));
                ui.add(egui::DragValue::new(&mut y).speed(0.01).suffix(" in").max_decimals(2));
                ui.end_row();
                ui.label(&*crate::locale::t("W"));
                ui.add(egui::DragValue::new(&mut w).speed(0.01).range(0.05..=100.0).suffix(" in").max_decimals(2));
                ui.label(&*crate::locale::t("H"));
                ui.add(egui::DragValue::new(&mut h).speed(0.01).range(0.05..=100.0).suffix(" in").max_decimals(2));
                ui.end_row();
                ui.label(&*crate::locale::t("Angle"));
                ui.add(egui::DragValue::new(&mut a).speed(1.0).suffix(SYM_DEG).max_decimals(1));
                ui.end_row();
            });
            let changed = (x * PX_PER_INCH - s.center.x).abs() > 0.01
                || (y * PX_PER_INCH - s.center.y).abs() > 0.01
                || (w * PX_PER_INCH - s.size.x).abs() > 0.01
                || (h * PX_PER_INCH - s.size.y).abs() > 0.01
                || (a - s.angle).abs() > 0.01;
            if changed {
                self.checkpoint();
                let sh = self.cur_mut().shape_mut(id).unwrap();
                sh.center = pos2(x, y) * PX_PER_INCH;
                sh.size = vec2(w, h) * PX_PER_INCH;
                sh.angle = a.rem_euclid(360.0);
            }
        }
    }
}
