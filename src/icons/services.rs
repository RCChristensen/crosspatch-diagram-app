// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Built-in picture sets for services and tools: cloud, wireless and IoT, security, WAN, voice and video, project and timeline.

use super::*;

fn virtual_machine() -> StencilItem {
    item("Virtual machine", (60.0, 60.0), vec![
        body(&rrect(-0.4, -0.4, 0.4, 0.4, 0.06)),
        tint(&rect(-0.3, -0.3, 0.3, 0.1), WHITE),
        tint(&rect(-0.22, -0.22, 0.0, -0.1), LIGHT),
        tint(&rect(-0.3, 0.18, 0.3, 0.24), LIGHT),
        tint(&circle(0.24, 0.31, 0.03), AMBER),
    ])
}

fn container() -> StencilItem {
    item("Container", (60.0, 64.0), cube_faces(0.0, -0.05, 0.4))
}

fn function() -> StencilItem {
    item("Function", (56.0, 56.0), vec![
        body(&circle(0.0, 0.0, 0.42)),
        stroke(&[(-0.1, -0.16), (-0.24, 0.0), (-0.1, 0.16)], WHITE, 3.0),
        stroke(&[(0.1, -0.16), (0.24, 0.0), (0.1, 0.16)], WHITE, 3.0),
        stroke(&[(0.06, -0.2), (-0.06, 0.2)], AMBER, 3.0),
    ])
}

fn object_storage() -> StencilItem {
    item("Object storage", (56.0, 64.0), vec![
        body(&[(-0.38, -0.24), (0.38, -0.24), (0.28, 0.42), (-0.28, 0.42)]),
        body(&ellipse(0.0, -0.24, 0.38, 0.12)),
        tint(&ellipse(0.0, -0.24, 0.3, 0.07), LIGHT),
        tint(&rect(-0.1, -0.02, 0.1, 0.12), WHITE),
        tint(&rect(-0.16, 0.16, 0.16, 0.28), WHITE),
    ])
}

fn volume() -> StencilItem {
    item("Block volume", (60.0, 56.0), vec![
        body(&rrect(-0.42, -0.34, 0.42, 0.34, 0.06)),
        tint(&circle(-0.08, 0.0, 0.22), WHITE),
        body(&circle(-0.08, 0.0, 0.07)),
        stroke(&[(-0.08, 0.0), (0.04, -0.14)], DARKER, 2.5),
        tint(&circle(0.3, 0.2, 0.035), AMBER),
        tint(&rect(0.2, -0.24, 0.36, -0.2), LIGHT),
    ])
}

fn managed_database() -> StencilItem {
    item("Managed database", (56.0, 64.0), vec![
        body(&rect(-0.3, -0.3, 0.3, 0.3)),
        body(&ellipse(0.0, 0.3, 0.3, 0.11)),
        body(&ellipse(0.0, -0.3, 0.3, 0.11)),
        stroke(&arc(0.0, -0.3, 0.3, 0.11, 0.0, 180.0), WHITE, 1.5),
        stroke(&arc(0.0, -0.08, 0.3, 0.11, 0.0, 180.0), WHITE, 1.5),
        tint(&circle(0.26, 0.3, 0.13), AMBER),
        stroke(&[(0.2, 0.3), (0.25, 0.35), (0.33, 0.25)], WHITE, 2.0),
    ])
}

fn api_gateway() -> StencilItem {
    item("API gateway", (64.0, 56.0), vec![
        body(&rrect(-0.44, -0.34, 0.44, 0.34, 0.06)),
        stroke(&[(-0.32, -0.1), (0.1, -0.1)], WHITE, 3.0),
        stroke(&[(0.0, -0.2), (0.12, -0.1), (0.0, 0.0)], WHITE, 3.0),
        stroke(&[(0.32, 0.12), (-0.1, 0.12)], AMBER, 3.0),
        stroke(&[(0.0, 0.02), (-0.12, 0.12), (0.0, 0.22)], AMBER, 3.0),
    ])
}

fn virtual_network() -> StencilItem {
    item("Virtual network", (68.0, 56.0), vec![
        stroke_main(&{
            let mut v = rrect(-0.46, -0.38, 0.46, 0.38, 0.08);
            v.push(v[0]);
            v
        }, 3.5),
        stroke_main(&[(-0.26, 0.0), (0.0, -0.16), (0.26, 0.0), (0.0, 0.18), (-0.26, 0.0)], 2.5),
        body(&circle(-0.26, 0.0, 0.07)),
        body(&circle(0.26, 0.0, 0.07)),
        body(&circle(0.0, -0.16, 0.07)),
        body(&circle(0.0, 0.18, 0.07)),
    ])
}

fn security_group() -> StencilItem {
    item("Security group", (52.0, 60.0), vec![
        body(&[(0.0, -0.44), (0.36, -0.3), (0.34, 0.1), (0.0, 0.44), (-0.34, 0.1), (-0.36, -0.3)]),
        stroke(&[(-0.15, 0.0), (-0.03, 0.13), (0.18, -0.12)], WHITE, 4.0),
    ])
}

fn vpn_gateway() -> StencilItem {
    item("VPN gateway", (72.0, 52.0), vec![
        body(&ellipse(-0.34, 0.0, 0.12, 0.17)),
        body(&ellipse(0.34, 0.0, 0.12, 0.17)),
        tint(&rect(-0.22, -0.07, 0.22, 0.07), LIGHT),
        body(&rrect(-0.09, -0.04, 0.09, 0.22, 0.03)),
        stroke(&arc(0.0, -0.04, 0.06, 0.07, 180.0, 360.0), WHITE, 2.5),
        tint(&circle(0.0, 0.09, 0.02), WHITE),
    ])
}

