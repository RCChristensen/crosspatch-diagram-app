//! The ribbon's the Insert tab: pages, pictures, shapes, links and text.

use super::*;

pub(super) fn insert_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Pages", |ui| {
        if big_button(ui, Icon::NewPage, "Blank Page", false, "Insert a new page").clicked() {
            app.new_page();
        }
        if big_button(ui, Icon::DeletePage, "Delete Page", false, "Delete the current page").clicked() {
            app.delete_page(app.page);
        }
    });
    let center = {
        let s = app.cur().size();
        pos2(s.x / 2.0, s.y / 2.0)
    };
    group(ui, "Floor Plan", |ui| {
        if big_button(ui, Icon::Line, "Wall", app.tool == Tool::Wall, "Drag along a wall: walls straighten and meet the ends of other walls. Doors and windows from Floor Plan Parts snap into them.").clicked() {
            app.tool = Tool::Wall;
        }
        if big_button(ui, Icon::Size, "Room Areas", false, "Write each selected room's area under its name (all rooms if none are selected), in the page's drawing scale").clicked() {
            app.label_room_areas();
        }
        if big_button(ui, Icon::Size, "Dimension Walls", false, "Add a self-measuring dimension line beside each selected wall (all walls if none are selected)").clicked() {
            app.dimension_walls();
        }
    });
    group(ui, "Diagram Parts", |ui| {
        if big_button(ui, Icon::Container, "Container", false, "Insert a container to group shapes visually").clicked() {
            app.add_shape(ShapeKind::Container, center);
        }
        if big_button(ui, Icon::Layout, "Swimlane", false, "Add a lane for a cross-functional flowchart (new lanes stack under the last one). Dragging a lane's edge moves the edge it shares with its neighbor, and the width of the whole column of lanes changes together; hold Option to move only the lane you grab").clicked() {
            app.add_shape(ShapeKind::Swimlane, center);
        }
        if big_button(ui, Icon::Callout, "Callout", false, "Insert a callout").clicked() {
            app.add_shape(ShapeKind::Callout, center);
        }
        if big_button(ui, Icon::Size, "Header & Footer", !app.cur().header_footer.is_empty(), "Text at the top and bottom of every page, with page numbers, date and file name").clicked() {
            app.open_header_footer();
        }
        let tb = app.cur().title_block.is_some();
        if big_button(ui, Icon::Size, "Title Block", tb, "Corner box with title, site, author, revision and date (date updates when you save)").clicked() {
            app.toggle_title_block();
        }
        if big_button(ui, Icon::Callout, "Note", false, "Insert a sticky note").clicked() {
            app.add_shape(ShapeKind::Note, center);
        }
    });
    group(ui, "Text", |ui| {
        if big_button(ui, Icon::Text, "Text Box", false, "Insert a text box").clicked() {
            let id = app.add_shape(ShapeKind::Text, center);
            app.start_edit(Sel::Shape(id), None);
        }
    });
    group(ui, "Illustrations", |ui| {
        if big_button(ui, Icon::Rect, "Rectangle", false, "Insert a rectangle").clicked() {
            app.add_shape(ShapeKind::Rectangle, center);
        }
        if big_button(ui, Icon::Ellipse, "Ellipse", false, "Insert an ellipse").clicked() {
            app.add_shape(ShapeKind::Ellipse, center);
        }
        if big_button(ui, Icon::Connector, "Connector", app.tool == Tool::Connector, "Draw connectors").clicked() {
            app.tool = Tool::Connector;
        }
        column(ui, |ui| {
            if small_button(ui, Icon::SelectAll, "Number Shapes", app.feat.num_open).on_hover_text(&*crate::locale::t("Number the selected shapes in reading order (1, 2, 3 or A, B, C, with a prefix)")).clicked() {
                app.feat.num_open = !app.feat.num_open;
                if app.feat.num_start == 0 && app.feat.num_prefix.is_empty() {
                    app.feat.num_start = 1;
                }
            }
            menu_small(ui, Icon::Connector, "Line Roles", |ui| {
                let any_line = !app.selected_conns().is_empty();
                for role in crate::lineroles::Role::ALL {
                    if ui.add_enabled(any_line, egui::Button::new(role.label())).on_hover_text(role.help()).clicked() {
                        app.set_line_role(role);
                        ui.close();
                    }
                }
                ui.separator();
                let two = app.selected_shapes().len() == 2;
                if ui.add_enabled(two, egui::Button::new(&*crate::locale::t("Add Message Between Lifelines"))).on_hover_text(&*crate::locale::t("Select two lifelines: a level message is drawn between them at the next free height")).clicked() {
                    app.add_sequence_message(false);
                    ui.close();
                }
                if ui.add_enabled(two, egui::Button::new(&*crate::locale::t("Add Return Between Lifelines"))).on_hover_text(&*crate::locale::t("Select two lifelines: a dashed return is drawn back at the next free height")).clicked() {
                    app.add_sequence_message(true);
                    ui.close();
                }
                ui.separator();
                if ui.button(&*crate::locale::t("Check BPMN Flows")).on_hover_text(&*crate::locale::t("Report a message flow inside one pool and a sequence flow that crosses pools")).clicked() {
                    app.check_bpmn_flows();
                    ui.close();
                }
            });
        });
    });
    group(ui, "Pictures", |ui| {
        if big_button(ui, Icon::Open, "Picture", false, "Insert a picture file (PNG, JPG, GIF, BMP or SVG) as a picture").clicked() {
            app.insert_picture_dialog();
        }
        if big_button(ui, Icon::Group, "SVG as Shapes", false, "Insert an SVG drawing as one editable shape made of outlines (recolor it, pull its corners with Edit Points), instead of a flat picture").clicked() {
            app.insert_svg_shapes_dialog();
        }
        if big_button(ui, Icon::Fit, "Crop Picture", app.feat.crop_open, "Cut the edges off the selected picture").clicked() {
            app.open_crop();
        }
        if big_button(ui, Icon::Size, "Adjust Picture", app.feat.adj_open, "Brightness, contrast, black and white, sepia, inverted colors and transparency for the selected picture").clicked() {
            app.open_adjust();
        }
    });
}
