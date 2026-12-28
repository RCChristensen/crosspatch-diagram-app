// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Built-in shape sets for engineering drawings: **Electrical** (resistor, capacitor, inductor, sources, ground,
//! switch, lamp, diode, LED, fuse, transformer, meters, motor), **Process & Instrumentation** (valves, pumps,
//! tanks, heat exchanger, instrument bubble, filter), **HVAC** (fan, air handler, damper, VAV box, diffuser, coils,
//! chiller, boiler, cooling tower, ducts) and **Floor Plan Parts** (wall, doors, windows, column, stairs, lift,
//! room). They are drawn here as simple line symbols in the shape's own line color; wire them up with lines
//! (the left and right side points are where the leads end). Doors and windows carry an "Opening" data field, and
//! Wall carries "Type = Wall": that is how a door or window dropped near a wall snaps into it.

use super::*;

const INK: Color32 = Color32::from_rgb(0x26, 0x32, 0x38);
const PALE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const WALL: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x4A);

/// A symbol: line work in the shape's own line color, a label below (or inside when `inside`).
fn symbol(name: &str, text: &str, parts: Vec<GeomPath>, inside: bool) -> StencilItem {
    let mut it = item(name, (60.0, 60.0), parts);
    let s = &mut it.shape;
    s.text = text.into();
    s.text_below = !inside;
    s.style.fill = PALE;
    s.style.line = INK;
    s.style.line_width = 1.6;
    s.style.text_color = INK;
    s.style.font_size = 10.0;
    it
}

/// A closed, filled and outlined path (the shape's own fill and line).
fn outlined(v: &[Pt]) -> GeomPath {
    GeomPath { pts: pts(v), closed: true, fill: true, line: true, fill_color: None, line_color: None, line_width: None }
}

/// An outline only, in the shape's line.
fn outline(v: &[Pt]) -> GeomPath {
    GeomPath { fill: false, ..outlined(v) }
}

fn line(v: &[Pt]) -> GeomPath {
    stroke_main(v, 1.6)
}

/// A filled shape in the line color.
fn solid(v: &[Pt]) -> GeomPath {
    tint(v, INK)
}

/// Leads from the sides to a part in the middle: (-0.5,0) to `a`, and `b` to (0.5,0).
fn leads(a: f32, b: f32) -> Vec<GeomPath> {
    vec![line(&[(-0.5, 0.0), (a, 0.0)]), line(&[(b, 0.0), (0.5, 0.0)])]
}

fn with_leads(a: f32, b: f32, mut parts: Vec<GeomPath>) -> Vec<GeomPath> {
    let mut v = leads(a, b);
    v.append(&mut parts);
    v
}

fn outline_closed(v: &[Pt]) -> GeomPath {
    let mut p = v.to_vec();
    p.push(v[0]);
    line(&p)
}

fn ring(cx: f32, cy: f32, r: f32) -> GeomPath {
    let mut v = arc(cx, cy, r, r, 0.0, 360.0);
    v.pop();
    outline_closed(&v)
}

// ---------------------------------------------------------------- Electrical

fn resistor() -> StencilItem {
    symbol("Resistor", "R", with_leads(-0.28, 0.28, vec![line(&[(-0.28, 0.0), (-0.2, -0.14), (-0.1, 0.14), (0.0, -0.14), (0.1, 0.14), (0.2, -0.14), (0.28, 0.0)])]), false)
}

fn capacitor() -> StencilItem {
    symbol("Capacitor", "C", with_leads(-0.06, 0.06, vec![line(&[(-0.06, -0.22), (-0.06, 0.22)]), line(&[(0.06, -0.22), (0.06, 0.22)])]), false)
}

fn inductor() -> StencilItem {
    let mut parts = Vec::new();
    for k in 0..4 {
        parts.push(line(&arc(-0.21 + k as f32 * 0.14, 0.0, 0.07, 0.1, 180.0, 360.0)));
    }
    symbol("Inductor", "L", with_leads(-0.28, 0.28, parts), false)
}

fn battery() -> StencilItem {
    symbol("Battery", "V", with_leads(-0.12, 0.12, vec![line(&[(-0.12, -0.22), (-0.12, 0.22)]), line(&[(-0.04, -0.12), (-0.04, 0.12)]), line(&[(0.04, -0.22), (0.04, 0.22)]), line(&[(0.12, -0.12), (0.12, 0.12)])]), false)
}

fn ac_source() -> StencilItem {
    let wave: Vec<Pt> = (0..=16).map(|i| (-0.2 + i as f32 * 0.025, -0.1 * (i as f32 / 16.0 * std::f32::consts::TAU).sin())).collect();
    symbol("AC source", "AC", with_leads(-0.28, 0.28, vec![ring(0.0, 0.0, 0.28), line(&wave)]), false)
}

fn dc_source() -> StencilItem {
    symbol("DC source", "DC", with_leads(-0.28, 0.28, vec![ring(0.0, 0.0, 0.28), line(&[(-0.18, -0.06), (-0.18, 0.06)]), line(&[(-0.24, 0.0), (-0.12, 0.0)]), line(&[(0.16, 0.0), (0.24, 0.0)])]), false)
}

fn ground() -> StencilItem {
    symbol("Ground", "", vec![line(&[(0.0, -0.5), (0.0, 0.0)]), line(&[(-0.24, 0.0), (0.24, 0.0)]), line(&[(-0.15, 0.1), (0.15, 0.1)]), line(&[(-0.06, 0.2), (0.06, 0.2)])], false)
}

fn switch() -> StencilItem {
    symbol("Switch", "S", with_leads(-0.2, 0.2, vec![ring(-0.2, 0.0, 0.03), ring(0.2, 0.0, 0.03), line(&[(-0.18, -0.01), (0.16, -0.22)])]), false)
}

fn lamp() -> StencilItem {
    symbol("Lamp", "", with_leads(-0.26, 0.26, vec![ring(0.0, 0.0, 0.26), line(&[(-0.18, -0.18), (0.18, 0.18)]), line(&[(-0.18, 0.18), (0.18, -0.18)])]), false)
}

fn diode_body() -> Vec<GeomPath> {
    vec![solid(&[(-0.12, -0.2), (-0.12, 0.2), (0.14, 0.0)]), line(&[(0.14, -0.2), (0.14, 0.2)])]
}

