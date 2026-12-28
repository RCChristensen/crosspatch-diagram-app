// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The network tools driven through the simulated window: the From Neighbors and From Config builders and what they draw, switch stacks,
//! addresses under devices, a device's own page, the IP check and subnet windows, weak points, trace path, the right-click device tools and
//! the cable list. (The general editing tests are in `ui.rs`, which also holds the example network `network_demo`; the harness is in `harness.rs`.)

use super::harness::Harness;
use super::ui::network_demo;
use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Event, Key, Modifiers, Pos2, Rect, pos2, vec2};

#[test]
fn network_features_render_report_and_round_trip() {
    let doc = network_demo();
    let dir = std::env::temp_dir();
    std::fs::write(dir.join("ds_network.diagram"), serde_json::to_string(&doc).unwrap()).unwrap();
    crate::pdf::write(&doc, &dir.join("ds_network.pdf")).unwrap();
    // Cable list: both ends, ports and link data.
    let (csv, n) = crate::netdocs::cable_csv(&doc);
    assert_eq!(n, 3);
    assert!(csv.contains("\"core-sw1\",\"Te1/0/10\",\"acc-sw1\",\"Te1/1/1\",\"Trunk\""), "{csv}");
    assert!(csv.lines().next().unwrap().ends_with("\"Speed\""));
    // Inventory counts by model.
    assert!(crate::netdocs::inventory_csv(&doc).contains("\"C9300-48P\",2"));
    // Color rule matches the Down switch.
    let p = &doc.pages[0];
    assert!(crate::netdocs::rule_color(p, &p.shapes[2]).is_some());
    // Ports, link type and link data survive a Visio round trip.
    let path = dir.join("ds_network.vsdx");
    crate::vsdx_write::write(&doc, &path).unwrap();
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let c = &back.pages[0].connectors[1];
    assert_eq!((c.start_label.as_str(), c.end_label.as_str()), ("Te1/0/10", "Te1/1/1"));
    assert_eq!(c.link_type, Some(LinkType::Trunk));
    assert_eq!(c.data[0].value, "10G");
    // And it all draws in the app.
    let mut h = Harness::new();
    h.app.doc = doc;
    h.app.need_fit = true;
    h.frame();
    h.frame();
}

#[test]
fn ip_check_and_topology_windows_draw_and_work() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    for s in h.app.doc.pages[0].shapes.iter_mut().take(2) {
        s.data.push(DataField { label: "IP address".into(), value: "10.9.9.9".into() });
    }
    h.app.run_ip_check();
    h.frame();
    h.frame();
    let issues = h.app.net.ip_issues.clone().unwrap();
    assert_eq!(issues.iter().filter(|i| i.message.contains("10.9.9.9 is used by 2")).count(), 2);
    h.app.go_to_shape(issues[0].page, issues[0].shape);
    assert_eq!(h.app.selection.len(), 1);

    h.app.net.topo.open = true;
    h.app.net.topo.text = "sw1,Gi1/0/1,sw2,Gi1/0/2\nsw1,Gi1/0/3,rtr1,Gi0/0\n".into();
    h.frame();
    h.frame();
    let found = crate::topology::parse(&h.app.net.topo.text, "");
    let page = crate::topology::build_page(&mut h.app.doc, 0, &found, Routing::RightAngle);
    h.app.page = page;
    h.frame();
    assert_eq!(h.app.doc.pages.len(), 2, "the demo page isn't empty, so the topology gets its own page");
    assert_eq!(h.app.cur().shapes.len(), 3);
}

#[test]
fn topology_window_stays_a_fixed_height_when_the_pasted_text_is_long() {
    let mut h = Harness::new();
    // A tall window, so the dialog's own height (not the screen) is what is measured.
    h.screen_h = 1400.0;
    h.app.net.topo.open = true;
    h.app.net.topo.text = "sw1,Gi1/0/1,sw2,Gi1/0/2\n".to_string();
    for _ in 0..3 {
        h.frame();
    }
    let height = |h: &Harness| {
        h.ctx
            .memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.height()).fold(0.0, f32::max))
    };
    let small = height(&h);
    // With ports and addresses to choose from, the choices stay folded under "Options" so the window stays compact.
    h.app.net.topo.text = "sw1,Gi1/0/1,sw2,Gi1/0/2\n".to_string();
    h.app.net.topo.text = "-----\nDevice ID: sw2\nIP address: 10.0.0.2\nPlatform: cisco WS-C3850-24P,  Capabilities: Switch\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi1/0/2\n".to_string();
    for _ in 0..3 {
        h.frame();
    }
    let with_options = height(&h);
    assert!(with_options < small + 60.0, "the options are folded away, not shown in front: {small} -> {with_options}");
    let small = with_options;
    h.app.net.topo.text += &"some other line of text\n".repeat(400);
    for _ in 0..3 {
        h.frame();
    }
    let big = height(&h);
    assert!(small > 100.0, "window was found: {small}");
    assert!((big - small).abs() < 2.0, "the window doesn't grow with the pasted text (the text box scrolls): {small} -> {big}");
}

#[test]
fn port_names_are_drawn_above_every_line() {
    let mut doc = network_demo();
    // (The legend is drawn last and has lines of its own.)
    doc.pages[0].show_legend = false;
    doc.pages[0].title_block = None;
    let svg = crate::export::page_to_svg(&doc.pages[0], &doc.images);
    let last_line = svg.rfind("<polyline").expect("lines are drawn");
    for port in ["Te1/0/10", "Te1/1/1", "port1"] {
        let at = svg.find(port).unwrap_or_else(|| panic!("{port} is drawn"));
        assert!(at > last_line, "{port} is drawn after the last line, so no line covers it");
    }
}

