// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Built-in shape sets for software and business diagrams: **UML** (class, interface, actor, use case, package,
//! component, node, note, states, lifeline, activation, fork), **Entity Relationship** (entity, weak entity,
//! relationship, attributes, associative entity, table) and **BPMN** (events, task, sub-process, gateways, data
//! object, data store, message, annotation). All are drawn here, as outlines in the shape's own line and fill, so
//! they can be recolored and resized like any other shape. For the line ends that go with them (hollow triangle,
//! hollow diamond, crow's feet) use the Format panel's arrow lists.

use super::*;

const INK: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
const BLACK: Color32 = Color32::BLACK;

/// A closed, filled and outlined path (the shape's own fill and line).
fn outlined(v: &[Pt]) -> GeomPath {
    GeomPath { pts: pts(v), closed: true, fill: true, line: true, fill_color: None, line_color: None, line_width: None }
}

/// An outline only (no fill), in the shape's line.
fn outline(v: &[Pt]) -> GeomPath {
    GeomPath { fill: false, ..outlined(v) }
}

/// A dashed line made of short strokes.
fn dashed(x0: f32, y0: f32, x1: f32, y1: f32, n: usize) -> Vec<GeomPath> {
    (0..n)
        .map(|i| {
            let (a, b) = (i as f32 / n as f32, (i as f32 + 0.55) / n as f32);
            stroke_main(&[(x0 + (x1 - x0) * a, y0 + (y1 - y0) * a), (x0 + (x1 - x0) * b, y0 + (y1 - y0) * b)], 1.2)
        })
        .collect()
}

/// A shape with its label inside (or below), in a plain look: pale fill, dark line.
fn shape(name: &str, size: (f32, f32), parts: Vec<GeomPath>, text: &str, fill: Color32, line: Color32, label_below: bool) -> StencilItem {
    let mut it = item(name, size, parts);
    let s = &mut it.shape;
    s.text = text.into();
    s.text_below = label_below;
    s.style.fill = fill;
    s.style.line = line;
    s.style.line_width = 1.2;
    s.style.text_color = INK;
    s.style.font_size = 11.0;
    it
}

const PALE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const NOTE_YELLOW: Color32 = Color32::from_rgb(0xFF, 0xF2, 0x9E);
const BLUE_PALE: Color32 = Color32::from_rgb(0xE3, 0xEE, 0xFB);
const BLUE_LINE: Color32 = Color32::from_rgb(0x2B, 0x6C, 0xB0);

// ---------------------------------------------------------------- UML

fn uml_class() -> StencilItem {
    // Three compartments: name, attributes, methods (one line each to start with; the dividers stay at thirds).
    shape("Class", (150.0, 60.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), stroke_main(&[(-0.5, -0.13), (0.5, -0.13)], 1.2), stroke_main(&[(-0.5, 0.13), (0.5, 0.13)], 1.2)], "ClassName\n- attribute: Type\n+ method(): Type", PALE, INK, false)
}

fn uml_abstract_class() -> StencilItem {
    let mut it = uml_class();
    it.name = "Abstract class".into();
    it.shape.text = "AbstractClass\n- attribute: Type\n+ method(): Type".into();
    it.shape.style.italic = true;
    it
}

fn uml_interface() -> StencilItem {
    shape("Interface", (150.0, 50.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), stroke_main(&[(-0.5, 0.1), (0.5, 0.1)], 1.2)], "\u{ab}interface\u{bb}\nInterfaceName", PALE, INK, false)
}

fn uml_actor() -> StencilItem {
    shape("Actor", (44.0, 84.0), vec![
        outline(&circle(0.0, -0.36, 0.14)),
        stroke_main(&[(0.0, -0.22), (0.0, 0.1)], 1.6),
        stroke_main(&[(-0.4, -0.1), (0.4, -0.1)], 1.6),
        stroke_main(&[(0.0, 0.1), (-0.34, 0.42)], 1.6),
        stroke_main(&[(0.0, 0.1), (0.34, 0.42)], 1.6),
    ], "Actor", PALE, INK, true)
}