fn cdn() -> StencilItem {
    let mut parts = vec![body(&circle(0.0, 0.0, 0.2))];
    for (x, y) in [(-0.34, -0.26), (0.34, -0.26), (-0.34, 0.26), (0.34, 0.26)] {
        parts.push(stroke_main(&[(0.0, 0.0), (x, y)], 2.5));
        parts.push(body(&circle(x, y, 0.1)));
    }
    parts.push(tint(&circle(0.0, 0.0, 0.08), WHITE));
    item("CDN", (64.0, 64.0), parts)
}

fn dns() -> StencilItem {
    item("DNS", (56.0, 64.0), vec![
        body(&rect(-0.04, -0.42, 0.04, 0.42)),
        body(&[(-0.04, -0.34), (0.36, -0.34), (0.44, -0.24), (0.36, -0.14), (-0.04, -0.14)]),
        body(&[(0.04, -0.04), (-0.36, -0.04), (-0.44, 0.06), (-0.36, 0.16), (0.04, 0.16)]),
        tint(&rect(0.0, -0.3, 0.3, -0.26), WHITE),
        tint(&rect(-0.3, 0.04, 0.0, 0.08), WHITE),
        body(&rrect(-0.16, 0.38, 0.16, 0.44, 0.02)),
    ])
}

fn queue() -> StencilItem {
    let mut parts = vec![];
    for k in 0..3 {
        let x = -0.44 + k as f32 * 0.24;
        parts.push(body(&rrect(x, -0.18, x + 0.2, 0.18, 0.04)));
    }
    parts.push(tint(&rect(-0.4, -0.04, -0.28, 0.04), WHITE));
    parts.push(tint(&rect(-0.16, -0.04, -0.04, 0.04), WHITE));
    parts.push(stroke_main(&[(0.32, 0.0), (0.46, 0.0)], 3.0));
    parts.push(stroke_main(&[(0.4, -0.08), (0.46, 0.0), (0.4, 0.08)], 3.0));
    item("Message queue", (72.0, 44.0), parts)
}

fn identity() -> StencilItem {
    let mut torso = arc(-0.06, 0.34, 0.3, 0.38, 180.0, 360.0);
    torso.push((0.24, 0.34));
    item("Identity", (60.0, 60.0), vec![
        body(&circle(-0.06, -0.2, 0.17)),
        body(&torso),
        tint(&circle(0.3, -0.04, 0.11), AMBER),
        tint(&circle(0.3, -0.04, 0.045), WHITE),
        tint(&rect(0.28, 0.05, 0.32, 0.3), AMBER),
        tint(&rect(0.32, 0.18, 0.4, 0.22), AMBER),
    ])
}

fn cluster() -> StencilItem {
    let mut parts = vec![stroke_main(&{
        let mut v = rrect(-0.46, -0.4, 0.46, 0.4, 0.08);
        v.push(v[0]);
        v
    }, 3.0)];
    parts.extend(cube_faces(-0.22, -0.1, 0.17));
    parts.extend(cube_faces(0.22, -0.1, 0.17));
    parts.extend(cube_faces(0.0, 0.2, 0.17));
    item("Cluster", (68.0, 60.0), parts)
}

fn monitoring() -> StencilItem {
    item("Monitoring", (60.0, 56.0), vec![
        body(&rrect(-0.44, -0.38, 0.44, 0.38, 0.05)),
        tint(&rect(-0.36, -0.3, 0.36, 0.3), WHITE),
        tint(&rect(-0.26, 0.08, -0.16, 0.26), LIGHT),
        tint(&rect(-0.06, -0.02, 0.04, 0.26), LIGHT),
        tint(&rect(0.14, 0.14, 0.24, 0.26), LIGHT),
        stroke(&[(-0.3, 0.02), (-0.12, -0.12), (0.0, -0.04), (0.18, -0.22), (0.3, -0.14)], AMBER, 2.5),
    ])
}

fn region() -> StencilItem {
    item("Region", (68.0, 64.0), vec![
        body(&circle(-0.2, 0.0, 0.18)),
        body(&circle(0.0, -0.1, 0.24)),
        body(&circle(0.2, 0.0, 0.18)),
        body(&rect(-0.2, 0.0, 0.2, 0.18)),
        tint(&[(0.28, 0.4), (0.2, 0.16), (0.2, 0.08), (0.36, 0.08), (0.36, 0.16)], AMBER),
        tint(&circle(0.28, 0.12, 0.13), AMBER),
        tint(&circle(0.28, 0.12, 0.05), WHITE),
    ])
}


fn load_balancer() -> StencilItem {
    let mut parts = vec![body(&circle(-0.3, 0.0, 0.14))];
    for y in [-0.3f32, 0.0, 0.3] {
        parts.push(stroke_main(&[(-0.2, 0.0), (0.2, y)], 2.5));
        parts.push(body(&rrect(0.2, y - 0.09, 0.44, y + 0.09, 0.03)));
    }
    parts.push(tint(&circle(-0.3, 0.0, 0.05), WHITE));
    item("Load balancer", (64.0, 60.0), parts)
}

fn auto_scaling() -> StencilItem {
    let mut parts = vec![stroke_main(&{
        let mut v = rrect(-0.46, -0.4, 0.46, 0.4, 0.06);
        v.push(v[0]);
        v
    }, 2.5)];
    for k in 0..3 {
        let x = -0.36 + k as f32 * 0.26;
        parts.push(body(&rrect(x, -0.14, x + 0.2, 0.14, 0.03)));
    }
    parts.push(stroke(&[(-0.3, 0.28), (0.3, 0.28)], AMBER, 2.5));
    parts.push(stroke(&[(0.2, 0.2), (0.32, 0.28), (0.2, 0.36)], AMBER, 2.5));
    item("Auto scaling", (68.0, 60.0), parts)
}

