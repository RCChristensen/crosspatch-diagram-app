//! Tests of the config reader.

use super::*;
use crate::app::App;
use crate::model::{Document, Routing};

const IOS: &str = "\
core-sw1#show running-config
Building configuration...

Current configuration : 3412 bytes
!
hostname core-sw1
!
vlan 10
 name Users
vlan 20
 name Voice
vlan 30,40
!
interface Loopback0
 ip address 10.255.0.1 255.255.255.255
!
interface Port-channel1
 description Uplink to dist-sw2
 switchport mode trunk
 switchport trunk allowed vlan 10,20
 switchport trunk native vlan 99
!
interface TenGigabitEthernet1/1/1
 description to dist-sw2 Te1/1/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20,30-35
 switchport trunk allowed vlan add 40
 channel-group 1 mode active
!
interface GigabitEthernet1/0/1
 description printer
 switchport access vlan 10
 switchport mode access
 spanning-tree portfast
!
interface range GigabitEthernet1/0/2 - 3
 switchport access vlan 20
 switchport mode access
!
interface Vlan10
 ip address 10.1.10.1 255.255.255.0
!
interface Vlan20
 ip address 10.1.20.1 255.255.255.0 secondary
 ip address 10.1.21.1 255.255.255.0
 shutdown
!
interface GigabitEthernet0/0
 no switchport
 description to edge-fw1 Gi0/1
 ip address 192.168.0.1 255.255.255.252
end
dist-sw2#show running-config
hostname dist-sw2
vlan 10
interface TenGigabitEthernet1/1/1
 description to core-sw1 Te1/1/1
 switchport mode trunk
 channel-group 1 mode active
interface Port-channel1
 description Uplink to core-sw1
 switchport trunk allowed vlan 10,20
 switchport trunk native vlan 99
interface GigabitEthernet1/0/24
 description to edge-sw3
 switchport trunk allowed vlan 10
end
";

const ASA: &str = "\
: Saved
ASA Version 9.12(4)
!
hostname edge-fw1
!
interface GigabitEthernet0/1
 nameif inside
 security-level 100
 description to core-sw1 Gi0/0
 ip address 192.168.0.2 255.255.255.252
!
interface GigabitEthernet0/2.100
 vlan 100
 nameif dmz
 ip address 172.16.0.1 255.255.255.0 standby 172.16.0.2
!
interface Management0/0
 management-only
 ip address 10.9.9.9/24
";

const NXOS: &str = "\
!Command: show running-config
version 9.3(5)
hostname nx-agg1
vlan 100,200
vlan 300
  name Servers
interface Ethernet1/1
  description to core-sw1
  switchport
  switchport mode trunk
  switchport trunk allowed vlan 100,200
  channel-group 10 mode active
interface port-channel10
  switchport mode trunk
  switchport trunk native vlan 100
interface Vlan100
  ip address 10.100.0.2/24
interface mgmt0
  ip address 172.31.0.5/24
";

#[test]
fn ios_config_gives_interfaces_vlans_modes_addresses_and_channels() {
    let cfgs = parse(IOS, "");
    assert_eq!(cfgs.iter().map(|c| c.hostname.as_str()).collect::<Vec<_>>(), ["core-sw1", "dist-sw2"]);
    let c = &cfgs[0];
    assert_eq!(c.caps, "Switch");
    assert_eq!(c.vlans.get(&10).map(String::as_str), Some("Users"));
    assert!(c.vlans.contains_key(&30) && c.vlans.contains_key(&40));
    let te = c.find("Te1/1/1").unwrap();
    assert_eq!(te.mode, Some(Mode::Trunk));
    assert_eq!(te.allowed.as_ref().map(|a| a.text()).as_deref(), Some("10,20,30-35,40"));
    assert_eq!(te.channel, Some(1));
    assert_eq!(c.find("Port-channel1").unwrap().native, Some(99));
    let gi = c.find("GigabitEthernet1/0/1").unwrap();
    assert_eq!((gi.access, gi.description.as_str()), (Some(10), "printer"));
    // interface range expands to each port
    assert_eq!(c.find("Gi1/0/3").unwrap().access, Some(20));
    assert_eq!(c.find("Vlan20").unwrap().addrs.len(), 2);
    assert!(c.find("Vlan20").unwrap().shutdown);
    assert_eq!(c.find("Vlan10").unwrap().addrs, vec![("10.1.10.1".parse().unwrap(), 24)]);
    assert!(c.find("Gi0/0").unwrap().routed);
    assert_eq!(c.primary().map(|p| p.1), Some("10.255.0.1".parse().unwrap()), "the loopback is the device's address");
}