fn uml_use_case() -> StencilItem {
    shape("Use case", (140.0, 64.0), vec![outlined(&ellipse(0.0, 0.0, 0.5, 0.5))], "Use case", BLUE_PALE, BLUE_LINE, false)
}

fn uml_package() -> StencilItem {
    shape("Package", (140.0, 90.0), vec![outlined(&rect(-0.5, -0.5, -0.1, -0.36)), outlined(&rect(-0.5, -0.36, 0.5, 0.5))], "package", PALE, INK, false)
}

fn uml_component() -> StencilItem {
    shape("Component", (130.0, 70.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outlined(&rect(-0.58, -0.3, -0.38, -0.1)), outlined(&rect(-0.58, 0.1, -0.38, 0.3))], "\u{ab}component\u{bb}\nName", PALE, INK, false)
}

fn uml_node() -> StencilItem {
    // A box seen from the corner: front, top and side.
    shape("Node", (130.0, 84.0), vec![
        outlined(&[(-0.5, -0.3), (0.38, -0.3), (0.38, 0.5), (-0.5, 0.5)]),
        outlined(&[(-0.5, -0.3), (-0.38, -0.5), (0.5, -0.5), (0.38, -0.3)]),
        outlined(&[(0.38, -0.3), (0.5, -0.5), (0.5, 0.3), (0.38, 0.5)]),
    ], "\u{ab}node\u{bb}\nName", PALE, INK, false)
}

fn uml_note() -> StencilItem {
    shape("Note", (110.0, 70.0), vec![outlined(&[(-0.5, -0.5), (0.3, -0.5), (0.5, -0.3), (0.5, 0.5), (-0.5, 0.5)]), outline(&[(0.3, -0.5), (0.3, -0.3), (0.5, -0.3)])], "A note", NOTE_YELLOW, Color32::from_rgb(0xB8, 0xA0, 0x30), false)
}

fn uml_state() -> StencilItem {
    shape("State", (120.0, 56.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.18))], "State", BLUE_PALE, BLUE_LINE, false)
}

fn uml_initial() -> StencilItem {
    shape("Initial state", (24.0, 24.0), vec![tint(&circle(0.0, 0.0, 0.5), BLACK)], "", PALE, INK, false)
}

fn uml_final() -> StencilItem {
    shape("Final state", (28.0, 28.0), vec![outline(&circle(0.0, 0.0, 0.5)), tint(&circle(0.0, 0.0, 0.28), BLACK)], "", PALE, INK, false)
}

fn uml_decision() -> StencilItem {
    shape("Decision", (44.0, 44.0), vec![outlined(&[(0.0, -0.5), (0.5, 0.0), (0.0, 0.5), (-0.5, 0.0)])], "", PALE, INK, false)
}

fn uml_fork() -> StencilItem {
    shape("Fork / join", (90.0, 8.0), vec![tint(&rect(-0.5, -0.5, 0.5, 0.5), BLACK)], "", PALE, INK, false)
}

fn uml_object() -> StencilItem {
    // The head of a lifeline in a sequence diagram: a box with an underlined name.
    let mut it = shape("Object", (110.0, 36.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5))], "name : Class", PALE, INK, false);
    it.shape.rich = vec![CharStyle { underline: true, ..CharStyle::default() }; it.shape.text.chars().count()];
    it
}

fn uml_lifeline() -> StencilItem {
    // Drop it under an Object: a dashed line you can stretch down as messages are added.
    let parts = dashed(0.0, -0.5, 0.0, 0.5, 24);
    shape("Lifeline", (10.0, 240.0), parts, "", PALE, INK, false)
}

fn uml_activation() -> StencilItem {
    shape("Activation", (14.0, 70.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5))], "", PALE, INK, false)
}

