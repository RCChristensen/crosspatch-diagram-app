//! The right-click menu on the canvas (shapes, lines, connection points and empty page).

use super::*;

pub(super) fn context_menu(app: &mut App, resp: &Response) {
    resp.context_menu(|ui| {
        ui.set_min_width(180.0);
        let has = !app.selection.is_empty();
        if ui.add_enabled(has, egui::Button::new(&*crate::locale::t("Cut")).shortcut_text(format!("{SYM_CMD}X"))).clicked() {
            app.copy_selection();
            app.delete_selection();
            ui.close();
        }
        if ui.add_enabled(has, egui::Button::new(&*crate::locale::t("Copy")).shortcut_text(format!("{SYM_CMD}C"))).clicked() {
            app.copy_selection();
            ui.close();
        }
        if ui.add(egui::Button::new(&*crate::locale::t("Copy as Picture")).shortcut_text(format!("{SYM_SHIFT}{SYM_CMD}C"))).clicked() {
            app.copy_as_picture();
            ui.close();
        }
        if ui.button(egui::RichText::new(&*crate::locale::t("Paste")).size(14.0)).on_hover_text(&*crate::locale::t("Paste shapes, or a picture from the clipboard")).clicked() {
            app.paste_from_clipboard();
            ui.close();
        }
        if ui.button(&*crate::locale::t("Paste in Place")).on_hover_text(&*crate::locale::t("Paste what was copied exactly where it was copied from")).clicked() {
            app.paste_in_place();
            ui.close();
        }
        if ui.add_enabled(has, egui::Button::new(&*crate::locale::t("Duplicate")).shortcut_text(format!("{SYM_CMD}D"))).clicked() {
            app.duplicate();
            ui.close();
        }
        ui.separator();
        if has {
            if !app.selected_shapes().is_empty() {
                crate::diagramtools::tools_menu(app, ui);
                ui.separator();
            }
            // A shape whose text was locked (a Visio stencil can bring that along) is unlocked by choosing Edit Text, instead of doing nothing.
            let text_locked = matches!(app.selection[0], Sel::Shape(id) if app.cur().shape(id).is_some_and(|s| s.lock.text));
            let edit_label = if text_locked { "Unlock Text and Edit" } else { "Edit Text" };
            if ui.button(&*crate::locale::t(edit_label)).on_hover_text(&*crate::locale::t(if text_locked { "This shape's text is locked; this unlocks it so you can type a name" } else { "Type the text of this shape or line" })).clicked() {
                let s = app.selection[0];
                if let Sel::Shape(id) = s
                    && text_locked {
                        app.set_lock(&[id], crate::shapetools::LockPart::Text, false);
                    }
                app.start_edit(s, None);
                ui.close();
            }
            if !app.selected_conns().is_empty() {
                if ui.button(&*crate::locale::t("Reverse direction")).on_hover_text(&*crate::locale::t("Swap the two ends of the line, so its arrow points at the other shape (for a Depends On line: which one needs which). Port names stay with their shapes")).clicked() {
                    app.reverse_lines();
                    ui.close();
                }
                // The port channel, where it is easy to find: one line becomes two side by side; two or more lines between the same devices become one bundle.
                let n_lines = app.selected_conns().len();
                let label = if n_lines >= 2 { crate::locale::tf("Bundle these {} lines as a port channel", &[&n_lines]) } else { crate::locale::t("Make a port channel (2 links)").to_string() };
                if ui.button(label).on_hover_text(&*crate::locale::t("One line becomes two side by side with an oval round them; several lines between the same two devices are merged into one bundle. More links: Connector > Port channel")).clicked() {
                    app.bundle_selected_lines();
                    ui.close();
                }
                let moved_label = app.selected_conns().iter().any(|id| app.cur().connector(*id).is_some_and(|c| c.label_at.is_some() || c.start_label_at.is_some() || c.end_label_at.is_some()));
                if ui.add_enabled(moved_label, egui::Button::new(&*crate::locale::t("Reset label position"))).on_hover_text(&*crate::locale::t("Put the text of the line back in the middle (select the line, then drag its text to slide it along the line)")).clicked() {
                    app.reset_label_positions();
                    ui.close();
                }
                if ui.add_enabled(app.selection_has_custom_path(), egui::Button::new(&*crate::locale::t("Reset line path"))).on_hover_text(&*crate::locale::t("Put the line back on its automatic route")).clicked() {
                    app.reset_line_path();
                    ui.close();
                }
                // Choose which side of a device a line attaches to (no zooming in to nudge it).
                if let [Sel::Conn(cid)] = app.selection[..]
                    && let Some(c) = app.cur().connector(cid) {
                        let (from_ok, to_ok) = (c.from.glued_shape().is_some(), c.to.glued_shape().is_some());
                        for (label, start, ok) in [("Attach start to", true, from_ok), ("Attach end to", false, to_ok)] {
                            if ok {
                                ui.menu_button(label, |ui| {
                                    for (name, side) in [("Top", 0usize), ("Right", 1), ("Bottom", 2), ("Left", 3)] {
                                        if ui.button(name).clicked() {
                                            app.attach_end_to_side(cid, start, side);
                                            ui.close();
                                        }
                                    }
                                });
                            }
                        }
                    }
                ui.menu_button(&*crate::locale::t("Set link speed"), |ui| {
                    ui.label(egui::RichText::new(&*crate::locale::t("What the link really runs at (the optic in use), not what the port can do")).size(11.0).color(egui::Color32::from_gray(100)));
                    for s in ["10M", "100M", "1G", "2.5G", "5G", "10G", "25G", "40G", "50G", "100G", "200G", "400G"] {
                        if ui.button(s).clicked() {
                            app.set_link_speed(Some(s));
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button(&*crate::locale::t("Clear the speed")).clicked() {
                        app.set_link_speed(None);
                        ui.close();
                    }
                });
                if app.selection_can_undo_snap() && ui.button(&*crate::locale::t("Undo line snap")).on_hover_text(&*crate::locale::t("Bring back the narrow step the line just snapped out")).clicked() {
                    app.undo_line_snap();
                    ui.close();
                }
            }
            // All four ways to change what is in front of what, in one place.
            ui.menu_button(&*crate::locale::t("Order"), |ui| {
                if ui.button(&*crate::locale::t("Bring to Front")).clicked() {
                    app.bring_to_front(true);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Bring Forward")).on_hover_text(&*crate::locale::t("Move the selection one step in front: past the nearest shape it overlaps")).clicked() {
                    app.step_order(true);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Send Backward")).on_hover_text(&*crate::locale::t("Move the selection one step behind: past the nearest shape it overlaps")).clicked() {
                    app.step_order(false);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Send to Back")).clicked() {
                    app.bring_to_front(false);
                    ui.close();
                }
                ui.separator();
                // Shapes are behind the lines unless set otherwise (an oval ringing a bundle of lines goes in front).
                if ui.button(&*crate::locale::t("In front of lines")).on_hover_text(&*crate::locale::t("Draw the selected shapes over the lines, for example an oval around lines that make a port channel")).clicked() {
                    app.set_over_lines(true);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Behind lines")).on_hover_text(&*crate::locale::t("Draw the selected shapes under the lines again (the usual)")).clicked() {
                    app.set_over_lines(false);
                    ui.close();
                }
            });
            // Lock what must not change by accident, and describe pictures for people who can't see them.
            {
                let ids = app.selected_shapes();
                if !ids.is_empty() {
                    let all = |f: fn(&Lock) -> bool| ids.iter().all(|id| app.cur().shape(*id).is_some_and(|s| f(&s.lock)));
                    let (mut pos, mut size, mut text) = (all(|l| l.pos), all(|l| l.size), all(|l| l.text));
                    ui.menu_button(&*crate::locale::t("Lock"), |ui| {
                        if ui.checkbox(&mut pos, &*crate::locale::t("Position")).changed() {
                            app.set_lock(&ids, crate::shapetools::LockPart::Position, pos);
                        }
                        if ui.checkbox(&mut size, &*crate::locale::t("Size")).changed() {
                            app.set_lock(&ids, crate::shapetools::LockPart::Size, size);
                        }
                        if ui.checkbox(&mut text, &*crate::locale::t("Text")).changed() {
                            app.set_lock(&ids, crate::shapetools::LockPart::Text, text);
                        }
                        ui.separator();
                        if ui.button(&*crate::locale::t("Unlock everything")).clicked() {
                            app.unlock_all(&ids);
                            ui.close();
                        }
                    });
                }
                if let [Sel::Shape(id)] = app.selection[..]
                    && ui.button(&*crate::locale::t("Alt text...")).clicked() {
                        app.edit_alt_text(id);
                        ui.close();
                    }
            }
            // Formulas for one shape's size, text, colors and data.
            if let [Sel::Shape(id)] = app.selection[..]
                && ui.button(&*crate::locale::t("ShapeSheet (formulas)...")).on_hover_text(&*crate::locale::t("Give this shape formulas, e.g. a fill that turns red when Status is Down")).clicked() {
                    app.sheet.id = Some(id);
                    ui.close();
                }
            // Any other data field, the same value on every selected shape.
            if app.data_targets().len() > 1 && ui.button(&*crate::locale::t("Set a data field on all selected...")).on_hover_text(&*crate::locale::t("Give VLAN, Location, Owner or any field the same value on every selected shape")).clicked() {
                app.start_multi_field();
                ui.close();
            }
            // Everything that only makes sense for one kind of device lives under "Device tools", in a submenu per kind, so the menu stays short
            // and the options can still be found.
            let device_selected = app.selected_shapes().iter().any(|id| app.cur().shape(*id).is_some_and(is_plain_device));
            let container_selected = matches!(app.selection[..], [Sel::Shape(id)] if app.cur().shape(id).is_some_and(|s| s.kind == ShapeKind::Container));
            if device_selected || container_selected {
                ui.menu_button(&*crate::locale::t("Device tools"), |ui| {
                    if device_selected {
                        ui.menu_button(&*crate::locale::t("Network devices"), |ui| {
                            net_tools(app, ui);
                        });
                    }
                    if matches!(app.selection[..], [Sel::Shape(_)]) {
                        ui.menu_button(&*crate::locale::t("Rack equipment"), |ui| {
                            rack_tools(app, ui);
                        });
                    }
                });
            }
            // Things that belong on every page (a title box, a logo, the page number) live on a shared background page.
            if !app.selected_shapes().is_empty() && !app.cur().is_background && ui.button(&*crate::locale::t("Show on every page")).on_hover_text(&*crate::locale::t("Moves the selection to a background page, so it appears on every page and is edited once")).clicked() {
                app.show_on_every_page();
                ui.close();
            }
            // Connect this shape to another page (a distribution switch to the page of everything below it).
            // For a switch stack drawn as several pictures the link belongs to the whole stack: it is kept on its top one.
            if let Some(id) = app.link_target() {
                let linked = app.cur().shape(id).and_then(|s| s.page_link.clone());
                let others: Vec<(usize, String)> = app.doc.pages.iter().enumerate().filter(|(i, _)| *i != app.page).map(|(i, p)| (i, p.name.clone())).collect();
                let has_url = app.cur().shape(id).is_some_and(|s| s.link_url.is_some());
                if ui.button(if has_url { "Edit the web or SSH link..." } else { "Web or SSH link..." }).clicked() {
                    app.start_url_edit(id);
                    ui.close();
                }
                if has_url && ui.button(&*crate::locale::t("Open the link")).clicked() {
                    app.open_link_of(id);
                    ui.close();
                }
                if has_url {
                    let more: Vec<String> = app.cur().shape(id).map(|s| s.more_links.clone()).unwrap_or_default();
                    ui.menu_button(if more.is_empty() { "More links".to_string() } else { format!("More links ({})", more.len()) }, |ui| {
                        for (i, url) in more.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button(url).on_hover_text(&*crate::locale::t("Open this link")).clicked() {
                                    app.open_more_link(id, i);
                                    ui.close();
                                }
                                if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Remove this link")).clicked() {
                                    app.remove_more_link(id, i);
                                    ui.close();
                                }
                            });
                        }
                        if more.len() < crate::pagelinks::MAX_MORE_LINKS && ui.button(&*crate::locale::t("Add another link...")).clicked() {
                            app.start_more_link_edit(id);
                            ui.close();
                        }
                    });
                }
                ui.menu_button(&*crate::locale::t("Page link"), |ui| {
                    if let Some(name) = &linked {
                        if ui.button(format!("Go to the page {name}")).clicked() {
                            app.go_to_page_of(id);
                            ui.close();
                        }
                        ui.separator();
                    }
                    if ui.button(&*crate::locale::t("New page for what's below this")).clicked() {
                        app.new_page_for_shape(id);
                        ui.close();
                    }
                    if !others.is_empty() {
                        ui.separator();
                        ui.label(&*crate::locale::t("Link to an existing page:"));
                        for (i, n) in &others {
                            if ui.button(n).clicked() {
                                app.link_shape_to_page(id, *i);
                                ui.close();
                            }
                        }
                    }
                    if linked.is_some() {
                        ui.separator();
                        if ui.button(&*crate::locale::t("Remove the page link")).clicked() {
                            app.remove_page_link(id);
                            ui.close();
                        }
                    }
                });
            }
            ui.menu_button(&*crate::locale::t("Group"), |ui| {
                if ui.button(&*crate::locale::t("Group")).clicked() {
                    app.group();
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Ungroup")).clicked() {
                    app.ungroup();
                    ui.close();
                }
            });
            if !app.selected_conns().is_empty() {
                ui.menu_button(&*crate::locale::t("Connector"), |ui| {
                    for r in [Routing::RightAngle, Routing::Straight, Routing::Curved] {
                        if ui.button(routing_label(r)).clicked() {
                            app.set_routing(r);
                            ui.close();
                        }
                    }
                    // One line made into a bundle of several side by side, with an oval round them (a port channel / link aggregation).
                    if let [Sel::Conn(_)] = app.selection[..] {
                        let now = app.bundle_size();
                        ui.menu_button(&*crate::locale::t("Port channel (bundle of lines)"), |ui| {
                            for n in [2usize, 3, 4, 6, 8] {
                                if ui.selectable_label(now == n, crate::locale::tf("{} links", &[&n])).clicked() {
                                    let ring = app.bundle_ring;
                                    app.make_port_channel(n, ring);
                                    ui.close();
                                }
                            }
                            ui.separator();
                            ui.checkbox(&mut app.bundle_ring, &*crate::locale::t("Ring them with an oval")).on_hover_text(&*crate::locale::t("Draws an oval round the lines, in front of them, when you choose a number above"));
                            if ui.add_enabled(now > 1, egui::Button::new(&*crate::locale::t("Back to one link"))).clicked() {
                                app.make_port_channel(1, false);
                                ui.close();
                            }
                        })
                        .response
                        .on_hover_text(&*crate::locale::t("Turn this line into several side by side (two links, three links...), like a port channel; each can be given its own port names"));
                    }
                    if ui.button(&*crate::locale::t("Direct link (straight, small dots)")).on_hover_text(&*crate::locale::t("A short straight line with a small dot on each end, for devices that connect straight to each other, such as the HA ports of a firewall pair")).clicked() {
                        app.make_direct_link();
                        ui.close();
                    }
                });
            }
            ui.separator();
            if ui.button(&*crate::locale::t("Format Shape...")).clicked() {
                app.show_format = true;
                ui.close();
            }
            if ui.button(&*crate::locale::t("Delete")).clicked() {
                app.delete_selection();
                ui.close();
            }
        } else {
            if ui.button(&*crate::locale::t("Select All")).clicked() {
                app.select_all();
                ui.close();
            }
            if ui.button(&*crate::locale::t("Fit to Window")).clicked() {
                app.need_fit = true;
                ui.close();
            }
            if ui.button(&*crate::locale::t("Format Page...")).clicked() {
                app.show_format = true;
                ui.close();
            }
        }
    });
}

