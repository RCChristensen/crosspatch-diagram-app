// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
use super::*;

const CDP: &str = "core-sw1#show cdp neighbors
Capability Codes: R - Router, T - Trans Bridge, B - Source Route Bridge
                  S - Switch, H - Host, I - IGMP, r - Repeater, P - Phone,
                  D - Remote, C - CVTA, M - Two-port Mac Relay

Device ID        Local Intrfce     Holdtme    Capability  Platform  Port ID
edge-fw1.corp.example.com
                 Ten 1/1/1         150             R S I  ASA5516   Gig 1/1
acc-sw1          Gig 1/0/1         141              S I   WS-C3850-48 Gig 1/0/48
acc-sw2          Gig 1/0/2         160              S I   WS-C2960X Gig 0/52
phone-12         Gig 1/0/10        120            H P     IP Phone  Port 1

Total cdp entries displayed : 4
";

#[test]
fn cdp_table_with_wrapped_names_and_spaced_ports() {
    let t = parse(CDP, "");
    assert_eq!(t.links.len(), 4, "{:#?}", t.links);
    assert!(t.links.contains(&Link { a: "core-sw1".into(), a_port: "Te1/1/1".into(), b: "edge-fw1".into(), b_port: "Gi1/1".into(), ..Default::default() }), "{:#?}", t.links);
    assert!(t.links.iter().any(|l| l.b == "acc-sw1" && l.a_port == "Gi1/0/1" && l.b_port == "Gi1/0/48"));
    let d = t.devices.iter().find(|d| d.name == "acc-sw1").unwrap();
    assert_eq!(d.platform, "WS-C3850-48");
    assert!(d.caps.contains('S'));
    assert_eq!(guess_kind(t.devices.iter().find(|d| d.name == "edge-fw1").unwrap()), ShapeKind::Firewall);
    assert_eq!(guess_kind(t.devices.iter().find(|d| d.name == "phone-12").unwrap()), ShapeKind::Monitor);
}

#[test]
fn two_devices_describing_the_same_link_give_one_link() {
    let both = format!("{CDP}\nacc-sw1#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\ncore-sw1         Gig 1/0/48        120             R S I  C9500     Gig 1/0/1\n");
    let t = parse(&both, "");
    assert_eq!(t.links.len(), 4, "the core/acc-sw1 link appears once: {:#?}", t.links);
}

#[test]
fn cdp_detail_gives_ip_platform_and_ports() {
    let text = "-------------------------
Device ID: dist-sw2.example.net
Entry address(es):
  IP address: 10.0.0.12
Platform: cisco WS-C3850-24P,  Capabilities: Router Switch IGMP
Interface: GigabitEthernet1/0/3,  Port ID (outgoing port): TenGigabitEthernet1/1/4
Holdtime : 133 sec
-------------------------
Device ID: acc-sw9
Entry address(es):
  IP address: 10.0.0.19
Platform: cisco C9200L-24P-4G,  Capabilities: Switch IGMP
Interface: GigabitEthernet1/0/4,  Port ID (outgoing port): GigabitEthernet1/0/24
";
    let t = parse(text, "core1");
    assert_eq!(t.links.len(), 2);
    assert_eq!(t.links[0], Link { a: "core1".into(), a_port: "Gi1/0/3".into(), b: "dist-sw2".into(), b_port: "Te1/1/4".into(), ..Default::default() });
    let d = t.devices.iter().find(|d| d.name == "dist-sw2").unwrap();
    assert_eq!((d.ip.as_str(), d.platform.as_str()), ("10.0.0.12", "WS-C3850-24P"));
}

#[test]
fn lldp_table_and_detail() {
    let table = "sw-a#show lldp neighbors
Capability codes:
    (R) Router, (B) Bridge, (T) Telephone

Device ID           Local Intf     Hold-time  Capability      Port ID
sw-b.lab            Gi1/0/1        120        B,R             Gi1/0/2
ap-3                Gi1/0/9        120        W               aabb.ccdd.eeff

Total entries displayed: 2
";
    let t = parse(table, "");
    assert_eq!(t.links.len(), 2, "{:#?}", t.links);
    assert_eq!(t.links[0], Link { a: "sw-a".into(), a_port: "Gi1/0/1".into(), b: "sw-b".into(), b_port: "Gi1/0/2".into(), ..Default::default() });
    let detail = "------------------------------------------------
Local Intf: Gi1/0/5
Chassis id: 0011.2233.4455
Port id: Gi0/1
Port Description: uplink
System Name: sw-c.example.com

System Description:
Cisco IOS Software
Time remaining: 100 seconds
System Capabilities: B,R
Enabled Capabilities: B,R
Management Addresses:
    IP: 10.1.1.3
";
    let d = parse(detail, "sw-a");
    assert_eq!(d.links.len(), 1);
    assert_eq!((d.links[0].b.as_str(), d.links[0].b_port.as_str(), d.links[0].a_port.as_str()), ("sw-c", "Gi0/1", "Gi1/0/5"));
    assert_eq!(d.devices.iter().find(|x| x.name == "sw-c").unwrap().ip, "10.1.1.3");
}

#[test]
fn vendor_stencils_are_used_only_for_exact_model_matches_and_only_when_asked() {
    use crate::stencils::CustomStencil;
    use crate::vsdx_read::StencilItem;
    let detail = "-------------------------
Device ID: dist-sw2
IP address: 10.0.0.12
Platform: cisco WS-C3850-24P,  Capabilities: Router Switch IGMP
Interface: GigabitEthernet1/0/3,  Port ID (outgoing port): TenGigabitEthernet1/1/4
-------------------------
Device ID: acc-sw9
IP address: 10.0.0.19
Platform: cisco C9200L-24P-4G,  Capabilities: Switch IGMP
Interface: GigabitEthernet1/0/4,  Port ID (outgoing port): GigabitEthernet1/0/24
";
    let t = parse(detail, "core1");
    let mut art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    art.size = vec2(72.0, 40.0);
    let item = |n: &str| StencilItem { name: n.into(), shape: art.clone(), images: Default::default() };
    let stencils = vec![CustomStencil { name: "Cisco: Switches".into(), items: vec![item("C9200L-24P-4G"), item("C9200L-24P")], bundled: true }];
    let m = stencil_matches(&t, &stencils);
    // Stencils with views: the front one is chosen, whatever the order.
    let views = vec![CustomStencil { name: "Cisco: Catalyst 9300".into(), items: vec![item("C9300-24P Rear"), item("C9300-24P Front"), item("C9300-48P Rear")], bundled: true }];
    let ask = |model: &str| {
        let t = parse(&format!("-----\nDevice ID: x\nPlatform: cisco {model},  Capabilities: Switch\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi1/0/2\n"), "core");
        let i = t.devices.iter().position(|d| d.name == "x").unwrap();
        stencil_matches(&t, &views)[i]
    };
    assert_eq!(ask("C9300-24P"), Some((0, 1)), "front view preferred over rear");
    assert_eq!(ask("C9300-48P"), Some((0, 2)), "a rear-only stencil is still the only option");
    assert_eq!(ask("C9300-24U"), None);
    let hit = |name: &str| m[t.devices.iter().position(|d| d.name == name).unwrap()];
    assert_eq!(hit("acc-sw9"), Some((0, 0)), "exact model name matches");
    assert_eq!(hit("dist-sw2"), None, "WS-C3850-24P isn't in any stencil");
    assert_eq!(hit("core1"), None, "no model known, stays generic");
    // Default: generic icons. Opt in: the matched device takes the stencil's artwork.
    let mut generic = Document::blank();
    build_page(&mut generic, 0, &t, Routing::RightAngle);
    assert!(generic.pages[0].shapes.iter().all(|s| s.kind != ShapeKind::Custom));
    let picks: Vec<Option<StencilItem>> = m.iter().map(|x| x.map(|(si, ii)| stencils[si].items[ii].clone())).collect();
    let mut vendor = Document::blank();
    build_page_with(&mut vendor, 0, &t, Routing::RightAngle, &picks);
    let custom: Vec<&Shape> = vendor.pages[0].shapes.iter().filter(|s| s.kind == ShapeKind::Custom).collect();
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].text, "acc-sw9");
    assert!(custom[0].data.iter().any(|d| d.label == "Model" && d.value == "C9200L-24P-4G"));
    assert_eq!(vendor.pages[0].connectors.len(), 2);
}