/// The "UML" stencil.
pub fn uml_icons() -> CustomStencil {
    let mut items = vec![uml_class(), uml_abstract_class(), uml_interface(), uml_actor(), uml_use_case(), uml_package(), uml_component(), uml_node(), uml_note(), uml_state(), uml_initial(), uml_final(), uml_decision(), uml_fork(), uml_object(), uml_lifeline(), uml_activation()];
    for it in &mut items {
        it.shape.data.push(DataField { label: UML_ELEMENT.into(), value: it.name.clone() });
    }
    CustomStencil { name: "UML".into(), items, bundled: true }
}

/// The shape data field that says which UML element a shape is (a class's compartments follow its text).
pub const UML_ELEMENT: &str = "UML element";

/// Is this a class box (three compartments: name, attributes, methods)?
pub fn is_uml_class(s: &Shape) -> bool {
    s.paths.len() == 3 && s.data.iter().any(|d| d.label == UML_ELEMENT && matches!(d.value.as_str(), "Class" | "Abstract class"))
}

/// Line of a class label that is an operation (has brackets) rather than an attribute.
fn is_method(line: &str) -> bool {
    line.contains('(')
}

fn is_member(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with(['+', '-', '#', '~', '/']) || t.contains(':') || is_method(t)
}

/// Make a class box fit its label: it grows or shrinks to the number of lines, the two dividers sit between the name, the
/// attributes and the methods (an empty compartment keeps one blank line), and it is widened for a long line. Attributes are
/// listed before methods. Returns whether anything changed. (Formatted labels keep their own line order and get no blank line.)
pub fn fit_class_to_text(s: &mut Shape) -> bool {
    if !is_uml_class(s) {
        return false;
    }
    let mut name: Vec<String> = Vec::new();
    let (mut attrs, mut methods): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut in_members = false;
    for line in s.text.lines() {
        if !in_members && is_member(line) {
            in_members = true;
        }
        if !in_members {
            name.push(line.to_string());
        } else if line.trim().is_empty() {
            continue;
        } else if is_method(line) {
            methods.push(line.to_string());
        } else {
            attrs.push(line.to_string());
        }
    }
    if name.is_empty() {
        name.push(String::new());
    }
    let plain = s.rich.is_empty();
    if plain {
        // An empty compartment is one blank line, so there is room to type into.
        let rebuilt: Vec<String> = name.iter().cloned().chain(if attrs.is_empty() { vec![String::new()] } else { attrs.clone() }).chain(if methods.is_empty() { vec![String::new()] } else { methods.clone() }).collect();
        s.text = rebuilt.join("\n");
    }
    let lines: Vec<&str> = s.text.lines().collect();
    let total = lines.len().max(3) as f32;
    let (n_name, n_attr) = if plain { (name.len() as f32, attrs.len().max(1) as f32) } else { (name.len() as f32, attrs.len() as f32) };
    let line_h = s.style.font_size * 1.3;
    let height = (total * line_h + 14.0).max(40.0);
    let top = (height - total * line_h) / 2.0;
    let (d1, d2) = (top + n_name * line_h, top + (n_name + n_attr) * line_h);
    let frac = |y: f32| y / height - 0.5;
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    let width = s.size.x.max(longest * s.style.font_size * 0.6 + 16.0).min(800.0);
    let before = (s.size, s.paths[1].pts.clone(), s.paths[2].pts.clone());
    s.size = eframe::egui::vec2(width, height);
    for (ix, y) in [(1, frac(d1)), (2, frac(d2))] {
        for p in &mut s.paths[ix].pts {
            p.y = y;
        }
    }
    before != (s.size, s.paths[1].pts.clone(), s.paths[2].pts.clone())
}

// ---------------------------------------------------------------- Entity Relationship

fn er_entity() -> StencilItem {
    shape("Entity", (120.0, 56.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5))], "Entity", PALE, INK, false)
}

fn er_weak_entity() -> StencilItem {
    shape("Weak entity", (120.0, 56.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outline(&rect(-0.43, -0.38, 0.43, 0.38))], "Weak entity", PALE, INK, false)
}