fn diode() -> StencilItem {
    symbol("Diode", "D", with_leads(-0.12, 0.14, diode_body()), false)
}

fn led() -> StencilItem {
    let mut parts = diode_body();
    for dx in [0.0f32, 0.12] {
        parts.push(line(&[(0.0 + dx, -0.26), (0.12 + dx, -0.4)]));
        parts.push(line(&[(0.08 + dx, -0.4), (0.12 + dx, -0.4), (0.12 + dx, -0.36)]));
    }
    symbol("LED", "LED", with_leads(-0.12, 0.14, parts), false)
}

fn fuse() -> StencilItem {
    symbol("Fuse", "F", with_leads(-0.24, 0.24, vec![outline_closed(&rect(-0.24, -0.1, 0.24, 0.1)), line(&[(-0.24, 0.0), (0.24, 0.0)])]), false)
}

fn transformer() -> StencilItem {
    let mut parts = Vec::new();
    for k in 0..3 {
        let y = -0.18 + k as f32 * 0.18;
        parts.push(line(&arc(-0.12, y, 0.09, 0.09, 270.0, 450.0)));
        parts.push(line(&arc(0.12, y, 0.09, 0.09, 90.0, 270.0)));
    }
    parts.push(line(&[(-0.03, -0.3), (-0.03, 0.3)]));
    parts.push(line(&[(0.03, -0.3), (0.03, 0.3)]));
    parts.push(line(&[(-0.5, 0.0), (-0.3, 0.0)]));
    parts.push(line(&[(0.3, 0.0), (0.5, 0.0)]));
    symbol("Transformer", "T", parts, false)
}

fn junction() -> StencilItem {
    let mut it = symbol("Junction", "", vec![solid(&circle(0.0, 0.0, 0.14))], false);
    it.shape.size = vec2(16.0, 16.0);
    it
}

fn meter(name: &str, letter: &str) -> StencilItem {
    symbol(name, letter, with_leads(-0.28, 0.28, vec![ring(0.0, 0.0, 0.28)]), true)
}

fn motor() -> StencilItem {
    symbol("Motor", "M", with_leads(-0.28, 0.28, vec![ring(0.0, 0.0, 0.28)]), true)
}

/// The "Electrical" stencil.
pub fn electrical_icons() -> CustomStencil {
    CustomStencil {
        name: "Electrical".into(),
        items: vec![resistor(), capacitor(), inductor(), battery(), ac_source(), dc_source(), ground(), switch(), lamp(), diode(), led(), fuse(), transformer(), junction(), meter("Ammeter", "A"), meter("Voltmeter", "V"), motor()],
        bundled: true,
    }
}

// ---------------------------------------------------------------- Process & Instrumentation

fn bowtie() -> Vec<GeomPath> {
    vec![outline_closed(&[(-0.26, -0.18), (0.0, 0.0), (-0.26, 0.18)]), outline_closed(&[(0.26, -0.18), (0.0, 0.0), (0.26, 0.18)])]
}

fn pipe_valve(name: &str, text: &str, extra: Vec<GeomPath>) -> StencilItem {
    let mut parts = leads(-0.26, 0.26);
    parts.extend(bowtie());
    parts.extend(extra);
    symbol(name, text, parts, false)
}

fn gate_valve() -> StencilItem {
    pipe_valve("Gate valve", "", vec![])
}

fn globe_valve() -> StencilItem {
    pipe_valve("Globe valve", "", vec![ring(0.0, 0.0, 0.07)])
}

fn ball_valve() -> StencilItem {
    pipe_valve("Ball valve", "", vec![solid(&circle(0.0, 0.0, 0.07))])
}

fn butterfly_valve() -> StencilItem {
    pipe_valve("Butterfly valve", "", vec![line(&[(0.0, -0.2), (0.0, 0.2)])])
}

fn check_valve() -> StencilItem {
    let mut parts = leads(-0.16, 0.16);
    parts.push(outline_closed(&[(-0.16, -0.18), (0.16, 0.0), (-0.16, 0.18)]));
    parts.push(line(&[(0.16, -0.22), (0.16, 0.22)]));
    symbol("Check valve", "", parts, false)
}

fn control_valve() -> StencilItem {
    pipe_valve("Control valve", "", vec![line(&[(0.0, 0.0), (0.0, -0.22)]), outline_closed(&{
        let mut v = arc(0.0, -0.22, 0.15, 0.15, 180.0, 360.0);
        v.push((0.15, -0.22));
        v
    })])
}

fn pump() -> StencilItem {
    let mut parts = leads(-0.26, 0.26);
    parts.push(ring(0.0, 0.0, 0.26));
    parts.push(line(&[(-0.12, -0.2), (0.26, 0.0)]));
    parts.push(line(&[(-0.12, 0.2), (0.26, 0.0)]));
    symbol("Pump", "P", parts, false)
}

fn compressor() -> StencilItem {
    let mut parts = leads(-0.26, 0.26);
    parts.push(ring(0.0, 0.0, 0.26));
    parts.push(line(&[(-0.18, -0.18), (0.22, -0.08)]));
    parts.push(line(&[(-0.18, 0.18), (0.22, 0.08)]));
    symbol("Compressor", "C", parts, false)
}

fn tank() -> StencilItem {
    symbol("Tank", "", vec![outline_closed(&rrect(-0.28, -0.46, 0.28, 0.46, 0.2)), line(&[(-0.28, -0.2), (0.28, -0.2)]), line(&[(-0.5, 0.0), (-0.28, 0.0)]), line(&[(0.28, 0.0), (0.5, 0.0)])], false)
}

fn heat_exchanger() -> StencilItem {
    let mut parts = leads(-0.26, 0.26);
    parts.push(ring(0.0, 0.0, 0.26));
    parts.push(line(&[(-0.26, 0.0), (-0.16, -0.14), (-0.06, 0.14), (0.06, -0.14), (0.16, 0.14), (0.26, 0.0)]));
    symbol("Heat exchanger", "", parts, false)
}

fn instrument() -> StencilItem {
    symbol("Instrument", "FIC\n101", vec![ring(0.0, 0.0, 0.34)], true)
}