fn secret_store() -> StencilItem {
    item("Secret store", (56.0, 60.0), vec![
        body(&rrect(-0.4, -0.12, 0.4, 0.42, 0.06)),
        stroke_main(&arc(0.0, -0.12, 0.24, 0.3, 180.0, 360.0), 4.0),
        tint(&circle(0.0, 0.08, 0.08), WHITE),
        tint(&rect(-0.025, 0.08, 0.025, 0.28), WHITE),
    ])
}

fn data_warehouse() -> StencilItem {
    item("Data warehouse", (60.0, 64.0), vec![
        body(&rect(-0.4, -0.36, 0.4, 0.36)),
        body(&ellipse(0.0, 0.36, 0.4, 0.12)),
        body(&ellipse(0.0, -0.36, 0.4, 0.12)),
        tint(&ellipse(0.0, -0.36, 0.32, 0.07), LIGHT),
        tint(&rect(-0.24, 0.0, -0.14, 0.26), WHITE),
        tint(&rect(-0.05, -0.14, 0.05, 0.26), WHITE),
        tint(&rect(0.14, -0.06, 0.24, 0.26), WHITE),
    ])
}

fn pub_sub() -> StencilItem {
    let mut parts = vec![body(&circle(-0.28, 0.0, 0.14)), tint(&circle(-0.28, 0.0, 0.05), WHITE)];
    for y in [-0.3f32, 0.0, 0.3] {
        parts.push(stroke_main(&[(-0.16, 0.0), (0.16, y)], 2.0));
        parts.push(body(&circle(0.28, y, 0.09)));
    }
    item("Topic (publish / subscribe)", (64.0, 60.0), parts)
}

fn notification() -> StencilItem {
    item("Notification", (52.0, 56.0), vec![
        body(&{
            let mut v = arc(0.0, -0.06, 0.3, 0.34, 180.0, 360.0);
            v.extend([(0.3, 0.26), (0.42, 0.34), (-0.42, 0.34), (-0.3, 0.26)]);
            v
        }),
        body(&circle(0.0, -0.4, 0.05)),
        tint(&arc(0.0, 0.4, 0.09, 0.07, 0.0, 180.0), AMBER),
        tint(&circle(0.3, -0.26, 0.1), AMBER),
    ])
}

fn search_service() -> StencilItem {
    item("Search service", (60.0, 60.0), vec![
        body(&rrect(-0.44, -0.4, 0.2, 0.3, 0.05)),
        tint(&rect(-0.36, -0.28, 0.12, -0.2), LIGHT),
        tint(&rect(-0.36, -0.12, 0.12, -0.04), LIGHT),
        tint(&rect(-0.36, 0.04, 0.0, 0.12), LIGHT),
        tint(&circle(0.18, 0.14, 0.2), WHITE),
        stroke(&arc(0.18, 0.14, 0.2, 0.2, 0.0, 360.0), AMBER, 4.0),
        stroke(&[(0.32, 0.28), (0.44, 0.42)], AMBER, 5.0),
    ])
}

fn ml_model() -> StencilItem {
    let layers: [&[f32]; 3] = [&[-0.2, 0.2], &[-0.3, 0.0, 0.3], &[-0.1]];
    let mut parts = Vec::new();
    for (li, ys) in layers.iter().enumerate() {
        let x = -0.3 + li as f32 * 0.3;
        if li + 1 < layers.len() {
            for y in *ys {
                for y2 in layers[li + 1] {
                    parts.push(stroke_main(&[(x, *y), (x + 0.3, *y2)], 1.5));
                }
            }
        }
    }
    for (li, ys) in layers.iter().enumerate() {
        for y in *ys {
            parts.push(body(&circle(-0.3 + li as f32 * 0.3, *y, 0.09)));
        }
    }
    item("Machine learning", (64.0, 56.0), parts)
}

fn iot_hub() -> StencilItem {
    let mut parts = vec![body(&circle(0.0, 0.0, 0.16)), tint(&circle(0.0, 0.0, 0.06), WHITE)];
    for k in 0..6 {
        let a = (k as f32 * 60.0 + 30.0).to_radians();
        let (x, y) = (0.36 * a.cos(), 0.36 * a.sin());
        parts.push(stroke_main(&[(0.12 * a.cos(), 0.12 * a.sin()), (x, y)], 2.0));
        parts.push(body(&rrect(x - 0.06, y - 0.06, x + 0.06, y + 0.06, 0.02)));
    }
    item("IoT hub", (64.0, 64.0), parts)
}

fn backup() -> StencilItem {
    item("Backup", (60.0, 64.0), vec![
        body(&rect(-0.3, -0.3, 0.3, 0.3)),
        body(&ellipse(0.0, 0.3, 0.3, 0.11)),
        body(&ellipse(0.0, -0.3, 0.3, 0.11)),
        tint(&ellipse(0.0, -0.3, 0.24, 0.06), LIGHT),
        stroke(&arc(0.0, 0.04, 0.16, 0.16, 40.0, 320.0), WHITE, 3.0),
        tint(&[(0.1, -0.2), (0.2, -0.06), (0.04, -0.06)], WHITE),
    ])
}

fn registry() -> StencilItem {
    let mut parts = cube_faces(-0.18, -0.14, 0.2);
    parts.extend(cube_faces(0.2, 0.16, 0.2));
    parts.push(tint(&[(-0.44, 0.1), (-0.12, 0.1), (-0.04, 0.22), (-0.12, 0.34), (-0.44, 0.34)], AMBER));
    parts.push(tint(&circle(-0.36, 0.22, 0.03), WHITE));
    item("Container registry", (64.0, 64.0), parts)
}

fn web_firewall() -> StencilItem {
    item("Web application firewall", (56.0, 60.0), vec![
        body(&[(0.0, -0.44), (0.36, -0.3), (0.34, 0.1), (0.0, 0.44), (-0.34, 0.1), (-0.36, -0.3)]),
        tint(&rect(-0.22, -0.2, 0.0, -0.08), WHITE),
        tint(&rect(0.04, -0.2, 0.22, -0.08), WHITE),
        tint(&rect(-0.12, -0.02, 0.1, 0.1), WHITE),
        tint(&rect(-0.22, 0.14, -0.02, 0.2), WHITE),
        tint(&rect(0.02, 0.14, 0.2, 0.2), AMBER),
    ])
}