#[test]
fn a_big_network_with_huge_pictures_doesnt_overlap_and_wraps_into_rows() {
    use crate::vsdx_read::StencilItem;
    let mut csv = String::from("Device,Port,Neighbor,Neighbor Port\n");
    for n in 1..=30 {
        csv.push_str(&format!("core,Gi1/0/{n},sw{n:02},Gi0/1\n"));
    }
    let mut t = parse(&csv, "");
    for d in &mut t.devices {
        d.ip = "10.0.0.1".into();
    }
    assert_eq!(t.devices.len(), 31);
    let mut art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    art.size = vec2(2000.0, 1500.0);
    let pick = Some(StencilItem { name: "huge".into(), shape: art, images: Default::default() });
    let picks = vec![pick; 31];
    let mut doc = Document::blank();
    build_page_with(&mut doc, 0, &t, Routing::RightAngle, &picks);
    let p = &doc.pages[0];
    assert_eq!(p.shapes.len(), 31);
    // Pictures were shrunk to the box, proportions kept (2000:1500 = 4:3).
    for s in &p.shapes {
        assert!(s.size.x <= 150.01 && s.size.y <= 100.01, "{:?}", s.size);
        assert!((s.size.x / s.size.y - 4.0 / 3.0).abs() < 0.01);
    }
    // Nothing overlaps (each device also gets room underneath for its name and address).
    for (i, a) in p.shapes.iter().enumerate() {
        for b in &p.shapes[i + 1..] {
            let ra = a.bounds();
            let rb = b.bounds();
            assert!(!ra.intersects(rb), "{} overlaps {}", a.text, b.text);
            let below = eframe::egui::Rect::from_min_max(ra.min, pos2(ra.max.x, ra.max.y + 40.0));
            assert!(!below.intersects(rb), "{}'s name would run into {}", a.text, b.text);
        }
    }
    // The 30 switches wrapped onto several rows and the page grew taller; the page stays near 1500 wide.
    let mut rows: Vec<i32> = p.shapes.iter().filter(|s| s.text.starts_with("sw")).map(|s| s.center.y.round() as i32).collect();
    rows.sort();
    rows.dedup();
    assert!(rows.len() >= 3, "wrapped rows: {rows:?}");
    let size = p.size();
    assert!(size.x <= 1600.0, "{size:?}");
    assert!(p.shapes.iter().all(|s| s.bounds().min.x >= 0.0 && s.bounds().max.x <= size.x && s.bounds().max.y + 40.0 <= size.y), "everything is on the page: {size:?}");
    assert!(size.y > 8.5 * PX_PER_INCH);
    // The address shows under each name.
    assert!(p.data_graphics.iter().any(|g| g == "IP address"));
}

#[test]
fn a_core_with_many_switches_keeps_its_port_labels_next_to_the_switches() {
    let mut csv = String::from("Device,Port,Neighbor,Neighbor Port\n");
    for n in 1..=26 {
        csv.push_str(&format!("core,Gi1/0/{n},sw{n:02},Te1/1/1\n"));
        // Every switch has a second uplink to the core.
        csv.push_str(&format!("core,Gi1/1/{n},sw{n:02},Te1/1/2\n"));
    }
    let t = parse(&csv, "");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    let p = &doc.pages[0];
    assert_eq!(p.connectors.len(), 52);
    // The two uplinks of a switch attach at different spots (they used to coincide).
    for n in 1..=26 {
        let name = format!("sw{n:02}");
        let sw = p.shapes.iter().find(|s| s.text == name).unwrap().id;
        let ends: Vec<eframe::egui::Pos2> = p.connectors.iter().filter(|c| c.to.glued_shape() == Some(sw)).map(|c| p.connector_ends(c).1.0).collect();
        assert_eq!(ends.len(), 2, "{name} has two uplinks");
        assert!(ends[0].distance(ends[1]) > 20.0, "{name}'s uplinks run apart: {ends:?}");
    }
    let spots = crate::netdocs::port_label_layout(p);
    let core = p.shapes.iter().find(|s| s.text == "core").unwrap().center;
    let mut boxes: Vec<eframe::egui::Rect> = Vec::new();
    for c in &p.connectors {
        let (up, own) = spots[&c.id];
        let sw = c.to.glued_shape().and_then(|id| p.shape(id)).unwrap().center;
        assert!((up.y - own.y).abs() < 0.5, "the two port names of a link are in one row");
        let device_x = c.to.glued_shape().and_then(|id| p.shape(id)).unwrap().center.x;
        assert!((own.x - device_x).abs() < (up.x - device_x).abs(), "the switch's own port name ({}) is nearer the switch than the upstream one ({})", c.end_label, c.start_label);
        assert!(own.distance(sw) < up.distance(core), "labels are by the switch, not crammed round the core");
        assert!(up.distance(core) > 60.0, "nothing piles up on the core: {up:?} vs {core:?}");
        for (spot, label) in [(up, &c.start_label), (own, &c.end_label)] {
            boxes.push(eframe::egui::Rect::from_center_size(spot, vec2(label.chars().count() as f32 * 5.5 + 7.0, 12.0)));
        }
    }
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(!a.intersects(*b), "two port labels overlap: {a:?} {b:?}");
        }
    }
}

#[test]
fn ips_and_ports_can_be_left_off_for_a_basic_view() {
    let detail = "-------------------------
Device ID: dist-sw2
IP address: 10.0.0.12
Platform: cisco WS-C3850-24P,  Capabilities: Router Switch IGMP
Interface: GigabitEthernet1/0/3,  Port ID (outgoing port): TenGigabitEthernet1/1/4
";
    let t = parse(detail, "core1");
    let mut full = Document::blank();
    build_page_opts(&mut full, 0, &t, Routing::RightAngle, &[], Include::default());
    let p = &full.pages[0];
    assert_eq!((p.connectors[0].start_label.as_str(), p.connectors[0].end_label.as_str()), ("Gi1/0/3", "Te1/1/4"));
    assert!(p.shapes.iter().any(|s| s.data.iter().any(|d| d.label == "IP address")));
    assert!(p.data_graphics.iter().any(|g| g == "IP address"));

    let mut basic = Document::blank();
    build_page_opts(&mut basic, 0, &t, Routing::RightAngle, &[], Include { ips: false, ports: false, ..Include::default() });
    let b = &basic.pages[0];
    assert!(b.connectors.iter().all(|c| c.start_label.is_empty() && c.end_label.is_empty()), "no port labels");
    assert!(b.shapes.iter().all(|s| s.data.iter().all(|d| d.label != "IP address")), "no addresses");
    assert!(b.data_graphics.is_empty());
    assert_eq!((b.shapes.len(), b.connectors.len()), (2, 1), "the topology itself is unchanged");

    // Ports on, IPs off.
    let mut mixed = Document::blank();
    build_page_opts(&mut mixed, 0, &t, Routing::RightAngle, &[], Include { ips: false, ports: true, ..Include::default() });
    assert_eq!(mixed.pages[0].connectors[0].start_label, "Gi1/0/3");
    assert!(mixed.pages[0].data_graphics.is_empty());
}

#[test]
fn real_detail_output_with_symbols_and_odd_lines_doesnt_crash() {
    let text = "core-sw1#show cdp neighbors detail
-------------------------
Device ID: dist-sw2.example.net
Entry address(es):
  IP address: 10.0.0.12
Platform: cisco WS-C3850-24P,  Capabilities: Router Switch IGMP
Interface: GigabitEthernet1/0/3,  Port ID (outgoing port): TenGigabitEthernet1/1/4
Holdtime : 133 sec

Version :
Cisco IOS Software [Fuji], Catalyst L3 Switch Software (CAT3K_CAA-UNIVERSALK9-M), Version 16.9.4
Technical Support: http://www.cisco.com/techsupport
Copyright \u{a9} 1986-2019 by Cisco Systems, Inc.
\u{2014} \u{2014} \u{2014}
Compiled Thu 22-Aug-19 18:18 by mcpre

advertisement version: 2
Native VLAN: 1
Duplex: full
Management address(es):
  IP address: 10.0.0.12
-------------------------
\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}
Device ID:\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}
Interface:\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}\u{a9}
core\u{a9}#show cdp neighbors
-------------------------
Device ID: acc-sw9
Platform: cisco C9200L-24P-4G,  Capabilities: Switch IGMP
Interface: GigabitEthernet1/0/4,  Port ID (outgoing port): GigabitEthernet1/0/24
";
    let t = parse(text, "");
    assert_eq!(t.links.len(), 2, "{:#?}", t.links);
    assert!(t.devices.iter().any(|d| d.name == "dist-sw2" && d.ip == "10.0.0.12"));
    // Odd pasted text of every kind is survived: symbols at every position, tiny lines, odd separators.
    let mut weird = String::new();
    for key in ["Device ID:", "Interface:", "Platform:", "Local Intf:", "Port id:", "System Name:", "IP:", "Management Addresses", "Capabilities:", "x#show", "#", ">"] {
        for cut in 0..key.len() {
            if key.is_char_boundary(cut) {
                weird.push_str(&format!("{}\u{a9}{}\n", &key[..cut], &key[cut..]));
                weird.push_str(&format!("\u{a9}{}\n", &key[..cut]));
            }
        }
    }
    weird.push_str("Device ID  Local Intrfce  Holdtme  Capability  Platform  Port ID\n\u{a9}\n\u{a9} \u{a9}\n\u{a9} \u{a9} \u{a9}\n1 2 3 4 5\n,,,,\n\u{0}\n-----\n-----\n");
    for chunk in [weird.as_str(), "", "\n\n\n", "-----", "#", "\u{a9}", "Device ID: \nInterface: ,"] {
        let _ = parse(chunk, "\u{a9}host");
        let _ = parse(chunk, "");
    }
    // Whatever was understood can be drawn.
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
}