fn er_relationship() -> StencilItem {
    shape("Relationship", (130.0, 76.0), vec![outlined(&[(0.0, -0.5), (0.5, 0.0), (0.0, 0.5), (-0.5, 0.0)])], "relates to", BLUE_PALE, BLUE_LINE, false)
}

fn er_attribute() -> StencilItem {
    shape("Attribute", (100.0, 46.0), vec![outlined(&ellipse(0.0, 0.0, 0.5, 0.5))], "attribute", PALE, INK, false)
}

fn er_key_attribute() -> StencilItem {
    // A key is underlined.
    let mut it = shape("Key attribute", (100.0, 46.0), vec![outlined(&ellipse(0.0, 0.0, 0.5, 0.5))], "key", PALE, INK, false);
    it.shape.rich = vec![CharStyle { underline: true, ..CharStyle::default() }; it.shape.text.chars().count()];
    it
}

fn er_multivalued() -> StencilItem {
    shape("Multivalued attribute", (104.0, 50.0), vec![outlined(&ellipse(0.0, 0.0, 0.5, 0.5)), outline(&ellipse(0.0, 0.0, 0.42, 0.38))], "attribute", PALE, INK, false)
}

fn er_associative() -> StencilItem {
    shape("Associative entity", (130.0, 76.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outline(&[(0.0, -0.46), (0.46, 0.0), (0.0, 0.46), (-0.46, 0.0)])], "Associative", PALE, INK, false)
}

fn er_table() -> StencilItem {
    // A table for crow's-foot diagrams: a header band, then one line per column.
    shape("Table", (150.0, 74.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), tint(&rect(-0.5, -0.5, 0.5, -0.21), BLUE_PALE), outline(&rect(-0.5, -0.5, 0.5, 0.5)), stroke_main(&[(-0.5, -0.21), (0.5, -0.21)], 1.2)], "Customer\n# id (PK)\nname\nemail", PALE, BLUE_LINE, false)
}

/// The "Entity Relationship" stencil.
pub fn er_icons() -> CustomStencil {
    CustomStencil { name: "Entity Relationship".into(), items: vec![er_entity(), er_weak_entity(), er_relationship(), er_attribute(), er_key_attribute(), er_multivalued(), er_associative(), er_table()], bundled: true }
}

// ---------------------------------------------------------------- BPMN

const GREEN_PALE: Color32 = Color32::from_rgb(0xE8, 0xF5, 0xE9);
const GREEN_LINE: Color32 = Color32::from_rgb(0x2E, 0x7D, 0x32);
const RED_PALE: Color32 = Color32::from_rgb(0xFF, 0xEB, 0xEE);
const RED_LINE: Color32 = Color32::from_rgb(0xC6, 0x28, 0x28);
const AMBER_PALE: Color32 = Color32::from_rgb(0xFF, 0xF8, 0xE1);
const AMBER_LINE: Color32 = Color32::from_rgb(0xB2, 0x7B, 0x00);

fn bpmn_start() -> StencilItem {
    shape("Start event", (38.0, 38.0), vec![outlined(&circle(0.0, 0.0, 0.5))], "Start", GREEN_PALE, GREEN_LINE, true)
}

fn bpmn_message_start() -> StencilItem {
    let mut it = shape("Message start event", (38.0, 38.0), vec![outlined(&circle(0.0, 0.0, 0.5)), outline(&rect(-0.24, -0.16, 0.24, 0.16)), stroke_main(&[(-0.24, -0.16), (0.0, 0.04), (0.24, -0.16)], 1.2)], "Message received", GREEN_PALE, GREEN_LINE, true);
    it.shape.size = vec2(38.0, 38.0);
    it
}

fn bpmn_timer_start() -> StencilItem {
    shape("Timer start event", (38.0, 38.0), vec![outlined(&circle(0.0, 0.0, 0.5)), outline(&circle(0.0, 0.0, 0.3)), stroke_main(&[(0.0, 0.0), (0.0, -0.2)], 1.2), stroke_main(&[(0.0, 0.0), (0.14, 0.06)], 1.2)], "Timer", GREEN_PALE, GREEN_LINE, true)
}