#[test]
fn asa_and_nxos_configs_are_read() {
    let a = &parse(ASA, "")[0];
    assert_eq!((a.hostname.as_str(), a.caps.as_str()), ("edge-fw1", "Firewall"));
    let inside = a.find("Gi0/1").unwrap();
    assert_eq!((inside.nameif.as_str(), inside.addrs.clone()), ("inside", vec![("192.168.0.2".parse().unwrap(), 30)]));
    let sub = a.find("Gi0/2.100").unwrap();
    assert_eq!((sub.tag, sub.addrs[0].1), (Some(100), 24));
    assert_eq!(a.find("Mgmt0/0").unwrap().addrs[0].1, 24);
    let n = &parse(NXOS, "")[0];
    assert_eq!(n.hostname, "nx-agg1");
    assert_eq!(n.vlans.get(&300).map(String::as_str), Some("Servers"));
    assert_eq!(n.find("Eth1/1").unwrap().channel, Some(10));
    assert_eq!(n.find("Po10").unwrap().native, Some(100));
    assert_eq!(n.find("Eth1/1").unwrap().allowed.as_ref().map(|a| a.text()).as_deref(), Some("100,200"));
    assert_eq!(n.primary().map(|p| p.0.name.clone()).as_deref(), Some("Mgmt0"));
    // All three pasted together are three devices.
    let all = parse(&format!("{IOS}\n{ASA}\n{NXOS}"), "");
    assert_eq!(all.len(), 4, "{:?}", all.iter().map(|c| &c.hostname).collect::<Vec<_>>());
}

#[test]
fn two_ends_of_a_trunk_that_disagree_are_reported_and_only_the_overlap_is_carried() {
    let text = "hostname sw-a
interface GigabitEthernet1/0/1
 description to sw-b Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20,30
 switchport trunk native vlan 1
interface GigabitEthernet1/0/2
 description to sw-b Gi1/0/2
 switchport mode trunk
 switchport trunk allowed vlan 10
hostname sw-b
interface GigabitEthernet1/0/1
 description to sw-a Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 20,30,40
 switchport trunk native vlan 99
interface GigabitEthernet1/0/2
 description to sw-a Gi1/0/2
 switchport mode access
 switchport access vlan 10
";
    let t = crate::topology::parse_config(text, "");
    let field = |l: &crate::topology::Link, label: &str| l.data.iter().find(|d| d.label == label).map(|d| d.value.clone());
    let l1 = t.links.iter().find(|l| l.a_port == "Gi1/0/1" || l.b_port == "Gi1/0/1").expect("the first trunk");
    assert_eq!(field(l1, "Allowed VLANs").as_deref(), Some("20,30"), "only what both ends allow: {:?}", l1.data);
    let m = field(l1, "Mismatch").unwrap_or_default();
    assert!(m.contains("allowed VLANs") && m.contains("native VLAN: sw-a 1, sw-b 99"), "{m}");
    // One side trunk, the other access: the mismatch says so, and the link still shows as a trunk.
    let l2 = t.links.iter().find(|l| l.a_port == "Gi1/0/2" || l.b_port == "Gi1/0/2").expect("the second link");
    assert!(field(l2, "Mismatch").unwrap_or_default().contains("mode: sw-a trunk, sw-b access"), "{:?}", l2.data);
    assert_eq!(l2.link_type, Some(crate::model::LinkType::Trunk));
    assert!(t.notes.iter().filter(|n| n.contains("disagree")).count() == 2, "{:?}", t.notes);
    // Two ends that agree get no mismatch at all.
    let same = "hostname a
interface GigabitEthernet1/0/1
 description to b Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20
hostname b
interface GigabitEthernet1/0/1
 description to a Gi1/0/1
 switchport mode trunk
 switchport trunk allowed vlan 10,20
";
    let t = crate::topology::parse_config(same, "");
    assert_eq!(t.links.len(), 1);
    assert!(field(&t.links[0], "Mismatch").is_none() && t.notes.is_empty(), "{:?} {:?}", t.links[0].data, t.notes);
    assert_eq!(field(&t.links[0], "Allowed VLANs").as_deref(), Some("10,20"));
}