#[test]
fn dual_uplinks_share_one_line_and_split_on_the_last_drop() {
    let mut csv = String::from("Device,Port,Neighbor,Neighbor Port\n");
    for n in 1..=26 {
        csv.push_str(&format!("core,Gi1/0/{n},sw{n:02},Te1/1/1\ncore,Gi1/1/{n},sw{n:02},Te1/1/2\n"));
    }
    let t = parse(&csv, "");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    let p = &doc.pages[0];
    for n in 1..=26 {
        let sw = p.shapes.iter().find(|s| s.text == format!("sw{n:02}")).unwrap().id;
        let paths: Vec<Vec<eframe::egui::Pos2>> = p.connectors.iter().filter(|c| c.to.glued_shape() == Some(sw)).map(|c| p.connector_path(c)).collect();
        assert_eq!(paths.len(), 2);
        let (a, b) = (&paths[0], &paths[1]);
        assert_eq!(a.len(), b.len(), "sw{n:02}: same turns: {a:?} / {b:?}");
        assert!(a[0].distance(b[0]) < 0.5, "sw{n:02}: both leave the core from one point");
        // Everything but the last bend and the end is the same line.
        let shared = a.iter().zip(b.iter()).filter(|(u, v)| u.distance(**v) < 0.5).count();
        assert!(shared >= a.len() - 2, "sw{n:02}: the runs coincide: {a:?} / {b:?}");
        // The last drops end side by side on the switch.
        let (ea, eb) = (a[a.len() - 1], b[b.len() - 1]);
        assert!(ea.distance(eb) > 5.0 && ea.distance(eb) <= 36.5, "sw{n:02}: {ea:?} {eb:?}");
    }
    // Still two separate connectors, each with its own ports, so a Visio file holds ordinary single lines.
    assert_eq!(p.connectors.len(), 52);
    assert!(p.connectors.iter().all(|c| !c.start_label.is_empty() && !c.end_label.is_empty()));
    let follower = p.connectors.iter().find(|c| c.parallel.is_some()).unwrap();
    let json = serde_json::to_string(&doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert!(back.pages[0].connectors.iter().any(|c| c.id == follower.id && c.parallel == follower.parallel && c.bundle_end == follower.bundle_end));
    crate::vsdx_write::write(&doc, &std::env::temp_dir().join("ds_bundle.vsdx")).unwrap();
    assert_eq!(crate::vsdx_check::validate(&std::env::temp_dir().join("ds_bundle.vsdx")), Vec::<String>::new());
}

#[test]
fn table_and_detail_together_dont_double_links_and_no_line_floats() {
    // The same links listed twice: in the table (abbreviated ports) and in the detail (full names).
    let both = "DEMOLAND-Core#show cdp neighbors
Device ID        Local Intrfce     Holdtme    Capability  Platform  Port ID
DEMO-Core        Twe 1/0/46        162             R S I  C9606R    Fif 2/5/0/10
DEMO-Core        Twe 2/0/46        151             R S I  C9606R    Fif 1/5/0/10
SITE-DB-Lighthouse.DEMOLAND
                 Twe 2/0/3         153              S I   C9300X-48 Twe 1/1/8
12A3456AB00C7    Twe 1/0/45        179               R    M4350-24F 1/0/25
SITE-Grill.DEMOLAND
                 Twe 2/0/26        134              S I   C9200CX-8 Ten 1/1/2
Total cdp entries displayed : 5
DEMOLAND-Core#show cdp neighbors detail
-------------------------
Device ID: DEMO-Core
Entry address(es):
  IP address: 10.1.0.1
Platform: cisco C9606R,  Capabilities: Router Switch IGMP
Interface: TwentyFiveGigE1/0/46,  Port ID (outgoing port): FiftyGigE2/5/0/10
-------------------------
Device ID: DEMO-Core
Entry address(es):
  IP address: 10.1.0.1
Platform: cisco C9606R,  Capabilities: Router Switch IGMP
Interface: TwentyFiveGigE2/0/46,  Port ID (outgoing port): FiftyGigE1/5/0/10
-------------------------
Device ID: SITE-DB-Lighthouse.DEMOLAND
Entry address(es):
  IP address: 10.20.10.86
Platform: cisco C9300X-48HX,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE2/0/3,  Port ID (outgoing port): TwentyFiveGigE1/1/8
-------------------------
Device ID: 12A3456AB00C7
Entry address(es):
  IPv6 address: FE80::200:5EFF:FE00:5301  (link-local)
  IP address: 10.20.35.2
Platform: M4350-24F4V,  Capabilities: Router
Interface: TwentyFiveGigE1/0/45,  Port ID (outgoing port): 1/0/25
-------------------------
Device ID: SITE-Grill.DEMOLAND
Entry address(es):
  IP address: 10.20.10.184
Platform: cisco C9200CX-8UXG-2X,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE2/0/26,  Port ID (outgoing port): TenGigabitEthernet1/1/2
";
    let t = parse(both, "");
    assert_eq!(t.links.len(), 5, "each link once, not once per format: {:#?}", t.links);
    assert_eq!(t.links.iter().filter(|l| l.b == "DEMO-Core").count(), 2);
    // Four parallel links between two devices, plus the table above.
    let mut csv = String::from("Device,Port,Neighbor,Neighbor Port\n");
    for n in 1..=4 {
        csv.push_str(&format!("core,Hu1/0/{n},dist,Hu2/0/{n}\n"));
    }
    csv.push_str("core,Gi1/0/9,edge,Gi0/1\ndist,Gi1/0/9,acc1,Gi0/1\ndist,Gi1/0/10,acc2,Gi0/1\n");
    for text in [t, parse(&csv, "")] {
        let mut doc = Document::blank();
        build_page(&mut doc, 0, &text, Routing::RightAngle);
        let p = &doc.pages[0];
        for c in &p.connectors {
            let path = p.connector_path(c);
            for (end, which) in [(&c.from, path[0]), (&c.to, path[path.len() - 1])] {
                let s = p.shape(end.glued_shape().unwrap()).unwrap();
                let (_, dist, _, _) = s.nearest_edge(which);
                assert!(dist < 3.0, "a line ends {dist:.1}px from its device ({} - {}): {path:?}", c.start_label, c.end_label);
            }
        }
    }
}

#[test]
fn the_root_device_can_be_given_a_model_to_find_its_stencil() {
    use crate::stencils::CustomStencil;
    use crate::vsdx_read::StencilItem;
    let text = "DEMOLAND-Core#show cdp neighbors detail
-------------------------
Device ID: acc-sw9
Platform: cisco C9200L-24P-4G,  Capabilities: Switch IGMP
Interface: TwentyFiveGigE2/0/4,  Port ID (outgoing port): TwentyFiveGigE1/1/8
";
    let mut t = parse(text, "");
    assert_eq!(t.root.as_deref(), Some("DEMOLAND-Core"));
    let root_idx = |t: &Topology| t.devices.iter().position(|d| d.name == "DEMOLAND-Core").unwrap();
    assert!(t.devices[root_idx(&t)].platform.is_empty(), "the output never says what the root device is");
    let art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    let item = |n: &str| StencilItem { name: n.into(), shape: art.clone(), images: Default::default() };
    let stencils = vec![CustomStencil { name: "Cisco: Cores".into(), items: vec![item("C9606R Rear"), item("C9606R Front")], bundled: true }];
    assert_eq!(stencil_matches(&t, &stencils)[root_idx(&t)], None);
    apply_root_model(&mut t, "  C9606R ");
    assert_eq!(stencil_matches(&t, &stencils)[root_idx(&t)], Some((0, 1)), "typed model finds the front view");
    apply_root_model(&mut t, "");
    assert_eq!(t.devices[root_idx(&t)].platform, "C9606R", "an empty box leaves it alone");
    // With a hint instead of a prompt, the hint is the root.
    let t2 = parse("-----\nDevice ID: x\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi0/1\n", "edge1");
    assert_eq!(t2.root.as_deref(), Some("edge1"));
    // CSV doesn't say which device is the root.
    assert_eq!(parse("a,Gi1,b,Gi2\n", "").root, None);
}


/// A made-up neighbor table in the shape of a big two-member stack ("DEMOLAND-Core"): 47 links, members 1 and 2.
fn demoland_text() -> String {
    // (device, local port, capabilities, platform, remote port)
    let rows: [(&str, &str, &str, &str, &str); 46] = [
        ("SITE-DB-Lighthouse.DEMOLAND", "Twe 2/0/3", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Lighthouse.DEMOLAND", "Twe 1/0/3", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-DB-Waterfront.DEMOLAND", "Twe 2/0/12", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Meadow.DEMOLAND", "Twe 2/0/14", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Meadow.DEMOLAND", "Twe 1/0/14", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-DB-Waterfront.DEMOLAND", "Twe 1/0/12", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-ShopsNorth.DEMOLAND", "Twe 2/0/6", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-ShopsNorth.DEMOLAND", "Twe 1/0/6", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-DB-Picnic.DEMOLAND", "Twe 2/0/5", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Picnic.DEMOLAND", "Twe 1/0/5", "S I", "C9300X-48", "Twe 1/1/7"),
        ("DEMO-Core", "Twe 1/0/46", "R S I", "C9606R", "Fif 2/5/0/10"),
        ("DEMO-Core", "Twe 2/0/46", "R S I", "C9606R", "Fif 1/5/0/10"),
        ("SITE-Lakeside.DEMOLAND", "Twe 2/0/10", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Garden.DEMOLAND", "Twe 2/0/11", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-Lakeside.DEMOLAND", "Twe 1/0/10", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-DB-Garden.DEMOLAND", "Twe 1/0/11", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-NorthGatehouse.DEMOLAND", "Twe 2/0/19", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-NorthGatehouse.DEMOLAND", "Twe 1/0/19", "S I", "C9300X-48", "Twe 1/1/7"),
        ("12A3456AB00C7", "Twe 1/0/45", "R", "M4350-24F", "1/0/25"),
        ("SITE-B20-IDF.DEMOLAND", "Twe 2/0/40", "S I", "C9300X-48", "Twe 2/1/8"),
        ("SITE-B20-IDF.DEMOLAND", "Twe 1/0/40", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-Ent-Admin.DEMOLAND", "Twe 2/0/2", "S I", "C9300X-48", "Twe 2/1/8"),
        ("SITE-Ent-Admin.DEMOLAND", "Twe 1/0/2", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Orchard.DEMOLAND", "Twe 2/0/7", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Observatory.DEMOLAND", "Twe 2/0/8", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Orchard.DEMOLAND", "Twe 1/0/7", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-DB-Observatory.DEMOLAND", "Twe 1/0/8", "S I", "C9300X-48", "Twe 1/1/7"),
        ("12A3456CD0089", "Twe 2/0/45", "R", "M4350-24F", "1/0/25"),
        ("SITE-Grill.DEMOLAND", "Twe 2/0/26", "S I", "C9200CX-8", "Ten 1/1/2"),
        ("SITE-DB-Fountains.DEMOLAND", "Twe 2/0/17", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Fountains.DEMOLAND", "Twe 1/0/17", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-Diner.DEMOLAND", "Twe 2/0/28", "S I", "C9200CX-8", "Ten 1/1/2"),
        ("SITE-Ent-Retail.DEMOLAND", "Twe 2/0/1", "S I", "C9300X-48", "Twe 2/1/8"),
        ("SITE-Ent-Retail.DEMOLAND", "Twe 1/0/1", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-Kiosk.DEMOLAND", "Twe 2/0/32", "S I", "C9200CX-8", "Ten 1/1/2"),
        ("SITE-Lighthouse-Maint.DEMOLAND", "Twe 2/0/4", "S I", "C9200CX-8", "Ten 1/1/2"),
        ("SITE-Lighthouse-Maint.DEMOLAND", "Twe 1/0/4", "S I", "C9200CX-8", "Ten 1/1/1"),
        ("SITE-DB-Hilltop.DEMOLAND", "Twe 2/0/16", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-Hilltop.DEMOLAND", "Twe 1/0/16", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-DB-ExhibitionHallA.DEMOLAND", "Twe 2/0/15", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-ExhibitionHallA.DEMOLAND", "Twe 1/0/15", "S I", "C9300X-48", "Twe 1/1/7"),
        ("SITE-B20-MDF-R3.DEMOLAND", "Twe 2/0/41", "S I", "C9300X-48", "Twe 2/1/8"),
        ("SITE-B20-MDF-R3.DEMOLAND", "Twe 1/0/41", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-B20-MDF-R1.DEMOLAND", "Twe 2/0/42", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-B20.DEMOLAND", "Twe 2/0/13", "S I", "C9300X-48", "Twe 1/1/8"),
        ("SITE-DB-B20.DEMOLAND", "Twe 1/0/13", "S I", "C9300X-48", "Twe 1/1/7"),
    ];
    let mut text = String::from("DEMOLAND-Core#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\n");
    for (dev, local, caps, platform, remote) in rows {
        // Long device IDs wrap onto their own line, as Cisco switches print them.
        if dev.len() > 16 {
            text.push_str(&format!("{dev}\n                 {local:<17} 150              {caps}   {platform} {remote}\n"));
        } else {
            text.push_str(&format!("{dev:<16} {local:<17} 150              {caps}   {platform} {remote}\n"));
        }
    }
    text.push_str("SITE-B20-MDF-R1.DEMOLAND\n                 Twe 1/0/42        131              S I   C9300X-48 Twe 1/1/7\n");
    text.push_str("\nTotal cdp entries displayed : 47\n");
    text
}

/// Every line ends on its device, and nothing overlaps (frames and a device's own pieces aside).
fn assert_clean(p: &Page) {
    for c in &p.connectors {
        let path = p.connector_path(c);
        for (end, at) in [(&c.from, path[0]), (&c.to, path[path.len() - 1])] {
            let s = p.shape(end.glued_shape().unwrap()).unwrap();
            assert!(s.nearest_edge(at).1 < 3.0, "a line ends away from its device: {} - {}", c.start_label, c.end_label);
        }
    }
    for (i, a) in p.shapes.iter().enumerate() {
        for b in &p.shapes[i + 1..] {
            if a.kind == ShapeKind::Container || b.kind == ShapeKind::Container || (a.group.is_some() && a.group == b.group) {
                continue;
            }
            assert!(!a.bounds().intersects(b.bounds()), "{:?} overlaps {:?}", a.text, b.text);
        }
    }
    for frame in p.shapes.iter().filter(|s| s.kind == ShapeKind::Container) {
        let base = frame.text.trim_end_matches(" stack");
        for s in p.shapes.iter().filter(|s| s.kind != ShapeKind::Container && s.bounds().intersects(frame.bounds())) {
            let host = s.data.iter().find(|d| d.label == "Hostname").map(|d| d.value.as_str()).unwrap_or(&s.text);
            assert!(host.starts_with(base) || s.text.starts_with(base), "the frame \"{}\" runs into {:?}", frame.text, host);
        }
    }
    let size = p.size();
    // Rows wrap near 1500 px; a laned drawing with dozens of links is wider, because the gaps beside the devices hold a line for every link.
    assert!(size.x <= 2100.0, "rows wrap near 1500 px: {size:?}");
    assert!(p.shapes.iter().all(|s| s.bounds().min.x >= 0.0 && s.bounds().max.x <= size.x && s.bounds().max.y <= size.y));
}

#[test]
fn stacks_are_detected_from_the_first_interface_number() {
    let t = parse(&demoland_text(), "");
    assert_eq!(t.links.len(), 47);
    assert_eq!(t.root.as_deref(), Some("DEMOLAND-Core"));
    let dev = |n: &str| t.devices.iter().find(|d| d.name == n).unwrap();
    assert_eq!((dev("DEMOLAND-Core").members.clone(), dev("DEMOLAND-Core").port_numbers), (vec![1, 2], 3), "the root is a two-member stack");
    let stacks: std::collections::BTreeSet<&str> = t.devices.iter().filter(|d| d.members.len() >= 2 && d.name != "DEMOLAND-Core").map(|d| d.name.as_str()).collect();
    assert_eq!(stacks, ["SITE-Ent-Admin", "SITE-Ent-Retail", "SITE-B20-IDF", "SITE-B20-MDF-R3", "DEMO-Core"].into());
    assert_eq!(dev("DEMO-Core").port_numbers, 4, "2/5/0/10 has four numbers");
    assert_eq!(dev("SITE-B20-IDF").port_numbers, 3);
    assert_eq!(dev("SITE-DB-Lighthouse").members, vec![1], "one member: not a stack");
    // The root's own model isn't in the output, but a switch's is.
    assert_eq!(dev("SITE-DB-Lighthouse").platform, "C9300X-48");
}

#[test]
fn grouped_root_is_one_device_and_downstream_stacks_get_an_outline_and_a_note() {
    let t = parse(&demoland_text(), "");
    let mut doc = Document::blank();
    build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &[], Include::default());
    let p = &doc.pages[0];
    assert_eq!(p.connectors.len(), 47);
    assert_eq!(p.shapes.iter().filter(|s| s.text == "DEMOLAND-Core").count(), 1, "one root device");
    assert!(!p.shapes.iter().any(|s| s.text.starts_with("DEMOLAND-Core (")));
    assert!(!p.shapes.iter().any(|s| s.kind == ShapeKind::Container), "no frame when grouped");
    // Five downstream stacks: each one device with an outline and a "2x" note, all grouped together.
    let notes: Vec<&Shape> = p.shapes.iter().filter(|s| s.text == "2x").collect();
    assert_eq!(notes.len(), 5);
    for n in notes {
        assert_eq!(p.shapes.iter().filter(|s| s.group == n.group).count(), 3, "outline, device and note");
    }
    // The root's links keep the member numbers in their port names.
    assert!(p.connectors.iter().any(|c| c.start_label == "Twe1/0/46") && p.connectors.iter().any(|c| c.start_label == "Twe2/0/46"));
    assert_clean(p);
}

#[test]
fn separate_members_get_their_own_boxes_inside_a_stack_frame() {
    let t = parse(&demoland_text(), "");
    let mut doc = Document::blank();
    build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &[], Include { stack: true, ..Include::default() });
    let p = &doc.pages[0];
    assert_eq!(p.connectors.len(), 47, "the choice only changes how things are drawn");
    let m1 = p.shapes.iter().find(|s| s.text == "DEMOLAND-Core (1)").expect("member 1");
    let m2 = p.shapes.iter().find(|s| s.text == "DEMOLAND-Core (2)").expect("member 2");
    assert!(!p.shapes.iter().any(|s| s.text == "DEMOLAND-Core"), "no single root box");
    assert!((m1.center.y - m2.center.y).abs() < 0.5 && (m1.center.x - m2.center.x).abs() > 100.0, "side by side");
    let frame = p.shapes.iter().find(|s| s.kind == ShapeKind::Container).expect("the stack frame");
    assert!(frame.text.contains("stack") && frame.bounds().contains(m1.center) && frame.bounds().contains(m2.center));
    // Every downstream switch with two uplinks has one into each member, not two into the same box.
    let into = |name: &str| -> Vec<u64> {
        let id = p.shapes.iter().find(|s| s.text == name).unwrap().id;
        p.connectors.iter().filter(|c| c.to.glued_shape() == Some(id)).filter_map(|c| c.from.glued_shape()).collect()
    };
    let mut ends = into("SITE-DB-Lighthouse");
    ends.sort();
    let mut want = vec![m1.id, m2.id];
    want.sort();
    assert_eq!(ends, want);
    // Port names still say which member each link lands on.
    let labels: Vec<&str> = p.connectors.iter().filter(|c| c.from.glued_shape() == Some(m2.id)).map(|c| c.start_label.as_str()).collect();
    assert!(labels.iter().all(|l| l.starts_with("Twe2/")) && labels.len() >= 20, "{labels:?}");
    assert_clean(p);
}

#[test]
fn a_side_by_side_stack_gets_its_address_in_the_middle_and_port_names_on_the_outer_sides() {
    let mut t = parse(&demoland_text(), "");
    apply_root_ip(&mut t, "10.9.0.1");
    let mut doc = Document::blank();
    build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &[], Include { stack: true, ..Include::default() });
    let p = &doc.pages[0];
    let m1 = p.shapes.iter().find(|s| s.text == "DEMOLAND-Core (1)").unwrap().clone();
    let m2 = p.shapes.iter().find(|s| s.text == "DEMOLAND-Core (2)").unwrap().clone();
    let holder = [&m1, &m2].into_iter().find(|s| s.data.iter().any(|d| d.label == "IP address" && d.value == "10.9.0.1")).expect("the address is held by one member");
    // Its block is centered under the whole stack, not under that one member.
    let (at, w) = crate::datalink::data_anchor_in(p, holder);
    let middle = (m1.center.x + m2.center.x) / 2.0;
    assert!((at.x + w / 2.0 - middle).abs() < 1.0, "block center {} vs stack middle {middle}", at.x + w / 2.0);
    assert!((at.x + w / 2.0 - holder.center.x).abs() > 50.0, "and so away from the member that holds it");
    assert!(w > m1.bounds().width() * 1.5, "as wide as the stack");
    // A small stack (few links per member), so port names sit beside each line at the stack, not at the far device.
    let mut small = String::from("Core#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\n");
    for (k, name) in ["acc-a", "acc-b", "acc-c"].iter().enumerate() {
        for member in [1, 2] {
            small.push_str(&format!("{name}.lan  Twe {member}/0/{}  150  S I  C9200  Gi1/0/{}\n", k + 1, 48 + member));
        }
    }
    let t2 = parse(&small, "");
    let mut doc2 = Document::blank();
    build_page_opts(&mut doc2, 0, &t2, Routing::RightAngle, &[], Include { stack: true, ..Include::default() });
    let p2 = &doc2.pages[0];
    let (l, r) = (p2.shapes.iter().find(|s| s.text == "Core (1)").unwrap().clone(), p2.shapes.iter().find(|s| s.text == "Core (2)").unwrap().clone());
    let spots = crate::netdocs::port_label_layout(p2);
    let middle = (l.center.x + r.center.x) / 2.0;
    let (mut outer, mut total) = (0, 0);
    for c in &p2.connectors {
        let Some(&(a, b)) = spots.get(&c.id) else { continue };
        let path = p2.connector_path(c);
        let n = path.len();
        let leaves_vertically = |from: eframe::egui::Pos2, next: eframe::egui::Pos2| (next.y - from.y).abs() > (next.x - from.x).abs();
        for (k, (end, spot)) in [(&c.from, a), (&c.to, b)].into_iter().enumerate() {
            let Some(sid) = end.glued_shape() else { continue };
            // Only lines that leave the member straight down or up have an "outer side" to speak of.
            let vertical = if k == 0 { leaves_vertically(path[0], path[1]) } else { leaves_vertically(path[n - 1], path[n - 2]) };
            if !vertical {
                continue;
            }
            if sid == l.id {
                total += 1;
                outer += usize::from(spot.x < l.center.x + 1.0);
            } else if sid == r.id {
                total += 1;
                outer += usize::from(spot.x > r.center.x - 1.0);
            }
        }
    }
    let _ = middle;
    assert!(total >= 2, "some links leave the members vertically: {total}");
    assert!(outer == total, "{outer} of {total} member port names (on lines leaving them vertically) sit on the outer side");
    assert_clean(p);
}

#[test]
fn stencil_stacks_are_stacked_pictures_or_side_by_side_members() {
    use crate::vsdx_read::StencilItem;
    let t = parse(&demoland_text(), "");
    let mut art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    art.size = vec2(440.0, 44.0);
    let item = StencilItem { name: "switch".into(), shape: art, images: Default::default() };
    let picks: Vec<Option<StencilItem>> = t.devices.iter().map(|_| Some(item.clone())).collect();
    for stack in [false, true] {
        let mut doc = Document::blank();
        build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &picks, Include { stack, ..Include::default() });
        let p = &doc.pages[0];
        assert_eq!(p.connectors.len(), 47);
        let by_host = |h: &str| -> Vec<&Shape> { p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname" && d.value == h)).collect() };
        // Three numbers in the interface (2/1/8): two pictures one on top of the other, grouped as one object.
        let idf = by_host("SITE-B20-IDF");
        assert_eq!(idf.len(), 2);
        assert_eq!(idf[0].group, idf[1].group);
        assert!(idf[0].group.is_some() && (idf[0].center.x - idf[1].center.x).abs() < 0.5 && (idf[0].center.y - idf[1].center.y).abs() > 10.0, "stacked vertically");
        assert!(idf.iter().all(|s| s.size.x <= 150.01 && s.size.y <= 50.0), "the whole stack fits the picture box: {:?}", idf[0].size);
        // Each line ends on the picture of its own switch (2/1/8 is on switch 2), top picture first, and the pairs of names still sit in one box.
        let mut tops = idf.clone();
        tops.sort_by(|a, b| a.center.y.total_cmp(&b.center.y));
        for (k, pic) in tops.iter().enumerate() {
            let own: Vec<&str> = p.connectors.iter().filter_map(|c| if c.to.glued_shape() == Some(pic.id) { Some(c.end_label.as_str()) } else if c.from.glued_shape() == Some(pic.id) { Some(c.start_label.as_str()) } else { None }).collect();
            assert!(!own.is_empty() && own.iter().all(|l| crate::topology::port_numbers(l).first() == Some(&(k as u32 + 1))), "picture {} takes only the lines of switch {}: {own:?}", k + 1, k + 1);
        }
        let spots = crate::netdocs::port_label_layout(p);
        assert!(crate::netdocs::port_label_groups(p, &spots).iter().any(|g| Some(g.shape) == idf[0].group), "one box of names for the whole stack");
        // Four numbers (2/5/0/10): the two members sit side by side, each with its own link.
        let m1 = by_host("DEMO-Core (1)");
        let m2 = by_host("DEMO-Core (2)");
        assert_eq!((m1.len(), m2.len()), (1, 1));
        assert_eq!(m1[0].group, m2[0].group);
        assert!(m1[0].group.is_some() && (m1[0].center.y - m2[0].center.y).abs() < 0.5 && (m1[0].center.x - m2[0].center.x).abs() > 50.0);
        // Side-by-side members of a downstream stack sit in a frame of their own, grouped with it.
        let frame = p.shapes.iter().find(|s| s.kind == ShapeKind::Container && s.text == "DEMO-Core stack").expect("a frame around DEMO-Core's members");
        assert!(frame.bounds().contains(m1[0].center) && frame.bounds().contains(m2[0].center));
        assert_eq!(frame.group, m1[0].group, "the frame moves with its members");
        let links_into = |id: u64| p.connectors.iter().filter(|c| c.to.glued_shape() == Some(id) || c.from.glued_shape() == Some(id)).count();
        assert_eq!((links_into(m1[0].id), links_into(m2[0].id)), (1, 1), "one interface to each member");
        // The root: one picture when grouped, two members when asked.
        let root_pics = p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname" && d.value.starts_with("DEMOLAND-Core"))).count();
        assert_eq!(root_pics, if stack { 2 } else { 1 });
        assert_clean(p);
    }
}

#[test]
fn every_topology_layout_saves_a_file_that_passes_the_visio_check() {
    use crate::vsdx_read::StencilItem;
    let t = parse(&demoland_text(), "");
    let mut art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    art.size = vec2(300.0, 40.0);
    // A stencil picture has an outline, like real vendor shapes do.
    art.paths = vec![GeomPath { pts: vec![pos2(-0.5, -0.5), pos2(0.5, -0.5), pos2(0.5, 0.5), pos2(-0.5, 0.5)], closed: true, fill: true, line: true, fill_color: None, line_color: None, line_width: None }];
    let item = StencilItem { name: "switch".into(), shape: art, images: Default::default() };
    let picks: Vec<Option<StencilItem>> = t.devices.iter().map(|_| Some(item.clone())).collect();
    for (stencils, stack, ips, ports) in [(false, false, true, true), (false, true, true, true), (true, false, true, true), (true, true, true, true), (false, false, false, false), (true, true, false, false)] {
        let mut doc = Document::blank();
        let p: &[Option<StencilItem>] = if stencils { &picks } else { &[] };
        build_page_opts(&mut doc, 0, &t, Routing::RightAngle, p, Include { ips, ports, stack, ..Include::default() });
        let path = std::env::temp_dir().join(format!("ds_topology_{stencils}_{stack}_{ips}_{ports}.vsdx"));
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new(), "stencils={stencils} stack={stack}");
        // And it reads back with every device and link.
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[0].connectors.len(), 47);
        assert_eq!(back.pages[0].shapes.len(), doc.pages[0].shapes.len(), "stencils={stencils} stack={stack}");
    }
}

#[test]
fn a_typed_model_that_misses_gets_suggestions_that_would_match() {
    use crate::stencils::CustomStencil;
    use crate::vsdx_read::StencilItem;
    let art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    let item = |n: &str| StencilItem { name: n.into(), shape: art.clone(), images: Default::default() };
    let stencils = vec![CustomStencil { name: "Cisco: Cores".into(), items: ["C9606R Front", "C9606R Rear", "C9606R-FAN", "C9300X-48HX Front", "C9500-24Y4C Front", "Catalyst 9600"].iter().map(|n| item(n)).collect(), bundled: true }];
    let s = suggest_models("c9606", &stencils);
    assert_eq!(s.first().map(String::as_str), Some("C9606R"), "{s:?}");
    assert_eq!(suggest_models("C9606 R", &stencils).first().map(String::as_str), Some("C9606R"));
    assert_eq!(suggest_models("C9606T", &stencils).first().map(String::as_str), Some("C9606R"), "one letter off");
    assert!(suggest_models("C9300X", &stencils).contains(&"C9300X-48HX".to_string()));
    assert!(suggest_models("zzzz", &stencils).is_empty());
    // A number or a piece from the middle of the name finds it too: "9500" needs no leading C.
    let s9500 = suggest_models("9500", &stencils);
    assert_eq!(s9500, vec!["C9500-24Y4C".to_string()], "{s9500:?}");
    assert!(suggest_models("9500-24", &stencils).contains(&"C9500-24Y4C".to_string()));
    assert!(suggest_models("c9500", &stencils).contains(&"C9500-24Y4C".to_string()));
    assert!(suggest_models("9600", &stencils).contains(&"Catalyst 9600".to_string()), "a model number inside a longer name");
    assert!(suggest_models("48hx", &stencils).contains(&"C9300X-48HX".to_string()));
    // Even one or two characters find names (the list is cut to ten and narrows as more is typed).
    assert_eq!(suggest_models("95", &stencils), vec!["C9500-24Y4C".to_string()]);
    assert!(suggest_models("9", &stencils).len() >= 4 && suggest_models("9", &stencils).len() <= 10);
    assert!(suggest_models("", &stencils).is_empty());
    let many = CustomStencil { name: "Many".into(), items: (1..=30).map(|k| item(&format!("C95{k:02}-X Front"))).collect(), bundled: true };
    assert_eq!(suggest_models("c9", std::slice::from_ref(&many)).len(), 10, "no more than ten");
    assert_eq!(suggest_models("c9515", &[many]), vec!["C9515-X".to_string()], "narrows as more is typed");
    assert!(!suggest_models("C9606R", &stencils).contains(&"C9606R".to_string()), "an exact name needs no suggestion");
}

#[test]
fn port_labels_stay_off_the_name_and_address_under_a_device() {
    let mut t = parse("Device,Port,Neighbor,Neighbor Port\ncore,Gi1/0/1,sw1,Gi0/1\ncore,Gi1/0/2,sw2,Gi0/1\ncore,Gi1/0/3,sw3,Gi0/1\n", "");
    for d in &mut t.devices {
        d.ip = "10.20.10.86".into();
    }
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    let p = &doc.pages[0];
    let spots = crate::netdocs::port_label_layout(p);
    for c in &p.connectors {
        let (a, b) = spots[&c.id];
        for (spot, label) in [(a, &c.start_label), (b, &c.end_label)] {
            let r = Rect::from_center_size(spot, vec2(label.chars().count() as f32 * 5.5 + 8.0, 13.0));
            for s in &p.shapes {
                // The device's name sits under its picture, and the address under the name.
                let name_lines = if s.label_below() { s.text.lines().count() } else { 0 } as f32;
                let ip = crate::datalink::data_lines(p, s);
                if ip.is_empty() {
                    continue;
                }
                let (at, aw) = crate::datalink::data_anchor_in(p, s);
                let cx = at.x + aw / 2.0;
                let block = Rect::from_min_max(pos2(cx - 40.0, s.bounds().max.y + 6.0 + name_lines * 0.0), pos2(cx + 40.0, at.y + ip.len() as f32 * 12.0));
                assert!(!r.intersects(block), "port label {label} sits on {}'s name/address", s.text);
            }
        }
    }
}

#[test]
fn the_root_device_can_be_given_an_address() {
    let mut t = parse("core1#show cdp neighbors detail\n-----\nDevice ID: acc1\nPlatform: cisco C9200,  Capabilities: Switch\nInterface: Gi1/0/1,  Port ID (outgoing port): Gi1/0/48\n", "");
    assert_eq!(t.root.as_deref(), Some("core1"));
    apply_root_ip(&mut t, "  10.1.0.1 ");
    apply_root_ip(&mut t, "");
    assert_eq!(t.devices.iter().find(|d| d.name == "core1").unwrap().ip, "10.1.0.1");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    assert!(doc.pages[0].shapes.iter().any(|s| s.text == "core1" && s.data.iter().any(|d| d.label == "IP address" && d.value == "10.1.0.1")));
}

#[test]
fn csv_pairs_work() {
    let t = parse("Device,Port,Neighbor,Neighbor Port\nsw1,Gi1/0/1,sw2,Gi1/0/2\nsw1,Gi1/0/3,rtr1,Gi0/0\n", "");
    assert_eq!(t.links.len(), 2);
    assert_eq!(t.devices.len(), 3);
}

#[test]
fn page_has_tiers_ports_and_data() {
    let t = parse(CDP, "");
    let mut doc = Document::blank();
    let page = build_page(&mut doc, 0, &t, Routing::RightAngle);
    assert_eq!(page, 0, "an empty page is reused");
    let p = &doc.pages[0];
    assert_eq!((p.shapes.len(), p.connectors.len()), (t.devices.len(), 4));
    let y = |name: &str| p.shapes.iter().find(|s| s.text == name).unwrap().center.y;
    assert!(y("edge-fw1") < y("core-sw1") && y("core-sw1") < y("acc-sw1"), "firewall above core above access");
    assert!((y("acc-sw1") - y("acc-sw2")).abs() < 1.0, "same tier, same height");
    let c = p.connectors.iter().find(|c| c.end_label == "Gi1/0/48").unwrap();
    assert_eq!(c.start_label, "Gi1/0/1");
    let model = p.shapes.iter().find(|s| s.text == "acc-sw1").unwrap().data.iter().any(|d| d.label == "Model" && d.value == "WS-C3850-48");
    assert!(model);
    // A second build goes to its own page.
    let again = build_page(&mut doc, 0, &t, Routing::RightAngle);
    assert_eq!((again, doc.pages[1].name.as_str()), (1, "Network topology"));
    let size = doc.pages[0].size();
    assert!(doc.pages[0].shapes.iter().all(|s| s.bounds().max.x < size.x && s.bounds().max.y < size.y));
}

#[test]
fn neighbors_and_a_config_together_let_the_neighbors_decide_the_links() {
    let neighbors = "core-sw1#show cdp neighbors
Device ID        Local Intrfce     Holdtme    Capability  Platform  Port ID
acc-sw1          Gig 1/0/1         141              S I   WS-C3850-48 Gig 1/0/48
acc-sw2          Gig 1/0/2         160              S I   WS-C2960X Gig 0/52
";
    let config = "hostname core-sw1
vlan 10
 name Users
interface GigabitEthernet1/0/1
 description to acc-sw2 Gi0/1
interface GigabitEthernet1/0/5
 description to acc-sw1
interface GigabitEthernet1/0/9
 description to edge-fw1 Gi0/1
interface Vlan10
 ip address 10.1.10.1 255.255.255.0
hostname edge-fw1
interface GigabitEthernet0/1
 description to core-sw1 Gi1/0/9
";
    let t = parse_both(neighbors, config, "");
    let names: Vec<&str> = t.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    let at = |dev: &str, port: &str| t.links.iter().filter(|l| (l.a == dev && l.a_port == port) || (l.b == dev && l.b_port == port)).count();
    // Port 1/0/1 goes to acc-sw1 because the neighbor says so, whatever its description claims.
    assert_eq!(at("core-sw1", "Gi1/0/1"), 1, "{:?}", t.links);
    assert!(t.links.iter().any(|l| (l.a == "core-sw1" && l.a_port == "Gi1/0/1" && l.b == "acc-sw1") || (l.b == "core-sw1" && l.b_port == "Gi1/0/1" && l.a == "acc-sw1")));
    assert_eq!(at("acc-sw2", "Gi0/1"), 0, "a port the description names but the neighbor doesn't confirm is left alone");
    // A vague description for a pair the neighbors already join adds nothing; a link they don't know is added.
    assert_eq!(t.links.iter().filter(|l| l.a == "acc-sw1" || l.b == "acc-sw1").count(), 1, "{:?}", t.links);
    assert_eq!(at("core-sw1", "Gi1/0/9"), 1, "{:?}", t.links);
    assert_eq!(t.links.len(), 3, "{:?}", t.links);
    // The config's own data is still taken.
    let core = t.devices.iter().find(|d| d.name == "core-sw1").unwrap();
    assert!(core.cfg.is_some() && core.ip.contains("10.1.10.1"), "{core:?}");
    // Each paste on its own is untouched by all this.
    assert_eq!(parse(neighbors, "").links.len(), 2);
}

/// The straight stretches of every line, each with the line it belongs to.
fn stretches(p: &Page) -> Vec<(u64, eframe::egui::Pos2, eframe::egui::Pos2)> {
    p.connectors.iter().flat_map(|c| p.connector_path(c).windows(2).map(|w| (c.id, w[0], w[1])).collect::<Vec<_>>()).collect()
}

/// How many times two different lines cross, and how many stretches of different lines run along each other for more than a pixel.
fn crossings_and_overlaps(p: &Page) -> (usize, usize) {
    let all = stretches(p);
    let (mut crossings, mut overlaps) = (0, 0);
    for (i, (ia, a0, a1)) in all.iter().enumerate() {
        for (ib, b0, b1) in &all[i + 1..] {
            if ia == ib {
                continue;
            }
            let (a_flat, b_flat) = ((a0.y - a1.y).abs() < 0.5, (b0.y - b1.y).abs() < 0.5);
            let (a_tall, b_tall) = ((a0.x - a1.x).abs() < 0.5, (b0.x - b1.x).abs() < 0.5);
            let span = |u: f32, v: f32, x: f32, y: f32| u.max(v).min(x.max(y)) - u.min(v).max(x.min(y));
            let along_x = a_flat && b_flat && (a0.y - b0.y).abs() < 0.5 && span(a0.x, a1.x, b0.x, b1.x) > 1.0;
            let along_y = a_tall && b_tall && (a0.x - b0.x).abs() < 0.5 && span(a0.y, a1.y, b0.y, b1.y) > 1.0;
            if along_x || along_y {
                overlaps += 1;
            } else if (a_flat && b_tall) || (a_tall && b_flat) {
                let ((f0, f1), (t0, t1)) = if a_flat { ((a0, a1), (b0, b1)) } else { ((b0, b1), (a0, a1)) };
                if t0.x > f0.x.min(f1.x) + 0.5 && t0.x < f0.x.max(f1.x) - 0.5 && f0.y > t0.y.min(t1.y) + 0.5 && f0.y < t0.y.max(t1.y) - 0.5 {
                    crossings += 1;
                }
            }
        }
    }
    (crossings, overlaps)
}

/// Lines stay out of every device they don't belong to, and out of the names under all devices.
fn assert_lines_keep_clear(p: &Page) {
    for c in &p.connectors {
        let ends: Vec<u64> = [&c.from, &c.to].iter().filter_map(|e| e.glued_shape()).collect();
        let end_groups: Vec<Option<u64>> = ends.iter().map(|e| p.shape(*e).and_then(|s| s.group)).collect();
        let path = p.connector_path(c);
        for s in p.shapes.iter().filter(|s| s.kind != ShapeKind::Container && s.kind != ShapeKind::Text) {
            let theirs = ends.contains(&s.id) || (s.group.is_some() && end_groups.contains(&s.group));
            let name_w = s.text.chars().count() as f32 * 6.0;
            let name = eframe::egui::Rect::from_center_size(pos2(s.center.x, s.bounds().max.y + 8.0), vec2(name_w.min(s.bounds().width().max(name_w)), 12.0));
            for w in path.windows(2) {
                let seg = eframe::egui::Rect::from_two_pos(w[0], w[1]);
                assert!(theirs || !seg.intersects(s.bounds().shrink(1.0)), "a line ({} - {}) runs through {}", c.start_label, c.end_label, s.text);
                assert!(!seg.intersects(name.shrink(1.0)), "a line ({} - {}) runs through the name {}", c.start_label, c.end_label, s.text);
            }
        }
    }
}

#[test]
fn a_paste_from_one_device_gives_every_link_a_lane_of_its_own() {
    for (stack, ports) in [(false, false), (false, true), (true, true)] {
        let t = parse(&demoland_text(), "");
        let mut doc = Document::blank();
        build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &[], Include { stack, ports, ..Include::default() });
        let p = &doc.pages[0];
        assert_eq!(p.connectors.len(), 47);
        assert!(p.connectors.iter().all(|c| c.waypoints.len() == 3 && c.parallel.is_none()), "every link has its own route");
        assert_clean(p);
        assert_lines_keep_clear(p);
        let (crossings, overlaps) = crossings_and_overlaps(p);
        assert_eq!(overlaps, 0, "no line runs along another (stack {stack})");
        // One box: no line has to cross another. Two stack members that each have a link to every switch cannot avoid a crossing for
        // every pair of switches on either side (about 13 x 13 here), but the lines only cross, never run along each other.
        assert!(crossings <= if stack { 300 } else { 0 }, "{crossings} crossings (stack {stack})");
        // The lanes are all different heights.
        let mut lanes: Vec<i32> = p.connectors.iter().map(|c| (c.waypoints[0].y * 10.0).round() as i32).collect();
        lanes.sort();
        lanes.dedup();
        assert_eq!(lanes.len(), 47);
        // The port names of a device are not on top of each other.
        if ports {
            let spots = crate::netdocs::port_label_layout(p);
            let boxes: Vec<eframe::egui::Rect> = p
                .connectors
                .iter()
                .flat_map(|c| {
                    let (a, b) = spots[&c.id];
                    [(a, c.start_label.clone()), (b, c.end_label.clone())]
                })
                .map(|(spot, label)| eframe::egui::Rect::from_center_size(spot, vec2(label.chars().count() as f32 * 5.5 + 7.0, 12.0)))
                .collect();
            let piled = (0..boxes.len()).flat_map(|i| (i + 1..boxes.len()).map(move |j| (i, j))).filter(|(i, j)| boxes[*i].intersects(boxes[*j])).count();
            assert!(piled <= 4, "{piled} port names sit on each other (stack {stack})");
        }
    }
}

