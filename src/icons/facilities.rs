// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Built-in picture sets for the physical side: power and facilities, offices, data centers, cabling and telecom.

use super::*;

fn bolt(cx: f32, cy: f32, s: f32) -> Vec<Pt> {
    [(0.06, -0.5), (-0.22, 0.06), (-0.02, 0.06), (-0.08, 0.5), (0.22, -0.08), (0.02, -0.08), (0.14, -0.5)].iter().map(|p| (cx + p.0 * s, cy + p.1 * s)).collect()
}

fn ups() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.38, -0.42, 0.38, 0.42, 0.05)), tint(&rect(-0.3, -0.34, 0.3, -0.08), WHITE), tint(&bolt(0.0, -0.21, 0.22), AMBER)];
    for k in 0..4 {
        parts.push(tint(&rect(-0.28 + k as f32 * 0.15, 0.04, -0.2 + k as f32 * 0.15, 0.16), LIGHT));
    }
    parts.push(tint(&rect(-0.28, 0.26, 0.28, 0.32), LIGHT));
    item("UPS", (56.0, 64.0), parts)
}

fn battery() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.22, 0.36, 0.22, 0.04)), body(&rect(0.36, -0.1, 0.46, 0.1))];
    for k in 0..3 {
        parts.push(tint(&rect(-0.38 + k as f32 * 0.24, -0.14, -0.22 + k as f32 * 0.24, 0.14), if k < 2 { AMBER } else { LIGHT }));
    }
    item("Battery", (64.0, 40.0), parts)
}

fn generator() -> StencilItem {
    item("Generator", (72.0, 56.0), vec![
        body(&rrect(-0.46, -0.3, 0.46, 0.26, 0.05)),
        tint(&circle(-0.14, -0.02, 0.2), WHITE),
        tint(&bolt(-0.14, -0.02, 0.28), AMBER),
        tint(&rect(0.14, -0.2, 0.38, 0.16), LIGHT),
        body(&rect(-0.4, 0.26, -0.28, 0.4)),
        body(&rect(0.28, 0.26, 0.4, 0.4)),
    ])
}

fn pdu() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.16, 0.46, 0.16, 0.05))];
    for k in 0..6 {
        let x = -0.38 + k as f32 * 0.15;
        parts.push(tint(&rect(x, -0.08, x + 0.1, 0.08), WHITE));
    }
    item("PDU", (80.0, 32.0), parts)
}

fn outlet() -> StencilItem {
    item("Power outlet", (48.0, 56.0), vec![
        body(&rrect(-0.32, -0.4, 0.32, 0.4, 0.07)),
        tint(&circle(0.0, 0.0, 0.22), WHITE),
        body(&rect(-0.1, -0.14, -0.05, -0.02)),
        body(&rect(0.05, -0.14, 0.1, -0.02)),
        body(&circle(0.0, 0.1, 0.03)),
    ])
}

fn cooling() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.44, -0.38, 0.44, 0.38, 0.05)), tint(&circle(-0.02, -0.04, 0.26), WHITE)];
    for a in [0.0f32, 90.0, 180.0, 270.0] {
        let r = a.to_radians();
        parts.push(stroke_main(&[(-0.02, -0.04), (-0.02 + 0.2 * r.cos(), -0.04 + 0.2 * r.sin())], 4.0));
    }
    parts.push(tint(&rect(-0.36, 0.26, 0.36, 0.3), LIGHT));
    item("Cooling unit", (64.0, 60.0), parts)
}

fn power_source() -> StencilItem {
    item("Power", (56.0, 56.0), vec![body(&circle(0.0, 0.0, 0.42)), tint(&bolt(0.0, 0.0, 0.62), AMBER)])
}

fn extinguisher() -> StencilItem {
    item("Fire extinguisher", (40.0, 68.0), vec![
        body(&rrect(-0.2, -0.16, 0.2, 0.46, 0.1)),
        body(&rect(-0.07, -0.3, 0.07, -0.14)),
        body(&rect(-0.14, -0.38, 0.14, -0.3)),
        stroke_main(&[(0.14, -0.34), (0.3, -0.18), (0.3, 0.0)], 3.0),
        tint(&rect(-0.2, 0.02, 0.2, 0.2), WHITE),
    ])
}