#[test]
fn two_descriptions_that_claim_the_same_port_draw_one_link_and_say_so() {
    let text = "hostname sw-a
interface GigabitEthernet1/0/1
 description to sw-b Gi1/0/5
hostname sw-b
interface GigabitEthernet1/0/7
 description to sw-a Gi1/0/1
";
    let t = crate::topology::parse_config(text, "");
    assert_eq!(t.links.len(), 1, "{:?}", t.links);
    assert!(t.links[0].a_port == "Gi1/0/1" || t.links[0].b_port == "Gi1/0/1");
    assert!(t.notes.iter().any(|n| n.contains("already linked elsewhere")), "{:?}", t.notes);
}

#[test]
fn allowed_vlan_commands_add_remove_except() {
    let t = |l: &[&str]| {
        let mut i = Iface::new("Gi1/0/1".into());
        for x in l {
            i.apply(&format!("switchport trunk allowed vlan {x}"));
        }
        i.allowed.unwrap().text()
    };
    assert_eq!(t(&["10,20", "add 30", "remove 20"]), "10,30");
    assert_eq!(t(&["all"]), "all");
    assert_eq!(t(&["none"]), "none");
    assert_eq!(t(&["except 5-7"]), "1-4,8-4094");
    assert_eq!(t(&["add 5"]), "5");
}

#[test]
fn descriptions_and_shared_subnets_become_links_with_vlan_data() {
    let mut topo = Topology::default();
    merge(&mut topo, parse(&format!("{IOS}\n{ASA}"), ""));
    // Port-channel members are drawn, not the channel; the far port is read from the far side.
    let l = topo.links.iter().find(|l| l.a == "core-sw1" && l.b == "dist-sw2").expect("core to dist link");
    assert_eq!((l.a_port.as_str(), l.b_port.as_str()), ("Te1/1/1", "Te1/1/1"));
    assert_eq!(topo.links.iter().filter(|l| (l.a == "core-sw1" && l.b == "dist-sw2") || (l.a == "dist-sw2" && l.b == "core-sw1")).count(), 1, "{:#?}", topo.links);
    let get = |f: &str| l.data.iter().find(|d| d.label == f).map(|d| d.value.clone());
    assert_eq!(l.link_type, Some(LinkType::Trunk));
    assert_eq!(get("Mode").as_deref(), Some("trunk"));
    // core-sw1 allows 10,20,30-35,40 but dist-sw2 only 10,20: the link carries the overlap and says they differ.
    assert_eq!(get("Allowed VLANs").as_deref(), Some("10,20"));
    assert!(get("Mismatch").is_some_and(|m| m.contains("allowed VLANs")), "{:?}", l.data);
    assert_eq!(get("Native VLAN").as_deref(), Some("99"));
    assert_eq!(get("Port-channel").as_deref(), Some("Po1 / Po1"));
    // The firewall link comes from the descriptions on both sides and shares a /30.
    let fw = topo.links.iter().find(|l| l.b == "edge-fw1" || l.a == "edge-fw1").expect("firewall link");
    assert_eq!(topo.links.iter().filter(|l| l.b == "edge-fw1" || l.a == "edge-fw1").count(), 1, "{:#?}", topo.links);
    assert!(fw.data.iter().any(|d| d.label == "Subnet" && d.value == "192.168.0.0/30"));
    // Devices carry their addresses, subnets and VLANs.
    let core = topo.devices.iter().find(|d| d.name == "core-sw1").unwrap();
    assert_eq!(core.ip, "10.255.0.1/32");
    let f = device_fields(core.cfg.as_ref().unwrap(), crate::topology::Include::default(), &HashSet::new(), None);
    let get = |l: &str| f.iter().find(|d| d.label == l).map(|d| d.value.clone());
    assert!(get("Subnet").unwrap().contains("10.1.10.0/24") && get("Subnet").unwrap().contains("192.168.0.0/30"));
    assert!(get("VLANs").unwrap().starts_with("10,20"));
    assert_eq!(get("VLAN names").as_deref(), Some("10=Users; 20=Voice"));
    assert!(get("Port Gi1/0/1").unwrap().contains("access VLAN 10"));
    assert!(get("IP Vlan10").is_some());
    let none = device_fields(core.cfg.as_ref().unwrap(), crate::topology::Include { ips: false, ..Default::default() }, &HashSet::new(), None);
    assert!(none.iter().all(|d| d.label != "Subnet" && !d.label.starts_with("IP ")), "IP data can be left off");
}