fn filter() -> StencilItem {
    let mut parts = leads(-0.24, 0.24);
    parts.push(outline_closed(&rect(-0.24, -0.2, 0.24, 0.2)));
    parts.push(line(&[(-0.24, 0.2), (0.24, -0.2)]));
    symbol("Filter", "", parts, false)
}

fn flow_arrow() -> StencilItem {
    let mut it = symbol("Flow direction", "", vec![solid(&[(-0.4, -0.3), (0.4, 0.0), (-0.4, 0.3)])], false);
    it.shape.size = vec2(24.0, 18.0);
    it
}

/// The "Process & Instrumentation" stencil.
pub fn pid_icons() -> CustomStencil {
    CustomStencil {
        name: "Process & Instrumentation".into(),
        items: vec![gate_valve(), globe_valve(), ball_valve(), butterfly_valve(), check_valve(), control_valve(), pump(), compressor(), tank(), heat_exchanger(), instrument(), filter(), flow_arrow()],
        bundled: true,
    }
}

// ---------------------------------------------------------------- HVAC

fn boxed(name: &str, text: &str, mut inside: Vec<GeomPath>, label_inside: bool) -> StencilItem {
    let mut parts = vec![outline_closed(&rect(-0.48, -0.3, 0.48, 0.3))];
    parts.append(&mut inside);
    symbol(name, text, parts, label_inside)
}

fn fan() -> StencilItem {
    let mut parts = vec![ring(0.0, 0.0, 0.34)];
    for k in 0..3 {
        let a = (k as f32 * 120.0 - 90.0).to_radians();
        let (c, s) = (a.cos(), a.sin());
        let rot = |p: Pt| (p.0 * c - p.1 * s, p.0 * s + p.1 * c);
        parts.push(solid(&[rot((0.0, 0.0)), rot((0.3, -0.1)), rot((0.3, 0.1))]));
    }
    symbol("Fan", "", parts, false)
}

fn air_handler() -> StencilItem {
    boxed("Air handler", "AHU", vec![line(&[(-0.2, -0.3), (-0.2, 0.3)]), line(&[(-0.2, -0.2), (-0.1, -0.1), (-0.2, 0.0), (-0.1, 0.1), (-0.2, 0.2)]), ring(0.2, 0.0, 0.16)], false)
}

fn damper() -> StencilItem {
    boxed("Damper", "", vec![line(&[(-0.3, 0.3), (-0.1, -0.3)]), line(&[(-0.1, 0.3), (0.1, -0.3)]), line(&[(0.1, 0.3), (0.3, -0.3)])], false)
}

fn vav() -> StencilItem {
    boxed("VAV box", "VAV", vec![line(&[(-0.34, 0.0), (0.2, 0.0)]), line(&[(0.1, -0.1), (0.2, 0.0), (0.1, 0.1)]), line(&[(0.3, -0.3), (0.3, 0.3)])], false)
}

fn diffuser() -> StencilItem {
    symbol("Diffuser", "", vec![outline_closed(&rect(-0.3, -0.3, 0.3, 0.3)), outline_closed(&rect(-0.16, -0.16, 0.16, 0.16)), line(&[(-0.3, -0.3), (-0.16, -0.16)]), line(&[(0.3, -0.3), (0.16, -0.16)]), line(&[(-0.3, 0.3), (-0.16, 0.16)]), line(&[(0.3, 0.3), (0.16, 0.16)])], false)
}

fn heating_coil() -> StencilItem {
    boxed("Heating coil", "", vec![line(&[(-0.36, 0.0), (-0.26, -0.18), (-0.14, 0.18), (-0.02, -0.18), (0.1, 0.18), (0.22, -0.18), (0.34, 0.0)])], false)
}

fn cooling_coil() -> StencilItem {
    let wave: Vec<Pt> = (0..=20).map(|i| (-0.36 + i as f32 * 0.036, 0.14 * (i as f32 / 20.0 * std::f32::consts::TAU * 2.0).sin())).collect();
    boxed("Cooling coil", "", vec![line(&wave)], false)
}

fn thermostat() -> StencilItem {
    symbol("Thermostat", "T", vec![ring(0.0, 0.0, 0.26)], true)
}

fn air_filter() -> StencilItem {
    let mut dashes = Vec::new();
    for k in 0..6 {
        let t0 = k as f32 / 6.0;
        let t1 = (k as f32 + 0.55) / 6.0;
        dashes.push(line(&[(-0.4 + 0.8 * t0, 0.24 - 0.48 * t0), (-0.4 + 0.8 * t1, 0.24 - 0.48 * t1)]));
    }
    boxed("Air filter", "", dashes, false)
}

fn chiller() -> StencilItem {
    boxed("Chiller", "", vec![line(&[(0.0, -0.2), (0.0, 0.2)]), line(&[(-0.17, -0.1), (0.17, 0.1)]), line(&[(-0.17, 0.1), (0.17, -0.1)])], false)
}

fn boiler() -> StencilItem {
    boxed("Boiler", "", vec![solid(&[(0.0, -0.22), (0.14, 0.02), (0.08, 0.2), (-0.08, 0.2), (-0.14, 0.02), (-0.05, -0.05)])], false)
}

fn cooling_tower() -> StencilItem {
    symbol("Cooling tower", "", vec![outline_closed(&[(-0.4, 0.4), (-0.28, -0.2), (0.28, -0.2), (0.4, 0.4)]), ring(0.0, -0.32, 0.1), line(&[(-0.2, 0.1), (0.2, 0.1)]), line(&[(-0.22, 0.2), (0.22, 0.2)])], false)
}

fn duct() -> StencilItem {
    symbol("Duct", "", vec![line(&[(-0.5, -0.14), (0.5, -0.14)]), line(&[(-0.5, 0.14), (0.5, 0.14)])], false)
}

fn duct_elbow() -> StencilItem {
    symbol("Duct elbow", "", vec![line(&[(-0.5, -0.14), (0.14, -0.14), (0.14, 0.5)]), line(&[(-0.5, 0.14), (-0.14, 0.14), (-0.14, 0.5)])], false)
}

/// The "HVAC" stencil.
pub fn hvac_icons() -> CustomStencil {
    CustomStencil {
        name: "HVAC".into(),
        items: vec![fan(), air_handler(), damper(), vav(), diffuser(), heating_coil(), cooling_coil(), thermostat(), air_filter(), chiller(), boiler(), cooling_tower(), duct(), duct_elbow()],
        bundled: true,
    }
}