#[test]
fn drawings_that_are_not_a_star_keep_the_tier_layout() {
    // Few neighbors: as before.
    let t = parse(CDP, "core-sw1");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    assert!(doc.pages[0].connectors.iter().all(|c| c.waypoints.is_empty()));
    // Many neighbors, but two of them are also linked to each other: the tiers show that better.
    let mut text = String::from("Core#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\n");
    for k in 1..=8 {
        text.push_str(&format!("acc-{k}.lan  Gig 1/0/{k}  150  S I  C9200  Gi1/0/48\n"));
    }
    let mut t = parse(&text, "Core");
    t.add_link("acc-1.lan", "Gi1/0/1", "acc-2.lan", "Gi1/0/2");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    assert!(doc.pages[0].connectors.iter().all(|c| c.waypoints.is_empty()));
    // Other looks are never changed.
    let t = parse(&demoland_text(), "");
    for routing in [Routing::Straight, Routing::Curved] {
        let mut doc = Document::blank();
        build_page(&mut doc, 0, &t, routing);
        assert!(doc.pages[0].connectors.iter().all(|c| c.waypoints.is_empty()), "{routing:?}");
    }
}

#[test]
fn selecting_a_switch_marks_the_lines_that_end_on_it() {
    let t = parse(CDP, "core-sw1");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    let p = &doc.pages[0];
    let core = p.shapes.iter().find(|s| s.text == "core-sw1").unwrap().id;
    let acc = p.shapes.iter().find(|s| s.text == "acc-sw1").unwrap().id;
    let all = crate::canvas::connectors_of_selected_shapes(p, &[Sel::Shape(core)]);
    assert_eq!(all.len(), p.connectors.len(), "every line of the root");
    let one = crate::canvas::connectors_of_selected_shapes(p, &[Sel::Shape(acc)]);
    assert_eq!(one.len(), 1);
    assert!(crate::canvas::connectors_of_selected_shapes(p, &[]).is_empty());
}