fn bpmn_intermediate() -> StencilItem {
    shape("Intermediate event", (38.0, 38.0), vec![outlined(&circle(0.0, 0.0, 0.5)), outline(&circle(0.0, 0.0, 0.4))], "Event", AMBER_PALE, AMBER_LINE, true)
}

fn bpmn_end() -> StencilItem {
    let mut it = shape("End event", (38.0, 38.0), vec![outlined(&circle(0.0, 0.0, 0.5))], "End", RED_PALE, RED_LINE, true);
    it.shape.style.line_width = 3.5;
    it
}

fn bpmn_task() -> StencilItem {
    shape("Task", (110.0, 60.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.12))], "Task", BLUE_PALE, BLUE_LINE, false)
}

fn bpmn_subprocess() -> StencilItem {
    shape("Sub-process", (120.0, 70.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.1)), outline(&rect(-0.07, 0.3, 0.07, 0.45)), stroke_main(&[(-0.04, 0.375), (0.04, 0.375)], 1.0), stroke_main(&[(0.0, 0.33), (0.0, 0.42)], 1.0)], "Sub-process", BLUE_PALE, BLUE_LINE, false)
}

fn diamond_path() -> Vec<Pt> {
    vec![(0.0, -0.5), (0.5, 0.0), (0.0, 0.5), (-0.5, 0.0)]
}

fn bpmn_exclusive() -> StencilItem {
    shape("Exclusive gateway", (46.0, 46.0), vec![outlined(&diamond_path()), stroke_main(&[(-0.2, -0.2), (0.2, 0.2)], 2.2), stroke_main(&[(-0.2, 0.2), (0.2, -0.2)], 2.2)], "Either", AMBER_PALE, AMBER_LINE, true)
}

fn bpmn_parallel() -> StencilItem {
    shape("Parallel gateway", (46.0, 46.0), vec![outlined(&diamond_path()), stroke_main(&[(-0.24, 0.0), (0.24, 0.0)], 2.2), stroke_main(&[(0.0, -0.24), (0.0, 0.24)], 2.2)], "Both", AMBER_PALE, AMBER_LINE, true)
}

fn bpmn_inclusive() -> StencilItem {
    shape("Inclusive gateway", (46.0, 46.0), vec![outlined(&diamond_path()), outline(&circle(0.0, 0.0, 0.22))], "One or more", AMBER_PALE, AMBER_LINE, true)
}

fn bpmn_data_object() -> StencilItem {
    shape("Data object", (40.0, 52.0), vec![outlined(&[(-0.5, -0.5), (0.2, -0.5), (0.5, -0.2), (0.5, 0.5), (-0.5, 0.5)]), outline(&[(0.2, -0.5), (0.2, -0.2), (0.5, -0.2)])], "Data", PALE, INK, true)
}

fn bpmn_data_store() -> StencilItem {
    shape("Data store", (50.0, 50.0), vec![outlined(&rect(-0.5, -0.38, 0.5, 0.38)), outlined(&ellipse(0.0, 0.38, 0.5, 0.12)), outlined(&ellipse(0.0, -0.38, 0.5, 0.12)), stroke_main(&arc(0.0, -0.18, 0.5, 0.12, 0.0, 180.0), 1.0)], "Store", PALE, INK, true)
}

fn bpmn_message() -> StencilItem {
    shape("Message", (40.0, 28.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), stroke_main(&[(-0.5, -0.5), (0.0, 0.05), (0.5, -0.5)], 1.2)], "Message", PALE, INK, true)
}

fn bpmn_annotation() -> StencilItem {
    // A bracket on the left with the note beside it.
    let mut it = shape("Annotation", (100.0, 50.0), vec![outline_open(&[(-0.34, -0.5), (-0.5, -0.5), (-0.5, 0.5), (-0.34, 0.5)])], "Note", PALE, INK, false);
    it.shape.style.align = HAlign::Left;
    it
}

/// An open line in the shape's own line color.
fn outline_open(v: &[Pt]) -> GeomPath {
    stroke_main(v, 1.2)
}

