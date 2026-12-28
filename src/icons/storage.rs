// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Built-in picture sets for storage networks and individual hosts: "SAN & Storage" (arrays, disk shelves, NAS, Fibre Channel switches, HBAs, volumes) and
//! "Hosts & Servers" (rack, tower, blade, virtual and container hosts, and servers by the job they do).

use super::*;

/// Drive bays: `n` small slots in a row between `x0` and `x1`, from `y0` to `y1`.
fn bays(x0: f32, x1: f32, y0: f32, y1: f32, n: usize, c: Color32) -> Vec<GeomPath> {
    let step = (x1 - x0) / n as f32;
    (0..n).map(|k| tint(&rect(x0 + k as f32 * step + step * 0.12, y0, x0 + (k + 1) as f32 * step - step * 0.12, y1), c)).collect()
}

/// A row of small square ports.
fn port_row(x0: f32, x1: f32, y: f32, h: f32, n: usize) -> Vec<GeomPath> {
    bays(x0, x1, y, y + h, n, WHITE)
}

fn cylinder(cx: f32, cy: f32, rx: f32, h: f32, ry: f32, c: Color32) -> Vec<GeomPath> {
    vec![
        tint(&rect(cx - rx, cy - h / 2.0, cx + rx, cy + h / 2.0), c),
        tint(&ellipse(cx, cy + h / 2.0, rx, ry), c),
        tint(&ellipse(cx, cy - h / 2.0, rx, ry), LIGHT),
    ]
}

fn san_array() -> StencilItem {
    // A controller on top and three shelves of drives under it.
    let mut parts = vec![body(&rrect(-0.46, -0.44, 0.46, 0.44, 0.04)), tint(&rect(-0.38, -0.36, 0.38, -0.2), LIGHT), tint(&circle(-0.28, -0.28, 0.035), AMBER), tint(&circle(-0.16, -0.28, 0.035), AMBER)];
    parts.extend(port_row(0.0, 0.34, -0.32, 0.08, 4));
    for y in [-0.1f32, 0.08, 0.26] {
        parts.push(tint(&rect(-0.38, y, 0.38, y + 0.14), WHITE));
        parts.extend(bays(-0.34, 0.2, y + 0.025, y + 0.115, 6, LIGHT));
        parts.push(tint(&circle(0.3, y + 0.07, 0.025), AMBER));
    }
    item("SAN array", (72.0, 64.0), parts)
}

fn disk_shelf() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.34, 0.46, 0.34, 0.04)), tint(&rect(-0.4, -0.24, 0.4, 0.24), WHITE)];
    parts.extend(bays(-0.4, 0.4, -0.18, 0.18, 12, LIGHT));
    item("Disk shelf", (72.0, 36.0), parts)
}

fn nas() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.36, -0.44, 0.36, 0.44, 0.05))];
    for k in 0..4 {
        let y = -0.36 + k as f32 * 0.17;
        parts.push(tint(&rect(-0.28, y, 0.2, y + 0.13), WHITE));
        parts.push(tint(&rect(-0.24, y + 0.045, 0.1, y + 0.085), LIGHT));
        parts.push(tint(&circle(0.27, y + 0.065, 0.03), AMBER));
    }
    item("NAS", (52.0, 64.0), parts)
}

fn fc_switch() -> StencilItem {
    // A flat switch with two rows of ports, drawn with square (optic) ports.
    let mut parts = vec![body(&rrect(-0.46, -0.32, 0.46, 0.32, 0.03)), tint(&circle(-0.39, 0.0, 0.03), AMBER)];
    parts.extend(port_row(-0.3, 0.4, -0.2, 0.15, 12));
    parts.extend(port_row(-0.3, 0.4, 0.05, 0.15, 12));
    item("Fibre Channel switch", (76.0, 40.0), parts)
}

fn fc_director() -> StencilItem {
    // A chassis with a blade in each slot, each blade with its own ports.
    let mut parts = vec![body(&rrect(-0.42, -0.46, 0.42, 0.46, 0.04))];
    for k in 0..5 {
        let y = -0.38 + k as f32 * 0.155;
        parts.push(tint(&rect(-0.34, y, 0.34, y + 0.12), WHITE));
        parts.extend(port_row(-0.28, 0.12, y + 0.03, 0.06, 8).into_iter().map(|p| GeomPath { fill_color: Some(LIGHT), ..p }));
        parts.push(tint(&circle(0.26, y + 0.06, 0.025), AMBER));
    }
    item("Fibre Channel director", (60.0, 72.0), parts)
}