fn private_link() -> StencilItem {
    item("Private link", (72.0, 52.0), vec![
        body(&rrect(-0.46, -0.24, -0.16, 0.24, 0.05)),
        body(&rrect(0.16, -0.24, 0.46, 0.24, 0.05)),
        stroke_main(&[(-0.16, 0.0), (0.16, 0.0)], 3.0),
        tint(&rrect(-0.07, -0.02, 0.07, 0.2, 0.03), AMBER),
        stroke(&arc(0.0, -0.02, 0.05, 0.07, 180.0, 360.0), AMBER, 2.5),
    ])
}

fn cache() -> StencilItem {
    item("Cache", (60.0, 56.0), vec![
        body(&rrect(-0.44, -0.34, 0.44, 0.34, 0.06)),
        tint(&rect(-0.32, -0.22, 0.32, -0.16), LIGHT),
        tint(&rect(-0.32, 0.16, 0.32, 0.22), LIGHT),
        tint(&[(0.06, -0.14), (-0.14, 0.04), (-0.02, 0.04), (-0.08, 0.16), (0.14, -0.04), (0.02, -0.04)], AMBER),
    ])
}

fn email_service() -> StencilItem {
    item("Email service", (60.0, 48.0), vec![
        body(&rrect(-0.46, -0.34, 0.46, 0.34, 0.05)),
        stroke(&[(-0.46, -0.3), (0.0, 0.06), (0.46, -0.3)], WHITE, 3.0),
        tint(&circle(0.34, 0.26, 0.12), AMBER),
    ])
}

fn workflow() -> StencilItem {
    item("Workflow", (72.0, 52.0), vec![
        body(&rrect(-0.46, -0.3, -0.2, -0.06, 0.04)),
        body(&rrect(-0.13, -0.3, 0.13, -0.06, 0.04)),
        body(&rrect(0.2, -0.3, 0.46, -0.06, 0.04)),
        body(&rrect(-0.13, 0.12, 0.13, 0.36, 0.04)),
        stroke_main(&[(-0.2, -0.18), (-0.13, -0.18)], 2.0),
        stroke_main(&[(0.13, -0.18), (0.2, -0.18)], 2.0),
        stroke_main(&[(0.0, -0.06), (0.0, 0.12)], 2.0),
    ])
}

fn log_analytics() -> StencilItem {
    item("Log analytics", (60.0, 60.0), vec![
        body(&rrect(-0.4, -0.42, 0.24, 0.3, 0.05)),
        tint(&rect(-0.3, -0.3, 0.14, -0.24), LIGHT),
        tint(&rect(-0.3, -0.16, 0.14, -0.1), LIGHT),
        tint(&rect(-0.3, -0.02, 0.0, 0.04), LIGHT),
        tint(&circle(0.2, 0.16, 0.2), WHITE),
        stroke(&arc(0.2, 0.16, 0.2, 0.2, 0.0, 360.0), AMBER, 4.0),
        stroke(&[(0.2, 0.26), (0.2, 0.1)], DARKER, 2.5),
        stroke(&[(0.12, 0.26), (0.12, 0.16)], DARKER, 2.5),
        stroke(&[(0.28, 0.26), (0.28, 0.04)], DARKER, 2.5),
    ])
}

fn batch_jobs() -> StencilItem {
    item("Batch jobs", (64.0, 56.0), vec![
        body(&rrect(-0.46, -0.1, 0.1, 0.34, 0.04)),
        body(&rrect(-0.36, -0.22, 0.2, 0.22, 0.04)),
        tint(&rrect(-0.26, -0.34, 0.3, 0.1, 0.04), LIGHT),
        tint(&circle(0.3, 0.14, 0.2), WHITE),
        stroke(&arc(0.3, 0.14, 0.2, 0.2, 0.0, 360.0), AMBER, 4.0),
        stroke(&[(0.3, 0.14), (0.3, 0.02)], DARKER, 2.5),
        stroke(&[(0.3, 0.14), (0.4, 0.18)], DARKER, 2.5),
    ])
}

fn data_stream() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.2, 0.46, 0.2, 0.2))];
    for k in 0..3 {
        let y = -0.08 + k as f32 * 0.08;
        parts.push(stroke(&[(-0.34, y), (-0.16, y - 0.06), (0.0, y + 0.06), (0.16, y - 0.06), (0.34, y)], WHITE, 1.5));
    }
    parts.push(stroke(&[(0.34, 0.34), (0.46, 0.34)], AMBER, 3.0));
    parts.push(stroke(&[(0.4, 0.28), (0.46, 0.34), (0.4, 0.4)], AMBER, 3.0));
    item("Data stream", (72.0, 52.0), parts)
}

/// The "Cloud Services" stencil: our own vendor-neutral pictures of what is rented from a cloud provider.
pub fn cloud_icons() -> CustomStencil {
    CustomStencil {
        name: "Cloud Services".into(),
        items: vec![virtual_machine(), container(), function(), cluster(), object_storage(), volume(), managed_database(), api_gateway(), virtual_network(), security_group(), vpn_gateway(), cdn(), dns(), queue(), identity(), monitoring(), region(), load_balancer(), auto_scaling(), secret_store(), data_warehouse(), pub_sub(), notification(), search_service(), ml_model(), iot_hub(), backup(), registry(), web_firewall(), private_link(), cache(), email_service(), workflow(), log_analytics(), batch_jobs(), data_stream()],
        bundled: true,
    }
}