#[test]
fn odd_input_never_crashes() {
    for text in ["", "interface", "interface ", "interface range", "interface range Gi1/0/1 - ", "interface range - - ,,", "hostname", "vlan ", "vlan 99999999999", "vlan ,,,", "ip address 1.2.3.4", " ip address 1.2.3.4 255.0.255.0", "interface Gi1\n ip address 1.2.3.4/99\n switchport trunk allowed vlan add\n switchport trunk allowed vlan except", "\u{feff}hostname \u{1F4A5}\ninterface \u{e9}\u{e9}\n description \u{4e2d}\u{6587}", "a#show run\n!\nend\nend\nend", "interface Gi0/1\n!\nhostname x\ninterface Gi0/1", "interface range Port-channel1 - 4000"] {
        let cfgs = parse(text, "");
        let mut topo = Topology::default();
        merge(&mut topo, cfgs);
        let _ = crate::topology::parse_config(text, "");
    }
    // The neighbors builder leaves configs alone: they are only read by the running-config builder.
    let n = crate::topology::parse(IOS, "");
    assert!(n.devices.iter().all(|d| d.cfg.is_none()) && n.links.is_empty());
    assert!(parse("just some words\nnothing here", "").is_empty());
    // Indentation lost in the paste still reads.
    let flat = parse("hostname sw9\ninterface Gi1/0/1\ndescription x\nswitchport mode access\nswitchport access vlan 7\n!\n", "");
    assert_eq!(flat[0].find("Gi1/0/1").unwrap().access, Some(7));
    // No hostname: the box or prompt name is used.
    assert_eq!(parse("interface Gi1\n ip address 1.1.1.1 255.255.255.0", "edge9")[0].hostname, "edge9");
}