fn san_fabric() -> StencilItem {
    // The meshed switches of a fabric, in a rounded cloud-like body.
    let nodes = [(-0.24f32, -0.12f32), (0.24, -0.12), (-0.24, 0.14), (0.24, 0.14)];
    let mut parts = vec![body(&ellipse(0.0, 0.0, 0.46, 0.36))];
    for a in 0..nodes.len() {
        for b in a + 1..nodes.len() {
            parts.push(stroke(&[nodes[a], nodes[b]], WHITE, 1.5));
        }
    }
    for n in nodes {
        parts.push(tint(&circle(n.0, n.1, 0.06), WHITE));
    }
    item("SAN fabric", (88.0, 60.0), parts)
}

fn storage_controller() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.44, -0.34, 0.44, 0.34, 0.04)), tint(&rect(-0.36, -0.24, 0.1, 0.24), WHITE), tint(&rect(-0.3, -0.16, 0.04, -0.08), LIGHT), tint(&rect(-0.3, 0.0, 0.04, 0.08), LIGHT)];
    parts.extend(port_row(0.18, 0.38, -0.2, 0.1, 2));
    parts.extend(port_row(0.18, 0.38, 0.0, 0.1, 2));
    parts.push(tint(&circle(0.28, 0.2, 0.03), AMBER));
    item("Storage controller", (64.0, 44.0), parts)
}

fn hba() -> StencilItem {
    // An adapter card: a bracket with two optic ports, a chip, and the edge connector.
    let mut parts = vec![body(&rrect(-0.4, -0.22, 0.46, 0.2, 0.03)), tint(&rect(-0.48, -0.3, -0.38, 0.28), LIGHT), tint(&rect(-0.47, -0.2, -0.39, -0.1), AMBER), tint(&rect(-0.47, 0.0, -0.39, 0.1), AMBER), tint(&rect(-0.12, -0.1, 0.16, 0.1), WHITE)];
    parts.extend(bays(-0.2, 0.44, 0.2, 0.3, 10, LIGHT));
    item("HBA", (68.0, 40.0), parts)
}

fn iscsi_target() -> StencilItem {
    // A disk cylinder with a plug arrow going in.
    let parts = vec![
        body(&rect(-0.22, -0.3, 0.38, 0.3)),
        body(&ellipse(0.08, 0.3, 0.3, 0.1)),
        body(&ellipse(0.08, -0.3, 0.3, 0.1)),
        stroke(&arc(0.08, -0.3, 0.3, 0.1, 0.0, 180.0), WHITE, 1.5),
        stroke(&arc(0.08, -0.08, 0.3, 0.1, 0.0, 180.0), WHITE, 1.5),
        stroke(&arc(0.08, 0.14, 0.3, 0.1, 0.0, 180.0), WHITE, 1.5),
        tint(&[(-0.46, -0.1), (-0.24, 0.0), (-0.46, 0.1)], AMBER),
    ];
    item("iSCSI target", (60.0, 64.0), parts)
}

fn lun() -> StencilItem {
    // A volume cut from a pool: three slices, one picked out.
    let mut parts = vec![body(&rect(-0.3, -0.3, 0.3, 0.3)), body(&ellipse(0.0, 0.3, 0.3, 0.11)), body(&ellipse(0.0, -0.3, 0.3, 0.11))];
    parts.push(tint(&rect(-0.3, -0.08, 0.3, 0.14), AMBER));
    parts.push(tint(&ellipse(0.0, 0.14, 0.3, 0.11), AMBER));
    parts.push(tint(&ellipse(0.0, -0.08, 0.3, 0.11), AMBER));
    parts.push(stroke(&arc(0.0, -0.3, 0.3, 0.11, 0.0, 180.0), WHITE, 1.5));
    item("LUN / volume", (52.0, 60.0), parts)
}

fn storage_pool() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.1, 0.46, 0.44, 0.06))];
    for cx in [-0.28f32, 0.0, 0.28] {
        parts.extend(cylinder(cx, 0.1, 0.12, 0.34, 0.05, WHITE));
    }
    parts.push(tint(&rect(-0.46, -0.1, 0.46, -0.02), LIGHT));
    parts.push(tint(&circle(0.38, -0.06, 0.02), AMBER));
    item("Storage pool", (64.0, 56.0), parts)
}

fn object_storage() -> StencilItem {
    // A bucket with objects above it.
    let mut parts = vec![body(&[(-0.34, -0.1), (0.34, -0.1), (0.26, 0.42), (-0.26, 0.42)]), body(&ellipse(0.0, -0.1, 0.34, 0.1)), tint(&ellipse(0.0, -0.1, 0.28, 0.06), WHITE)];
    parts.push(tint(&rect(-0.22, -0.4, -0.08, -0.26), AMBER));
    parts.push(tint(&rect(-0.04, -0.46, 0.1, -0.32), LIGHT));
    parts.push(tint(&rect(0.12, -0.36, 0.26, -0.22), AMBER));
    item("Object storage", (56.0, 60.0), parts)
}

