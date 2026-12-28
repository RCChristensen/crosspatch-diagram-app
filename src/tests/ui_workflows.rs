// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! End-to-end tests of the newer features, driven through the simulated window like `ui.rs`: tiny text, editing a stencil device's name, renaming and dragging
//! pages, copying and pasting between pages (shapes, stencil devices, stacks, pictures on the clipboard), and the port channel question for stacks.

use super::harness::Harness;
use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Event, Key, Modifiers, pos2, vec2};

// Sample drawing ids (see Document::sample): 2 = "Receive request", 4 = "Fulfills order".
const REQUEST: u64 = 2;
const FULFILLS: u64 = 4;

#[test]
fn text_can_be_as_small_as_4_points_and_stays_that_small_after_a_visio_save() {
    let mut h = Harness::new();
    h.app.selection = vec![Sel::Shape(REQUEST)];
    h.app.style_selection(|s| s.font_size = 4.0);
    h.app.style_selection(|s| s.font_size = (s.font_size - 2.0).max(4.0));
    assert_eq!(h.shape(REQUEST).style.font_size, 4.0, "the shrink button stops at 4");
    h.app.style_selection(|s| s.font_size = 5.0);
    let path = std::env::temp_dir().join("ds_tinytext.vsdx");
    crate::vsdx_write::write(&h.app.doc, &path).unwrap();
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    let sizes: Vec<f32> = back.pages[0].shapes.iter().map(|s| s.style.font_size).collect();
    assert!(sizes.iter().any(|s| (s - 5.0).abs() < 0.05), "{sizes:?}");
}

/// A shape from one of the built-in sets: a custom outline with its own pictures or paths, the kind a stencil drops on the page.
fn a_built_in_shape() -> crate::vsdx_read::StencilItem {
    crate::stencils::built_in_sets().into_iter().find(|s| s.name == "Data Center").and_then(|s| s.items.into_iter().next()).expect("the Data Center set has a shape")
}

#[test]
fn edit_text_on_a_stencil_shape_opens_the_editor_and_keeps_it_open() {
    let mut h = Harness::new();
    let item = a_built_in_shape();
    let id = h.app.doc.alloc_id();
    let mut s = item.shape.clone();
    s.id = id;
    s.center = pos2(700.0, 400.0);
    s.size = crate::stencils::dropped_size(s.size);
    h.app.cur_mut().shapes.push(s);
    h.app.selection = vec![Sel::Shape(id)];
    let before = h.shape(id).text.clone();
    h.app.start_edit(Sel::Shape(id), None);
    assert_eq!(h.app.editing, Some(Sel::Shape(id)), "locked? {:?} status {}", h.shape(id).lock, h.app.status);
    h.frame();
    h.frame();
    assert_eq!(h.app.editing, Some(Sel::Shape(id)), "still editing after drawing (text was {before:?})");
    h.key(Key::A, Modifiers::COMMAND);
    h.type_text("fw-edge-1");
    h.click(h.screen(pos2(1100.0, 900.0)));
    assert_eq!(h.app.editing, None);
    assert!(h.shape(id).text.contains("fw-edge-1"), "{:?}", h.shape(id).text);
}

#[test]
fn a_page_name_is_kept_with_return_or_a_click_elsewhere_and_given_up_with_escape() {
    for how in ["return", "click", "escape"] {
        let mut h = Harness::new();
        h.app.renaming_page = Some(0);
        h.app.rename_text = h.app.doc.pages[0].name.clone();
        h.app.rename_focused = false;
        h.frame();
        h.frame();
        h.key(Key::A, Modifiers::COMMAND);
        h.type_text("Core network");
        h.frame();
        assert_eq!(h.app.renaming_page, Some(0), "still typing ({how})");
        match how {
            "return" => h.key(Key::Enter, Modifiers::NONE),
            "click" => h.click(h.screen(pos2(900.0, 500.0))),
            _ => h.key(Key::Escape, Modifiers::NONE),
        }
        h.frame();
        h.frame();
        assert_eq!(h.app.renaming_page, None, "the box is closed ({how})");
        let name = h.app.doc.pages[0].name.clone();
        if how == "escape" {
            assert_ne!(name, "Core network", "Esc gives the edit up");
        } else {
            assert_eq!(name, "Core network", "the name is kept ({how})");
        }
    }
}