/// A drawn device: not a container, a text box or a note.
fn is_plain_device(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note)
}

/// Device tools > Network devices: pasted output for one device (neighbors, config, routing table), subnets, ports, stacks.
fn net_tools(app: &mut App, ui: &mut egui::Ui) {
    // Pasted output for the device that was right-clicked: neighbors are added around it, the other two go into its data.
    if let [Sel::Shape(id)] = app.selection[..]
        && app.cur().shape(id).is_some_and(is_plain_device) {
            if ui.button(&*crate::locale::t("Add neighbors...")).on_hover_text(&*crate::locale::t("Paste this device's show cdp / lldp neighbors: its neighbors are added around it")).clicked() {
                app.open_neighbors_for(id);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Add running config...")).on_hover_text(&*crate::locale::t("Paste this device's show running-config: its subnets, VLANs and addresses go into its data")).clicked() {
                app.open_config_for(id);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Add routing table...")).on_hover_text(&*crate::locale::t("Paste this layer-3 device's show ip route: its routes go into its data, for following paths the way the router would")).clicked() {
                app.open_routes_for(id);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Add interface status...")).on_hover_text(&*crate::locale::t("Paste this switch's show interfaces status: every drawn line on one of its connected ports gets the speed the port is running at")).clicked() {
                app.open_status_for(id);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Select downstream")).on_hover_text(&*crate::locale::t("Select this device and everything that depends on it: the devices further from the core that are reached only through it or the devices below it")).clicked() {
                app.select_around(id, None);
                ui.close();
            }
            ui.menu_button(&*crate::locale::t("Select within N hops"), |ui| {
                for n in 1..=4usize {
                    if ui.button(format!("{n} hop{}", if n == 1 { "" } else { "s" })).clicked() {
                        app.select_around(id, Some(n));
                        ui.close();
                    }
                }
            });
            if ui.button(&*crate::locale::t("Add VLAN table...")).on_hover_text(&*crate::locale::t("Paste this switch's show vlan brief: its VLANs and their names go into its data, so the VLAN view includes it")).clicked() {
                app.open_vlans_for(id);
                ui.close();
            }
            if ui.button(&*crate::locale::t("Set as spanning tree root")).on_hover_text(&*crate::locale::t("Gives this device the lowest STP priority (4096) so Trace Path's spanning-tree logic uses it as the root bridge; any other device that had a priority that low is moved up")).clicked() {
                app.set_stp_root(id);
                ui.close();
            }
            if app.has_stp_priority(id) && ui.button(&*crate::locale::t("Clear spanning tree priority")).on_hover_text(&*crate::locale::t("Removes this device's STP priority field")).clicked() {
                app.clear_stp_priority(id);
                ui.close();
            }
        }
    // Set a device's subnet (CIDR or mask) by hand, for one device or several at once.
    if app.selected_shapes().iter().any(|id| app.cur().shape(*id).is_some_and(is_plain_device)) && ui.button(if app.selected_shapes().len() > 1 { "Set subnet on all selected (CIDR or mask)..." } else { "Set subnet (CIDR or mask)..." }).clicked() {
        app.start_subnet_edit();
        ui.close();
    }
    // Connection points of your own on a single device.
    if let [Sel::Shape(id)] = app.selection[..]
        && app.cur().shape(id).is_some_and(|s| !s.kind.is_container() && s.kind != ShapeKind::Text) {
            if let Some((sid, idx)) = app.context_point.filter(|(sid, _)| *sid == id) {
                if ui.button(&*crate::locale::t("Name this port...")).on_hover_text(&*crate::locale::t("Gi1/0/12, Port 3...: a line that ends here shows this name")).clicked() {
                    app.start_point_rename(sid, idx);
                    ui.close();
                }
                if ui.button(&*crate::locale::t("Remove this connection point")).clicked() {
                    app.remove_connection_point(sid, idx);
                    ui.close();
                }
            } else if app.cur().shape(id).is_some_and(|s| s.bounds().contains(app.context_at)) && ui.button(&*crate::locale::t("Add connection point here")).clicked() {
                app.add_connection_point(id, app.context_at);
                ui.close();
            }
        }
    // Numbered ports on one device or on several selected devices at once.
    let ported: Vec<u64> = app.selected_shapes().into_iter().filter(|id| app.cur().shape(*id).is_some_and(|s| !s.kind.is_container() && s.kind != ShapeKind::Text)).collect();
    if !ported.is_empty() && ported.len() == app.selection.len() {
        if ui.button(&*crate::locale::t("Add numbered ports...")).on_hover_text(&*crate::locale::t("Connection points named Gi1/0/1, Gi1/0/2... along the device, so a line can end on one specific port")).clicked() {
            app.start_ports_edit(&ported);
            ui.close();
        }
        if ported.iter().any(|id| app.cur().shape(*id).is_some_and(|s| !s.custom_points.is_empty())) && ui.button(&*crate::locale::t("Remove all my connection points")).clicked() {
            app.clear_connection_points(&ported);
            ui.close();
        }
    }
    // A switch with one uplink module looks like a single switch: this makes it a stack of any size.
    if let [Sel::Shape(id)] = app.selection[..] {
        let stackable = app.cur().shape(id).is_some_and(|s| matches!(s.kind, ShapeKind::Switch | ShapeKind::Router | ShapeKind::Firewall | ShapeKind::Server | ShapeKind::Custom));
        if stackable {
            ui.menu_button(&*crate::locale::t("Make this a stack"), |ui| {
                for n in 2..=10usize {
                    if ui.button(format!("{n} units")).clicked() {
                        app.make_stack(id, n);
                        ui.close();
                    }
                }
            });
        }
    }
}