/// The "SAN & Storage" stencil.
pub fn san_icons() -> CustomStencil {
    CustomStencil { name: "SAN & Storage".into(), items: vec![san_array(), disk_shelf(), nas(), fc_switch(), fc_director(), san_fabric(), storage_controller(), hba(), iscsi_target(), lun(), storage_pool(), object_storage()], bundled: true }
}

// ---- Hosts ---------------------------------------------------------------------------------------------------------------------------------------------

fn rack_server_1u() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.4, 0.46, 0.4, 0.04))];
    parts.extend(bays(-0.4, 0.1, -0.24, 0.24, 4, WHITE));
    parts.push(tint(&circle(0.26, 0.0, 0.07), WHITE));
    parts.push(tint(&circle(0.4, 0.0, 0.035), AMBER));
    item("Rack server (1U)", (76.0, 30.0), parts)
}

fn rack_server_2u() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.44, 0.46, 0.44, 0.04))];
    for y in [-0.3f32, 0.02] {
        parts.extend(bays(-0.4, 0.14, y, y + 0.26, 4, WHITE));
    }
    parts.push(tint(&rect(0.22, -0.3, 0.4, 0.28), LIGHT));
    parts.push(tint(&circle(0.31, 0.34, 0.035), AMBER));
    item("Rack server (2U)", (76.0, 46.0), parts)
}

fn tower_server() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.4, -0.46, 0.4, 0.46, 0.07))];
    for k in 0..3 {
        let y = -0.36 + k as f32 * 0.14;
        parts.push(tint(&rect(-0.28, y, 0.28, y + 0.1), WHITE));
    }
    parts.push(tint(&circle(0.0, 0.18, 0.07), AMBER));
    for k in 0..4 {
        parts.push(tint(&rect(-0.26, 0.3 + k as f32 * 0.04, 0.26, 0.32 + k as f32 * 0.04), LIGHT));
    }
    item("Tower server", (44.0, 72.0), parts)
}

fn blade_server() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.32, -0.46, 0.32, 0.46, 0.04)), tint(&rect(-0.22, -0.38, 0.22, -0.2), WHITE), tint(&rect(-0.22, -0.14, 0.22, 0.04), WHITE), tint(&rect(-0.22, 0.1, 0.22, 0.22), LIGHT)];
    parts.push(tint(&rect(-0.1, 0.3, 0.1, 0.4), AMBER));
    item("Blade server", (40.0, 72.0), parts)
}

fn virtual_machine() -> StencilItem {
    // A window (the guest) inside a frame (the host).
    let parts = vec![
        body(&rrect(-0.44, -0.4, 0.44, 0.4, 0.06)),
        tint(&rect(-0.34, -0.3, 0.34, 0.3), WHITE),
        tint(&rect(-0.34, -0.3, 0.34, -0.16), LIGHT),
        tint(&circle(-0.27, -0.23, 0.025), AMBER),
        tint(&circle(-0.19, -0.23, 0.025), WHITE),
        tint(&rect(-0.26, -0.08, 0.12, -0.02), LIGHT),
        tint(&rect(-0.26, 0.04, 0.26, 0.1), LIGHT),
        tint(&rect(-0.26, 0.16, 0.0, 0.22), LIGHT),
    ];
    item("Virtual machine", (60.0, 56.0), parts)
}

fn container_host() -> StencilItem {
    // Boxes stacked on a base, like a ship's containers.
    let mut parts = vec![body(&rect(-0.46, 0.3, 0.46, 0.4))];
    for (x, y, c) in [(-0.4f32, 0.0f32, false), (-0.02, 0.0, true), (-0.21, -0.28, true)] {
        parts.push(body(&rect(x, y, x + 0.36, y + 0.26)));
        for k in 0..4 {
            parts.push(tint(&rect(x + 0.04 + k as f32 * 0.08, y + 0.04, x + 0.06 + k as f32 * 0.08, y + 0.22), if c { AMBER } else { WHITE }));
        }
    }
    item("Container host", (64.0, 60.0), parts)
}

/// The body of a server by role: a rack unit at the bottom, with the room above it for what the role is.
fn role_server(name: &str, above: Vec<GeomPath>) -> StencilItem {
    let mut parts = vec![body(&rrect(-0.4, 0.1, 0.4, 0.42, 0.04))];
    parts.extend(bays(-0.32, 0.1, 0.18, 0.34, 4, WHITE));
    parts.push(tint(&circle(0.26, 0.26, 0.04), AMBER));
    parts.extend(above);
    item(name, (56.0, 64.0), parts)
}