#[test]
fn the_glow_on_a_selected_shapes_lines_is_narrower_where_other_lines_run_close() {
    let t = parse(&demoland_text(), "");
    let mut doc = Document::blank();
    build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &[], Include::default());
    let p = &doc.pages[0];
    let paths = p.connector_paths();
    let mine = p.shapes.iter().find(|s| s.text == "SITE-Kiosk").map(|s| s.id).unwrap();
    let c = p.connectors.iter().find(|c| c.to.glued_shape() == Some(mine) || c.from.glued_shape() == Some(mine)).unwrap();
    let path = &paths.iter().find(|(id, _)| *id == c.id).unwrap().1;
    // The long drop beside its neighbors is a few pixels from the next line; the last stretch into the device has nothing beside it.
    let gaps: Vec<Option<f32>> = path.windows(2).map(|w| crate::render::clearance_of(w[0], w[1], c.id, &paths)).collect();
    assert!(gaps.iter().flatten().any(|g| *g < 12.0), "{gaps:?}");
    assert!(gaps.iter().any(|g| g.is_none()) || gaps.iter().flatten().any(|g| *g > 12.0), "{gaps:?}");
    // Alone on a page, a line has no neighbor at all.
    let alone = vec![(c.id, path.clone())];
    assert!(path.windows(2).all(|w| crate::render::clearance_of(w[0], w[1], c.id, &alone).is_none()));
}