fn waves(cx: f32, cy: f32, from: f32, to: f32, radii: &[f32], width: f32) -> Vec<GeomPath> {
    radii.iter().map(|r| stroke_main(&arc(cx, cy, *r, *r, from, to), width)).collect()
}

fn sensor() -> StencilItem {
    let mut parts = vec![body(&circle(-0.14, 0.14, 0.2)), tint(&circle(-0.14, 0.14, 0.08), WHITE)];
    parts.extend(waves(-0.14, 0.14, -80.0, 10.0, &[0.32, 0.44], 3.5));
    item("Sensor", (56.0, 56.0), parts)
}

fn thermostat() -> StencilItem {
    item("Thermostat", (52.0, 52.0), vec![
        body(&rrect(-0.4, -0.4, 0.4, 0.4, 0.1)),
        tint(&circle(0.0, 0.0, 0.26), WHITE),
        body(&circle(0.0, 0.0, 0.05)),
        stroke(&[(0.0, 0.0), (0.12, -0.12)], DARKER, 2.5),
        tint(&rect(-0.12, 0.12, 0.12, 0.17), LIGHT),
    ])
}

fn rfid_tag() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.46, -0.3, 0.46, 0.3, 0.06)), tint(&rect(-0.36, -0.18, -0.12, 0.06), AMBER), stroke(&[(-0.24, -0.18), (-0.24, 0.06)], DARKER, 1.5)];
    for (i, r) in [0.1f32, 0.18, 0.26].iter().enumerate() {
        let _ = i;
        parts.push(stroke(&arc(0.0, 0.0, *r, *r, -50.0, 50.0), WHITE, 2.5));
    }
    parts.push(tint(&rect(-0.36, 0.16, 0.2, 0.21), LIGHT));
    item("RFID tag", (64.0, 44.0), parts)
}

fn wireless_controller() -> StencilItem {
    let mut parts = vec![body(&rrect(-0.44, 0.0, 0.44, 0.34, 0.05)), tint(&circle(-0.32, 0.17, 0.03), AMBER), tint(&circle(-0.22, 0.17, 0.03), AMBER)];
    parts.push(tint(&rect(0.0, 0.1, 0.36, 0.14), LIGHT));
    parts.push(body(&circle(0.0, -0.1, 0.04)));
    parts.extend(waves(0.0, -0.1, 215.0, 325.0, &[0.14, 0.26, 0.38], 3.5));
    item("Wireless controller", (68.0, 56.0), parts)
}

fn display() -> StencilItem {
    item("Display", (72.0, 56.0), vec![
        body(&rrect(-0.46, -0.38, 0.46, 0.22, 0.03)),
        tint(&rect(-0.4, -0.32, 0.4, 0.16), WHITE),
        tint(&rect(-0.3, -0.22, 0.0, -0.08), LIGHT),
        body(&rect(-0.05, 0.22, 0.05, 0.34)),
        body(&rrect(-0.22, 0.34, 0.22, 0.4, 0.02)),
    ])
}

fn iot_gateway() -> StencilItem {
    item("IoT gateway", (56.0, 56.0), vec![
        body(&circle(0.0, 0.0, 0.42)),
        tint(&circle(0.0, 0.0, 0.3), LIGHT),
        body(&circle(0.0, 0.0, 0.18)),
        tint(&circle(0.0, 0.0, 0.06), AMBER),
        stroke(&[(0.0, -0.42), (0.0, -0.5)], DARKER, 2.0),
    ])
}

fn beacon() -> StencilItem {
    let mut parts = vec![body(&circle(0.0, 0.0, 0.14))];
    parts.extend(waves(0.0, 0.0, 0.0, 360.0, &[0.26, 0.38], 3.0));
    item("Beacon", (56.0, 56.0), parts)
}

/// The "Wireless & IoT" stencil.
pub fn wireless_icons() -> CustomStencil {
    CustomStencil { name: "Wireless & IoT".into(), items: vec![sensor(), thermostat(), rfid_tag(), wireless_controller(), access_point(), display(), iot_gateway(), beacon()], bundled: true }
}

fn siem() -> StencilItem {
    item("SIEM", (64.0, 60.0), vec![
        body(&rrect(-0.44, -0.4, 0.3, 0.3, 0.05)),
        tint(&rect(-0.36, -0.32, 0.22, 0.22), WHITE),
        tint(&rect(-0.3, -0.24, 0.1, -0.2), LIGHT),
        tint(&rect(-0.3, -0.14, 0.0, -0.1), LIGHT),
        tint(&rect(-0.3, -0.04, 0.14, 0.0), AMBER),
        tint(&rect(-0.3, 0.06, 0.04, 0.1), LIGHT),
        stroke(&circle(0.18, 0.2, 0.17), DARKER, 4.0),
        stroke_main(&[(0.3, 0.32), (0.44, 0.46)], 5.0),
    ])
}

fn ids() -> StencilItem {
    item("IDS / IPS", (52.0, 60.0), vec![
        body(&[(0.0, -0.44), (0.36, -0.3), (0.34, 0.1), (0.0, 0.44), (-0.34, 0.1), (-0.36, -0.3)]),
        stroke(&[(-0.24, 0.0), (-0.1, 0.0), (-0.04, -0.2), (0.06, 0.2), (0.12, 0.0), (0.24, 0.0)], WHITE, 3.0),
    ])
}

fn access_control() -> StencilItem {
    item("Access control", (64.0, 56.0), vec![
        body(&rect(-0.44, -0.3, -0.34, 0.38)),
        body(&rect(0.34, -0.3, 0.44, 0.38)),
        body(&rect(-0.34, 0.0, 0.34, 0.1)),
        tint(&circle(0.0, -0.1, 0.17), AMBER),
        stroke(&[(-0.08, -0.1), (-0.02, -0.04), (0.1, -0.18)], WHITE, 3.0),
        tint(&rect(-0.44, 0.38, 0.44, 0.42), LIGHT),
    ])
}