// ---------------------------------------------------------------- Floor Plan Parts

/// What each opening is called in its "Opening" data field.
pub const OPENING: &str = "Opening";

fn plan_item(name: &str, size: (f32, f32), parts: Vec<GeomPath>, text: &str, data: &[(&str, &str)]) -> StencilItem {
    let mut it = item(name, size, parts);
    let s = &mut it.shape;
    s.text = text.into();
    s.text_below = false;
    s.style.fill = PALE;
    s.style.line = INK;
    s.style.line_width = 1.4;
    s.style.text_color = INK;
    s.style.font_size = 10.0;
    s.data = data.iter().map(|(l, v)| DataField { label: l.to_string(), value: v.to_string() }).collect();
    it
}

/// A wall: a dark bar 5 feet long and 8 pixels thick at the 1/4 inch = 1 foot scale.
fn wall() -> StencilItem {
    let mut it = plan_item("Wall", (120.0, 8.0), vec![body(&rect(-0.5, -0.5, 0.5, 0.5))], "", &[("Type", "Wall")]);
    it.shape.style.fill = WALL;
    it.shape.style.no_line = true;
    it
}

fn door() -> StencilItem {
    // The wall line is near the top edge (the "door" opening is anchored there); the leaf swings down.
    let mut it = plan_item("Door", (72.0, 80.0), vec![
        tint(&rect(-0.5, -0.5, 0.5, -0.39), PALE),
        stroke_main(&[(-0.5, -0.45), (-0.5, 0.5)], 2.5),
        stroke_main(&arc(-0.5, -0.45, 1.0, 0.95, 0.0, 90.0), 1.0),
    ], "", &[(OPENING, "door")]);
    it.shape.style.no_fill = true;
    it
}

fn double_door() -> StencilItem {
    let mut it = plan_item("Double door", (144.0, 80.0), vec![
        tint(&rect(-0.5, -0.5, 0.5, -0.39), PALE),
        stroke_main(&[(-0.5, -0.45), (-0.5, 0.5)], 2.5),
        stroke_main(&[(0.5, -0.45), (0.5, 0.5)], 2.5),
        stroke_main(&arc(-0.5, -0.45, 0.5, 0.95, 0.0, 90.0), 1.0),
        stroke_main(&arc(0.5, -0.45, 0.5, 0.95, 90.0, 180.0), 1.0),
    ], "", &[(OPENING, "door")]);
    it.shape.style.no_fill = true;
    it
}

fn window() -> StencilItem {
    plan_item("Window", (72.0, 10.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), stroke_main(&[(-0.5, 0.0), (0.5, 0.0)], 1.0)], "", &[(OPENING, "window")])
}

fn sliding_door() -> StencilItem {
    plan_item("Sliding door", (96.0, 10.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outlined(&rect(-0.5, -0.5, 0.05, 0.1)), outlined(&rect(-0.05, -0.1, 0.5, 0.5))], "", &[(OPENING, "window")])
}

fn column() -> StencilItem {
    let mut it = plan_item("Column", (24.0, 24.0), vec![body(&rect(-0.5, -0.5, 0.5, 0.5))], "", &[]);
    it.shape.style.fill = WALL;
    it
}

fn stairs() -> StencilItem {
    let mut parts = vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5))];
    for k in 1..8 {
        let y = -0.5 + k as f32 / 8.0;
        parts.push(stroke_main(&[(-0.5, y), (0.5, y)], 1.0));
    }
    parts.push(stroke_main(&[(0.0, 0.4), (0.0, -0.4)], 1.4));
    parts.push(stroke_main(&[(-0.1, -0.28), (0.0, -0.4), (0.1, -0.28)], 1.4));
    plan_item("Stairs", (96.0, 72.0), parts, "", &[])
}

fn lift() -> StencilItem {
    plan_item("Lift", (72.0, 72.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outline(&rect(-0.36, -0.36, 0.36, 0.36)), stroke_main(&[(-0.36, -0.36), (0.36, 0.36)], 1.0), stroke_main(&[(-0.36, 0.36), (0.36, -0.36)], 1.0)], "", &[])
}

fn room() -> StencilItem {
    let mut it = plan_item("Room", (240.0, 168.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5))], "Room", &[("Room", "yes")]);
    it.shape.style.fill = Color32::from_rgb(0xF3, 0xF6, 0xFA);
    it.shape.style.line_width = 2.0;
    it
}

/// The "Floor Plan Parts" stencil.
pub fn floor_plan_icons() -> CustomStencil {
    CustomStencil { name: "Floor Plan Parts".into(), items: vec![wall(), door(), double_door(), window(), sliding_door(), column(), stairs(), lift(), room()], bundled: true }
}

// ---------------------------------------------------------------- Piping fittings

fn elbow_90() -> StencilItem {
    symbol("Elbow 90", "", vec![line(&[(-0.5, 0.0), (0.0, 0.0), (0.0, 0.5)]), solid(&circle(0.0, 0.0, 0.04))], false)
}

fn pipe_tee() -> StencilItem {
    symbol("Tee", "", vec![line(&[(-0.5, 0.0), (0.5, 0.0)]), line(&[(0.0, 0.0), (0.0, 0.5)]), solid(&circle(0.0, 0.0, 0.05))], false)
}

fn reducer() -> StencilItem {
    let mut parts = leads(-0.2, 0.2);
    parts.push(outline_closed(&[(-0.2, -0.2), (0.2, -0.09), (0.2, 0.09), (-0.2, 0.2)]));
    symbol("Reducer", "", parts, false)
}

fn flange() -> StencilItem {
    let mut parts = leads(-0.05, 0.05);
    parts.push(line(&[(-0.05, -0.2), (-0.05, 0.2)]));
    parts.push(line(&[(0.05, -0.2), (0.05, 0.2)]));
    symbol("Flange", "", parts, false)
}

fn union_fitting() -> StencilItem {
    let mut parts = leads(-0.12, 0.12);
    parts.push(outline_closed(&rect(-0.12, -0.14, 0.12, 0.14)));
    parts.push(line(&[(0.0, -0.14), (0.0, 0.14)]));
    symbol("Union", "", parts, false)
}