/// Device tools > Rack equipment: make a rack, its size, the height of a piece of equipment.
fn rack_tools(app: &mut App, ui: &mut egui::Ui) {
    // Rack elevations: a container becomes a rack; equipment gets a height in rack units and snaps into the rack.
    if let [Sel::Shape(id)] = app.selection[..] {
        if let Some(ShapeKind::Container | ShapeKind::Rectangle | ShapeKind::RoundedRect) = app.cur().shape(id).map(|s| s.kind) {
            ui.menu_button(&*crate::locale::t("Make this a rack"), |ui| {
                for u in [6u32, 12, 24, 42, 45, 48] {
                    if ui.button(format!("{u}U rack")).clicked() {
                        app.make_rack(id, u);
                        ui.close();
                    }
                }
            });
        }
        if app.cur().shape(id).is_some_and(|s| crate::rack::rack_units(s).is_some()) {
            ui.menu_button(&*crate::locale::t("Rack size (U)"), |ui| crate::rack::rack_size_menu(app, ui, id));
        }
        if app.cur().shape(id).is_some_and(|s| !s.kind.is_container() && s.kind != ShapeKind::Text) {
            ui.menu_button(&*crate::locale::t("Rack unit height"), |ui| {
                for h in 1..=8u32 {
                    if ui.button(format!("{h}U")).clicked() {
                        app.set_u_height(id, h);
                        ui.close();
                    }
                }
            });
        }
    }
}