fn web_filter() -> StencilItem {
    item("Web filter", (56.0, 56.0), vec![
        body(&[(-0.42, -0.36), (0.42, -0.36), (0.08, 0.02), (0.08, 0.4), (-0.08, 0.3), (-0.08, 0.02)]),
        tint(&rect(-0.32, -0.3, 0.32, -0.24), LIGHT),
        tint(&circle(0.3, 0.3, 0.14), AMBER),
        stroke(&[(0.22, 0.22), (0.38, 0.38)], WHITE, 2.5),
        stroke(&[(0.38, 0.22), (0.22, 0.38)], WHITE, 2.5),
    ])
}

fn waf() -> StencilItem {
    let mut parts = vec![];
    for r in 0..4 {
        let y = -0.4 + r as f32 * 0.2;
        let off = if r % 2 == 0 { 0.0 } else { 0.15 };
        let mut x: f32 = -0.46 - off;
        while x < 0.46 {
            let (x0, x1) = (x.max(-0.46), (x + 0.28).min(0.46));
            if x1 - x0 > 0.03 {
                parts.push(body(&rect(x0 + 0.01, y + 0.01, x1 - 0.01, y + 0.18)));
            }
            x += 0.3;
        }
    }
    parts.push(tint(&[(0.18, 0.0), (0.4, 0.08), (0.38, 0.3), (0.18, 0.46), (-0.02, 0.3), (-0.04, 0.08)], AMBER));
    parts.push(stroke(&[(0.08, 0.22), (0.16, 0.3), (0.3, 0.14)], WHITE, 3.0));
    item("Web app firewall", (64.0, 64.0), parts)
}

fn key() -> StencilItem {
    item("Key", (64.0, 40.0), vec![
        body(&circle(-0.28, 0.0, 0.2)),
        tint(&circle(-0.32, 0.0, 0.08), WHITE),
        body(&rect(-0.1, -0.06, 0.46, 0.06)),
        body(&rect(0.28, 0.06, 0.36, 0.22)),
        body(&rect(0.4, 0.06, 0.46, 0.18)),
    ])
}

fn certificate() -> StencilItem {
    item("Certificate", (60.0, 52.0), vec![
        body(&rrect(-0.46, -0.36, 0.46, 0.3, 0.03)),
        tint(&rect(-0.38, -0.28, 0.38, 0.22), WHITE),
        tint(&rect(-0.3, -0.18, 0.2, -0.13), LIGHT),
        tint(&rect(-0.3, -0.06, 0.1, -0.01), LIGHT),
        tint(&circle(0.26, 0.1, 0.12), AMBER),
        tint(&[(0.18, 0.2), (0.14, 0.42), (0.26, 0.34), (0.38, 0.42), (0.34, 0.2)], AMBER),
    ])
}

fn vuln_scanner() -> StencilItem {
    item("Vulnerability scanner", (60.0, 60.0), vec![
        body(&ellipse(0.0, 0.08, 0.2, 0.28)),
        body(&circle(0.0, -0.24, 0.12)),
        stroke_main(&[(-0.2, -0.04), (-0.4, -0.14)], 3.0),
        stroke_main(&[(-0.2, 0.1), (-0.42, 0.1)], 3.0),
        stroke_main(&[(-0.18, 0.26), (-0.38, 0.38)], 3.0),
        stroke_main(&[(0.2, -0.04), (0.4, -0.14)], 3.0),
        stroke_main(&[(0.2, 0.1), (0.42, 0.1)], 3.0),
        stroke_main(&[(0.18, 0.26), (0.38, 0.38)], 3.0),
        stroke(&[(0.0, -0.12), (0.0, 0.34)], WHITE, 2.0),
        stroke_main(&[(-0.06, -0.34), (-0.14, -0.46)], 2.5),
        stroke_main(&[(0.06, -0.34), (0.14, -0.46)], 2.5),
    ])
}

/// The "Security Tools" stencil.
pub fn security_icons() -> CustomStencil {
    CustomStencil { name: "Security Tools".into(), items: vec![siem(), ids(), access_control(), web_filter(), waf(), key(), certificate(), vuln_scanner()], bundled: true }
}

fn sdwan_edge() -> StencilItem {
    item("SD-WAN edge", (64.0, 56.0), vec![
        body(&rrect(-0.44, -0.3, 0.44, 0.3, 0.06)),
        stroke(&[(-0.3, -0.1), (0.1, -0.1)], WHITE, 3.0),
        stroke(&[(0.0, -0.2), (0.12, -0.1), (0.0, 0.0)], WHITE, 3.0),
        stroke(&[(0.3, 0.12), (-0.1, 0.12)], AMBER, 3.0),
        stroke(&[(0.0, 0.02), (-0.12, 0.12), (0.0, 0.22)], AMBER, 3.0),
        tint(&circle(0.34, -0.2, 0.0), AMBER),
        stroke_main(&[(0.0, 0.3), (0.0, 0.42)], 3.0),
        stroke_main(&[(-0.16, 0.42), (0.16, 0.42)], 3.0),
    ])
}

fn mpls_cloud() -> StencilItem {
    let mut parts = vec![
        body(&circle(-0.22, 0.04, 0.2)),
        body(&circle(0.0, -0.12, 0.26)),
        body(&circle(0.24, 0.04, 0.2)),
        body(&rect(-0.22, 0.04, 0.24, 0.24)),
        body(&circle(-0.12, 0.14, 0.1)),
        body(&circle(0.14, 0.14, 0.1)),
    ];
    for (x, y) in [(-0.2, 0.0), (0.0, -0.14), (0.2, 0.0), (0.0, 0.12)] {
        parts.push(tint(&circle(x, y, 0.05), WHITE));
    }
    parts.push(stroke(&[(-0.2, 0.0), (0.0, -0.14), (0.2, 0.0), (0.0, 0.12), (-0.2, 0.0)], WHITE, 1.5));
    item("MPLS cloud", (88.0, 60.0), parts)
}