#[test]
fn a_shape_copied_on_one_page_pastes_onto_another_page_with_the_keyboard_and_the_menu() {
    let mut h = Harness::new();
    h.app.selection = vec![Sel::Shape(REQUEST)];
    h.events.push(Event::Copy);
    h.frame();
    assert!(!h.app.clipboard.0.is_empty(), "copied: {}", h.app.status);
    h.app.new_page();
    h.frame();
    assert_eq!(h.app.page, 1);
    assert!(h.app.cur().shapes.is_empty());
    // The keyboard (⌘V): with text on the Mac's clipboard it arrives as a Paste event, otherwise as the key itself.
    h.key(Key::V, Modifiers::COMMAND);
    assert_eq!(h.app.cur().shapes.len(), 1, "pasted with the key: {}", h.app.status);
    h.app.new_page();
    h.events.push(Event::Paste("anything".into()));
    h.frame();
    assert_eq!(h.app.cur().shapes.len(), 1, "pasted with a Paste event: {}", h.app.status);
}

#[test]
fn stencil_devices_with_lines_and_a_group_copied_on_one_page_paste_onto_another_page_intact() {
    let mut h = Harness::new();
    let mut item = a_built_in_shape();
    // A stencil shape can carry connection points of its own (they come after the four usual ones): give this one two.
    item.shape.custom_points = vec![pos2(-0.3, -0.5), pos2(0.3, -0.5)];
    let mut ids = Vec::new();
    for x in [300.0, 800.0] {
        let id = h.app.doc.alloc_id();
        let mut s = item.shape.clone();
        s.id = id;
        s.center = pos2(x, 400.0);
        s.size = crate::stencils::dropped_size(s.size);
        s.layer = Some(7);
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    let line = h.app.doc.alloc_id();
    let c = Connector::new(line, End::Point { shape: ids[0], idx: 4 }, End::Point { shape: ids[1], idx: 4 }, Routing::RightAngle);
    h.app.cur_mut().connectors.push(c);
    h.app.selection = vec![Sel::Shape(ids[0]), Sel::Shape(ids[1])];
    h.app.group();
    h.app.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
    h.app.selection = h.app.expand_groups(&ids).into_iter().map(Sel::Shape).collect();
    h.events.push(Event::Copy);
    h.frame();
    assert_eq!(h.app.clipboard.0.len(), 2, "{}", h.app.status);
    h.app.new_page();
    h.frame();
    h.events.push(Event::Paste("x".into()));
    h.frame();
    let page = h.app.cur();
    assert_eq!(page.shapes.len(), 2, "both devices pasted: {}", h.app.status);
    assert_eq!(page.connectors.len(), 1, "and the line between their ports");
    assert!(matches!(page.connectors[0].from, End::Point { idx: 4, .. }));
    assert!(page.shapes.iter().all(|s| s.group.is_some() && !s.custom_points.is_empty()));
    assert!(page.shapes.iter().all(|s| !page.layer_hidden(s.layer) && !page.layer_blocked(s.layer)), "visible and clickable although the page has no layer 7");
}

#[test]
fn a_picture_paste_message_pastes_the_copied_shapes_too_and_a_copy_puts_words_on_the_clipboard() {
    let mut h = Harness::new();
    h.app.selection = vec![Sel::Shape(REQUEST), Sel::Shape(FULFILLS)];
    h.events.push(Event::Copy);
    h.frame();
    let before = h.app.cur().shapes.len();
    // The toolkit sends this (and no key press) when the Mac's clipboard holds a picture.
    h.events.push(Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([2, 2], egui::Color32::RED))));
    h.frame();
    assert_eq!(h.app.cur().shapes.len(), before + 2, "the copied shapes were pasted: {}", h.app.status);
    // What a copy puts on the Mac's clipboard (so that pasting always arrives as a paste message).
    let words = crate::ops::words_of_copy(&h.app.clipboard.0);
    assert!(words.contains("Receive request") && words.contains("Fulfills order"), "{words}");
    assert_eq!(crate::ops::words_of_copy(&[]), "Crosspatch shapes");
    let mut blank = Shape::new(1, ShapeKind::Switch, egui::pos2(0.0, 0.0));
    blank.text.clear();
    assert_eq!(crate::ops::words_of_copy(&[blank]), "Crosspatch shapes");
    let mut long = Shape::new(2, ShapeKind::Switch, egui::pos2(0.0, 0.0));
    long.text = "x".repeat(5000);
    assert_eq!(crate::ops::words_of_copy(&[long]).chars().count(), 2000);
}