#[test]
fn the_link_glow_setting_is_on_unless_turned_off() {
    assert!(crate::privacy::Privacy::default().link_glow);
    let old: crate::privacy::Privacy = serde_json::from_str("{\"autosave\":true}").unwrap();
    assert!(old.link_glow, "a settings file from before the setting existed keeps the glow on");
}

#[test]
fn a_switchs_pairs_of_port_names_sit_in_tinted_boxes_and_the_next_switch_has_its_own_color() {
    let mut csv = String::from("Device,Port,Neighbor,Neighbor Port\n");
    for n in 1..=12 {
        csv.push_str(&format!("core,Gi1/0/{n},sw{n:02},Te1/1/1\ncore,Gi1/1/{n},sw{n:02},Te1/1/2\n"));
    }
    // A switch with one link is no set.
    csv.push_str("core,Gi2/0/1,lonely,Gi0/1\n");
    let t = parse(&csv, "");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    let p = &doc.pages[0];
    let spots = crate::netdocs::port_label_layout(p);
    let groups = crate::netdocs::port_label_groups(p, &spots);
    let lonely = p.shapes.iter().find(|s| s.text == "lonely").unwrap().id;
    assert!(groups.iter().all(|g| g.shape != lonely), "one link is not a set");
    let color = |g: &crate::netdocs::LabelGroup| (g.fill.r(), g.fill.g(), g.fill.b());
    let mut colors = Vec::new();
    for n in 1..=12 {
        let sw = p.shapes.iter().find(|s| s.text == format!("sw{n:02}")).unwrap().id;
        let mine: Vec<&crate::netdocs::LabelGroup> = groups.iter().filter(|g| g.shape == sw).collect();
        assert!(!mine.is_empty() && mine.len() <= 2 && mine.iter().all(|g| color(g) == color(mine[0])), "sw{n:02}: one color");
        colors.push(color(mine[0]));
        // Every name of this switch is in one of its boxes, and no name of another switch is.
        for c in p.connectors.iter().filter(|c| c.to.glued_shape().is_some_and(|o| p.shape(o).is_some_and(|s| s.text.starts_with("sw")))) {
            let (a, b) = spots[&c.id];
            let own = c.to.glued_shape() == Some(sw);
            for spot in [a, b] {
                assert_eq!(mine.iter().any(|g| g.rect.contains(spot)), own, "sw{n:02}'s boxes and the name at {spot:?} of {}", c.start_label);
            }
        }
    }
    colors.sort();
    colors.dedup();
    assert!(colors.len() >= 6, "the sets take turns through a palette of colors: {colors:?}");
}

