// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the File tab: opening, saving, exporting, history, stencils, calendar, privacy, help and about.

use super::*;

pub(super) fn file_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Drawing", |ui| {
        if big_button(ui, Icon::New, "New", false, &format!("Start a blank drawing ({SYM_CMD}N)")).clicked() {
            app.new_document();
        }
        if big_button(ui, Icon::Layout, "From Template", app.templates_open, "Start from a network diagram, rack layout, floor plan or flowchart").clicked() {
            app.open_templates();
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let open = big_button(ui, Icon::Open, "Open", false, &format!("Open a saved drawing: Visio, draw.io and the other drawing files ({SYM_CMD}O)"));
            let open_w = open.rect.width();
            if open.clicked() {
                app.open_dialog();
            }
            // A slim bar under Open, as wide as the Open button (a whole button beside it would not fit the ribbon in every language).
            let (arrow_rect, arrow) = ui.allocate_exact_size(vec2(open_w, 16.0), Sense::click());
            if arrow.hovered() {
                ui.painter().rect(arrow_rect, 3.0, accent_wash(), Stroke::new(1.0, Color32::from_rgb(0xB9, 0xCE, 0xEC)), egui::StrokeKind::Inside);
            }
            ui.painter().text(arrow_rect.center(), Align2::CENTER_CENTER, SYM_OPEN, FontId::proportional(11.0), gray(60));
            a11y_button(ui, &arrow, "Open Recent", None);
            let arrow = arrow.on_hover_text(&*crate::locale::t("Open Recent: the last drawings you opened or saved"));
            egui::Popup::menu(&arrow).show(|ui| {
                ui.set_min_width(190.0);
                let mut pick = None;
                if app.recent.items.is_empty() {
                    ui.label(egui::RichText::new(&*crate::locale::t(if app.privacy.keep_recent { "No recent drawings yet" } else { "Open Recent is switched off (File > Privacy)" })).size(11.0).color(gray(110)));
                }
                for p in &app.recent.items {
                    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                    if ui.button(name).on_hover_text(p.display().to_string()).clicked() {
                        pick = Some(p.clone());
                        ui.close();
                    }
                }
                if !app.recent.items.is_empty() {
                    ui.separator();
                    if ui.button(&*crate::locale::t("Clear Menu")).clicked() {
                        app.recent.clear();
                        ui.close();
                    }
                }
                if let Some(p) = pick {
                    app.open_recent(p);
                }
            });
        });
        if big_button(ui, Icon::Save, "Save", false, &format!("Save ({SYM_CMD}S)")).clicked() {
            app.save(false);
        }
        if big_button(ui, Icon::Save, "Save As", false, "Save a copy under a new name").clicked() {
            app.save(true);
        }
    });
    // One Export button for every file format (Open already reads Visio, draw.io and the other drawing files, so there is no import button
    // for them). Calendar and stencils keep their own groups.
    group(ui, "Export", |ui| {
        menu_big(ui, Icon::Export, "Export", "Save this drawing as a Visio, draw.io or AutoCAD file, a picture, a PDF or a web page", |ui| {
            ui.label(egui::RichText::new(&*crate::locale::t("Drawing files")).size(11.0).color(gray(110)));
            if ui.button(&*crate::locale::t("Visio copy (.vsdx)")).on_hover_text(&*crate::locale::t("Save a copy of this drawing as a Visio file")).clicked() {
                app.export_vsdx();
                ui.close();
            }
            if ui.checkbox(&mut app.doc.visio_effect_cells, &*crate::locale::t("Visio effect settings in Visio files")).on_hover_text(&*crate::locale::t("Also write glow, soft edges, reflection and bevel as Visio's own effect settings when saving a .vsdx. Not checked in desktop Visio (it is not available here), so it is off unless you choose it; the effects come back in Crosspatch either way.")).changed() {
                app.mark_changed();
            }
            if ui.button(&*crate::locale::t("draw.io (.drawio)")).on_hover_text(&*crate::locale::t("Save a copy for draw.io / diagrams.net: shapes, lines with their bends, port names, device data and icons; checked when saved")).clicked() {
                app.export_drawio();
                ui.close();
            }
            if ui.button(&*crate::locale::t("AutoCAD (.dxf)")).on_hover_text(&*crate::locale::t("Save this page for AutoCAD and other CAD programs: outlines, lines and text, in real units if the page has a scale (DWG itself is Autodesk's closed format)")).clicked() {
                app.export_dxf();
                ui.close();
            }
            ui.separator();
            ui.label(egui::RichText::new(&*crate::locale::t("Pictures")).size(11.0).color(gray(110)));
            if ui.button(&*crate::locale::t("PNG picture (.png)")).on_hover_text(&*crate::locale::t("Export this page as a PNG image at the chosen quality")).clicked() {
                app.export_png();
                ui.close();
            }
            ui.menu_button(&*crate::locale::t("PNG quality"), |ui| {
                for (label, scale) in crate::pictureio::PNG_SCALES {
                    if ui.selectable_label((app.png_scale - scale).abs() < 0.01, label).clicked() {
                        app.png_scale = scale;
                        ui.close();
                    }
                }
            });
            ui.checkbox(&mut app.png_embed, &*crate::locale::t("Include the drawing in the PNG")).on_hover_text(&*crate::locale::t("Store the whole drawing inside the picture, so opening the PNG here brings the drawing back for editing. Anyone who gets the picture can read every detail of the drawing from it: addresses, VLANs, descriptions. Off by default."));
            for (idx, label) in [(5usize, "JPEG picture (.jpg)"), (6, "GIF picture (.gif)"), (7, "TIFF picture (.tiff)")] {
                if ui.button(label).clicked() {
                    app.export_format(idx);
                    ui.close();
                }
            }
            if ui.button(&*crate::locale::t("SVG vector (.svg)")).on_hover_text(&*crate::locale::t("Export this page as an SVG drawing")).clicked() {
                app.export_svg();
                ui.close();
            }
            ui.separator();
            ui.label(egui::RichText::new(&*crate::locale::t("Documents")).size(11.0).color(gray(110)));
            if ui.button(&*crate::locale::t("PDF, every page (.pdf)")).clicked() {
                app.export_pdf();
                ui.close();
            }
            if ui.button(&*crate::locale::t("PDF, this page only")).clicked() {
                app.export_pdf_page();
                ui.close();
            }
            if ui.button(&*crate::locale::t("Web page, all pages (.html)")).clicked() {
                app.export_format(8);
                ui.close();
            }
        });
        if big_button(ui, Icon::Paste, "Print", false, &format!("Print every page ({SYM_CMD}P)")).clicked() {
            app.print();
        }
    });
    group(ui, "History", |ui| {
        if big_button(ui, Icon::RotateR, "Version History", app.history.is_some(), "See the copies kept each time you saved, what changed, and bring one back").clicked() {
            app.open_history();
        }
        if big_button(ui, Icon::Save, "Save a Version", false, "Keep a copy of the drawing as it is now, even before saving").clicked() {
            app.save_version("");
        }
    });
    group(ui, "Undo", |ui| {
        if big_button(ui, Icon::Undo, "Undo", false, &format!("Undo ({SYM_CMD}Z)")).clicked() {
            app.do_undo();
        }
        if big_button(ui, Icon::Redo, "Redo", false, &format!("Redo ({SYM_SHIFT}{SYM_CMD}Z)")).clicked() {
            app.do_redo();
        }
        if big_button(ui, Icon::RotateR, "Undo List", app.feat.undo_open, "See every step that can be taken back, in words, and go back to just before any of them").clicked() {
            app.feat.undo_open = !app.feat.undo_open;
        }
        if big_button(ui, Icon::Undo, "Back to Saved", false, "Take back everything since the drawing was last saved or opened").clicked() {
            app.back_to_saved();
        }
    });
    group(ui, "Stencils", |ui| {
        if big_button(ui, Icon::Container, "Import Stencil", false, "Add Visio stencils (.vssx) or icon pictures to My Shapes").clicked() {
            app.import_stencil_dialog(false);
        }
        if big_button(ui, Icon::Open, "Import Folder", false, "Add every stencil and icon in a folder").clicked() {
            app.import_stencil_dialog(true);
        }
    });
    group(ui, "Calendar", |ui| {
        if big_button(ui, Icon::Export, "Export Calendar", false, "Save the notes typed into the day boxes of a calendar page (File > From Template > Calendar) as events in a .ics file. Open that file in Calendar: it asks which calendar to add them to").clicked() {
            app.export_calendar();
        }
        if big_button(ui, Icon::Export, "Add to Calendar", false, "Open this calendar page's notes in the Calendar app, which shows the events and asks which calendar to add them to; nothing is added unless you confirm there").clicked() {
            app.add_to_calendar();
        }
    });
    group(ui, "Privacy", |ui| {
        if big_button(ui, Icon::Save, "Saved Copies", app.privacy_open, "See what the app keeps on this Mac (recovery copies, saved versions), turn it off, or delete it").clicked() {
            app.privacy_open = !app.privacy_open;
        }
    });
    group(ui, "Info", |ui| {
        if big_button(ui, Icon::SelectAll, "Properties", app.feat.info_open, "Title, author, company, keywords and description: saved in the file (Windows and the Finder show them)").clicked() {
            app.open_info();
        }
    });
    group(ui, "Help", |ui| {
        if big_button(ui, Icon::SelectAll, "Help & Privacy", app.help_tab.is_some(), "Getting started, the keyboard shortcuts, and what the app does with your files (it never uses the network)").clicked() {
            app.help_tab = Some(crate::help::HelpTab::Start);
        }
        if big_button(ui, Icon::Fit, "Welcome Tour", app.feat.tour_open, "Six short steps on what to try first").clicked() {
            app.feat.tour_step = 0;
            app.feat.tour_open = true;
        }
    });
    group(ui, "About", |ui| {
        column(ui, |ui| {
            // (Never wrapped: near the right edge a wrapped label became hundreds of points tall and ran out of the ribbon.)
            let line = |ui: &mut Ui, t: egui::RichText| {
                ui.add(egui::Label::new(t).wrap_mode(egui::TextWrapMode::Extend));
            };
            line(ui, egui::RichText::new(&*crate::locale::t("Crosspatch")).strong().size(13.0));
            line(ui, egui::RichText::new(format!("Version {}", crate::app::VERSION)).size(11.5).color(gray(90)));
            line(ui, egui::RichText::new(&*crate::locale::t("No data leaves this Mac")).size(11.0).color(gray(110)));
        });
    });
}
