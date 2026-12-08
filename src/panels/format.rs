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
                    ui.label(RichText::new(title).size(15.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new(SYM_CLOSE).size(18.0)).frame(false)).on_hover_text("Close the Format panel").clicked() {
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
        section(ui, "Page Setup");
        let mut paper = self.cur().paper;
        let mut landscape = self.cur().landscape;
        let mut bg = self.cur().background;
        egui::Grid::new("pg").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Size");
            egui::ComboBox::from_id_salt("paper").selected_text(paper.label()).width(150.0).show_ui(ui, |ui| {
                for p in PaperSize::ALL {
                    ui.selectable_value(&mut paper, p, p.label());
                }
            });
            ui.end_row();
            ui.label("Orientation");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut landscape, false, "Portrait");
                ui.selectable_value(&mut landscape, true, "Landscape");
            });
            ui.end_row();
            ui.label("Background");
            ui.color_edit_button_srgba(&mut bg);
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
        section(ui, "Title Block");
        self.title_block_ui(ui);
        ui.add_space(8.0);
        section(ui, "Drawing");
        let page = self.cur();
        ui.label(format!("{} shapes, {} connectors", page.shapes.len(), page.connectors.len()));
        ui.label(format!("{} page(s) in this drawing", self.doc.pages.len()));
        ui.add_space(8.0);
        ui.label(
            RichText::new("Tip: select a shape to change its fill, line, text and size here.")
                .color(grey(110))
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
            section(ui, "Fill");
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.no_fill, true, "No fill");
                ui.radio_value(&mut st.no_fill, false, "Solid fill");
            });
            if !st.no_fill {
                egui::Grid::new("fill").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Color");
                    ui.color_edit_button_srgba(&mut st.fill);
                    ui.end_row();
                    ui.label("Gradient");
                    let mut grad = st.fill2.is_some();
                    if ui.checkbox(&mut grad, "Two colours").changed() {
                        st.fill2 = grad.then(|| crate::render::lerp_color(st.fill, Color32::BLACK, 0.35));
                    }
                    ui.end_row();
                    if let Some(c2) = &mut st.fill2 {
                        ui.label("Second colour");
                        ui.color_edit_button_srgba(c2);
                        ui.end_row();
                        ui.label("Middle colour");
                        ui.horizontal(|ui| {
                            let mut on = st.fill_mid.is_some();
                            if ui.checkbox(&mut on, "Add").on_hover_text("A third colour halfway between the first and the second").changed() {
                                st.fill_mid = on.then(|| crate::render::lerp_color(st.fill, *c2, 0.5));
                            }
                            if let Some(m) = &mut st.fill_mid {
                                ui.color_edit_button_srgba(m);
                            }
                        });
                        ui.end_row();
                        ui.label("Direction");
                        egui::ComboBox::from_id_salt("graddir").selected_text(if st.grad_vertical { "Top to bottom" } else { "Left to right" }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut st.grad_vertical, true, "Top to bottom");
                            ui.selectable_value(&mut st.grad_vertical, false, "Left to right");
                        });
                        ui.end_row();
                    }
                    ui.label("Pattern");
                    egui::ComboBox::from_id_salt("fillpattern").selected_text(FILL_PATTERNS[st.fill_pattern.min(7) as usize]).show_ui(ui, |ui| {
                        for (i, n) in FILL_PATTERNS.iter().enumerate() {
                            ui.selectable_value(&mut st.fill_pattern, i as u8, *n);
                        }
                    });
                    ui.end_row();
                    ui.label("Transparency");
                    let mut tr = (100.0 - st.fill.a() as f32 / 2.55).round();
                    if ui.add(egui::Slider::new(&mut tr, 0.0..=100.0).suffix("%").integer()).changed() {
                        let a = ((100.0 - tr) * 2.55) as u8;
                        let [r, g, b, _] = st.fill.to_srgba_unmultiplied();
                        st.fill = Color32::from_rgba_unmultiplied(r, g, b, a);
                    }
                    ui.end_row();
                });
            }
            ui.checkbox(&mut st.shadow, "Shadow");
            if st.shadow {
                ui.horizontal(|ui| {
                    ui.label("Shadow size");
                    egui::ComboBox::from_id_salt("shadowsize").selected_text(["Small", "Medium", "Large"][st.shadow_size.min(2) as usize]).show_ui(ui, |ui| {
                        for (i, n) in ["Small", "Medium", "Large"].iter().enumerate() {
                            ui.selectable_value(&mut st.shadow_size, i as u8, *n);
                        }
                    });
                });
            }
            // Effects.
            ui.add_space(4.0);
            ui.label(RichText::new("Effects").size(11.0).color(grey(110)));
            egui::Grid::new("effects").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for (label, id, value) in [("Glow", "fxglow", &mut st.glow), ("Soft edges", "fxsoft", &mut st.soft_edge), ("Bevel", "fxbevel", &mut st.bevel), ("3-D depth", "fxdepth", &mut st.depth)] {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(id).selected_text(crate::effects::SIZES[(*value).min(3) as usize]).width(90.0).show_ui(ui, |ui| {
                        for (i, n) in crate::effects::SIZES.iter().enumerate() {
                            ui.selectable_value(value, i as u8, *n);
                        }
                    });
                    ui.end_row();
                }
            });
            ui.checkbox(&mut st.reflection, "Reflection");
            ui.add_space(6.0);
        }

        section(ui, "Line");
        if !is_conn {
            ui.horizontal(|ui| {
                ui.radio_value(&mut st.no_line, true, "No line");
                ui.radio_value(&mut st.no_line, false, "Solid line");
            });
        }
        egui::Grid::new("line").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Color");
            ui.color_edit_button_srgba(&mut st.line);
            ui.end_row();
            ui.label("Width");
            ui.add(egui::Slider::new(&mut st.line_width, 0.25..=8.0).suffix(" pt").step_by(0.25));
            ui.end_row();
            ui.label("Dash type");
            egui::ComboBox::from_id_salt("dash").selected_text(st.pattern.label()).show_ui(ui, |ui| {
                for p in LinePattern::ALL {
                    ui.selectable_value(&mut st.pattern, p, p.label());
                }
            });
            ui.end_row();
            ui.label("Line ends");
            egui::ComboBox::from_id_salt("linecap").selected_text(match st.cap { LineCap::Flat => "Flat", LineCap::Round => "Round", LineCap::Square => "Square" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.cap, LineCap::Flat, "Flat");
                ui.selectable_value(&mut st.cap, LineCap::Round, "Round");
                ui.selectable_value(&mut st.cap, LineCap::Square, "Square (sticks out half a line width)");
            });
            ui.end_row();
            ui.label("Corners");
            egui::ComboBox::from_id_salt("linejoin").selected_text(match st.join { LineJoin::Sharp => "Sharp", LineJoin::Round => "Round", LineJoin::Bevel => "Cut off" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.join, LineJoin::Sharp, "Sharp");
                ui.selectable_value(&mut st.join, LineJoin::Round, "Round");
                ui.selectable_value(&mut st.join, LineJoin::Bevel, "Cut off (shown sharp on screen, exact in PDF and pictures)");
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
            egui::Grid::new("conn").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Routing");
                egui::ComboBox::from_id_salt("route").selected_text(routing_label(routing)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut routing, Routing::RightAngle, "Right-angle");
                    ui.selectable_value(&mut routing, Routing::Straight, "Straight");
                    ui.selectable_value(&mut routing, Routing::Curved, "Curved");
                });
                ui.end_row();
                ui.label("Corners");
                ui.checkbox(&mut rounded, "Rounded").on_hover_text("Draw the bends of this line with rounded corners");
                ui.end_row();
                for (label, v) in [("Begin arrow", &mut sa), ("End arrow", &mut ea)] {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(label).selected_text(v.label()).show_ui(ui, |ui| {
                        for a in ArrowHead::ALL {
                            ui.selectable_value(v, a, a.label());
                        }
                    });
                    ui.end_row();
                }
                ui.label("Arrow size");
                egui::ComboBox::from_id_salt("arrow_size").selected_text(ARROW_SIZE_NAMES[arrow_size as usize]).show_ui(ui, |ui| {
                    for (i, name) in ARROW_SIZE_NAMES.iter().enumerate() {
                        ui.selectable_value(&mut arrow_size, i as u8, *name);
                    }
                });
                ui.end_row();
            });
            if routing != c.routing || sa != c.start_arrow || ea != c.end_arrow || rounded != c.rounded || arrow_size != c.arrow_size.min(3) {
                self.checkpoint();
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
                }
            }
        }
        ui.add_space(6.0);
        if let (true, Sel::Conn(id)) = (is_conn, first) {
            section(ui, "Link");
            self.link_ui(ui, id);
            ui.add_space(6.0);
        }

        section(ui, "Text");
        egui::Grid::new("text").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Size");
            ui.add(egui::DragValue::new(&mut st.font_size).range(6.0..=72.0).suffix(" pt").speed(0.2));
            ui.end_row();
            ui.label("Color");
            ui.color_edit_button_srgba(&mut st.text_color);
            ui.end_row();
            ui.label("Style");
            ui.horizontal(|ui| {
                ui.toggle_value(&mut st.bold, RichText::new("B").strong());
                ui.toggle_value(&mut st.italic, RichText::new("I").italics());
            });
            ui.end_row();
            ui.label("Align");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.align, HAlign::Left, "Left");
                ui.selectable_value(&mut st.align, HAlign::Center, "Center");
                ui.selectable_value(&mut st.align, HAlign::Right, "Right");
            });
            ui.end_row();
            if !is_conn {
                ui.label("Up and down");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut st.valign, VAlign::Top, "Top");
                    ui.selectable_value(&mut st.valign, VAlign::Middle, "Middle");
                    ui.selectable_value(&mut st.valign, VAlign::Bottom, "Bottom");
                });
                ui.end_row();
                ui.label("Direction");
                egui::ComboBox::from_id_salt("textdir").selected_text(match st.text_dir { TextDir::Across => "Across", TextDir::Down => "Down", TextDir::Up => "Up" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.text_dir, TextDir::Across, "Across");
                    ui.selectable_value(&mut st.text_dir, TextDir::Down, "Down (turned a quarter, clockwise)");
                    ui.selectable_value(&mut st.text_dir, TextDir::Up, "Up (turned a quarter, anticlockwise)");
                });
                ui.end_row();
                ui.label("Margin");
                ui.add(egui::DragValue::new(&mut st.margin).range(0..=60).suffix(" pt").speed(0.3)).on_hover_text("Space kept clear between the text and the edge of the shape");
                ui.end_row();
            }
        });
        ui.add_space(6.0);

        if st != before {
            // Apply only the fields that changed so a multi-selection keeps its other differences.
            self.style_selection(move |s| {
                macro_rules! upd {
                    ($($f:ident),*) => { $( if st.$f != before.$f { s.$f = st.$f; } )* };
                }
                upd!(fill, line, line_width, pattern, text_color, font_size, bold, italic, align, shadow, no_fill, no_line, fill2, grad_vertical, shadow_size, fill_pattern, glow, soft_edge, bevel, depth, reflection, valign, text_dir, margin, cap, join, fill_mid);
            });
        }

        if let Sel::Shape(id) = first {
            let s = self.cur().shape(id).unwrap().clone();
            section(ui, "Shape Data");
            self.shape_data_ui(ui, id);
            ui.add_space(6.0);
            section(ui, "Size & Position");
            let mut x = s.center.x / PX_PER_INCH;
            let mut y = s.center.y / PX_PER_INCH;
            let mut w = s.size.x / PX_PER_INCH;
            let mut h = s.size.y / PX_PER_INCH;
            let mut a = s.angle;
            egui::Grid::new("geom").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                ui.label("X");
                ui.add(egui::DragValue::new(&mut x).speed(0.01).suffix(" in").max_decimals(2));
                ui.label("Y");
                ui.add(egui::DragValue::new(&mut y).speed(0.01).suffix(" in").max_decimals(2));
                ui.end_row();
                ui.label("W");
                ui.add(egui::DragValue::new(&mut w).speed(0.01).range(0.05..=100.0).suffix(" in").max_decimals(2));
                ui.label("H");
                ui.add(egui::DragValue::new(&mut h).speed(0.01).range(0.05..=100.0).suffix(" in").max_decimals(2));
                ui.end_row();
                ui.label("Angle");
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