#[test]
fn configs_build_a_page_that_feeds_the_vlan_and_ip_views_and_saves() {
    let text = format!("{IOS}\n{ASA}\n{NXOS}");
    let topo = crate::topology::parse_config(&text, "");
    let names: Vec<&str> = topo.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(topo.devices.len(), 4, "{names:?}");
    let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    let page = crate::topology::build_page_opts(&mut app.doc, 0, &topo, Routing::RightAngle, &[], crate::topology::Include::default());
    let p = &app.doc.pages[page];
    assert_eq!(p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname")).count(), 4);
    assert!(p.connectors.iter().any(|c| c.link_type == Some(LinkType::Trunk) && c.data.iter().any(|d| d.label == "Allowed VLANs" && d.value == "10,20")));
    let fw = p.shapes.iter().find(|s| s.text == "edge-fw1").unwrap();
    assert_eq!(fw.kind, crate::model::ShapeKind::Firewall);
    assert!(fw.data.iter().any(|d| d.label == "Subnet" && d.value.contains("172.16.0.0/24")));
    // The extra views read what the configs filled in.
    app.page = page;
    app.generate_view("vlan");
    let v = app.cur().clone();
    assert!(v.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 10")), "{:?}", v.shapes.iter().map(|s| &s.text).collect::<Vec<_>>());
    assert!(!v.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("VLAN 99")), "native VLAN 99 is not in the trunk's allowed list, so it is not carried");
    app.switch_page(page);
    app.generate_view("ip");
    let ip = app.cur().clone();
    assert!(ip.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("192.168.0.0/30")));
    assert!(ip.shapes.iter().any(|s| s.kind.is_container() && s.text.starts_with("10.1.10.0/24")));
    let path = std::env::temp_dir().join("ds_runconfig.vsdx");
    crate::vsdx_write::write(&app.doc, &path).unwrap();
    assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
    let back = crate::vsdx_read::read(&path).unwrap().doc;
    assert_eq!(back.pages.len(), 3);
    // Configs with no way to tell what connects to what still draw the devices.
    let lone = crate::topology::parse_config("hostname lone\ninterface Gi0/1\n ip address 10.0.0.1 255.255.255.0\n", "");
    assert_eq!((lone.devices.len(), lone.links.len()), (1, 0));
    let mut doc = Document::blank();
    let pg = crate::topology::build_page_opts(&mut doc, 0, &lone, Routing::RightAngle, &[], crate::topology::Include::default());
    assert_eq!(doc.pages[pg].shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname")).count(), 1);
}

#[test]
fn only_a_speed_written_on_a_port_is_read_and_two_ends_that_disagree_are_noted() {
    let text = "hostname sw1\ninterface TenGigabitEthernet1/0/1\n description to sw2 Te1/0/1\n switchport mode trunk\n speed 10000\n!\ninterface GigabitEthernet1/0/2\n description to sw3 Gi1/0/2\n speed auto 100 1000\n!\ninterface GigabitEthernet1/0/3\n description to sw3 Gi1/0/3\n speed nonegotiate\n!\nhostname sw2\ninterface TenGigabitEthernet1/0/1\n description to sw1 Te1/0/1\n switchport mode trunk\n speed 1000\n!\nhostname sw3\ninterface GigabitEthernet1/0/2\n description to sw1 Gi1/0/2\n!\ninterface GigabitEthernet1/0/3\n description to sw1 Gi1/0/3\n!\n";
    let topo = crate::topology::parse_config(text, "");
    let link = |a: &str, port: &str| topo.links.iter().find(|l| (l.a == a && l.a_port == port) || (l.b == a && l.b_port == port)).unwrap_or_else(|| panic!("no link at {a} {port}: {:?}", topo.links.iter().map(|l| (&l.a, &l.a_port, &l.b, &l.b_port)).collect::<Vec<_>>()));
    let get = |l: &crate::topology::Link, label: &str| l.data.iter().find(|d| d.label == label).map(|d| d.value.clone());
    let l1 = link("sw1", "Te1/0/1");
    assert_eq!(get(l1, "Speed").as_deref(), Some("1G"), "the slower end sets the speed: {:?}", l1.data);
    assert!(get(l1, "Mismatch").is_some_and(|m| m.contains("speed: sw1 10G, sw2 1G") || m.contains("speed: sw2 1G, sw1 10G")), "{:?}", get(l1, "Mismatch"));
    assert_eq!(get(link("sw1", "Gi1/0/2"), "Speed"), None, "speed auto leaves it to the port: nothing is known");
    assert_eq!(get(link("sw1", "Gi1/0/3"), "Speed"), None, "nonegotiate is not a number");
    // Duplex: only a hand-set full or half is read, and two ends that differ are reported.
    let text2 = "hostname r1\ninterface Gi0/1\n description to r2 Gi0/1\n speed 100\n duplex full\n!\nhostname r2\ninterface Gi0/1\n description to r1 Gi0/1\n speed 100\n duplex half\n!\nhostname r3\ninterface Gi0/2\n description to r1 Gi0/2\n duplex auto\n!\ninterface Gi0/2\n!\n";
    let topo2 = crate::topology::parse_config(text2, "");
    let l = topo2.links.iter().find(|l| l.a_port == "Gi0/1" || l.b_port == "Gi0/1").expect("the r1 r2 link");
    let get2 = |label: &str| l.data.iter().find(|d| d.label == label).map(|d| d.value.clone());
    assert_eq!(get2("Speed").as_deref(), Some("100M"));
    assert!(get2("Mismatch").is_some_and(|m| m.contains("duplex: r1 full, r2 half") || m.contains("duplex: r2 half, r1 full")), "{:?}", get2("Mismatch"));
    assert_eq!((speed_text(10000), speed_text(2500), speed_text(100), speed_text(1000), speed_text(400000)), ("10G".to_string(), "2.5G".to_string(), "100M".to_string(), "1G".to_string(), "400G".to_string()));
}

#[test]
fn a_config_written_by_an_older_version_still_marks_its_firewall() {
    let body = "hostname fw9\ninterface GigabitEthernet0/0\n nameif outside\n ip address 203.0.113.1 255.255.255.252\n";
    for (marker, firewall) in [("!crosspatch firewall", true), ("!diagramcraft firewall", true), ("!something else", false)] {
        let devices = parse(&format!("{marker}\n{body}"), "");
        assert_eq!(devices[0].asa, firewall, "{marker}");
    }
}