#[test]
fn a_paired_port_name_gets_an_up_arrow_when_it_is_the_busy_devices_port_and_a_down_arrow_when_it_is_the_devices_own() {
    let mut csv = String::from("Device,Port,Neighbor,Neighbor Port\n");
    for n in 1..=6 {
        csv.push_str(&format!("core,Gi1/0/{n},sw{n:02},Te1/1/1\n"));
    }
    let t = parse(&csv, "");
    let mut doc = Document::blank();
    build_page(&mut doc, 0, &t, Routing::RightAngle);
    let p = &doc.pages[0];
    let spots = crate::netdocs::port_label_layout(p);
    let pairs = crate::netdocs::paired_links(p, &spots);
    assert_eq!(pairs.len(), 6, "every link is a pair next to its switch");
    let core = p.shapes.iter().find(|s| s.text == "core").unwrap().id;
    for (id, shape, start_up) in pairs {
        let c = p.connector(id).unwrap();
        assert_ne!(shape, core);
        assert_eq!(start_up, c.from.glued_shape() == Some(core), "the core's port is the upstream one");
    }
    // The arrow points where it says.
    let up = crate::netdocs::arrow_points(pos2(10.0, 10.0), true, 1.0);
    assert!(up[0].y < up[1].y && up[0].y < up[2].y);
    let down = crate::netdocs::arrow_points(pos2(10.0, 10.0), false, 1.0);
    assert!(down[0].y > down[1].y && down[0].y > down[2].y);
}