#[test]
fn double_clicking_an_address_under_a_device_edits_it() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    h.app.cur_mut().data_graphics = vec!["Model".into()];
    h.app.need_fit = true;
    h.frame();
    h.frame();
    let shape = h.app.cur().shapes[0].clone();
    let (at, w) = crate::datalink::data_anchor(&shape);
    let spot = h.screen(pos2(at.x + w / 2.0, at.y + 6.0));
    h.double_click(spot);
    let edit = h.app.data_edit.clone().expect("the editor opened on the line that was clicked");
    assert_eq!((edit.shape, edit.label.as_str()), (shape.id, "Model"));
    assert_eq!(edit.text, "C9500-48Y4C");
    h.frame();
    h.frame();
    // Type a different address and keep it: the value changes, in one undo step.
    h.app.data_edit.as_mut().unwrap().text = "10.9.9.9".into();
    h.app.commit_data_edit();
    let value = |h: &Harness| h.app.cur().shapes[0].data.iter().find(|d| d.label == "Model").unwrap().value.clone();
    assert_eq!(value(&h), "10.9.9.9");
    h.app.do_undo();
    assert_eq!(value(&h), "C9500-48Y4C");
    // Canceling (Esc) leaves it alone.
    for _ in 0..40 {
        h.frame();
    }
    h.double_click(spot);
    assert!(h.app.data_edit.is_some());
    h.key(Key::Escape, Modifiers::NONE);
    h.frame();
    assert!(h.app.data_edit.is_none());
    assert_eq!(value(&h), "C9500-48Y4C");
}

#[test]
fn an_address_entered_on_one_stack_member_is_entered_on_all_of_them() {
    use crate::vsdx_read::StencilItem;
    let text = "core1#show cdp neighbors detail
-------------------------
Device ID: DEMO-Core
IP address: 10.1.0.1
Platform: cisco C9606R,  Capabilities: Router Switch IGMP
Interface: TwentyFiveGigE1/0/46,  Port ID (outgoing port): FiftyGigE2/5/0/10
-------------------------
Device ID: DEMO-Core
IP address: 10.1.0.1
Platform: cisco C9606R,  Capabilities: Router Switch IGMP
Interface: TwentyFiveGigE2/0/46,  Port ID (outgoing port): FiftyGigE1/5/0/10
";
    let t = crate::topology::parse(text, "");
    let art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    let item = StencilItem { name: "x".into(), shape: art, images: Default::default() };
    let picks: Vec<Option<StencilItem>> = t.devices.iter().map(|_| Some(item.clone())).collect();
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    // Stencils give separate member boxes (four numbers in the interface); the root is split too when asked.
    crate::topology::build_page_opts(&mut h.app.doc, 0, &t, Routing::RightAngle, &picks, crate::topology::Include { stack: true, ..Default::default() });
    let ip = |h: &Harness, name: &str| -> String {
        let s = h.app.cur().shapes.iter().find(|s| s.text == name).unwrap_or_else(|| panic!("{name}"));
        s.data.iter().find(|d| d.label == "IP address").map(|d| d.value.clone()).unwrap_or_default()
    };
    let id = |h: &Harness, name: &str| h.app.cur().shapes.iter().find(|s| s.text == name).unwrap().id;
    assert_eq!((ip(&h, "DEMO-Core (1)"), ip(&h, "DEMO-Core (2)")), ("10.1.0.1".into(), "10.1.0.1".into()));
    h.app.start_data_edit(id(&h, "DEMO-Core (1)"), "IP address");
    h.app.data_edit.as_mut().unwrap().text = "10.9.9.9".into();
    h.app.commit_data_edit();
    assert_eq!((ip(&h, "DEMO-Core (1)"), ip(&h, "DEMO-Core (2)")), ("10.9.9.9".into(), "10.9.9.9".into()), "both members changed");
    // Each box keeps its own name.
    assert!(h.app.cur().shapes.iter().any(|s| s.text == "DEMO-Core (2)"));
    // One undo puts both back.
    h.app.do_undo();
    assert_eq!((ip(&h, "DEMO-Core (1)"), ip(&h, "DEMO-Core (2)")), ("10.1.0.1".into(), "10.1.0.1".into()));
}

#[test]
fn right_clicking_a_switch_can_turn_it_into_a_stack_of_any_size() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    let sw = h.app.cur().shapes[2].clone();
    let before = h.app.cur().shapes.len();
    // A plain switch: gets an outline and a small note, grouped with it.
    h.app.make_stack(sw.id, 6);
    let p = h.app.cur();
    assert_eq!(p.shapes.len(), before + 2);
    let note = p.shapes.iter().find(|s| s.text == "6x").expect("the 6x note");
    assert_eq!(p.shapes.iter().filter(|s| s.group == note.group).count(), 3, "outline, switch and note are one object");
    h.frame();
    h.app.do_undo();
    assert_eq!(h.app.cur().shapes.len(), before);

    // A stencil picture: six pictures, one under the other, grouped; the name goes under the bottom one.
    let mut pic = Shape::new(h.app.doc.alloc_id(), ShapeKind::Custom, pos2(300.0, 300.0));
    pic.size = vec2(80.0, 30.0);
    pic.text = "edge-sw".into();
    pic.data = vec![DataField { label: "Hostname".into(), value: "edge-sw".into() }, DataField { label: "IP address".into(), value: "10.0.0.5".into() }];
    let pid = pic.id;
    h.app.cur_mut().shapes.push(pic);
    h.app.make_stack(pid, 6);
    let members: Vec<Shape> = h.app.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Stack" && d.value == "edge-sw")).cloned().collect();
    assert_eq!(members.len(), 6);
    assert!(members.iter().all(|s| s.group == members[0].group && s.group.is_some()));
    let mut ys: Vec<i32> = members.iter().map(|s| s.center.y as i32).collect();
    ys.sort();
    ys.dedup();
    assert_eq!(ys.len(), 6, "stacked one under the other");
    assert_eq!(members.iter().filter(|s| !s.text.is_empty()).count(), 1, "one name, under the bottom picture");
    // And an address changed on one is changed on all six.
    h.app.start_data_edit(members[0].id, "IP address");
    h.app.data_edit.as_mut().unwrap().text = "10.0.0.99".into();
    h.app.commit_data_edit();
    let ips: Vec<String> = h.app.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Stack")).map(|s| s.data.iter().find(|d| d.label == "IP address").unwrap().value.clone()).collect();
    assert_eq!(ips, vec!["10.0.0.99"; 6]);
}