fn strainer() -> StencilItem {
    let mut parts = leads(-0.18, 0.18);
    parts.push(line(&[(-0.18, 0.0), (0.18, 0.0)]));
    parts.push(line(&[(0.0, 0.0), (0.14, 0.26)]));
    parts.push(solid(&rect(0.1, 0.24, 0.2, 0.3)));
    symbol("Strainer", "", parts, false)
}

fn expansion_joint() -> StencilItem {
    symbol("Expansion joint", "", with_leads(-0.2, 0.2, vec![line(&[(-0.2, 0.0), (-0.12, -0.2), (-0.04, 0.2), (0.04, -0.2), (0.12, 0.2), (0.2, 0.0)])]), false)
}

fn orifice_plate() -> StencilItem {
    let mut parts = leads(-0.06, 0.06);
    parts.push(line(&[(-0.06, -0.22), (-0.06, 0.22)]));
    parts.push(line(&[(0.06, -0.22), (0.06, 0.22)]));
    parts.push(solid(&rect(-0.02, -0.14, 0.02, -0.04)));
    parts.push(solid(&rect(-0.02, 0.04, 0.02, 0.14)));
    symbol("Orifice plate", "", parts, false)
}

fn pipe_support() -> StencilItem {
    symbol("Pipe support", "", vec![line(&[(0.0, -0.4), (0.0, 0.0)]), outline_closed(&[(0.0, 0.0), (-0.2, 0.3), (0.2, 0.3)]), line(&[(-0.32, 0.3), (0.32, 0.3)])], false)
}

fn spec_break() -> StencilItem {
    symbol("Specification break", "", with_leads(-0.02, 0.02, vec![line(&[(0.0, -0.3), (0.0, 0.3)]), outline_closed(&[(-0.02, -0.3), (0.12, -0.3), (0.02, -0.16)])]), false)
}

/// The "Piping Fittings" stencil: fittings to go with the valves and pumps of "Process & Instrumentation" (the left and right side points are where the pipe joins).
pub fn piping_icons() -> CustomStencil {
    CustomStencil { name: "Piping Fittings".into(), items: vec![elbow_90(), pipe_tee(), reducer(), flange(), union_fitting(), strainer(), expansion_joint(), orifice_plate(), pipe_support(), spec_break()], bundled: true }
}

// ---------------------------------------------------------------- Civil and structural

/// A closed section in the line color with the shape's fill.
fn section(name: &str, text: &str, outline_pts: &[Pt]) -> StencilItem {
    symbol(name, text, vec![outlined(outline_pts)], false)
}

/// Diagonal hatch lines across a box (concrete and earth in section drawings).
fn hatch(x0: f32, y0: f32, x1: f32, y1: f32, n: usize) -> Vec<GeomPath> {
    let (w, h) = (x1 - x0, y1 - y0);
    (1..=n)
        .map(|k| {
            let t = k as f32 / (n as f32 + 1.0);
            // A line at 45 degrees clipped to the box: from the left or top edge to the bottom or right.
            let d = t * (w + h);
            let (ax, ay) = if d <= h { (x0, y0 + d) } else { (x0 + (d - h), y1) };
            let (bx, by) = if d <= w { (x0 + d, y0) } else { (x1, y0 + (d - w)) };
            line(&[(ax, ay), (bx, by)])
        })
        .collect()
}

fn i_beam() -> StencilItem {
    section("Steel I-beam", "", &[(-0.3, -0.4), (0.3, -0.4), (0.3, -0.28), (0.06, -0.28), (0.06, 0.28), (0.3, 0.28), (0.3, 0.4), (-0.3, 0.4), (-0.3, 0.28), (-0.06, 0.28), (-0.06, -0.28), (-0.3, -0.28)])
}

fn steel_channel() -> StencilItem {
    section("Steel channel", "", &[(-0.3, -0.4), (0.3, -0.4), (0.3, -0.28), (-0.16, -0.28), (-0.16, 0.28), (0.3, 0.28), (0.3, 0.4), (-0.3, 0.4)])
}

fn steel_angle() -> StencilItem {
    section("Steel angle", "", &[(-0.3, -0.4), (-0.14, -0.4), (-0.14, 0.24), (0.3, 0.24), (0.3, 0.4), (-0.3, 0.4)])
}

fn square_column() -> StencilItem {
    symbol("Square column", "", vec![outlined(&rect(-0.3, -0.3, 0.3, 0.3)), line(&[(-0.3, -0.3), (0.3, 0.3)]), line(&[(-0.3, 0.3), (0.3, -0.3)])], false)
}

fn round_column() -> StencilItem {
    let mut ring_path = arc(0.0, 0.0, 0.3, 0.3, 0.0, 360.0);
    ring_path.pop();
    symbol("Round column", "", vec![outlined(&ring_path), line(&[(-0.21, -0.21), (0.21, 0.21)]), line(&[(-0.21, 0.21), (0.21, -0.21)])], false)
}

fn footing() -> StencilItem {
    symbol("Footing", "", vec![outlined(&rect(-0.45, 0.05, 0.45, 0.35)), outlined(&rect(-0.15, -0.4, 0.15, 0.05))], false)
}

fn concrete_wall() -> StencilItem {
    let mut parts = vec![outlined(&rect(-0.2, -0.45, 0.2, 0.45))];
    parts.extend(hatch(-0.2, -0.45, 0.2, 0.45, 7));
    symbol("Concrete wall", "", parts, false)
}

fn concrete_slab() -> StencilItem {
    let mut parts = vec![outlined(&rect(-0.5, -0.12, 0.5, 0.12))];
    parts.extend(hatch(-0.5, -0.12, 0.5, 0.12, 10));
    symbol("Concrete slab", "", parts, false)
}

fn pile() -> StencilItem {
    symbol("Pile", "", vec![outlined(&[(-0.1, -0.45), (0.1, -0.45), (0.1, 0.25), (0.0, 0.45), (-0.1, 0.25)])], false)
}

fn retaining_wall() -> StencilItem {
    let mut parts = vec![outlined(&[(-0.1, -0.45), (0.05, -0.45), (0.05, 0.3), (0.4, 0.3), (0.4, 0.45), (-0.1, 0.45)])];
    for k in 0..4 {
        let y = -0.35 + k as f32 * 0.2;
        parts.push(line(&[(-0.4, y + 0.1), (-0.12, y)]));
    }
    symbol("Retaining wall", "", parts, false)
}

