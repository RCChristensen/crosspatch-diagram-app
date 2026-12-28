// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The ribbon's the Network tab: topology, analysis, planning and comparing, views, links and colors, reports.

use super::*;

/// The Network tab: everything that reads the drawing as a network, apart from the general data tools (which stay in Data).
pub(super) fn network_tab(app: &mut App, ui: &mut Ui) {
    group(ui, "Topology", |ui| {
        if big_button(ui, Icon::Container, "From Neighbors", app.net.topo.open, "Draw the network from pasted show cdp / lldp neighbors output or a CSV of device and port pairs (live data: best for switch-to-switch links)").clicked() {
            app.net.topo.open = !app.net.topo.open;
        }
        if big_button(ui, Icon::Open, "From Config", app.net.cfg.open, "Draw devices from pasted show running-config (IOS, IOS-XE, NX-OS, ASA, Arista, Aruba, Juniper, MikroTik, FortiGate, FortiSwitch): addresses, VLANs, trunk or access ports (best for edge devices)").clicked() {
            app.net.cfg.open = !app.net.cfg.open;
        }
        if big_button(ui, Icon::Size, "Link Speeds", app.ifstatus.open, "Set the speed of the drawn lines from pasted show interfaces status (one or several switches): the speed each connected port is really running at, optics included").clicked() {
            app.open_status_for_all();
        }
    });
    group(ui, "Analyze", |ui| {
        if big_button(ui, Icon::SelectAll, "Find Weak Points", app.netcheck.open && app.netcheck.trace.is_none(), "List the devices and links whose failure would cut part of the network off (single points of failure), devices that aren't connected, and a port name used by two links on one device").clicked() {
            app.find_weak_points();
        }
        if big_button(ui, Icon::Connector, "Trace Path", (app.netcheck.open && app.netcheck.trace.is_some()) || matches!(app.net_pick, Some(crate::netcheck::Pick::TraceFirst | crate::netcheck::Pick::TraceSecond(_))), "Click this, then click the two devices one after the other (or select two first). It traces the path between them (across all pages: a device drawn on two pages is the same device): each hop with its ports, link types and speeds, the slowest link, and whether a second path with no shared link exists").clicked() {
            app.trace_selected_path();
        }
        if big_button(ui, Icon::Delete, "Failure Test", matches!(app.netcheck.last, Some(crate::netcheck::Action::Fail { .. })) && app.netcheck.open, "Select one device or line (or click this and then click a device), then see everything that would lose its way to the internet or the core (you choose which) if it failed").clicked() {
            app.failure_test_selected();
        }
        // The rarer checks live in one menu, so the ribbon stays short: each one reads what is drawn or pasted and answers one question.
        menu_big(ui, Icon::Layout, "More Checks", "Spanning tree, trunk consistency, uplink load and the resilience map", |ui| {
            if ui.button(&*crate::locale::t("Spanning Tree")).on_hover_text(&*crate::locale::t("Show the spanning tree of the whole drawing: the root bridge of each connected part (blue) and every line the tree blocks (gray), with a warning where there are loops and the root is only a guess")).clicked() {
                app.run_stp();
                ui.close();
            }
            if ui.button(&*crate::locale::t("Trunk Check")).on_hover_text(&*crate::locale::t("List the lines with something wrong written on them: the two ends disagree (mode, allowed or native VLANs, speed, duplex, from the configs pasted in From Config), a trunk allowed to carry no VLAN, a native VLAN left out of its own allowed list")).clicked() {
                app.run_trunk_check();
                ui.close();
            }
            if ui.button(&*crate::locale::t("Uplink Load")).on_hover_text(&*crate::locale::t("For every switch, add up the speed written on its drawn links toward the core (what each really runs at) against the links below it and flag the ones where the links below could carry far more than the uplinks; you choose the limit")).clicked() {
                app.run_oversub(None);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Resilience Map")).on_hover_text(&*crate::locale::t("Color every device by how well it is protected against a failure, judged for the kind of network you say this is (hub and spoke, spine and leaf, three tier, ring or mesh), with advice per device")).clicked() {
                app.open_resilience();
                ui.close();
            }
        });
    });
    group(ui, "Plan and Compare", |ui| {
        if big_button(ui, Icon::Layout, "IP Planner", app.plan.open && app.plan.tab == crate::netplan::Tab::Ip, "Which subnets the drawing uses, and the next free block of a size you ask for inside a range").clicked() {
            app.open_planner(crate::netplan::Tab::Ip);
        }
        if big_button(ui, Icon::Export, "Config Lines", app.plan.open && app.plan.tab == crate::netplan::Tab::Config, "interface and description lines for a device, written from the port names on its lines, ready to paste").clicked() {
            app.open_planner(crate::netplan::Tab::Config);
        }
        if big_button(ui, Icon::Connector, "Reachability", app.plan.open && app.plan.tab == crate::netplan::Tab::Reach, "Can one IP address reach another, and through which routers? Uses the running configs pasted in From Config: it needs the config of every router and layer-3 switch on the way, and says so where one is missing instead of guessing").clicked() {
            app.open_planner(crate::netplan::Tab::Reach);
        }
        if big_button(ui, Icon::SelectAll, "Drift Check", app.plan.open && app.plan.tab == crate::netplan::Tab::Drift, "Compare the drawing with the show cdp / lldp neighbors output or running configs pasted in From Neighbors and From Config: devices and cables only in the drawing, and only on the network").clicked() {
            app.open_planner(crate::netplan::Tab::Drift);
        }
    });
    group(ui, "Network Views", |ui| {
        menu_big(ui, Icon::Layout, "Network Views", "Make a VLAN view or an IP / subnet view of this page as a new page, or split it into one page per site; generating again replaces it", |ui| {
            if ui.button(&*crate::locale::t("VLAN view")).on_hover_text(&*crate::locale::t("One box per VLAN with the devices that carry it and the links between them")).clicked() {
                app.generate_view("vlan");
                ui.close();
            }
            if ui.button(&*crate::locale::t("IP / subnet view")).on_hover_text(&*crate::locale::t("One box per subnet with each device's address; routers sit where subnets meet; IP problems show in red")).clicked() {
                app.generate_view("ip");
                ui.close();
            }
            ui.separator();
            // On a generated page the choice is still offered for the page it was made from.
            let from = app.cur().generated.as_ref().and_then(|g| app.page_index(&g.source)).filter(|i| app.doc.pages[*i].generated.is_none()).unwrap_or(app.page);
            let fields = crate::areaview::area_fields(&app.doc.pages[from]);
            ui.menu_button(&*crate::locale::t("Per-area views"), |ui| {
                if fields.is_empty() {
                    ui.label(&*crate::locale::t("Give devices a data field such as Site or Area with two or more different values first."));
                }
                for f in &fields {
                    if ui.button(format!("Split by {f}")).on_hover_text(&*crate::locale::t("Makes NEW pages (an overview plus one page per area, linked both ways); this page is not changed")).clicked() {
                        app.generate_area_views(f);
                        ui.close();
                    }
                }
            });
        });
    });
    group(ui, "Links and Colors", |ui| {
        let sel_links = !app.selected_conns().is_empty();
        menu_big(ui, Icon::Connector, "Link Type", "Style the selected connectors as fiber, copper, trunk, access, WAN or VPN", |ui| {
            if !sel_links {
                ui.label(&*crate::locale::t("Select one or more connectors first."));
            }
            for t in LinkType::ALL {
                let (c, w, _) = t.look();
                if ui.add_enabled(sel_links, egui::Button::new(RichText::new(format!("\u{2501}\u{2501}  {}", t.label())).color(c).strong())).on_hover_text(format!("{w} pt")).clicked() {
                    app.set_link_type(Some(t));
                    ui.close();
                }
            }
            ui.separator();
            if ui.add_enabled(sel_links, egui::Button::new(&*crate::locale::t("None"))).clicked() {
                app.set_link_type(None);
                ui.close();
            }
        });
        if big_button(ui, Icon::Fill, "Color by Data", app.net.rules_open, "Color devices by a data field, e.g. Status = Down in red").clicked() {
            app.net.rules_open = !app.net.rules_open;
        }
        let legend = app.cur().show_legend;
        if big_button(ui, Icon::SelectAll, "Legend", legend, "Show a legend of the link types and colors used on this page").clicked() {
            app.checkpoint();
            app.cur_mut().show_legend = !legend;
        }
    });
    group(ui, "Network Reports", |ui| {
        if big_button(ui, Icon::SelectAll, "Check IPs", app.net.ip_issues.is_some(), "Find duplicate IP addresses, malformed addresses and addresses outside their zone's subnet").clicked() {
            app.run_ip_check();
        }
        if big_button(ui, Icon::Export, "Cable List", false, "Port-to-port list of every link, with link data").clicked() {
            app.export_cable_report();
        }
        if big_button(ui, Icon::Export, "Inventory", false, "Device counts by model on each page and in total").clicked() {
            app.export_inventory_report();
        }
        if big_button(ui, Icon::Export, "Rack Report", false, "What is in every rack unit of every rack, as a spreadsheet (right-click a container to make a rack)").clicked() {
            app.export_rack_report();
        }
        menu_big(ui, Icon::Container, "Rack Size", "Add or remove units on the selected rack (you can also drag its top or bottom edge)", |ui| {
            let selected = app.selected_shapes();
            match selected.iter().copied().find(|id| app.cur().shape(*id).is_some_and(|s| crate::rack::rack_units(s).is_some())) {
                Some(id) => crate::rack::rack_size_menu(app, ui, id),
                None => {
                    ui.label(&*crate::locale::t("Select a rack first (a container made into a rack)."));
                }
            }
        });
    });
}