#[test]
fn the_neighbors_dialog_shows_every_setting_without_scrolling_on_a_normal_window() {
    let text = "DEMOLAND-Core#show cdp neighbors detail
-------------------------
Device ID: SITE-A
IP address: 10.1.0.2
Platform: cisco C9300X-48HX,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE1/0/1,  Port ID (outgoing port): TwentyFiveGigE1/1/7
-------------------------
Device ID: SITE-A
IP address: 10.1.0.2
Platform: cisco C9300X-48HX,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE2/0/1,  Port ID (outgoing port): TwentyFiveGigE2/1/8
";
    let mut h = Harness::new();
    h.app.net.topo.open = true;
    h.app.net.topo.text = text.into();
    // Everything that can appear at once: stencil question, root model box with a "didn't match" notice, all options.
    h.app.net.topo.use_stencils = true;
    h.app.net.topo.root_model = "C9606X".into();
    h.app.custom_stencils = vec![crate::stencils::CustomStencil { name: "Cisco: Cores".into(), items: vec![], bundled: true }];
    let height_at = |h: &mut Harness, screen_h: f32| -> f32 {
        let mut last = 0.0;
        for _ in 0..4 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, screen_h))),
                time: Some(h.time),
                focused: true,
                ..Default::default()
            };
            h.time += 1.0 / 60.0;
            let app = &mut h.app;
            let mut out = h.ctx.run_ui(raw, |ui| app.draw(ui));
            out.textures_delta.clear();
            last = h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.height()).fold(0.0, f32::max));
        }
        last
    };
    let normal = height_at(&mut h, 900.0);
    let tall = height_at(&mut h, 2000.0);
    assert!(tall > 300.0, "the dialog is showing: {tall}");
    assert!((normal - tall).abs() < 2.0, "on a 900-tall window the dialog is as tall as it needs to be ({normal} vs {tall}), so nothing needs scrolling");
}

#[test]
fn a_device_opens_its_own_page_and_that_page_leads_back() {
    let mut h = Harness::new();
    h.app.doc = network_demo();
    h.app.doc.pages[0].name = "Top level".into();
    let dist = h.app.cur().shapes[0].clone();
    let before = h.app.doc.pages.len();
    h.app.new_page_for_shape(dist.id);
    // A new page named after the device, with a way back; the device links to it.
    assert_eq!(h.app.doc.pages.len(), before + 1);
    assert_eq!(h.app.page, before, "you land on the new page");
    assert_eq!(h.app.cur().name, "core-sw1");
    let back = h.app.cur().shapes.iter().find(|s| s.page_link.as_deref() == Some("Top level")).expect("a Back button").clone();
    assert!(back.text.contains("Back to Top level"));
    assert_eq!(h.app.doc.pages[0].shape(dist.id).unwrap().page_link.as_deref(), Some("core-sw1"));
    h.frame();
    h.frame();

    // Double-click the Back button: the top-level diagram. Double-click the device: its page again.
    let at = h.screen(back.center);
    h.double_click(at);
    assert_eq!(h.app.page, 0, "the Back button returns to the top level");
    assert!(h.app.editing.is_none(), "it opened the page instead of editing the text");
    for _ in 0..40 {
        h.frame();
    }
    let spot = h.screen(dist.center);
    h.double_click(spot);
    assert_eq!(h.app.doc.pages[h.app.page].name, "core-sw1", "double-clicking the device opens its page");
    // The badge on a linked shape also opens the page (one click).
    h.app.switch_page(0);
    for _ in 0..40 {
        h.frame();
    }
    let corner = h.screen(h.app.cur().shape(dist.id).unwrap().bounds().right_top()) + vec2(-10.0, 10.0);
    h.click(corner);
    assert_eq!(h.app.doc.pages[h.app.page].name, "core-sw1", "the arrow badge opens it too");

    // Linking to an existing page adds one Back button there, however many times it's linked.
    h.app.switch_page(0);
    h.app.doc.pages.push(Page::new("Branch".into()));
    let other = h.app.cur().shapes[1].id;
    h.app.link_shape_to_page(other, h.app.doc.pages.len() - 1);
    h.app.link_shape_to_page(other, h.app.doc.pages.len() - 1);
    let branch = h.app.doc.pages.last().unwrap();
    assert_eq!(branch.shapes.iter().filter(|s| s.page_link.as_deref() == Some("Top level")).count(), 1);

    // Renaming a page keeps every link and Back button pointing at it.
    h.app.rename_page(1, "Distribution A");
    assert_eq!(h.app.doc.pages[0].shape(dist.id).unwrap().page_link.as_deref(), Some("Distribution A"));
    assert!(h.app.doc.pages[1].shapes.iter().any(|s| s.page_link.as_deref() == Some("Top level")));
    h.app.rename_page(0, "Core and distribution");
    assert!(h.app.doc.pages[1].shapes.iter().any(|s| s.text == "\u{2190} Back to Core and distribution"));

    // Saved as a Visio file: ordinary page hyperlinks that pass the file check and read back.
    let path = std::env::temp_dir().join("ds_pagelinks.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back_in = crate::vsdx_read::read(&path).unwrap().doc;
    assert_eq!(back_in.pages[0].shape(dist.id).map(|s| s.page_link.clone()).unwrap_or(None).as_deref().or(back_in.pages[0].shapes.iter().find_map(|s| s.page_link.as_deref().filter(|l| *l == "Distribution A"))), Some("Distribution A"));
    assert!(back_in.pages[1].shapes.iter().any(|s| s.page_link.as_deref() == Some("Core and distribution")), "the Back button survives");
    // A link to a page that isn't in the file is dropped, and the check notices a broken one.
    let mut broken = h.app.doc.clone();
    broken.pages[0].shapes[0].page_link = Some("No such page".into());
    let bad = std::env::temp_dir().join("ds_pagelinks_bad.vsdx");
    crate::vsdx_write::write(&broken, &bad).unwrap();
    assert!(crate::vsdx_check::validate(&bad).iter().any(|p| p.contains("doesn't exist")));
    assert!(crate::vsdx_read::read(&bad).unwrap().doc.pages[0].shapes.iter().all(|s| s.page_link.as_deref() != Some("No such page")));

    // Deleting a page drops the links to it.
    h.app.delete_page(1);
    assert!(h.app.doc.pages[0].shapes.iter().all(|s| s.page_link.as_deref() != Some("Distribution A")));
}

#[test]
fn a_stack_lists_its_address_once_under_the_last_box_and_is_not_a_duplicate() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    // Three boxes stacked one on top of the other: same device, same address.
    let mut ids = Vec::new();
    for k in 0..3 {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(300.0, 200.0 + 50.0 * k as f32));
        s.text = if k == 2 { "dist-stack".into() } else { String::new() };
        s.data = vec![DataField { label: "Hostname".into(), value: "dist-stack".into() }, DataField { label: "IP address".into(), value: "10.0.0.9".into() }, DataField { label: "Stack".into(), value: "dist-stack".into() }];
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    h.app.cur_mut().data_graphics = vec!["IP address".into()];
    let page = h.app.cur();
    let shown: Vec<bool> = ids.iter().map(|id| !crate::datalink::data_lines(page, page.shape(*id).unwrap()).is_empty()).collect();
    assert_eq!(shown, vec![false, false, true], "only the last (lowest) box shows the address");
    // Side by side: listed once too, under the last (rightmost) one.
    let mut side = Document::blank();
    for k in 0..2 {
        let id = side.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(200.0 + 150.0 * k as f32, 200.0));
        s.data = vec![DataField { label: "IP address".into(), value: "10.0.0.5".into() }, DataField { label: "Stack".into(), value: "core".into() }];
        side.pages[0].shapes.push(s);
    }
    side.pages[0].data_graphics = vec!["IP address".into()];
    let shown: Vec<bool> = side.pages[0].shapes.iter().map(|s| !crate::datalink::data_lines(&side.pages[0], s).is_empty()).collect();
    assert_eq!(shown, vec![false, true]);
    // The IP check doesn't call a stack sharing its address a duplicate; two different devices still are.
    h.app.run_ip_check();
    assert!(h.app.net.ip_issues.clone().unwrap().iter().all(|i| !i.message.contains("is used by")), "{:?}", h.app.net.ip_issues);
    let other = h.app.doc.alloc_id();
    let mut s = Shape::new(other, ShapeKind::Switch, pos2(600.0, 200.0));
    s.data = vec![DataField { label: "IP address".into(), value: "10.0.0.9".into() }];
    h.app.cur_mut().shapes.push(s);
    h.app.run_ip_check();
    assert!(h.app.net.ip_issues.clone().unwrap().iter().any(|i| i.message.contains("10.0.0.9 is used by 2")));
}