fn web_server() -> StencilItem {
    role_server("Web server", vec![body(&circle(0.0, -0.18, 0.24)), stroke(&ellipse(0.0, -0.18, 0.1, 0.24), WHITE, 1.5), stroke(&[(-0.24, -0.18), (0.24, -0.18)], WHITE, 1.5)])
}

fn database_server() -> StencilItem {
    let mut above = vec![body(&rect(-0.2, -0.3, 0.2, -0.08)), body(&ellipse(0.0, -0.08, 0.2, 0.07)), body(&ellipse(0.0, -0.3, 0.2, 0.07))];
    above.push(stroke(&arc(0.0, -0.3, 0.2, 0.07, 0.0, 180.0), WHITE, 1.5));
    above.push(stroke(&arc(0.0, -0.19, 0.2, 0.07, 0.0, 180.0), WHITE, 1.5));
    role_server("Database server", above)
}

fn file_server() -> StencilItem {
    role_server("File server", vec![body(&[(-0.26, -0.36), (-0.06, -0.36), (0.0, -0.28), (0.26, -0.28), (0.26, 0.0), (-0.26, 0.0)]), tint(&rect(-0.26, -0.22, 0.26, 0.0), AMBER)])
}

fn application_server() -> StencilItem {
    let mut above = Vec::new();
    for (x, y, c) in [(-0.24f32, -0.4f32, false), (0.02, -0.4, true), (-0.24, -0.14, true), (0.02, -0.14, false)] {
        above.push(if c { tint(&rect(x, y, x + 0.22, y + 0.22), AMBER) } else { body(&rect(x, y, x + 0.22, y + 0.22)) });
    }
    role_server("Application server", above)
}

fn jump_host() -> StencilItem {
    // An arrow that goes in and comes out again: the way through to the machines behind.
    role_server("Jump host", vec![tint(&[(-0.34, -0.3), (0.0, -0.3), (0.0, -0.4), (0.3, -0.2), (0.0, 0.0), (0.0, -0.1), (-0.34, -0.1)], AMBER)])
}

fn dns_server() -> StencilItem {
    // Name to address: two boxes with arrows between them.
    role_server("DNS / DHCP server", vec![body(&rect(-0.34, -0.38, -0.1, -0.12)), body(&rect(0.1, -0.38, 0.34, -0.12)), stroke(&[(-0.06, -0.3), (0.06, -0.3)], AMBER, 2.5), stroke(&[(0.06, -0.2), (-0.06, -0.2)], AMBER, 2.5)])
}

fn backup_server() -> StencilItem {
    // A clock face with a turning arrow: copies kept on a schedule.
    role_server("Backup server", vec![body(&circle(0.0, -0.18, 0.24)), tint(&circle(0.0, -0.18, 0.18), WHITE), stroke(&[(0.0, -0.18), (0.0, -0.32)], DARKER, 2.0), stroke(&[(0.0, -0.18), (0.1, -0.12)], DARKER, 2.0)])
}

/// The "Hosts & Servers" stencil.
pub fn host_icons() -> CustomStencil {
    CustomStencil { name: "Hosts & Servers".into(), items: vec![rack_server_1u(), rack_server_2u(), tower_server(), blade_server(), virtual_machine(), container_host(), web_server(), database_server(), file_server(), application_server(), dns_server(), jump_host(), backup_server()], bundled: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_san_and_host_sets_have_the_pictures_a_storage_or_server_drawing_needs() {
        let san: Vec<String> = san_icons().items.iter().map(|i| i.name.clone()).collect();
        for want in ["SAN array", "Disk shelf", "NAS", "Fibre Channel switch", "Fibre Channel director", "SAN fabric", "HBA", "iSCSI target", "LUN / volume", "Object storage"] {
            assert!(san.iter().any(|n| n == want), "SAN & Storage should have {want}: {san:?}");
        }
        let hosts: Vec<String> = host_icons().items.iter().map(|i| i.name.clone()).collect();
        for want in ["Rack server (1U)", "Rack server (2U)", "Tower server", "Blade server", "Virtual machine", "Container host", "Web server", "Database server", "File server", "Jump host"] {
            assert!(hosts.iter().any(|n| n == want), "Hosts & Servers should have {want}: {hosts:?}");
        }
        // Each is a labelled picture that takes the shape's colour.
        for it in san_icons().items.into_iter().chain(host_icons().items) {
            assert_eq!(it.shape.text, it.name);
            assert!(it.shape.text_below && !it.shape.paths.is_empty());
        }
    }
}