/// The "Power & Facilities" stencil: what a network room depends on besides the network.
pub fn power_icons() -> CustomStencil {
    CustomStencil { name: "Power & Facilities".into(), items: vec![ups(), battery(), generator(), pdu(), outlet(), cooling(), power_source(), extinguisher()], bundled: true }
}

fn desk() -> StencilItem {
    item("Desk", (80.0, 56.0), vec![
        body(&rrect(-0.46, -0.2, 0.46, -0.1, 0.02)),
        body(&rect(-0.4, -0.1, -0.34, 0.4)),
        body(&rect(0.34, -0.1, 0.4, 0.4)),
        tint(&rect(0.1, -0.08, 0.34, 0.3), LIGHT),
        tint(&rect(0.15, 0.0, 0.29, 0.04), WHITE),
        tint(&rect(0.15, 0.12, 0.29, 0.16), WHITE),
    ])
}

fn chair() -> StencilItem {
    item("Chair", (48.0, 64.0), vec![
        body(&rrect(-0.24, -0.44, 0.24, 0.0, 0.08)),
        body(&rrect(-0.3, 0.04, 0.3, 0.16, 0.05)),
        body(&rect(-0.03, 0.16, 0.03, 0.34)),
        stroke_main(&[(-0.3, 0.42), (0.0, 0.34), (0.3, 0.42)], 3.5),
    ])
}

fn meeting_table() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.3, -0.16, 0.3, 0.16, 0.12))];
    for k in 0..3 {
        let x = -0.18 + k as f32 * 0.18;
        parts.push(tint(&circle(x, -0.3, 0.07), LIGHT));
        parts.push(tint(&circle(x, 0.3, 0.07), LIGHT));
    }
    parts.push(tint(&circle(-0.42, 0.0, 0.07), LIGHT));
    parts.push(tint(&circle(0.42, 0.0, 0.07), LIGHT));
    item("Meeting table", (84.0, 60.0), parts)
}

fn door() -> StencilItem {
    item("Door", (56.0, 56.0), vec![
        body(&rect(-0.46, 0.34, 0.5, 0.4)),
        body(&rect(-0.46, -0.4, -0.4, 0.4)),
        stroke_main(&arc(-0.4, 0.37, 0.8, 0.77, -90.0, 0.0), 2.0),
    ])
}

fn window() -> StencilItem {
    item("Window", (64.0, 56.0), vec![
        body(&rrect(-0.42, -0.4, 0.42, 0.4, 0.03)),
        tint(&rect(-0.34, -0.32, -0.02, 0.32), WHITE),
        tint(&rect(0.02, -0.32, 0.34, 0.32), WHITE),
        tint(&rect(-0.5, 0.4, 0.5, 0.46), LIGHT),
    ])
}

fn cubicle() -> StencilItem {
    item("Cubicle", (72.0, 64.0), vec![
        body(&[(-0.44, -0.4), (0.44, -0.4), (0.44, -0.32), (-0.36, -0.32), (-0.36, 0.4), (-0.44, 0.4)]),
        body(&[(0.36, -0.32), (0.44, -0.32), (0.44, 0.1), (0.36, 0.1)]),
        tint(&rect(-0.3, -0.26, 0.3, -0.04), LIGHT),
        tint(&rrect(-0.1, 0.1, 0.1, 0.3, 0.1), LIGHT),
    ])
}

fn whiteboard() -> StencilItem {
    item("Whiteboard", (72.0, 56.0), vec![
        body(&rrect(-0.46, -0.34, 0.46, 0.3, 0.03)),
        tint(&rect(-0.4, -0.28, 0.4, 0.24), WHITE),
        stroke(&[(-0.3, -0.14), (-0.1, -0.04), (0.04, -0.16), (0.3, -0.06)], Color32::from_rgb(0x2F, 0x6F, 0xB5), 2.0),
        stroke(&[(-0.3, 0.1), (0.1, 0.1)], Color32::from_rgb(0xD3, 0x2F, 0x2F), 2.0),
        body(&rect(-0.16, 0.3, 0.16, 0.36)),
    ])
}