#[test]
fn topology_window_reads_pasted_running_configs_and_keeps_its_fixed_text_box() {
    let mut h = Harness::new();
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = "hostname sw1\nvlan 10\ninterface Gi1/0/1\n description to sw2 Gi1/0/2\n switchport mode trunk\n switchport trunk allowed vlan 10\n ip address 10.0.0.1 255.255.255.0\nend\nhostname sw2\ninterface Gi1/0/2\n description to sw1 Gi1/0/1\n switchport mode trunk\nend\n".to_string();
    for _ in 0..3 {
        h.frame();
    }
    let height = |h: &Harness| {
        h.ctx
            .memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).map(|r| r.height()).fold(0.0, f32::max))
    };
    let small = height(&h);
    let found = crate::topology::parse_config(&h.app.net.cfg.text, "");
    assert_eq!((found.devices.len(), found.links.len()), (2, 1));
    h.app.net.cfg.text += &"! a comment line\n".repeat(500);
    for _ in 0..3 {
        h.frame();
    }
    assert!((height(&h) - small).abs() < 2.0, "the pasted-text box scrolls instead of growing the window");
}

#[test]
fn set_subnet_window_draws_and_applies_from_its_button_path() {
    let mut h = Harness::new();
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(200.0, 200.0));
    s.text = "sw1".into();
    s.data = vec![DataField { label: "IP address".into(), value: "10.4.0.9".into() }];
    h.app.cur_mut().shapes.push(s);
    h.app.selection = vec![Sel::Shape(id)];
    h.app.start_subnet_edit();
    h.app.subnet_edit.as_mut().unwrap().text = "10.4.0.0/22".into();
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.subnet_edit.is_some(), "the window stays open until Set subnet is pressed");
    assert!(h.app.apply_subnet_edit());
    let s = h.app.cur().shape(id).unwrap();
    assert!(s.data.iter().any(|d| d.label == "IP address" && d.value == "10.4.0.9/22") && s.data.iter().any(|d| d.label == "Subnet" && d.value == "10.4.0.0/22"));
}

const CDP_TEXT: &str = "core1#show cdp neighbors detail\n-------------------------\nDevice ID: dist-sw2\nIP address: 10.0.0.2\nPlatform: cisco WS-C3850-24P,  Capabilities: Switch\nInterface: GigabitEthernet1/0/3,  Port ID (outgoing port): TenGigabitEthernet1/1/4\n";
const CONFIG_TEXT: &str = "hostname edge-sw1\nvlan 10\ninterface GigabitEthernet1/0/1\n description to ap1\n switchport access vlan 10\n ip address 10.4.0.5 255.255.255.0\nend\n";