fn manhole() -> StencilItem {
    symbol("Manhole", "", vec![ring(0.0, 0.0, 0.32), ring(0.0, 0.0, 0.2), line(&[(-0.2, 0.0), (0.2, 0.0)]), line(&[(0.0, -0.2), (0.0, 0.2)])], false)
}

fn benchmark() -> StencilItem {
    symbol("Benchmark", "BM", vec![outlined(&[(0.0, -0.36), (0.32, 0.2), (-0.32, 0.2)]), solid(&circle(0.0, 0.02, 0.05))], false)
}

fn north_arrow() -> StencilItem {
    symbol("North arrow", "N", vec![ring(0.0, 0.0, 0.34), solid(&[(0.0, -0.3), (0.12, 0.22), (0.0, 0.1), (-0.12, 0.22)])], false)
}

fn grid_bubble() -> StencilItem {
    symbol("Grid bubble", "1", vec![ring(0.0, -0.18, 0.26), line(&[(0.0, 0.08), (0.0, 0.5)])], true)
}

/// The "Civil & Structural" stencil: steel sections, columns, footings, concrete in section, piles, manholes and the marks of a site or structural plan.
pub fn civil_icons() -> CustomStencil {
    CustomStencil {
        name: "Civil & Structural".into(),
        items: vec![i_beam(), steel_channel(), steel_angle(), square_column(), round_column(), footing(), concrete_wall(), concrete_slab(), pile(), retaining_wall(), manhole(), benchmark(), north_arrow(), grid_bubble()],
        bundled: true,
    }
}

// ---------------------------------------------------------------- Furniture (plan view)

fn furniture(name: &str, size: (f32, f32), parts: Vec<GeomPath>) -> StencilItem {
    let mut it = symbol(name, "", parts, false);
    it.shape.size = vec2(size.0, size.1);
    it
}

fn bed() -> StencilItem {
    furniture("Bed", (72.0, 90.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outlined(&rrect(-0.42, -0.44, -0.04, -0.2, 0.06)), outlined(&rrect(0.04, -0.44, 0.42, -0.2, 0.06)), line(&[(-0.5, -0.05), (0.5, -0.05)])])
}

fn sofa() -> StencilItem {
    furniture("Sofa", (96.0, 48.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.1)), outlined(&rrect(-0.42, -0.4, 0.42, -0.02, 0.06)), line(&[(-0.14, -0.4), (-0.14, -0.02)]), line(&[(0.14, -0.4), (0.14, -0.02)])])
}

fn armchair() -> StencilItem {
    furniture("Armchair", (52.0, 52.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.12)), outlined(&rrect(-0.28, -0.4, 0.28, 0.0, 0.06)), line(&[(-0.5, 0.1), (-0.3, 0.1)]), line(&[(0.3, 0.1), (0.5, 0.1)])])
}

fn round_table() -> StencilItem {
    furniture("Round table", (60.0, 60.0), vec![ring(0.0, 0.0, 0.5), ring(0.0, 0.0, 0.36)])
}

fn table() -> StencilItem {
    furniture("Table", (84.0, 48.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outline(&rect(-0.42, -0.38, 0.42, 0.38))])
}

fn chair() -> StencilItem {
    furniture("Chair", (28.0, 28.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.1)), line(&[(-0.5, -0.28), (0.5, -0.28)])])
}

fn desk() -> StencilItem {
    furniture("Desk", (84.0, 40.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), outline(&rect(0.1, -0.5, 0.5, 0.1)), outline(&rect(0.14, -0.46, 0.46, 0.06)), line(&[(-0.5, 0.1), (-0.1, 0.1)])])
}

fn wardrobe() -> StencilItem {
    furniture("Wardrobe", (84.0, 34.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), line(&[(0.0, -0.5), (0.0, 0.5)]), line(&[(-0.5, -0.5), (0.5, 0.5)]), line(&[(-0.5, 0.5), (0.5, -0.5)])])
}

fn toilet() -> StencilItem {
    furniture("Toilet", (30.0, 44.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, -0.05, 0.1)), outlined(&{
        let mut v = arc(0.0, 0.05, 0.45, 0.45, 0.0, 180.0);
        v.push((0.45, 0.05));
        v
    })])
}

fn sink() -> StencilItem {
    furniture("Sink", (44.0, 34.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.15)), ring(0.0, 0.05, 0.28), solid(&circle(0.0, -0.36, 0.06))])
}

fn bath() -> StencilItem {
    furniture("Bath", (72.0, 36.0), vec![outlined(&rrect(-0.5, -0.5, 0.5, 0.5, 0.12)), outline(&rrect(-0.42, -0.38, 0.42, 0.38, 0.2)), solid(&circle(-0.34, 0.0, 0.05))])
}

fn cooker() -> StencilItem {
    furniture("Cooker", (48.0, 48.0), vec![outlined(&rect(-0.5, -0.5, 0.5, 0.5)), ring(-0.22, -0.22, 0.14), ring(0.22, -0.22, 0.14), ring(-0.22, 0.22, 0.14), ring(0.22, 0.22, 0.14)])
}

/// The "Furniture" stencil: plan-view furniture and fittings for floor plans.
pub fn furniture_icons() -> CustomStencil {
    CustomStencil { name: "Furniture".into(), items: vec![bed(), sofa(), armchair(), round_table(), table(), chair(), desk(), wardrobe(), toilet(), sink(), bath(), cooker()], bundled: true }
}

// ---------------------------------------------------------------- Plant layout (plan view)

fn tank_plan() -> StencilItem {
    symbol("Tank (plan)", "", vec![ring(0.0, 0.0, 0.42), ring(0.0, 0.0, 0.3), line(&[(-0.3, 0.0), (0.3, 0.0)]), line(&[(0.0, -0.3), (0.0, 0.3)])], false)
}

fn vessel_plan() -> StencilItem {
    symbol("Vessel (plan)", "", vec![outlined(&rrect(-0.46, -0.2, 0.46, 0.2, 0.18)), line(&[(-0.28, -0.2), (-0.28, 0.2)]), line(&[(0.28, -0.2), (0.28, 0.2)])], false)
}

