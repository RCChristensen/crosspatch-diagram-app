// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the Home tab: clipboard, font, tools, shape styles, arrange and editing.

use super::*;

pub(super) fn home_tab(app: &mut App, ui: &mut Ui) {
    let has_sel = !app.selection.is_empty();
    group(ui, "Clipboard", |ui| {
        if big_button(ui, Icon::Paste, "Paste", false, &format!("Paste shapes, or a picture from the clipboard ({SYM_CMD}V)")).clicked() {
            app.paste_from_clipboard();
        }
        column(ui, |ui| {
            if small_button(ui, Icon::Cut, "Cut", false).clicked() {
                app.copy_selection();
                app.delete_selection();
            }
            if small_button(ui, Icon::Copy, "Copy", false).clicked() {
                app.copy_selection();
            }
            if small_button(ui, Icon::Duplicate, "Duplicate", false).clicked() {
                app.duplicate();
            }
        });
        if big_button(ui, Icon::Fill, "Format Painter", app.brush.is_some(), "Copy the look of the selected shape or line, then click another to give it that look (Cmd-Option-C picks up, Cmd-Option-V applies to the selection)").clicked() {
            if app.brush.is_some() {
                app.brush = None;
                app.status = "Format Painter put down".into();
            } else {
                app.pick_up_format();
            }
        }
        if big_button(ui, Icon::Copy, "Copy as Picture", false, &format!("Copy the selection (or the page) as a picture to paste into Word or PowerPoint ({SYM_SHIFT}{SYM_CMD}C)")).clicked() {
            app.copy_as_picture();
        }
    });

    group(ui, "Font", |ui| {
        let first_style = app.selection.first().and_then(|s| match *s {
            Sel::Shape(id) => app.cur().shape(id).map(|s| s.style),
            Sel::Conn(id) => app.cur().connector(id).map(|c| c.style),
        });
        let st = first_style.unwrap_or_default();
        column(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                egui::ComboBox::from_id_salt("font").selected_text(crate::fonts::entry(st.font).name).width(104.0).show_ui(ui, |ui| {
                    for e in crate::fonts::offered() {
                        if ui.selectable_label(st.font == e.id && has_sel, e.name).on_hover_text(e.license).clicked() {
                            let id = e.id;
                            app.style_selection(|s| s.font = id);
                        }
                    }
                    ui.separator();
                    ui.label(egui::RichText::new(&*crate::locale::t("Fonts from your Mac are used as they are there;\nthey are not copied into drawings or exports.")).size(10.0).color(gray(110)));
                });
                let mut size = st.font_size;
                egui::ComboBox::from_id_salt("fsize").selected_text(format!("{size:.0}pt")).width(48.0).show_ui(ui, |ui| {
                    for s in [4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 24.0, 30.0, 36.0, 48.0] {
                        ui.selectable_value(&mut size, s, format!("{s:.0}pt"));
                    }
                });
                if (size - st.font_size).abs() > 0.01 {
                    app.style_selection(|s| s.font_size = size);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui.selectable_label(st.bold && has_sel, RichText::new(&*crate::locale::t(" B ")).strong()).on_hover_text(&*crate::locale::t("Bold")).clicked() {
                    let v = !st.bold;
                    app.style_selection(|s| s.bold = v);
                }
                if ui.selectable_label(st.italic && has_sel, RichText::new(&*crate::locale::t(" I ")).italics()).on_hover_text(&*crate::locale::t("Italic")).clicked() {
                    let v = !st.italic;
                    app.style_selection(|s| s.italic = v);
                }
                if ui.selectable_label(has_sel && app.label_marked(crate::richtext::LabelMark::Underline), RichText::new(&*crate::locale::t(" U ")).underline()).on_hover_text(&*crate::locale::t("Underline the whole label (select text while editing to underline just a part)")).clicked() {
                    app.toggle_label_mark(crate::richtext::LabelMark::Underline);
                }
                if ui.selectable_label(has_sel && app.label_marked(crate::richtext::LabelMark::Strike), RichText::new(&*crate::locale::t(" S ")).strikethrough()).on_hover_text(&*crate::locale::t("Strike through the whole label")).clicked() {
                    app.toggle_label_mark(crate::richtext::LabelMark::Strike);
                }
                if ui.button(RichText::new(&*crate::locale::t("A+")).size(12.0)).on_hover_text(&*crate::locale::t("Grow font")).clicked() {
                    app.style_selection(|s| s.font_size = (s.font_size + 2.0).min(96.0));
                }
                if ui.button(RichText::new(&*crate::locale::t("A-")).size(12.0)).on_hover_text(&*crate::locale::t("Shrink font")).clicked() {
                    app.style_selection(|s| s.font_size = (s.font_size - 2.0).max(4.0));
                }
                // A red "A" over a bar in the color the text has now (white text would otherwise leave an invisible button).
                let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
                let hot = resp.hovered();
                ui.painter().rect(rect, 3.0, if hot { accent_wash() } else { gray(236) }, Stroke::new(1.0, if hot { Color32::from_rgb(0xA8, 0xC0, 0xE6) } else { gray(210) }), egui::StrokeKind::Inside);
                ui.painter().text(pos2(rect.center().x, rect.min.y + 11.0), Align2::CENTER_CENTER, "A", FontId::proportional(14.0), Color32::from_rgb(0xC6, 0x28, 0x28));
                let bar = egui::Rect::from_min_size(pos2(rect.min.x + 5.0, rect.max.y - 6.0), vec2(rect.width() - 10.0, 3.5));
                ui.painter().rect(bar, 1.0, st.text_color, Stroke::new(1.0, gray(150)), egui::StrokeKind::Inside);
                let resp = resp.on_hover_text(&*crate::locale::t("Font color"));
                egui::Popup::menu(&resp).show(|ui| color_palette(ui, |c| app.style_selection(|s| s.text_color = c)));
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (a, label) in [(HAlign::Left, "Left"), (HAlign::Center, "Center"), (HAlign::Right, "Right")] {
                    if ui.selectable_label(has_sel && st.align == a, &*crate::locale::t(label)).clicked() {
                        app.style_selection(|s| s.align = a);
                    }
                }
            });
        });
    });

    group(ui, "Tools", |ui| {
        if big_button(ui, Icon::Pointer, "Pointer Tool", app.tool == Tool::Pointer, &format!("Select and move shapes ({SYM_CMD}1)")).clicked() {
            app.tool = Tool::Pointer;
        }
        if big_button(ui, Icon::Connector, "Connector", app.tool == Tool::Connector, &format!("Draw connectors between shapes ({SYM_CMD}3)")).clicked() {
            app.tool = Tool::Connector;
        }
        if big_button(ui, Icon::Text, "Text", app.tool == Tool::Text, &format!("Add text anywhere ({SYM_CMD}2)")).clicked() {
            app.tool = Tool::Text;
        }
        column(ui, |ui| {
            shapes_menu(app, ui);
            if small_button(ui, Icon::Line, "Line", app.tool == Tool::Line).clicked() {
                app.tool = Tool::Line;
            }
            // Freehand, arc and curve share one menu (three buttons took a column of their own).
            let drawing = matches!(app.tool, Tool::Freehand | Tool::Arc | Tool::Curve);
            let icon = match app.tool {
                Tool::Arc => Icon::Arc,
                Tool::Curve => Icon::Curve,
                _ => Icon::Pencil,
            };
            let draw = small_button(ui, icon, &format!("Draw {SYM_OPEN}"), drawing);
            egui::Popup::menu(&draw).show(|ui| {
                ui.set_min_width(170.0);
                if ui.button(&*crate::locale::t("Freehand")).on_hover_text(&*crate::locale::t("Draw a line by hand: drag on the page (finish near the start to close a loop)")).clicked() {
                    app.tool = Tool::Freehand;
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Arc")).on_hover_text(&*crate::locale::t("Drag corner to corner to draw a quarter-ellipse arc (Shift bulges it the other way). Esc cancels.")).clicked() {
                    app.tool = Tool::Arc;
                    app.curve_pts.clear();
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Curve")).on_hover_text(&*crate::locale::t("Click points one by one for a smooth curve through them; double-click or Return finishes, click the first point to close it, Esc cancels.")).clicked() {
                    app.tool = Tool::Curve;
                    app.curve_pts.clear();
                    ui.close();
                }
            });
        });
    });

    group(ui, "Shape Styles", |ui| {
        // Quick style gallery: one row of swatches and a button that opens the rest, as in desktop Visio.
        let styles = themes();
        let apply_style = |app: &mut App, t: &Theme| {
            let (f, l, tx) = (t.fill, t.line, t.text);
            app.style_selection(|s| {
                s.fill = f;
                s.line = l;
                s.text_color = tx;
                s.no_fill = false;
            });
        };
        // As many swatches as the window leaves room for (seven when it is wide); the drop-down beside them has them all.
        let in_row = (((app.ribbon_room_w - HOME_BASE_W) / 42.0).floor().max(0.0) as usize).clamp(3, 7);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for t in styles.iter().take(in_row) {
                let (r, resp) = ui.allocate_exact_size(vec2(38.0, 34.0), Sense::click());
                let p = ui.painter();
                let hot = resp.hovered();
                p.rect(r, 5.0, t.fill, Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { ACCENT } else { t.line }), egui::StrokeKind::Inside);
                p.text(r.center(), Align2::CENTER_CENTER, "Abc", FontId::proportional(11.5), t.text);
                if resp.on_hover_text(format!("{} style", t.name)).clicked() && has_sel {
                    apply_style(app, t);
                }
            }
            // The gallery's own drop-down: every style, as a grid.
            let (r, more) = ui.allocate_exact_size(vec2(16.0, 34.0), Sense::click());
            let hot = more.hovered();
            let p = ui.painter();
            if hot {
                p.rect_filled(r, 3.0, accent_wash());
            }
            let c = r.center();
            p.line_segment([pos2(c.x - 4.0, c.y - 3.0), pos2(c.x + 4.0, c.y - 3.0)], Stroke::new(1.2, gray(90)));
            p.add(egui::Shape::convex_polygon(vec![pos2(c.x - 4.0, c.y + 1.0), pos2(c.x + 4.0, c.y + 1.0), pos2(c.x, c.y + 5.5)], gray(90), Stroke::NONE));
            let more = more.on_hover_text(&*crate::locale::t("All styles"));
            egui::Popup::menu(&more).show(|ui| {
                for row in styles.chunks(4) {
                    ui.horizontal(|ui| {
                        for t in row {
                            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 30.0), Sense::click());
                            ui.painter().rect(r, 5.0, t.fill, Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { ACCENT } else { t.line }), egui::StrokeKind::Inside);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, "Abc", FontId::proportional(11.5), t.text);
                            if resp.on_hover_text(format!("{} style", t.name)).clicked() && has_sel {
                                apply_style(app, t);
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
        column(ui, |ui| {
            menu_small(ui, Icon::Fill, "Fill", |ui| {
                if ui.button(&*crate::locale::t("No Fill")).clicked() {
                    app.style_selection(|s| s.no_fill = true);
                    ui.close();
                }
                color_palette(ui, |c| {
                    app.style_selection(|s| {
                        s.fill = c;
                        s.no_fill = false;
                    });
                });
            });
            menu_small(ui, Icon::LineColor, "Line", |ui| {
                if ui.button(&*crate::locale::t("No Line")).clicked() {
                    app.style_selection(|s| s.no_line = true);
                    ui.close();
                }
                ui.menu_button(&*crate::locale::t("Weight"), |ui| {
                    for w in [0.5, 0.75, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0] {
                        if ui.button(format!("{w} pt")).clicked() {
                            app.style_selection(|s| s.line_width = w);
                            ui.close();
                        }
                    }
                });
                ui.menu_button(&*crate::locale::t("Dashes"), |ui| {
                    for pat in LinePattern::ALL {
                        if ui.button(pat.label()).clicked() {
                            app.style_selection(|s| s.pattern = pat);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                color_palette(ui, |c| {
                    app.style_selection(|s| {
                        s.line = c;
                        s.no_line = false;
                    });
                });
            });
            // Effects: shadow, glow, soft edges, bevel, 3-D depth and reflection in one menu, as in desktop Visio.
            let now = app.selection.first().and_then(|s| if let Sel::Shape(id) = s { app.cur().shape(*id) } else { None }).map(|s| s.style);
            menu_small(ui, Icon::Shadow, "Effects", |ui| {
                if !has_sel {
                    ui.label(&*crate::locale::t("Select a shape first."));
                }
                let shadow_on = now.is_some_and(|s| s.shadow);
                if ui.add_enabled(has_sel, egui::Button::new(format!("{} Shadow", if shadow_on { "\u{2713}" } else { "  " }))).clicked() {
                    app.style_selection(|s| s.shadow = !shadow_on);
                    ui.close();
                }
                let reflection_on = now.is_some_and(|s| s.reflection);
                if ui.add_enabled(has_sel, egui::Button::new(format!("{} Reflection", if reflection_on { "\u{2713}" } else { "  " }))).clicked() {
                    app.style_selection(|s| s.reflection = !reflection_on);
                    ui.close();
                }
                ui.separator();
                for (label, get) in [("Glow", 0u8), ("Soft edges", 1), ("Bevel", 2), ("3-D depth", 3)] {
                    let current = now.map(|s| match get { 0 => s.glow, 1 => s.soft_edge, 2 => s.bevel, _ => s.depth }).unwrap_or(0);
                    ui.add_enabled_ui(has_sel, |ui| {
                        ui.menu_button(label, |ui| {
                            for (i, n) in crate::effects::SIZES.iter().enumerate() {
                                if ui.selectable_label(current as usize == i, *n).clicked() {
                                    let v = i as u8;
                                    app.style_selection(|s| match get { 0 => s.glow = v, 1 => s.soft_edge = v, 2 => s.bevel = v, _ => s.depth = v });
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            });
            named_styles_menu(app, ui);
        });
    });

    group(ui, "Arrange", |ui| {
        column(ui, |ui| {
            menu_small(ui, Icon::Group, "Operations", |ui| {
                let enough = app.selected_shapes().len() >= 2;
                if !enough {
                    ui.label(&*crate::locale::t("Select two or more shapes first."));
                }
                for op in crate::shapeops::Op::ALL {
                    if ui.add_enabled(enough, egui::Button::new(op.label())).on_hover_text(op.help()).clicked() {
                        app.shape_operation(op);
                        ui.close();
                    }
                }
                if ui.add_enabled(enough, egui::Button::new(&*crate::locale::t("Trim"))).on_hover_text(&*crate::locale::t("Where the selected shapes overlap, cut the overlap away from all of them and keep the pieces")).clicked() {
                    app.shape_trim();
                    ui.close();
                }
                let any_shape = !app.selected_shapes().is_empty();
                ui.add_enabled_ui(any_shape, |ui| {
                    ui.menu_button(&*crate::locale::t("Offset Outline"), |ui| {
                        for (label, by) in [("Grow by 6 pt", 6.0f32), ("Grow by 12 pt", 12.0), ("Grow by 24 pt", 24.0), ("Shrink by 6 pt", -6.0), ("Shrink by 12 pt", -12.0), ("Shrink by 24 pt", -24.0)] {
                            if ui.button(label).clicked() {
                                app.shape_offset(by);
                                ui.close();
                            }
                        }
                    });
                });
                ui.separator();
                let has_container = app.selected_shapes().iter().any(|id| app.cur().shape(*id).is_some_and(|s| s.kind == ShapeKind::Container));
                for (label, dir, tip) in [
                    ("Make a Vertical List", Some(true), "Keep the shapes in the selected container in a neat column, in the order they sit; drop one between two to put it there"),
                    ("Make a Horizontal List", Some(false), "Keep the shapes in the selected container in a neat row, in the order they sit"),
                    ("Stop Being a List", None, "Make the selected container an ordinary container again"),
                ] {
                    if ui.add_enabled(has_container, egui::Button::new(label)).on_hover_text(tip).clicked() {
                        app.set_container_list(dir);
                        ui.close();
                    }
                }
                ui.separator();
                let one = app.selected_shapes().len() == 1 && app.selection.len() == 1;
                if ui.add_enabled(one, egui::Button::new(&*crate::locale::t("Edit Points"))).on_hover_text(&*crate::locale::t("Pull the corners of the selected shape into a new outline: drag a corner, double-click an edge to add one, click a corner and press Delete to remove it")).clicked() {
                    app.start_edit_points();
                    ui.close();
                }
                ui.separator();
                crate::diagramtools::tools_menu(app, ui);
            });
            menu_small(ui, Icon::Align, "Align", |ui| {
                for (how, name) in [("left", "Align Left"), ("center", "Align Center"), ("right", "Align Right"), ("top", "Align Top"), ("middle", "Align Middle"), ("bottom", "Align Bottom")] {
                    if ui.button(name).clicked() {
                        app.align(how);
                        ui.close();
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new(&*crate::locale::t("Relative to the page (the selection moves as one block)")).size(11.0).weak());
                for (how, name) in crate::diagramtools::PAGE_ALIGNS {
                    if ui.add_enabled(!app.selected_shapes().is_empty(), egui::Button::new(name)).clicked() {
                        app.align_to_page(how);
                        ui.close();
                    }
                }
            });
            menu_small(ui, Icon::Position, "Position", |ui| {
                if ui.button(&*crate::locale::t("Distribute Horizontally")).clicked() {
                    app.distribute(true);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Distribute Vertically")).clicked() {
                    app.distribute(false);
                    ui.close();
                }
                ui.separator();
                ui.menu_button(&*crate::locale::t("Make Same Size"), |ui| {
                    for (name, w, h) in [("Same Width", true, false), ("Same Height", false, true), ("Same Width and Height", true, true)] {
                        if ui.button(name).on_hover_text(&*crate::locale::t("Every selected shape takes the size of the first one selected")).clicked() {
                            app.make_same_size(w, h);
                            ui.close();
                        }
                    }
                });
                if ui.button(&*crate::locale::t("Fit to Text")).on_hover_text(&*crate::locale::t("Resize the selected shapes to fit their labels")).clicked() {
                    app.fit_to_text();
                    ui.close();
                }
                let (auto_on, ratio_on) = {
                    let sel: Vec<&Shape> = app.selected_shapes().iter().filter_map(|id| app.cur().shape(*id)).collect();
                    (!sel.is_empty() && sel.iter().all(|s| s.autosize), !sel.is_empty() && sel.iter().all(|s| s.keep_ratio))
                };
                if ui.checkbox(&mut { auto_on }, &*crate::locale::t("Auto-size to Text")).on_hover_text(&*crate::locale::t("The shape grows and shrinks with its label")).clicked() {
                    app.set_shape_flags(Some(!auto_on), None);
                }
                if ui.checkbox(&mut { ratio_on }, &*crate::locale::t("Lock Aspect Ratio")).on_hover_text(&*crate::locale::t("Resizing keeps the shape's proportions")).clicked() {
                    app.set_shape_flags(None, Some(!ratio_on));
                }
                ui.separator();
                ui.menu_button(&*crate::locale::t("Layout"), |ui| {
                    ui.label(egui::RichText::new(&*crate::locale::t("Places the selected shapes (all if fewer than two) by how their lines connect them")).size(11.0));
                    for l in crate::arrange::Layout::ALL {
                        if ui.button(l.label()).clicked() {
                            app.apply_layout(l);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button(&*crate::locale::t("Rotate Right 90\u{B0}")).clicked() {
                    app.rotate_selection(90.0);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Rotate Left 90\u{B0}")).clicked() {
                    app.rotate_selection(-90.0);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Flip Horizontal")).clicked() {
                    app.flip_selection(true);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Flip Vertical")).clicked() {
                    app.flip_selection(false);
                    ui.close();
                }
            });
            if small_button(ui, Icon::RotateR, "Rotate", false).clicked() {
                app.rotate_selection(90.0);
            }
        });
        if big_button(ui, Icon::Front, "Bring to Front", false, "Bring the selection in front of other shapes").clicked() {
            app.bring_to_front(true);
        }
        if big_button(ui, Icon::Back, "Send to Back", false, "Send the selection behind other shapes").clicked() {
            app.bring_to_front(false);
        }
        column(ui, |ui| {
            menu_small(ui, Icon::Group, "Lock", |ui| {
                crate::shapetools::lock_menu(app, ui);
            });
            menu_small(ui, Icon::Group, "Group", |ui| {
                if ui.button(format!("Group  ({SYM_CMD}G)")).clicked() {
                    app.group();
                    ui.close();
                }
                if ui.button(format!("Ungroup  ({SYM_SHIFT}{SYM_CMD}G)")).clicked() {
                    app.ungroup();
                    ui.close();
                }
            });
        });
    });

    group(ui, "Editing", |ui| {
        column(ui, |ui| {
            if small_button(ui, Icon::SelectAll, "Select All", false).clicked() {
                app.select_all();
            }
            if small_button(ui, Icon::Delete, "Delete", false).clicked() {
                app.delete_selection();
            }
            replace_shape_menu(app, ui);
        });
    });
}
