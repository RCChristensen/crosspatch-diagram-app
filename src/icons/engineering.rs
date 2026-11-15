//! Built-in shape sets for engineering drawings: **Electrical** (resistor, capacitor, inductor, sources, ground,
//! switch, lamp, diode, LED, fuse, transformer, meters, motor), **Process & Instrumentation** (valves, pumps,
//! tanks, heat exchanger, instrument bubble, filter), **HVAC** (fan, air handler, damper, VAV box, diffuser, coils,
//! chiller, boiler, cooling tower, ducts) and **Floor Plan Parts** (wall, doors, windows, column, stairs, lift,
//! room). They are drawn here as simple line symbols in the shape's own line colour; wire them up with lines
//! (the left and right side points are where the leads end). Doors and windows carry an "Opening" data field, and
//! Wall carries "Type = Wall": that is how a door or window dropped near a wall snaps into it.

use super::*;

const INK: Color32 = Color32::from_rgb(0x26, 0x32, 0x38);
const PALE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const WALL: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x4A);

/// A symbol: line work in the shape's own line colour, a label below (or inside when `inside`).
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

/// A filled shape in the line colour.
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
        let names: Vec<String> = crate::stencils::bundled().iter().map(|s| s.name.clone()).collect();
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