#[test]
fn closing_either_builder_empties_its_paste_but_keeps_its_choices_and_leaves_the_other_alone() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    // Both windows open with something pasted, typed boxes filled in and options changed.
    h.app.net.topo.open = true;
    h.app.net.cfg.open = true;
    h.app.net.topo.text = CDP_TEXT.into();
    h.app.net.topo.local = "core1".into();
    h.app.net.topo.root_model = "C9606R".into();
    h.app.net.topo.root_ip = "10.0.0.1".into();
    h.app.net.topo.use_stencils = true;
    h.app.net.topo.include.ips = false;
    h.app.net.topo.include.ports = false;
    h.app.net.topo.include.stack = true;
    h.app.net.cfg.text = CONFIG_TEXT.into();
    h.app.net.cfg.local = "edge-sw1".into();
    h.app.net.cfg.include.ips = false;
    for _ in 0..3 {
        h.frame();
    }
    assert_eq!(h.app.net.topo.text, CDP_TEXT, "an open window keeps what was pasted");
    // The neighbors window is closed without drawing (as the X or the ribbon button does).
    h.app.net.topo.open = false;
    for _ in 0..3 {
        h.frame();
    }
    let n = &h.app.net.topo;
    assert!(n.text.is_empty() && n.local.is_empty() && n.root_model.is_empty() && n.root_ip.is_empty() && n.note.is_empty(), "the paste and what was typed for it are gone");
    assert!(n.use_stencils && !n.include.ips && !n.include.ports && n.include.stack, "the choices stay");
    // The config window is untouched, still open, with its text.
    assert!(h.app.net.cfg.open && h.app.net.cfg.text == CONFIG_TEXT && h.app.net.cfg.local == "edge-sw1" && !h.app.net.cfg.include.ips);
    // Now the config window closes: it empties, and the neighbors one is not touched.
    h.app.net.topo.text = "typed while closed".into();
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.cfg.text.is_empty() && h.app.net.cfg.local.is_empty() && !h.app.net.cfg.include.ips);
    assert_eq!(h.app.net.topo.text, "typed while closed", "closing one window doesn't touch the other's text");
    // Reopened right away, the window is fine and starts empty.
    h.app.net.cfg.open = true;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.cfg.open && h.app.net.cfg.text.is_empty());
    assert!(crate::topology::parse_config(&h.app.net.cfg.text, "").devices.is_empty(), "so it says nothing is recognized yet");
}

#[test]
fn a_drawn_network_keeps_all_its_data_after_the_windows_close() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    // Draw from a neighbors paste and a config paste, as the windows do, then close both.
    for config in [false, true] {
        let found = if config { crate::topology::parse_config(CONFIG_TEXT, "") } else { crate::topology::parse(CDP_TEXT, "core1") };
        assert!(!found.devices.is_empty());
        crate::topology::build_page_opts(&mut h.app.doc, h.app.page, &found, Routing::RightAngle, &[], crate::topology::Include::default());
        if config {
            h.app.net.cfg.open = true;
            h.app.net.cfg.text = CONFIG_TEXT.into();
        } else {
            h.app.net.topo.open = true;
            h.app.net.topo.text = CDP_TEXT.into();
        }
    }
    for _ in 0..3 {
        h.frame();
    }
    // Open windows keep the text; the drawings already hold everything.
    assert!(!h.app.net.topo.text.is_empty() && !h.app.net.cfg.text.is_empty());
    h.app.net.topo.open = false;
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.topo.text.is_empty() && h.app.net.cfg.text.is_empty());
    let pages = &h.app.doc.pages;
    let find = |name: &str| pages.iter().flat_map(|p| p.shapes.iter()).find(|s| s.data.iter().any(|d| d.label == "Hostname" && d.value == name)).cloned();
    let sw = find("edge-sw1").expect("the config device is still drawn");
    let get = |s: &Shape, l: &str| s.data.iter().find(|d| d.label == l).map(|d| d.value.clone());
    assert_eq!(get(&sw, "IP address").as_deref(), Some("10.4.0.5/24"));
    assert_eq!(get(&sw, "Subnet").as_deref(), Some("10.4.0.0/24"));
    assert_eq!(get(&sw, "VLANs").as_deref(), Some("10"));
    assert!(get(&sw, "Port Gi1/0/1").is_some_and(|v| v.contains("access VLAN 10")));
    let dist = find("dist-sw2").expect("the neighbor is still drawn");
    assert_eq!(get(&dist, "IP address").as_deref(), Some("10.0.0.2"));
    assert_eq!(get(&dist, "Model").as_deref(), Some("WS-C3850-24P"));
    assert!(pages.iter().flat_map(|p| p.connectors.iter()).any(|c| c.start_label == "Gi1/0/3" && c.end_label == "Te1/1/4"));
}

#[test]
fn the_builders_say_so_when_pasted_text_has_no_neighbors_or_no_config_and_only_then() {
    // Text with neither: each says what it could not find.
    let junk = "hello world\nthis is not network output\n";
    assert!(crate::topology::parse(junk, "").devices.is_empty());
    assert!(crate::topology::parse_config(junk, "").devices.is_empty());
    assert!(crate::topology::nothing_found_message(false).starts_with("No neighbors found"));
    assert!(crate::topology::nothing_found_message(true).starts_with("No device configuration found"));
    // Real input in the right builder finds something; the message is not needed.
    assert!(!crate::topology::parse(CDP_TEXT, "core1").devices.is_empty());
    assert!(!crate::topology::parse_config(CONFIG_TEXT, "").devices.is_empty());
    // Both windows draw with junk pasted, and with nothing pasted, without trouble.
    let mut h = Harness::new();
    h.app.net.topo.open = true;
    h.app.net.cfg.open = true;
    h.app.net.topo.text = junk.into();
    h.app.net.cfg.text = junk.into();
    for _ in 0..3 {
        h.frame();
    }
    h.app.net.topo.text.clear();
    h.app.net.cfg.text.clear();
    for _ in 0..3 {
        h.frame();
    }
}

