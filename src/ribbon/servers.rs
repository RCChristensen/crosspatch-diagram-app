// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's Servers tab: read a host's output, compare with an inventory, dependencies and capacity.

use super::*;

/// The Servers tab: the server and infrastructure side of a drawing.
pub(super) fn servers_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Hosts", |ui| {
        if big_button(ui, Icon::Rect, "Add Server", false, "Add a server shape at the middle of the view").clicked() {
            let c = app.view_center_page();
            app.checkpoint();
            let id = app.add_shape(ShapeKind::Server, c);
            app.selection = vec![Sel::Shape(id)];
        }
        if big_button(ui, Icon::Open, "Read a Host", app.feat.servers.inv_open, "Paste what a host printed (ip a, df -h, free, lscpu, systemctl, docker ps, ipconfig, systeminfo, Get-Service) and it fills the selected shape's data (name, addresses, OS, CPUs, memory, disks, services, containers), or adds a new host. Secrets in the paste are never kept").clicked() {
            app.open_inventory();
        }
    });
    group(ui, "Compare", |ui| {
        if big_button(ui, Icon::SelectAll, "Server Drift", app.feat.servers.drift_open, "Compare the drawn hosts with an inventory export (a CMDB or vCenter export as CSV or Excel, or cells pasted from a spreadsheet): hosts drawn only, hosts in the inventory only, and ones with a different address, CPU count or memory").clicked() {
            app.feat.servers.drift_open = !app.feat.servers.drift_open;
        }
    });
    group(ui, "Plan", |ui| {
        if big_button(ui, Icon::Connector, "Dependencies", app.feat.servers.deps_open, "What stops if a host or service fails, and the order to start and shut down: read from each shape's Depends on field and the lines given the Depends On role").clicked() {
            app.open_dependencies();
        }
        let pen = app.draw_role == Some(crate::lineroles::Role::DependsOn) && app.tool == Tool::Connector;
        if big_button(ui, Icon::Line, "Depends On Line", pen, "Click it, then drag from the thing that needs to the thing it needs: each line you draw is a Depends On line (Esc or click again when done). With lines already selected, it gives them the role instead").clicked() {
            app.depends_on_line_tool();
        }
        menu_big(ui, Icon::SelectAll, "Depends On Selected", "No drawing needed: click the shapes in order (click one, then Shift-click the others), then choose who needs whom", |ui| {
            ui.set_max_width(320.0);
            let ids = app.selected_shapes();
            let n = ids.len();
            // The names in the order they were clicked, so what each choice will do is written out before it is chosen.
            let names: Vec<String> = ids.iter().filter_map(|id| app.cur().shape(*id).map(crate::model::name_of)).collect();
            let list = |v: &[String]| if v.len() > 3 { format!("{}, \u{2026}", v[..3].join(", ")) } else { v.join(", ") };
            let weak = |ui: &mut egui::Ui, text: String| {
                ui.label(egui::RichText::new(text).size(11.0).weak());
            };
            if n < 2 {
                weak(ui, crate::locale::t("Select two or more shapes first: click one, then Shift-click the others. The order you click decides who needs whom.").into_owned());
            } else {
                weak(ui, crate::locale::tf("Clicked in this order: {}", &[&names.join(", ")]));
            }
            ui.separator();
            if ui.add_enabled(n >= 2, egui::Button::new(&*crate::locale::t("Each one needs the last one you clicked"))).on_hover_text(&*crate::locale::t("Click the shapes that depend, then Shift-click the one they all depend on last")).clicked() {
                app.set_dependencies(true);
                ui.close();
            }
            if n >= 2 {
                weak(ui, crate::locale::tf("{} \u{2192} needs \u{2192} {}", &[&list(&names[..n - 1]), &names[n - 1]]));
            }
            ui.add_space(4.0);
            if ui.add_enabled(n >= 2, egui::Button::new(&*crate::locale::t("The first one you clicked needs all the others"))).on_hover_text(&*crate::locale::t("Click the shape that depends first, then Shift-click everything it needs")).clicked() {
                app.set_dependencies(false);
                ui.close();
            }
            if n >= 2 {
                weak(ui, crate::locale::tf("{} \u{2192} needs \u{2192} {}", &[&names[0], &list(&names[1..])]));
            }
            ui.separator();
            if ui.add_enabled(n >= 1, egui::Button::new(&*crate::locale::t("Clear what the selected shapes need"))).clicked() {
                app.clear_dependencies();
                ui.close();
            }
        });
        if big_button(ui, Icon::Layout, "Host Capacity", app.feat.servers.cap_open, "Add up each host's VMs against its CPUs, memory and disk, and check that the other hosts of its cluster could take over if any one host failed (N+1)").clicked() {
            app.open_capacity();
        }
    });
}