fn badge_reader() -> StencilItem {
    item("Badge reader", (40.0, 60.0), vec![
        body(&rrect(-0.26, -0.44, 0.26, 0.44, 0.06)),
        tint(&circle(0.0, -0.26, 0.04), AMBER),
        stroke(&arc(0.0, -0.02, 0.08, 0.08, 200.0, 340.0), WHITE, 2.0),
        stroke(&arc(0.0, -0.02, 0.15, 0.15, 200.0, 340.0), WHITE, 2.0),
        stroke(&arc(0.0, -0.02, 0.22, 0.22, 200.0, 340.0), WHITE, 2.0),
        tint(&rect(-0.16, 0.2, 0.16, 0.34), LIGHT),
    ])
}

/// The "Office & Floor Plan" stencil: furniture, doors and windows for room and floor layouts.
pub fn office_icons() -> CustomStencil {
    CustomStencil { name: "Office & Floor Plan".into(), items: vec![desk(), chair(), meeting_table(), cubicle(), whiteboard(), door(), window(), badge_reader()], bundled: true }
}

fn patch_panel() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.3, 0.46, 0.3, 0.04))];
    for k in 0..12 {
        let x = -0.4 + k as f32 * 0.0675;
        parts.push(tint(&rect(x, -0.12, x + 0.045, 0.12), WHITE));
    }
    parts.push(tint(&rect(-0.4, 0.18, 0.4, 0.22), LIGHT));
    let ports: Vec<(f32, f32, String)> = (0..12).map(|k| (-0.4 + k as f32 * 0.0675 + 0.0225, 0.0, format!("Port {}", k + 1))).collect();
    with_ports(item("Patch panel", (96.0, 32.0), parts), &ports)
}

fn wall_jack() -> StencilItem {
    with_ports(
        item("Wall plate, 1 port", (48.0, 56.0), vec![
            body(&rrect(-0.34, -0.42, 0.34, 0.42, 0.07)),
            tint(&rrect(-0.2, -0.14, 0.2, 0.22, 0.04), WHITE),
            tint(&rect(-0.12, -0.04, 0.12, 0.1), DARKER),
            tint(&circle(0.0, -0.3, 0.035), LIGHT),
            tint(&circle(0.0, 0.33, 0.035), LIGHT),
        ]),
        &[(0.0, 0.04, "Port 1".to_string())],
    )
}

/// A wall faceplate with sockets at the given centers; each socket is a named connection point.
fn wall_plate(name: &str, size: (f32, f32), sockets: &[(f32, f32)], half: (f32, f32)) -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.44, 0.46, 0.44, 0.07))];
    for (x, y) in sockets {
        parts.push(tint(&rrect(x - half.0, y - half.1, x + half.0, y + half.1, 0.04), WHITE));
        parts.push(tint(&rect(x - half.0 * 0.6, y - half.1 * 0.35, x + half.0 * 0.6, y + half.1 * 0.55), DARKER));
    }
    parts.push(tint(&circle(0.0, -0.36, 0.03), LIGHT));
    parts.push(tint(&circle(0.0, 0.36, 0.03), LIGHT));
    let ports: Vec<(f32, f32, String)> = sockets.iter().enumerate().map(|(i, (x, y))| (*x, *y, format!("Port {}", i + 1))).collect();
    with_ports(item(name, size, parts), &ports)
}

fn wall_plate_2() -> StencilItem {
    wall_plate("Wall plate, 2 ports", (72.0, 48.0), &[(-0.22, 0.0), (0.22, 0.0)], (0.17, 0.22))
}

fn wall_plate_4() -> StencilItem {
    wall_plate("Wall plate, 4 ports", (64.0, 64.0), &[(-0.21, -0.17), (0.21, -0.17), (-0.21, 0.17), (0.21, 0.17)], (0.16, 0.14))
}