#[test]
fn a_switch_stack_drawn_as_several_pictures_takes_one_link_for_the_whole_stack_on_its_top_picture() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.doc.pages.push(Page::new("Detail".into()));
    let gid = h.app.doc.alloc_id();
    let mut ids = Vec::new();
    for y in [300.0, 340.0, 380.0] {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(300.0, y));
        s.group = Some(gid);
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    // Selecting the stack selects every picture in it; the link belongs to the top one.
    h.app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
    assert_eq!(h.app.link_target(), Some(ids[0]), "the top picture holds the link");
    h.app.set_link_url(ids[0], Some("ssh://stack-sw1".into()));
    h.app.link_shape_to_page(ids[0], 1);
    // Clicking any picture in the stack finds the stack's link.
    assert!(ids.iter().all(|i| h.app.link_owner(*i) == ids[0]));
    // Plain cases: one shape; several shapes that aren't one stack; nothing.
    h.app.selection = vec![Sel::Shape(ids[1])];
    assert_eq!(h.app.link_target(), Some(ids[1]));
    let loose = h.app.doc.alloc_id();
    h.app.cur_mut().shapes.push(Shape::new(loose, ShapeKind::Router, pos2(600.0, 300.0)));
    h.app.selection = vec![Sel::Shape(ids[0]), Sel::Shape(loose)];
    assert_eq!(h.app.link_target(), None);
    h.app.selection.clear();
    assert_eq!(h.app.link_target(), None);
    assert_eq!(h.app.link_owner(loose), loose);
    assert_eq!(h.app.link_owner(99_999), 99_999);
}

#[test]
fn right_click_add_neighbors_and_add_config_work_around_the_device_that_was_clicked() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let id = h.app.doc.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(500.0, 200.0));
    s.text = "core1".into();
    s.data = vec![DataField { label: "Hostname".into(), value: "core1".into() }];
    h.app.cur_mut().shapes.push(s);
    // Add neighbors: the window opens for that device with its name filled in.
    h.app.open_neighbors_for(id);
    assert!(h.app.net.topo.open && h.app.net.topo.attach_to == Some(id) && h.app.net.topo.local == "core1");
    h.app.net.topo.text = CDP_TEXT.into();
    for _ in 0..3 {
        h.frame();
    }
    // What the paste found is added around the device: new devices below it, links with port names.
    let found = crate::topology::parse(CDP_TEXT, "core1");
    let (devices, links) = crate::topology::add_neighbors_to_page(&mut h.app.doc, 0, id, &found, crate::topology::Include::default());
    assert_eq!((devices, links), (1, 1), "dist-sw2 is new; core1 is the device that was clicked");
    let page = h.app.cur();
    let dist = page.shapes.iter().find(|s| s.text == "dist-sw2").expect("the neighbor is drawn");
    assert!(dist.center.y > 200.0 + 60.0, "below the device: {:?}", dist.center);
    assert!(dist.data.iter().any(|d| d.label == "IP address" && d.value == "10.0.0.2"));
    let c = &page.connectors[0];
    assert_eq!((c.start_label.as_str(), c.end_label.as_str()), ("Gi1/0/3", "Te1/1/4"));
    assert_eq!((c.from.glued_shape(), c.to.glued_shape()), (Some(id), Some(dist.id)));
    assert_eq!(page.shapes.iter().filter(|s| s.text == "core1").count(), 1, "the clicked device isn't drawn twice");
    // Pasting the same thing again adds nothing.
    assert_eq!(crate::topology::add_neighbors_to_page(&mut h.app.doc, 0, id, &found, crate::topology::Include::default()), (0, 0));
    // A missing device adds nothing and doesn't crash.
    assert_eq!(crate::topology::add_neighbors_to_page(&mut h.app.doc, 0, 424242, &found, crate::topology::Include::default()), (0, 0));
    // Closing the window forgets which device it was for.
    h.app.net.topo.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.topo.attach_to.is_none() && h.app.net.topo.text.is_empty());
    // Add running config: the device gets its subnets, VLANs, addresses and described ports.
    h.app.open_config_for(id);
    assert!(h.app.net.cfg.open && h.app.net.cfg.attach_to == Some(id));
    h.app.net.cfg.text = CONFIG_TEXT.into();
    for _ in 0..3 {
        h.frame();
    }
    let cfgs = crate::topology::parse_config(CONFIG_TEXT, "core1");
    let mut shape = h.app.cur().shape(id).unwrap().clone();
    assert!(crate::topology::add_config_to_shape(&mut shape, &cfgs, crate::topology::Include::default()));
    let get = |l: &str| shape.data.iter().find(|d| d.label == l).map(|d| d.value.clone());
    assert_eq!(get("Subnet").as_deref(), Some("10.4.0.0/24"));
    assert_eq!(get("VLANs").as_deref(), Some("10"));
    assert!(get("Port Gi1/0/1").is_some_and(|v| v.contains("access VLAN 10")));
    assert_eq!(get("Hostname").as_deref(), Some("edge-sw1"), "the configuration's own hostname");
    // Nothing to add from text with no configuration.
    let mut other = h.app.cur().shape(id).unwrap().clone();
    assert!(!crate::topology::add_config_to_shape(&mut other, &crate::topology::parse_config("nothing here", ""), crate::topology::Include::default()));
}