/// ELAN (an Ethernet LAN service, many sites on one shared Ethernet network): a cloud with every site joined to every other, so all of them reach all.
fn elan_cloud() -> StencilItem {
    let sites = [(-0.2, 0.0), (0.0, -0.14), (0.2, 0.0), (0.0, 0.12)];
    let mut parts = vec![
        body(&circle(-0.22, 0.04, 0.2)),
        body(&circle(0.0, -0.12, 0.26)),
        body(&circle(0.24, 0.04, 0.2)),
        body(&rect(-0.22, 0.04, 0.24, 0.24)),
        body(&circle(-0.12, 0.14, 0.1)),
        body(&circle(0.14, 0.14, 0.1)),
    ];
    // Every pair of sites joined: the full mesh that tells an ELAN from a ring or a point-to-point line.
    for (i, a) in sites.iter().enumerate() {
        for b in &sites[i + 1..] {
            parts.push(stroke(&[*a, *b], WHITE, 1.5));
        }
    }
    for (x, y) in sites {
        parts.push(tint(&circle(x, y, 0.055), AMBER));
    }
    item("ELAN", (88.0, 60.0), parts)
}

fn satellite() -> StencilItem {
    item("Satellite", (68.0, 60.0), vec![
        body(&rrect(-0.1, -0.34, 0.1, -0.08, 0.03)),
        body(&rect(-0.46, -0.3, -0.16, -0.12)),
        body(&rect(0.16, -0.3, 0.46, -0.12)),
        stroke(&[(-0.31, -0.3), (-0.31, -0.12)], WHITE, 1.5),
        stroke(&[(0.31, -0.3), (0.31, -0.12)], WHITE, 1.5),
        stroke_main(&[(0.0, -0.08), (0.0, 0.02)], 3.0),
        stroke(&arc(0.0, 0.02, 0.1, 0.1, 0.0, 180.0), DARKER, 3.0),
        stroke(&arc(0.0, 0.1, 0.18, 0.12, 30.0, 150.0), AMBER, 2.5),
        stroke(&arc(0.0, 0.14, 0.3, 0.2, 40.0, 140.0), AMBER, 2.5),
    ])
}

fn radio_link() -> StencilItem {
    item("Radio link", (72.0, 56.0), vec![
        body(&rect(-0.4, 0.0, -0.3, 0.42)),
        body(&circle(-0.35, -0.12, 0.1)),
        stroke_main(&[(-0.4, 0.42), (-0.3, 0.42)], 4.0),
        body(&rect(0.3, 0.0, 0.4, 0.42)),
        body(&circle(0.35, -0.12, 0.1)),
        stroke_main(&[(0.3, 0.42), (0.4, 0.42)], 4.0),
        stroke(&[(-0.22, -0.12), (0.22, -0.12)], AMBER, 2.5),
        stroke(&[(-0.22, -0.04), (0.22, -0.04)], AMBER, 1.5),
    ])
}

fn branch_site() -> StencilItem {
    item("Branch site", (64.0, 56.0), vec![
        body(&[(-0.4, -0.08), (0.0, -0.4), (0.4, -0.08)]),
        body(&rect(-0.3, -0.1, 0.3, 0.38)),
        tint(&rect(-0.06, 0.16, 0.06, 0.38), WHITE),
        tint(&rect(-0.22, 0.0, -0.1, 0.1), WHITE),
        tint(&rect(0.1, 0.0, 0.22, 0.1), WHITE),
        stroke(&arc(0.0, -0.1, 0.1, 0.1, 200.0, 340.0), AMBER, 2.0),
    ])
}

fn leased_circuit() -> StencilItem {
    item("Leased circuit", (80.0, 40.0), vec![
        body(&ellipse(-0.38, 0.0, 0.08, 0.2)),
        body(&ellipse(0.38, 0.0, 0.08, 0.2)),
        stroke_main(&[(-0.3, 0.0), (0.3, 0.0)], 5.0),
        tint(&rect(-0.1, -0.12, 0.1, 0.12), AMBER),
        stroke(&[(0.0, -0.08), (-0.03, 0.01), (0.03, 0.01), (0.0, 0.08)], WHITE, 2.0),
    ])
}

/// The "WAN" stencil.
pub fn wan_icons() -> CustomStencil {
    CustomStencil { name: "WAN".into(), items: vec![sdwan_edge(), mpls_cloud(), elan_cloud(), leased_circuit(), satellite(), radio_link(), branch_site()], bundled: true }
}

fn conference_phone() -> StencilItem {
    let mut parts = vec![];
    for a in [90.0f32, 210.0, 330.0] {
        let r = a.to_radians();
        parts.push(body(&circle(0.26 * r.cos(), 0.26 * r.sin() - 0.02, 0.17)));
    }
    parts.push(body(&circle(0.0, -0.02, 0.2)));
    parts.push(tint(&circle(0.0, -0.02, 0.1), WHITE));
    parts.push(tint(&circle(0.0, -0.02, 0.035), AMBER));
    item("Conference phone", (64.0, 64.0), parts)
}

fn video_codec() -> StencilItem {
    item("Video codec", (72.0, 36.0), vec![
        body(&rrect(-0.46, -0.34, 0.46, 0.34, 0.06)),
        tint(&ellipse(-0.28, 0.0, 0.08, 0.2), WHITE),
        tint(&ellipse(-0.28, 0.0, 0.035, 0.09), DARKER),
        tint(&rect(-0.08, -0.14, 0.38, -0.08), LIGHT),
        tint(&rect(-0.08, 0.02, 0.26, 0.08), LIGHT),
        tint(&circle(0.36, 0.18, 0.0), AMBER),
        tint(&ellipse(0.34, 0.18, 0.025, 0.07), AMBER),
    ])
}