fn pump_skid() -> StencilItem {
    symbol("Pump skid", "", vec![outlined(&rect(-0.42, -0.3, 0.42, 0.3)), ring(-0.16, 0.0, 0.15), outlined(&rect(0.04, -0.1, 0.32, 0.1)), line(&[(-0.02, 0.0), (0.04, 0.0)])], false)
}

fn pipe_rack() -> StencilItem {
    let mut parts = vec![line(&[(-0.5, -0.14), (0.5, -0.14)]), line(&[(-0.5, 0.14), (0.5, 0.14)])];
    for k in 0..6 {
        let x = -0.4 + k as f32 * 0.16;
        parts.push(line(&[(x, -0.24), (x, 0.24)]));
    }
    symbol("Pipe rack", "", parts, false)
}

fn building_plan() -> StencilItem {
    symbol("Building", "", vec![outlined(&rect(-0.45, -0.34, 0.45, 0.34)), outline(&[(-0.38, -0.27), (0.38, -0.27), (0.38, 0.27), (-0.38, 0.27)]), line(&[(-0.45, 0.34), (-0.3, 0.2)]), line(&[(0.45, 0.34), (0.3, 0.2)])], false)
}

fn crane_plan() -> StencilItem {
    symbol("Crane", "", vec![solid(&circle(0.0, 0.0, 0.1)), line(&[(0.0, 0.0), (0.46, -0.3)]), line(&[(0.0, 0.0), (-0.2, 0.12)]), ring(0.0, 0.0, 0.2)], false)
}

fn conveyor() -> StencilItem {
    let mut parts = vec![outlined(&rrect(-0.5, -0.12, 0.5, 0.12, 0.1))];
    for k in 0..7 {
        let x = -0.36 + k as f32 * 0.12;
        parts.push(line(&[(x, -0.12), (x, 0.12)]));
    }
    symbol("Conveyor", "", parts, false)
}

fn loading_bay() -> StencilItem {
    symbol("Loading bay", "", vec![outline(&[(-0.4, -0.4), (-0.4, 0.4), (0.4, 0.4), (0.4, -0.4)]), outlined(&rect(-0.4, -0.4, 0.4, -0.28)), line(&[(-0.2, 0.3), (-0.2, -0.1)]), line(&[(0.2, 0.3), (0.2, -0.1)]), line(&[(-0.28, -0.02), (-0.2, -0.12), (-0.12, -0.02)]), line(&[(0.12, -0.02), (0.2, -0.12), (0.28, -0.02)])], false)
}