#[test]
fn the_second_paste_in_either_builder_is_used_and_cleared_with_the_rest() {
    let neighbors = "core1#show cdp neighbors
Device ID        Local Intrfce     Holdtme    Capability  Platform  Port ID
acc-sw1          Gig 1/0/1         141              S I   WS-C3850-48 Gig 1/0/48
";
    let config = "hostname core1
vlan 10
interface Vlan10
 ip address 10.1.10.1 255.255.255.0
";
    let mut h = Harness::new();
    // From Neighbors with a running-config added.
    h.app.net.topo.open = true;
    h.app.net.topo.text = neighbors.into();
    h.app.net.topo.extra_text = config.into();
    // From Config with neighbors added.
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = config.into();
    h.app.net.cfg.extra_text = neighbors.into();
    for _ in 0..3 {
        h.frame();
    }
    let both = crate::topology::parse_both(neighbors, config, "");
    assert_eq!(both.links.len(), 1);
    assert!(both.devices.iter().any(|d| d.name == "core1" && d.cfg.is_some()));
    // Closing a window empties both of its boxes.
    h.app.net.topo.open = false;
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.topo.text.is_empty() && h.app.net.topo.extra_text.is_empty());
    assert!(h.app.net.cfg.text.is_empty() && h.app.net.cfg.extra_text.is_empty());
}

#[test]
fn a_big_paste_is_read_once_not_on_every_screen_refresh() {
    let mut h = Harness::new();
    h.screen_h = 1400.0;
    let mut text = String::new();
    for k in 0..300 {
        text += &format!("hostname sw{k}\ninterface GigabitEthernet1/0/1\n description to sw{} Gi1/0/2\n switchport mode trunk\n", k + 1);
    }
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = text;
    h.frame();
    h.frame();
    let first = h.app.net.cfg.read_cache.clone().expect("the paste was read");
    for _ in 0..5 {
        h.frame();
    }
    let later = h.app.net.cfg.read_cache.clone().unwrap();
    assert!(std::rc::Rc::ptr_eq(&first.found, &later.found), "five more frames didn't read it again");
    assert!(first.found.devices.len() >= 300);
    // Changing the text (or the typed name of the device) reads it again.
    h.app.net.cfg.text.push_str("hostname extra\ninterface GigabitEthernet1/0/1\n description uplink\n switchport mode trunk\n");
    h.frame();
    let changed = h.app.net.cfg.read_cache.clone().unwrap();
    assert!(!std::rc::Rc::ptr_eq(&first.found, &changed.found));
    assert!(changed.found.devices.iter().any(|d| d.name == "extra"));
    // Closing the window drops the text and what was read from it.
    h.app.net.cfg.open = false;
    h.frame();
    h.frame();
    assert!(h.app.net.cfg.text.is_empty() && h.app.net.cfg.read_cache.is_none());
}

#[test]
fn weak_points_on_the_example_network_draw_and_survive_every_click_and_page() {
    let mut h = Harness::new();
    h.app.new_from_template(crate::templates::Template::Example);
    for _ in 0..3 {
        h.frame();
    }
    h.app.find_weak_points();
    for _ in 0..4 {
        h.frame();
    }
    assert!(h.app.netcheck.open && !h.app.netcheck.findings.is_empty());
    // Click every finding (it switches page and selects), on every page, with the marks drawn each time.
    let spots: Vec<_> = h.app.netcheck.findings.iter().map(|f| f.spot).collect();
    for s in spots {
        h.app.switch_page(s.page);
        h.app.selection = vec![Sel::Shape(s.shape)];
        h.frame();
        h.frame();
    }
    for p in 0..h.app.doc.pages.len() {
        h.app.switch_page(p);
        h.frame();
        h.frame();
    }
    h.app.netcheck.all_pages = false;
    h.app.find_weak_points();
    for p in 0..h.app.doc.pages.len() {
        h.app.switch_page(p);
        h.app.find_weak_points();
        h.frame();
        h.frame();
    }
}

#[test]
fn trace_path_with_nothing_selected_asks_for_two_clicks_then_traces() {
    let mut h = Harness::new();
    h.app.new_from_template(crate::templates::Template::Example);
    h.app.need_fit = true;
    for _ in 0..4 {
        h.frame();
    }
    let center = |h: &Harness, name: &str| -> Pos2 {
        let s = h.app.cur().shapes.iter().find(|s| s.text == name).unwrap_or_else(|| panic!("no {name}"));
        h.screen(s.bounds().center())
    };
    // Nothing selected: the button starts waiting for clicks instead of doing nothing.
    h.app.trace_selected_path();
    assert_eq!(h.app.net_pick, Some(crate::netcheck::Pick::TraceFirst));
    h.frame();
    let a = center(&h, "dist1");
    h.click(a);
    h.frame();
    assert!(matches!(h.app.net_pick, Some(crate::netcheck::Pick::TraceSecond(_))), "the first click is taken: {:?}", h.app.net_pick);
    // Choosing the same device again does not finish it.
    if let Some(crate::netcheck::Pick::TraceSecond(first)) = h.app.net_pick {
        h.app.selection = vec![Sel::Shape(first.shape)];
    }
    h.frame();
    assert!(matches!(h.app.net_pick, Some(crate::netcheck::Pick::TraceSecond(_))));
    let b = center(&h, "dist2");
    h.click(b);
    h.frame();
    h.frame();
    assert_eq!(h.app.net_pick, None);
    assert!(h.app.netcheck.open && h.app.netcheck.trace.is_some(), "the path is shown: {}", h.app.status);
    // One device already selected: the next click on another finishes the trace.
    h.app.netcheck.open = false;
    h.app.selection = vec![Sel::Shape(h.app.cur().shapes.iter().find(|s| s.text == "dist1").unwrap().id)];
    h.app.trace_selected_path();
    assert!(matches!(h.app.net_pick, Some(crate::netcheck::Pick::TraceSecond(_))));
    // Esc gives up.
    h.key(Key::Escape, Modifiers::NONE);
    h.frame();
    assert_eq!(h.app.net_pick, None);
    // Failure Test with nothing selected waits for one click.
    h.app.selection.clear();
    h.app.failure_test_selected();
    assert_eq!(h.app.net_pick, Some(crate::netcheck::Pick::FailDevice));
    h.frame();
    h.click(center(&h, "dist1"));
    h.frame();
    h.frame();
    assert_eq!(h.app.net_pick, None);
    assert!(h.app.netcheck.title.starts_with("If dist1 fails"), "{}", h.app.netcheck.title);
}