#[test]
fn with_vendor_pictures_a_neighbor_stack_drawn_as_two_boxes_sits_in_the_fan_with_one_link_on_each_outer_side() {
    use crate::vsdx_read::StencilItem;
    let mut text = String::from("Core#show cdp neighbors\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\n");
    for k in 1..=7 {
        text.push_str(&format!("acc-{k}.lan  Twe 1/0/{k}  150  S I  C9300X-48HX  Twe 1/1/8\nacc-{k}.lan  Twe 2/0/{k}  150  S I  C9300X-48HX  Twe 1/1/7\n"));
    }
    // A stack of two: four numbers in its port names, so with a picture its members are drawn as two boxes.
    text.push_str("big.lan  Twe 1/0/20  150  S I  C9606R  Fif 1/1/0/1\nbig.lan  Twe 2/0/20  150  S I  C9606R  Fif 2/1/0/1\n");
    let t = parse(&text, "");
    let art = Shape::new(1, ShapeKind::Custom, pos2(0.0, 0.0));
    let mut art = art;
    art.size = vec2(200.0, 40.0);
    let pick = Some(StencilItem { name: "switch".into(), shape: art, images: Default::default() });
    let picks = vec![pick; t.devices.len()];
    let mut doc = Document::blank();
    build_page_opts(&mut doc, 0, &t, Routing::RightAngle, &picks, Include::default());
    let p = &doc.pages[0];
    assert!(p.connectors.iter().all(|c| c.waypoints.len() == 3), "the fan layout, with the lanes");
    let frame = p.shapes.iter().find(|s| s.kind == ShapeKind::Container && s.text.contains("big")).expect("a frame round the stack");
    let (m1, m2) = (p.shapes.iter().find(|s| s.text == "big (1)").unwrap(), p.shapes.iter().find(|s| s.text == "big (2)").unwrap());
    assert!(frame.bounds().contains(m1.center) && frame.bounds().contains(m2.center) && m1.center.x < m2.center.x);
    // One line ends on the left side of the left member, the other on the right side of the right member: neither crosses the other member.
    for (member, other, left) in [(m1, m2, true), (m2, m1, false)] {
        let c = p.connectors.iter().find(|c| c.to.glued_shape() == Some(member.id) || c.from.glued_shape() == Some(member.id)).unwrap();
        let path = p.connector_path(c);
        let end = if c.to.glued_shape() == Some(member.id) { path[path.len() - 1] } else { path[0] };
        assert!(if left { end.x < member.center.x } else { end.x > member.center.x }, "{end:?}");
        for w in path.windows(2) {
            assert!(!eframe::egui::Rect::from_two_pos(w[0], w[1]).intersects(other.bounds().shrink(1.0)), "a line runs through the other member");
        }
    }
    assert_lines_keep_clear(p);
    let (crossings, overlaps) = crossings_and_overlaps(p);
    assert_eq!(overlaps, 0);
    assert!(crossings < 100, "{crossings}");
    // The stack stands in a middle column, so neither of its lines has to go out round the edge of the drawing.
    let (left, right) = p.shapes.iter().filter(|s| s.kind != ShapeKind::Container).fold((f32::MAX, f32::MIN), |(l, r), s| (l.min(s.bounds().min.x), r.max(s.bounds().max.x)));
    for c in &p.connectors {
        for q in p.connector_path(c) {
            assert!(q.x >= left - 1.0 && q.x <= right + 1.0, "a line goes out round the edge at {q:?} (devices span {left}..{right})");
        }
    }
    assert!(m1.center.x > left + 100.0 && m2.center.x < right - 100.0, "the stack is not in an outer column");
}

#[test]
fn zoomed_out_the_names_of_a_pair_shrink_with_the_page_so_they_never_run_over_each_other() {
    // The layout gives each name of a pair room for 9-point text; zoomed out, the screen must not draw it bigger than that room.
    for zoom in [0.2f32, 0.4, 0.55, 1.0, 2.0] {
        let (size, pad) = crate::netdocs::port_label_scale(zoom, true);
        assert!((size - 9.0 * zoom).abs() < 1e-4 && (pad - zoom).abs() < 1e-4, "zoom {zoom}: {size} {pad}");
    }
    // A loose name keeps its smallest readable size.
    assert_eq!(crate::netdocs::port_label_scale(0.2, false), (5.0, 1.0));
    assert_eq!(crate::netdocs::port_label_scale(2.0, false), (18.0, 1.0));
}