fn cable_tray() -> StencilItem {
    let mut parts = vec![body(&rect(-0.48, -0.3, 0.48, -0.22)), body(&rect(-0.48, 0.22, 0.48, 0.3))];
    for k in 0..9 {
        let x = -0.42 + k as f32 * 0.105;
        parts.push(body(&rect(x, -0.22, x + 0.035, 0.22)));
    }
    item("Cable tray", (96.0, 40.0), parts)
}

fn fiber_spool() -> StencilItem {
    item("Fiber spool", (56.0, 56.0), vec![
        body(&circle(0.0, 0.0, 0.44)),
        tint(&circle(0.0, 0.0, 0.34), LIGHT),
        tint(&circle(0.0, 0.0, 0.25), AMBER),
        tint(&circle(0.0, 0.0, 0.16), LIGHT),
        body(&circle(0.0, 0.0, 0.08)),
        stroke(&[(0.25, 0.0), (0.46, 0.2)], AMBER, 2.5),
    ])
}

fn media_converter() -> StencilItem {
    item("Media converter", (72.0, 36.0), vec![
        body(&rrect(-0.46, -0.36, 0.46, 0.36, 0.06)),
        tint(&rect(-0.4, -0.16, -0.2, 0.16), WHITE),
        tint(&rect(0.2, -0.16, 0.4, 0.16), WHITE),
        tint(&circle(-0.06, -0.12, 0.04), AMBER),
        tint(&circle(0.06, -0.12, 0.04), AMBER),
        tint(&rect(-0.12, 0.08, 0.12, 0.14), LIGHT),
    ])
}

fn transceiver() -> StencilItem {
    item("SFP transceiver", (72.0, 32.0), vec![
        body(&rrect(-0.4, -0.3, 0.3, 0.3, 0.05)),
        tint(&rect(0.3, -0.2, 0.46, 0.2), LIGHT),
        tint(&rect(-0.3, -0.16, -0.1, 0.16), WHITE),
        tint(&rect(-0.4, -0.06, -0.3, 0.06), AMBER),
        stroke(&[(0.0, -0.2), (0.0, 0.2)], WHITE, 1.5),
        stroke(&[(0.1, -0.2), (0.1, 0.2)], WHITE, 1.5),
    ])
}

fn splice_enclosure() -> StencilItem {
    item("Splice enclosure", (76.0, 44.0), vec![
        stroke_main(&[(-0.5, -0.1), (-0.32, -0.1)], 3.0),
        stroke_main(&[(-0.5, 0.1), (-0.32, 0.1)], 3.0),
        stroke_main(&[(0.32, 0.0), (0.5, 0.0)], 3.0),
        body(&ellipse(0.0, 0.0, 0.34, 0.36)),
        tint(&ellipse(0.0, 0.0, 0.26, 0.26), LIGHT),
        stroke(&[(-0.18, -0.1), (0.0, 0.0), (-0.18, 0.1)], AMBER, 2.5),
        stroke(&[(0.0, 0.0), (0.18, 0.0)], AMBER, 2.5),
    ])
}

fn dish() -> StencilItem {
    item("Dish antenna", (60.0, 60.0), vec![
        body(&{
            let mut v = arc(0.0, -0.1, 0.4, 0.4, 20.0, 160.0);
            v.push((-0.3, 0.12));
            v
        }),
        stroke_main(&[(0.0, 0.12), (0.0, 0.42)], 4.0),
        stroke_main(&[(-0.16, 0.42), (0.16, 0.42)], 4.0),
        stroke_main(&[(0.0, 0.12), (0.18, -0.2)], 2.5),
        tint(&circle(0.2, -0.24, 0.05), AMBER),
        stroke(&arc(0.2, -0.24, 0.12, 0.12, -70.0, 20.0), AMBER, 2.0),
    ])
}