#[test]
fn from_config_can_put_configs_on_drawn_devices_without_drawing_a_new_page() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    for name in ["edge-sw1", "other-sw"] {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, egui::pos2(300.0, 200.0));
        s.text = name.to_uppercase();
        h.app.cur_mut().shapes.push(s);
    }
    let pages_before = h.app.doc.pages.len();
    let shapes_before = h.app.cur().shapes.len();
    // The window, in config mode with text pasted: it draws, with the Options folded away.
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = CONFIG_TEXT.into();
    for _ in 0..4 {
        h.frame();
    }
    let found = crate::topology::parse_config(CONFIG_TEXT, "");
    let m = crate::topology::existing_matches(&h.app.doc, &found);
    assert_eq!((m.configs, m.unmatched.len()), (1, 0), "the hostname matches in any case: {:?}", m.unmatched);
    let r = crate::topology::apply_configs_to_existing(&mut h.app.doc, &found, crate::topology::Include::default());
    assert_eq!((r.configs, r.devices), (1, 1));
    assert_eq!(h.app.doc.pages.len(), pages_before, "no page is made");
    assert_eq!(h.app.cur().shapes.len(), shapes_before, "nothing is drawn");
    let sw = h.app.cur().shapes.iter().find(|s| s.text == "EDGE-SW1").unwrap();
    assert!(sw.data.iter().any(|d| d.label == "Subnet" && d.value == "10.4.0.0/24"), "{:?}", sw.data);
    assert_eq!(sw.data.iter().find(|d| d.label == "Hostname").map(|d| d.value.as_str()), Some("EDGE-SW1"), "it keeps the name it was drawn with");
    assert!(h.app.cur().shapes.iter().find(|s| s.text == "OTHER-SW").unwrap().data.is_empty(), "other devices are untouched");
    // A config for a device that is not drawn is reported, and nothing is added for it.
    let none = crate::topology::parse_config("hostname ghost-sw\ninterface Vlan1\n ip address 10.9.9.1 255.255.255.0\n", "");
    let m2 = crate::topology::existing_matches(&h.app.doc, &none);
    assert_eq!(m2.unmatched, vec!["ghost-sw".to_string()]);
}

#[test]
fn right_clicking_a_device_offers_device_tools_and_a_plain_text_box_does_not() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let (a, b) = (h.app.doc.alloc_id(), h.app.doc.alloc_id());
    let mut sw = Shape::new(a, ShapeKind::Switch, egui::pos2(300.0, 300.0));
    sw.text = "core1".into();
    let mut note = Shape::new(b, ShapeKind::Text, egui::pos2(700.0, 300.0));
    note.text = "a label".into();
    h.app.cur_mut().shapes.extend([sw, note]);
    h.app.need_fit = true;
    for _ in 0..3 {
        h.frame();
    }
    let right_click = |h: &mut Harness, id: u64| {
        let at = h.screen(h.app.cur().shape(id).unwrap().center);
        h.events.push(Event::PointerMoved(at));
        h.frame();
        h.events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
        h.events.push(Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
        h.frame();
        h.frame();
        h.frame();
    };
    right_click(&mut h, a);
    assert!(h.last_text.contains("Device tools"), "a device offers Device tools: {}", h.last_text);
    assert!(!h.last_text.contains("Rack unit height") && !h.last_text.contains("Add network settings"), "its options are one level down");
    h.key(Key::Escape, Modifiers::NONE);
    h.app.selection.clear();
    h.frame();
    right_click(&mut h, b);
    assert!(h.last_text.contains("Paste") && !h.last_text.contains("Device tools"), "a text box has no device tools: {}", h.last_text);
}

#[test]
fn right_click_set_link_speed_writes_the_speed_field_on_every_selected_line_and_clear_removes_it() {
    let mut h = Harness::new();
    h.app.doc = Document::blank();
    h.app.page = 0;
    let (a, b, c) = (h.app.doc.alloc_id(), h.app.doc.alloc_id(), h.app.doc.alloc_id());
    for (id, x) in [(a, 100.0), (b, 300.0), (c, 500.0)] {
        h.app.cur_mut().shapes.push(Shape::new(id, ShapeKind::Switch, egui::pos2(x, 300.0)));
    }
    let (l1, l2) = (h.app.doc.alloc_id(), h.app.doc.alloc_id());
    let mut first = Connector::new(l1, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
    first.data.push(DataField { label: "Speed".into(), value: "100M".into() });
    first.data.push(DataField { label: "Cable ID".into(), value: "C-12".into() });
    h.app.cur_mut().connectors.push(first);
    h.app.cur_mut().connectors.push(Connector::new(l2, End::Shape { shape: b }, End::Shape { shape: c }, Routing::Straight));
    h.app.selection = vec![Sel::Conn(l1), Sel::Conn(l2)];
    h.app.set_link_speed(Some("10G"));
    for id in [l1, l2] {
        let c = h.app.cur().connector(id).unwrap();
        assert_eq!(c.data.iter().filter(|d| d.label == "Speed").map(|d| d.value.as_str()).collect::<Vec<_>>(), vec!["10G"], "one Speed field, the new value");
    }
    assert!(h.app.cur().connector(l1).unwrap().data.iter().any(|d| d.label == "Cable ID"), "other link data is kept");
    h.app.set_link_speed(None);
    assert!(h.app.cur().connector(l1).unwrap().data.iter().all(|d| d.label != "Speed"));
    h.app.do_undo();
    assert!(h.app.cur().connector(l1).unwrap().data.iter().any(|d| d.label == "Speed"), "one undo puts the speed back");
    h.app.selection.clear();
    h.app.set_link_speed(Some("1G"));
    assert!(h.app.status.contains("Select"), "{}", h.app.status);
}