/// The "Plant Layout" stencil: equipment footprints for a site or plant plan.
pub fn plant_icons() -> CustomStencil {
    CustomStencil { name: "Plant Layout".into(), items: vec![tank_plan(), vessel_plan(), pump_skid(), pipe_rack(), building_plan(), crane_plan(), conveyor(), loading_bay()], bundled: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<CustomStencil> {
        vec![electrical_icons(), pid_icons(), hvac_icons(), floor_plan_icons()]
    }

    #[test]
    fn the_four_sets_have_their_parts_with_unique_names() {
        let sets = all();
        assert_eq!(sets.iter().map(|s| s.items.len()).collect::<Vec<_>>(), [17, 13, 14, 9]);
        for set in &sets {
            let names: std::collections::HashSet<&str> = set.items.iter().map(|i| i.name.as_str()).collect();
            assert_eq!(names.len(), set.items.len(), "{}", set.name);
            assert!(set.bundled);
        }
        for want in ["Resistor", "Capacitor", "Ground", "Transformer", "Motor"] {
            assert!(sets[0].items.iter().any(|i| i.name == want), "{want}");
        }
        for want in ["Gate valve", "Control valve", "Pump", "Tank", "Instrument"] {
            assert!(sets[1].items.iter().any(|i| i.name == want), "{want}");
        }
        for want in ["Fan", "Air handler", "Damper", "Duct elbow"] {
            assert!(sets[2].items.iter().any(|i| i.name == want), "{want}");
        }
        for want in ["Wall", "Door", "Window", "Stairs", "Room"] {
            assert!(sets[3].items.iter().any(|i| i.name == want), "{want}");
        }
    }

    #[test]
    fn every_part_has_geometry_inside_its_box_and_can_be_drawn() {
        for set in all() {
            for it in &set.items {
                let s = &it.shape;
                assert!(!s.paths.is_empty() && s.size.x >= 8.0 && s.size.y >= 8.0 && s.size.x <= 240.0 && s.size.y <= 240.0, "{} {:?}", it.name, s.size);
                for p in &s.paths {
                    assert!(p.pts.len() >= 2 && p.pts.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.x.abs() <= 0.62 && q.y.abs() <= 0.62), "{}: a point outside its box", it.name);
                }
                for p in s.paths.iter().filter(|p| p.closed && p.fill) {
                    let pts: Vec<_> = p.pts.iter().map(|q| pos2(q.x * s.size.x, q.y * s.size.y)).collect();
                    assert!(!crate::render::triangulate(&pts).is_empty(), "{} has a path that can't be filled", it.name);
                }
            }
        }
        // Electrical parts have leads that reach the left and right side points.
        let r = electrical_icons().items.into_iter().find(|i| i.name == "Resistor").unwrap();
        assert!(r.shape.paths.iter().any(|p| p.pts.iter().any(|q| q.x == -0.5 && q.y == 0.0)) && r.shape.paths.iter().any(|p| p.pts.iter().any(|q| q.x == 0.5 && q.y == 0.0)));
    }

    #[test]
    fn the_piping_civil_and_plant_sets_are_built_in_named_once_and_draw_inside_their_boxes() {
        let sets = [piping_icons(), civil_icons(), plant_icons(), furniture_icons()];
        assert_eq!(sets.iter().map(|s| s.items.len()).collect::<Vec<_>>(), [10, 14, 8, 12]);
        let built_in: Vec<String> = crate::stencils::built_in_sets().iter().map(|s| s.name.clone()).collect();
        for set in &sets {
            assert!(set.bundled && built_in.contains(&set.name), "{}", set.name);
            let names: std::collections::HashSet<&str> = set.items.iter().map(|i| i.name.as_str()).collect();
            assert_eq!(names.len(), set.items.len(), "{}", set.name);
            for it in &set.items {
                let s = &it.shape;
                assert!(!s.paths.is_empty() && s.size.x >= 8.0 && s.size.y >= 8.0, "{}", it.name);
                for p in &s.paths {
                    assert!(p.pts.len() >= 2 && p.pts.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.x.abs() <= 0.62 && q.y.abs() <= 0.62), "{}: a point outside its box", it.name);
                }
                for p in s.paths.iter().filter(|p| p.closed && p.fill) {
                    let pts: Vec<_> = p.pts.iter().map(|q| pos2(q.x * s.size.x, q.y * s.size.y)).collect();
                    assert!(!crate::render::triangulate(&pts).is_empty(), "{} has a path that can't be filled", it.name);
                }
            }
        }
        for want in ["Elbow 90", "Reducer", "Flange", "Orifice plate"] {
            assert!(sets[0].items.iter().any(|i| i.name == want), "{want}");
        }
        for want in ["Steel I-beam", "Concrete wall", "Manhole", "North arrow"] {
            assert!(sets[1].items.iter().any(|i| i.name == want), "{want}");
        }
        // Pipe fittings have their leads on the left and right side points, so a line can join them.
        let reducer = sets[0].items.iter().find(|i| i.name == "Reducer").unwrap();
        assert!(reducer.shape.paths.iter().any(|p| p.pts.iter().any(|q| q.x == -0.5 && q.y == 0.0)));
        // They survive every save, like the others.
        let mut doc = Document::blank();
        for (k, it) in sets.iter().flat_map(|s| s.items.iter()).enumerate() {
            let mut s = it.shape.clone();
            s.id = k as u64 + 1;
            s.center = pos2(100.0 + (k % 10) as f32 * 110.0, 120.0 + (k / 10) as f32 * 110.0);
            doc.pages[0].shapes.push(s);
        }
        let v = std::env::temp_dir().join("ds_engineering2.vsdx");
        crate::vsdx_write::write(&doc, &v).unwrap();
        assert_eq!(crate::vsdx_check::validate(&v), Vec::<String>::new());
        assert!(crate::export::render_page(&doc.pages[0], &Default::default(), 1.0).is_ok());
    }

    #[test]
    #[ignore = "writes a picture to the temporary folder"]
    fn preview_the_new_engineering_sets() {
        let mut doc = Document::blank();
        for (k, it) in [piping_icons(), civil_icons(), plant_icons()].iter().flat_map(|s| s.items.iter()).enumerate() {
            let mut s = it.shape.clone();
            s.id = k as u64 + 1;
            s.size *= 1.4;
            s.center = pos2(90.0 + (k % 8) as f32 * 120.0, 100.0 + (k / 8) as f32 * 130.0);
            doc.pages[0].shapes.push(s);
        }
        let img = crate::export::render_page(&doc.pages[0], &Default::default(), 1.0).unwrap();
        img.save(std::env::temp_dir().join("dpp_eng_preview.png")).unwrap();
    }

    #[test]
    fn walls_doors_and_windows_say_what_they_are() {
        let plan = floor_plan_icons();
        let get = |n: &str| plan.items.iter().find(|i| i.name == n).unwrap().shape.clone();
        assert!(get("Wall").data.iter().any(|d| d.label == "Type" && d.value == "Wall"));
        for n in ["Door", "Double door", "Window", "Sliding door"] {
            assert!(get(n).data.iter().any(|d| d.label == OPENING), "{n}");
        }
        assert!(get("Room").data.iter().any(|d| d.label == "Room"));
    }

    #[test]
    fn the_sets_are_built_in_and_survive_every_save() {
        let names: Vec<String> = crate::stencils::built_in_sets().iter().map(|s| s.name.clone()).collect();
        for want in ["Electrical", "Process & Instrumentation", "HVAC", "Floor Plan Parts"] {
            assert!(names.iter().any(|n| n == want), "{want}");
        }
        let mut doc = Document::blank();
        for (k, it) in all().into_iter().flat_map(|s| s.items).enumerate() {
            let mut s = it.shape.clone();
            s.id = k as u64 + 1;
            s.center = pos2(100.0 + (k % 10) as f32 * 110.0, 120.0 + (k / 10) as f32 * 110.0);
            doc.pages[0].shapes.push(s);
        }
        assert!(crate::export::render_page(&doc.pages[0], &Default::default(), 1.0).is_ok());
        assert!(crate::pdf::write(&doc, &std::env::temp_dir().join("ds_engineering.pdf")).is_ok());
        let v = std::env::temp_dir().join("ds_engineering.vsdx");
        crate::vsdx_write::write(&doc, &v).unwrap();
        assert_eq!(crate::vsdx_check::validate(&v), Vec::<String>::new());
        assert_eq!(crate::vsdx_read::read(&v).unwrap().doc.pages[0].shapes.len(), doc.pages[0].shapes.len());
        let d = std::env::temp_dir().join("ds_engineering.drawio");
        crate::drawio_write::write(&doc, &d).unwrap();
        assert_eq!(crate::drawio_check::validate(&d), Vec::<String>::new());
    }

    #[test]
    fn the_extra_cloud_icons_are_all_there_and_draw_inside_their_boxes() {
        let cloud = cloud_icons();
        assert_eq!(cloud.items.len(), 36);
        for want in ["Load balancer", "Auto scaling", "Secret store", "Data warehouse", "Machine learning", "IoT hub", "Backup", "Data stream"] {
            assert!(cloud.items.iter().any(|i| i.name == want), "{want}");
        }
        let names: std::collections::HashSet<&str> = cloud.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names.len(), cloud.items.len());
        for it in &cloud.items {
            for p in &it.shape.paths {
                assert!(p.pts.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.x.abs() <= 0.62 && q.y.abs() <= 0.62), "{}: a point outside its box", it.name);
            }
            for p in it.shape.paths.iter().filter(|p| p.closed && p.fill) {
                let pts: Vec<_> = p.pts.iter().map(|q| pos2(q.x * it.shape.size.x, q.y * it.shape.size.y)).collect();
                assert!(!crate::render::triangulate(&pts).is_empty(), "{}", it.name);
            }
        }
    }
}