fn modem() -> StencilItem {
    let mut parts = vec![
        body(&rrect(-0.44, -0.06, 0.44, 0.36, 0.06)),
        stroke_main(&[(-0.3, -0.06), (-0.34, -0.4)], 3.0),
        stroke_main(&[(0.3, -0.06), (0.34, -0.4)], 3.0),
    ];
    for k in 0..4 {
        parts.push(tint(&circle(-0.24 + k as f32 * 0.14, 0.14, 0.035), if k < 3 { AMBER } else { LIGHT }));
    }
    parts.push(tint(&rect(0.2, 0.08, 0.38, 0.2), WHITE));
    item("Modem", (64.0, 48.0), parts)
}

fn cable_tag() -> StencilItem {
    item("Cable label", (60.0, 36.0), vec![
        body(&[(-0.2, -0.34), (0.46, -0.34), (0.46, 0.34), (-0.2, 0.34), (-0.46, 0.0)]),
        tint(&circle(-0.22, 0.0, 0.06), WHITE),
        tint(&rect(-0.08, -0.14, 0.36, -0.08), WHITE),
        tint(&rect(-0.08, 0.04, 0.28, 0.1), LIGHT),
    ])
}

/// The "Cabling & Telecom" stencil: the physical side of a network and the links between sites.
pub fn cabling_icons() -> CustomStencil {
    CustomStencil { name: "Cabling & Telecom".into(), items: vec![patch_panel(), wall_jack(), wall_plate_2(), wall_plate_4(), cable_tray(), fiber_spool(), splice_enclosure(), media_converter(), transceiver(), cable_tag(), modem(), dish()], bundled: true }
}

fn kvm() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.2, 0.46, 0.2, 0.04)), tint(&rect(-0.4, -0.12, -0.14, 0.12), WHITE)];
    for k in 0..4 {
        parts.push(tint(&rect(-0.06 + k as f32 * 0.12, -0.12, 0.02 + k as f32 * 0.12, -0.04), LIGHT));
        parts.push(tint(&rect(-0.06 + k as f32 * 0.12, 0.02, 0.02 + k as f32 * 0.12, 0.1), LIGHT));
    }
    parts.push(tint(&circle(0.4, 0.0, 0.0), AMBER));
    item("KVM switch", (88.0, 32.0), parts)
}

fn tape_library() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.4, -0.42, 0.4, 0.42, 0.04)), tint(&rect(-0.3, -0.34, 0.3, 0.2), WHITE)];
    for r in 0..3 {
        for c in 0..3 {
            let (x, y) = (-0.26 + c as f32 * 0.19, -0.3 + r as f32 * 0.17);
            parts.push(tint(&rect(x, y, x + 0.15, y + 0.12), LIGHT));
            parts.push(tint(&rect(x + 0.03, y + 0.03, x + 0.12, y + 0.06), DARKER));
        }
    }
    parts.push(tint(&rect(-0.3, 0.28, 0.1, 0.34), LIGHT));
    parts.push(tint(&circle(0.26, 0.31, 0.03), AMBER));
    item("Tape library", (60.0, 64.0), parts)
}

fn blade_chassis() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.34, 0.46, 0.34, 0.04))];
    for k in 0..8 {
        let x = -0.4 + k as f32 * 0.1;
        parts.push(tint(&rect(x, -0.26, x + 0.07, 0.2), WHITE));
        parts.push(tint(&circle(x + 0.035, 0.26, 0.02), AMBER));
    }
    item("Blade chassis", (84.0, 56.0), parts)
}

fn console_server() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.22, 0.46, 0.22, 0.04))];
    for k in 0..8 {
        let x = -0.4 + k as f32 * 0.08;
        parts.push(tint(&rect(x, -0.12, x + 0.055, 0.06), WHITE));
    }
    parts.push(tint(&rect(0.28, -0.12, 0.4, 0.06), LIGHT));
    parts.push(tint(&rect(-0.4, 0.12, 0.0, 0.16), LIGHT));
    item("Console server", (88.0, 32.0), parts)
}