/// The "BPMN" stencil.
/// The shape data field that says which BPMN element a shape is, so the BPMN check can tell a start event from a task.
pub const BPMN_ELEMENT: &str = "BPMN element";

pub fn bpmn_icons() -> CustomStencil {
    let mut items = vec![bpmn_start(), bpmn_message_start(), bpmn_timer_start(), bpmn_intermediate(), bpmn_end(), bpmn_task(), bpmn_subprocess(), bpmn_exclusive(), bpmn_parallel(), bpmn_inclusive(), bpmn_data_object(), bpmn_data_store(), bpmn_message(), bpmn_annotation()];
    for it in &mut items {
        it.shape.data.push(DataField { label: BPMN_ELEMENT.into(), value: it.name.clone() });
    }
    CustomStencil { name: "BPMN".into(), items, bundled: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class() -> Shape {
        uml_icons().items.into_iter().find(|i| i.name == "Class").unwrap().shape
    }

    #[test]
    fn a_class_box_grows_with_its_text_and_keeps_its_dividers_between_the_compartments() {
        let mut s = class();
        let plain_h = s.size.y;
        s.text = "Order\n- id: Int\n- placed: Date\n- total: Money\n+ pay(card): Receipt\n+ cancel(): void".into();
        assert!(fit_class_to_text(&mut s));
        assert!(s.size.y > plain_h + 30.0, "five members need a taller box: {}", s.size.y);
        // The dividers sit after the 1st line and after the 4th (name | 3 attributes | 2 methods), in fractions of the height.
        let line_h = s.style.font_size * 1.3;
        let top = (s.size.y - 6.0 * line_h) / 2.0;
        for (ix, lines) in [(1usize, 1.0f32), (2, 4.0)] {
            let want = (top + lines * line_h) / s.size.y - 0.5;
            assert!(s.paths[ix].pts.iter().all(|p| (p.y - want).abs() < 0.001), "divider {ix}");
        }
        // Fitting again changes nothing.
        assert!(!fit_class_to_text(&mut s));
        // Methods typed before attributes are listed after them; an empty compartment keeps a blank line.
        s.text = "Thing\n+ run(): void".into();
        fit_class_to_text(&mut s);
        assert_eq!(s.text, "Thing\n\n+ run(): void");
        // A long line widens the box; other shapes are left alone.
        s.text = "Thing\n- a_very_long_attribute_name_indeed: SomeLongTypeName".into();
        let w = s.size.x;
        fit_class_to_text(&mut s);
        assert!(s.size.x > w);
        let mut other = uml_icons().items.into_iter().find(|i| i.name == "Actor").unwrap().shape;
        assert!(!fit_class_to_text(&mut other));
    }

    #[test]
    fn editing_a_class_label_in_the_app_refits_the_box() {
        let mut app = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        let mut s = class();
        s.id = app.doc.alloc_id();
        let id = s.id;
        app.cur_mut().shapes.push(s);
        app.start_edit(crate::app::Sel::Shape(id), None);
        app.edit_text = "Cat\n- name: String\n- age: Int\n- owner: Person\n- tail: Tail\n+ meow(): void".into();
        app.commit_edit();
        assert!(app.cur().shape(id).unwrap().size.y > 90.0);
    }

    fn all() -> Vec<CustomStencil> {
        vec![uml_icons(), er_icons(), bpmn_icons()]
    }

    #[test]
    fn the_three_sets_have_their_shapes_with_unique_names() {
        let [uml, er, bpmn] = <[CustomStencil; 3]>::try_from(all()).unwrap();
        assert_eq!((uml.items.len(), er.items.len(), bpmn.items.len()), (17, 8, 14));
        for set in [&uml, &er, &bpmn] {
            let names: std::collections::HashSet<&str> = set.items.iter().map(|i| i.name.as_str()).collect();
            assert_eq!(names.len(), set.items.len(), "{}", set.name);
            assert!(set.bundled);
        }
        for want in ["Class", "Interface", "Actor", "Use case", "Lifeline", "Fork / join"] {
            assert!(uml.items.iter().any(|i| i.name == want), "{want}");
        }
        for want in ["Entity", "Weak entity", "Relationship", "Key attribute", "Table"] {
            assert!(er.items.iter().any(|i| i.name == want), "{want}");
        }
        for want in ["Start event", "End event", "Task", "Exclusive gateway", "Parallel gateway", "Data store"] {
            assert!(bpmn.items.iter().any(|i| i.name == want), "{want}");
        }
    }

    #[test]
    fn every_shape_has_geometry_inside_its_box_a_sane_size_and_a_label_where_it_should() {
        for set in all() {
            for it in &set.items {
                let s = &it.shape;
                assert!(!s.paths.is_empty(), "{} has no outline", it.name);
                assert!(s.size.x >= 8.0 && s.size.y >= 8.0 && s.size.x <= 240.0 && s.size.y <= 260.0, "{} {:?}", it.name, s.size);
                for p in &s.paths {
                    assert!(p.pts.len() >= 2 && p.pts.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.x.abs() <= 0.6 && q.y.abs() <= 0.6), "{}: a point outside its box", it.name);
                }
                // A closed, filled path can be drawn (it triangulates to something).
                for p in s.paths.iter().filter(|p| p.closed && p.fill) {
                    let pts: Vec<_> = p.pts.iter().map(|q| pos2(q.x * s.size.x, q.y * s.size.y)).collect();
                    assert!(!crate::render::triangulate(&pts).is_empty(), "{} has a path that can't be filled", it.name);
                }
            }
        }
        // Classes show three lines to fit their three compartments; the key attribute's label is underlined.
        let uml = uml_icons();
        assert_eq!(uml.items[0].shape.text.lines().count(), 3);
        let key = er_icons().items.into_iter().find(|i| i.name == "Key attribute").unwrap();
        assert!(key.shape.rich.iter().all(|c| c.underline) && key.shape.rich.len() == key.shape.text.chars().count());
    }

    #[test]
    fn the_sets_are_in_the_shapes_panel_in_alphabetical_order_and_survive_every_save() {
        let sets = crate::stencils::built_in_sets();
        let names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
        for want in ["UML", "Entity Relationship", "BPMN"] {
            assert!(names.contains(&want), "{want} is built in");
        }
        let sorted: Vec<String> = {
            let mut v: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
            v.sort();
            v
        };
        assert_eq!(names.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>(), sorted);
        // Every shape dropped on a page, drawn, exported as a picture and a PDF, and saved as .vsdx and .drawio.
        let mut doc = Document::blank();
        for (k, it) in all().into_iter().flat_map(|s| s.items).enumerate() {
            let mut s = it.shape.clone();
            s.id = k as u64 + 1;
            s.center = pos2(100.0 + (k % 8) as f32 * 120.0, 120.0 + (k / 8) as f32 * 120.0);
            doc.pages[0].shapes.push(s);
        }
        let svg = crate::export::page_to_svg(&doc.pages[0], &Default::default());
        assert!(svg.contains("ClassName") && svg.contains("Task"));
        assert!(crate::export::render_page(&doc.pages[0], &Default::default(), 1.0).is_ok());
        assert!(crate::pdf::write(&doc, &std::env::temp_dir().join("ds_diagram_shapes.pdf")).is_ok());
        let v = std::env::temp_dir().join("ds_diagram_shapes.vsdx");
        crate::vsdx_write::write(&doc, &v).unwrap();
        assert_eq!(crate::vsdx_check::validate(&v), Vec::<String>::new());
        assert_eq!(crate::vsdx_read::read(&v).unwrap().doc.pages[0].shapes.len(), doc.pages[0].shapes.len());
        let d = std::env::temp_dir().join("ds_diagram_shapes.drawio");
        crate::drawio_write::write(&doc, &d).unwrap();
        assert_eq!(crate::drawio_check::validate(&d), Vec::<String>::new());
    }
}