fn pbx() -> StencilItem {
    item("PBX", (60.0, 60.0), vec![
        body(&rrect(-0.38, -0.4, 0.38, 0.4, 0.05)),
        stroke(&{
            let mut v = vec![(-0.2, -0.18)];
            v.extend(arc(-0.1, -0.22, 0.1, 0.1, 180.0, 270.0));
            v
        }, WHITE, 1.0),
        tint(&[(-0.24, -0.24), (-0.12, -0.28), (-0.04, -0.12), (-0.12, -0.04), (-0.04, 0.04), (-0.16, 0.0)], WHITE),
        tint(&rect(-0.26, 0.1, 0.26, 0.16), LIGHT),
        tint(&rect(-0.26, 0.22, 0.26, 0.28), LIGHT),
        tint(&circle(0.24, -0.24, 0.035), AMBER),
    ])
}

fn headset() -> StencilItem {
    item("Headset", (56.0, 56.0), vec![
        stroke_main(&arc(0.0, 0.04, 0.3, 0.32, 180.0, 360.0), 5.0),
        body(&rrect(-0.36, 0.0, -0.2, 0.28, 0.05)),
        body(&rrect(0.2, 0.0, 0.36, 0.28, 0.05)),
        stroke_main(&{
            let mut v = arc(0.3, 0.26, 0.16, 0.16, 0.0, 90.0);
            v.push((0.1, 0.42));
            v
        }, 2.5),
        tint(&circle(0.1, 0.42, 0.04), AMBER),
    ])
}

fn video_call() -> StencilItem {
    let mut torso = arc(0.0, 0.3, 0.22, 0.28, 180.0, 360.0);
    torso.push((0.22, 0.3));
    item("Video call", (68.0, 56.0), vec![
        body(&rrect(-0.46, -0.38, 0.46, 0.3, 0.04)),
        tint(&rect(-0.4, -0.32, 0.4, 0.24), WHITE),
        body(&circle(0.0, -0.1, 0.1)),
        body(&torso),
        body(&rect(-0.06, 0.3, 0.06, 0.4)),
        body(&rrect(-0.2, 0.4, 0.2, 0.46, 0.02)),
    ])
}

fn voice_gateway() -> StencilItem {
    item("Voice gateway", (68.0, 44.0), vec![
        body(&rrect(-0.46, -0.3, 0.46, 0.3, 0.06)),
        tint(&[(-0.34, -0.14), (-0.22, -0.2), (-0.1, -0.06), (-0.2, 0.0), (-0.1, 0.14), (-0.24, 0.1)], WHITE),
        stroke(&[(0.0, -0.08), (0.34, -0.08)], WHITE, 2.5),
        stroke(&[(0.26, -0.16), (0.34, -0.08), (0.26, 0.0)], WHITE, 2.5),
        stroke(&[(0.34, 0.12), (0.0, 0.12)], AMBER, 2.5),
        stroke(&[(0.08, 0.04), (0.0, 0.12), (0.08, 0.2)], AMBER, 2.5),
    ])
}

/// The "Voice & Video" stencil.
pub fn voice_icons() -> CustomStencil {
    CustomStencil { name: "Voice & Video".into(), items: vec![conference_phone(), video_codec(), pbx(), voice_gateway(), headset(), video_call()], bundled: true }
}

fn milestone() -> StencilItem {
    item("Milestone", (44.0, 44.0), vec![body(&[(0.0, -0.44), (0.44, 0.0), (0.0, 0.44), (-0.44, 0.0)]), tint(&[(0.0, -0.22), (0.22, 0.0), (0.0, 0.22), (-0.22, 0.0)], WHITE)])
}

fn task_bar() -> StencilItem {
    item("Task bar", (120.0, 32.0), vec![body(&rrect(-0.5, -0.3, 0.5, 0.3, 0.08)), tint(&rect(-0.44, -0.12, 0.44, 0.12), LIGHT)])
}

fn progress_bar() -> StencilItem {
    item("Task, part done", (120.0, 32.0), vec![
        tint(&rrect(-0.5, -0.3, 0.5, 0.3, 0.08), LIGHT),
        body(&rrect(-0.5, -0.3, 0.1, 0.3, 0.08)),
        stroke(&rect(-0.5, -0.3, 0.5, 0.3), DARKER, 1.0),
    ])
}

fn timeline() -> StencilItem {
    let mut parts = vec![body(&rect(-0.5, -0.03, 0.5, 0.03))];
    for k in 0..5 {
        let x = -0.4 + k as f32 * 0.2;
        parts.push(body(&ellipse(x, 0.0, 0.044, 0.175)));
        parts.push(tint(&ellipse(x, 0.0, 0.022, 0.088), WHITE));
    }
    item("Timeline", (160.0, 40.0), parts)
}

fn phase() -> StencilItem {
    item("Phase", (120.0, 40.0), vec![body(&[(-0.5, -0.4), (0.38, -0.4), (0.5, 0.0), (0.38, 0.4), (-0.5, 0.4), (-0.38, 0.0)]), tint(&rect(-0.3, -0.06, 0.2, 0.06), WHITE)])
}

fn deadline_flag() -> StencilItem {
    item("Deadline", (44.0, 56.0), vec![
        body(&rect(-0.32, -0.44, -0.24, 0.44)),
        tint(&[(-0.24, -0.4), (0.4, -0.4), (0.22, -0.2), (0.4, 0.0), (-0.24, 0.0)], AMBER),
    ])
}

/// The "Project & Timeline" stencil: stretch the bars to the length of the task.
pub fn project_icons() -> CustomStencil {
    CustomStencil { name: "Project & Timeline".into(), items: vec![milestone(), task_bar(), progress_bar(), phase(), timeline(), deadline_flag()], bundled: true }
}