fn rack_cabinet() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.34, -0.46, 0.34, 0.46, 0.03)), tint(&rect(-0.26, -0.38, 0.26, 0.38), WHITE)];
    for k in 0..5 {
        let y = -0.34 + k as f32 * 0.15;
        parts.push(body(&rect(-0.22, y, 0.22, y + 0.11)));
        parts.push(tint(&circle(-0.16, y + 0.055, 0.02), AMBER));
    }
    item("Rack cabinet", (48.0, 68.0), parts)
}

fn hypervisor_host() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.44, 0.04, 0.44, 0.4, 0.04)), tint(&circle(-0.32, 0.22, 0.03), AMBER), tint(&rect(-0.2, 0.18, 0.3, 0.26), WHITE)];
    parts.extend(cube_faces(-0.2, -0.22, 0.17));
    parts.extend(cube_faces(0.2, -0.22, 0.17));
    item("Hypervisor host", (68.0, 60.0), parts)
}

fn virtual_switch() -> StencilItem {
    // A switch with the virtual machines' connections hanging from it (a vSwitch on a hypervisor).
    let mut parts = vec![body(&rrect(-0.46, -0.4, 0.46, -0.04, 0.05)), stroke(&[(-0.3, -0.26), (0.3, -0.26)], WHITE, 3.0), stroke(&[(0.2, -0.34), (0.3, -0.26), (0.2, -0.18)], WHITE, 3.0), stroke(&[(-0.2, -0.34), (-0.3, -0.26), (-0.2, -0.18)], WHITE, 3.0)];
    for x in [-0.3f32, 0.0, 0.3] {
        parts.push(stroke_main(&[(x, -0.04), (x, 0.22)], 2.5));
        parts.push(body(&rrect(x - 0.1, 0.22, x + 0.1, 0.42, 0.03)));
        parts.push(tint(&rect(x - 0.06, 0.27, x + 0.06, 0.34), WHITE));
    }
    item("Virtual switch", (76.0, 60.0), parts)
}

fn port_group() -> StencilItem {
    // A box around the ports that share a VLAN and settings on a virtual switch.
    let mut parts = vec![stroke_main(&{
        let mut v = rrect(-0.46, -0.34, 0.46, 0.34, 0.08);
        v.push(v[0]);
        v
    }, 3.0), tint(&rect(-0.46, -0.34, 0.46, -0.14), LIGHT)];
    for x in [-0.28f32, 0.0, 0.28] {
        parts.push(body(&circle(x, 0.1, 0.09)));
    }
    parts.push(tint(&rect(-0.3, -0.27, 0.1, -0.2), WHITE));
    item("Port group", (72.0, 52.0), parts)
}

fn virtual_nic() -> StencilItem {
    // A network card with a lead, for the connection between a virtual machine and a virtual switch.
    let mut parts = vec![body(&rrect(-0.3, -0.2, 0.3, 0.2, 0.04)), tint(&rect(-0.2, -0.1, 0.2, 0.1), WHITE), tint(&rect(-0.12, -0.02, -0.04, 0.1), LIGHT), tint(&rect(0.04, -0.02, 0.12, 0.1), LIGHT)];
    parts.push(stroke_main(&[(0.3, 0.0), (0.46, 0.0)], 3.0));
    item("Virtual NIC", (56.0, 40.0), parts)
}

/// The "Data Center" stencil.
pub fn datacenter_icons() -> CustomStencil {
    CustomStencil { name: "Data Center".into(), items: vec![rack_cabinet(), blade_chassis(), hypervisor_host(), virtual_switch(), port_group(), virtual_nic(), tape_library(), kvm(), console_server()], bundled: true }
}

#[cfg(test)]
mod datacenter_tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn the_data_center_set_has_the_virtual_switch_port_group_and_virtual_nic_drawn_inside_their_boxes() {
        let set = datacenter_icons();
        for want in ["Hypervisor host", "Virtual switch", "Port group", "Virtual NIC"] {
            assert!(set.items.iter().any(|i| i.name == want), "{want}");
        }
        let names: std::collections::HashSet<&str> = set.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names.len(), set.items.len(), "names are unique");
        for it in &set.items {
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