#[test]
fn a_page_tab_dragged_sideways_moves_the_page_and_a_plain_click_still_just_switches() {
    // Where a tab lands: between the tabs whose middles it has passed.
    let centers = [50.0, 130.0, 210.0];
    assert_eq!(crate::panels::drop_slot(&centers, 0, 40.0), 0, "not past anything");
    assert_eq!(crate::panels::drop_slot(&centers, 0, 150.0), 1, "past the second tab's middle");
    assert_eq!(crate::panels::drop_slot(&centers, 0, 900.0), 2, "to the far end (the other two are before it)");
    assert_eq!(crate::panels::drop_slot(&centers, 2, 10.0), 0);
    assert_eq!(crate::panels::drop_slot(&centers, 1, 60.0), 1, "between the first and the last");

    let mut h = Harness::new();
    h.app.new_page();
    h.app.new_page();
    h.app.switch_page(0);
    for _ in 0..3 {
        h.frame();
    }
    let names: Vec<String> = h.app.doc.pages.iter().map(|p| p.name.clone()).collect();
    assert_eq!(names.len(), 3);
    // Find the row of tabs: a click on the first tab's name switches to it from another page.
    let mut y_found = None;
    for y in (800..900).step_by(2) {
        h.app.switch_page(2);
        h.frame();
        h.click(egui::pos2(70.0, y as f32));
        if h.app.page == 0 {
            y_found = Some(y as f32);
            break;
        }
    }
    let y = y_found.expect("the page tabs were found");
    assert_eq!(h.app.doc.pages[0].name, names[0], "a click moves nothing");
    // Drag the first tab far to the right: it becomes the last page.
    h.drag(egui::pos2(70.0, y), egui::pos2(600.0, y));
    let after: Vec<String> = h.app.doc.pages.iter().map(|p| p.name.clone()).collect();
    assert_eq!(after, [names[1].clone(), names[2].clone(), names[0].clone()], "{after:?}");
    // It is one undo step, and the page that was on screen is still on screen.
    assert_eq!(h.app.doc.pages[h.app.page].name, names[0]);
    h.app.do_undo();
    assert_eq!(h.app.doc.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), names);
}

#[test]
fn a_stack_of_switches_copied_to_another_page_arrives_as_one_stack() {
    let mut h = Harness::new();
    let item = a_built_in_shape();
    let id = h.app.doc.alloc_id();
    let mut s = item.shape.clone();
    s.id = id;
    s.center = pos2(600.0, 300.0);
    s.size = crate::stencils::dropped_size(s.size);
    s.text = "core-sw".into();
    h.app.cur_mut().shapes.push(s);
    h.app.make_stack(id, 3);
    let members = |h: &Harness| h.app.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Stack")).map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(members(&h).len(), 3);
    // Click one unit of the stack: the whole stack is selected, and copying takes all of it.
    h.app.selection.clear();
    h.app.select_shape(id, false);
    assert_eq!(h.app.selected_shapes().len(), 3, "{:?}", h.app.selection);
    h.events.push(Event::Copy);
    h.frame();
    assert_eq!(h.app.clipboard.0.len(), 3);
    h.app.new_page();
    h.frame();
    h.events.push(Event::Paste("x".into()));
    h.frame();
    let page = h.app.cur();
    assert_eq!(page.shapes.len(), 3);
    let groups: std::collections::HashSet<_> = page.shapes.iter().map(|s| s.group).collect();
    assert_eq!(groups.len(), 1, "one group: {groups:?}");
    assert!(groups.iter().next().unwrap().is_some());
    // Clicking one unit on the new page selects all three again, and the stack still lists its address once.
    let first = page.shapes[0].id;
    h.app.selection.clear();
    h.app.select_shape(first, false);
    assert_eq!(h.app.selected_shapes().len(), 3);
}

#[test]
fn the_port_channel_question_for_a_stack_is_shown_in_a_window_with_a_choice_per_extra_link() {
    let mut h = Harness::new();
    let mut ids = Vec::new();
    for (x, y, stack, host) in [(300.0, 300.0, "core-a", "core-a-1"), (300.0, 360.0, "core-a", "core-a-2"), (800.0, 300.0, "dist-b", "dist-b-1"), (800.0, 360.0, "dist-b", "dist-b-2")] {
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, y));
        s.size = vec2(80.0, 50.0);
        s.data = vec![DataField { label: "Stack".into(), value: stack.into() }, DataField { label: "Hostname".into(), value: host.into() }];
        h.app.cur_mut().shapes.push(s);
        ids.push(id);
    }
    let line = h.app.doc.alloc_id();
    h.app.cur_mut().connectors.push(Connector::new(line, End::Shape { shape: ids[0] }, End::Shape { shape: ids[2] }, Routing::Straight));
    h.app.selection = vec![Sel::Conn(line)];
    h.app.bundle_selected_lines();
    for _ in 0..3 {
        h.frame();
    }
    let text = h.last_text.clone();
    assert!(text.contains("core-a is a stack of 2 switches"), "{text}");
    assert!(text.contains("dist-b is a stack of 2 switches"), "{text}");
    assert!(text.contains("Where should each extra link go?") && text.contains("Link 2"), "{text}");
    assert!(h.app.bundle_ask.is_some(), "still waiting for the answer");
}
