// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
use super::*;
use crate::runconfig::{DeviceConfig, parse};

fn dev<'a>(devs: &'a [DeviceConfig], name: &str) -> &'a DeviceConfig {
    devs.iter().find(|d| d.hostname == name).unwrap_or_else(|| panic!("no device {name} in {:?}", devs.iter().map(|d| &d.hostname).collect::<Vec<_>>()))
}

#[test]
fn vendors_are_told_apart() {
    assert_eq!(detect("hostname sw1\ninterface GigabitEthernet1/0/1\n description x\n"), Vendor::Cisco);
    assert_eq!(detect("hostname sw1\ninterface lag 1\n"), Vendor::ArubaCx);
    assert_eq!(detect("hostname \"sw\"\nvlan 10\n   untagged 1-24\n"), Vendor::ArubaOsSwitch);
    assert_eq!(detect("set system host-name r1\nset interfaces ge-0/0/0 description x\n"), Vendor::Juniper);
    assert_eq!(detect("system {\n    host-name r1;\n}\ninterfaces {\n    ge-0/0/0 {\n        unit 0 {\n            family inet {\n"), Vendor::Juniper);
    assert_eq!(detect("/interface ethernet\nset [ find default-name=ether1 ] name=ether1\n"), Vendor::MikroTik);
    assert_eq!(detect("config system global\n    set hostname \"FGT\"\nend\nconfig firewall policy\nend\n"), Vendor::FortiGate);
    assert_eq!(detect("config system global\n    set hostname \"FSW\"\nend\nconfig switch interface\nend\n"), Vendor::FortiSwitch);
}

#[test]
fn arista_speed_lines_become_a_speed_and_a_duplex() {
    let text = "hostname leaf1\ninterface Ethernet1\n   description to spine1\n   speed forced 10000full\n   no switchport\n   ip address 10.0.1.1/31\ninterface Port-Channel10\n   switchport trunk allowed vlan 10,20\n   switchport mode trunk\ninterface Ethernet2\n   channel-group 10 mode active\n";
    let d = parse(text, "");
    let leaf = dev(&d, "leaf1");
    let e1 = leaf.find("Ethernet1").expect("Ethernet1");
    assert_eq!((e1.speed, e1.duplex), (Some(10000), Some("full")));
    assert_eq!(e1.addrs.len(), 1);
    assert_eq!(leaf.find("Ethernet2").unwrap().channel, Some(10));
}

#[test]
fn aruba_cx_vlans_trunks_lags_and_routed_ports() {
    let text = "!Version ArubaOS-CX FL.10.09\nhostname cx-core\nvlan 10\n    name Users\nvlan 20\n    name Voice\ninterface lag 1\n    description to cx-access1\n    vlan trunk native 1\n    vlan trunk allowed 10,20\ninterface 1/1/1\n    description to cx-access1 Gi1/1/48\n    lag 1\n    no shutdown\ninterface 1/1/2\n    description PC\n    vlan access 10\ninterface 1/1/3\n    description routed uplink\n    ip address 10.9.0.1/30\ninterface vlan 10\n    ip address 10.10.0.1/24\nip route 0.0.0.0/0 10.9.0.2\n";
    let d = parse(text, "");
    let c = dev(&d, "cx-core");
    assert_eq!(c.vlans.get(&10).map(String::as_str), Some("Users"));
    let p2 = c.find("1/1/2").expect("1/1/2");
    assert_eq!((p2.access, p2.description.as_str()), (Some(10), "PC"));
    assert_eq!(c.find("1/1/1").unwrap().channel, Some(1));
    let lag = c.find("Po1").expect("lag 1 is port-channel 1");
    assert_eq!(lag.native, Some(1));
    assert!(lag.allowed.is_some());
    let up = c.find("1/1/3").unwrap();
    assert!(up.routed && up.addrs.len() == 1);
    assert_eq!(c.find("Vlan10").unwrap().addrs.len(), 1);
    assert_eq!(c.caps, "Switch");
}

#[test]
fn aruba_os_switch_untagged_and_tagged_ports_become_access_and_trunk() {
    let text = "; J9729A Configuration Editor; Created on release #YA.16.10\nhostname \"hp-sw1\"\nvlan 1\n   name \"DEFAULT_VLAN\"\n   untagged 3-48\nvlan 10\n   name \"Users\"\n   untagged 1-2\n   tagged 49-50\n   ip address 10.10.0.2 255.255.255.0\nvlan 20\n   tagged 49-50\ninterface 49\n   name \"to core\"\nip route 0.0.0.0/0 10.10.0.1\n";
    let d = parse(text, "");
    let s = dev(&d, "hp-sw1");
    assert_eq!(s.find("1").unwrap().access, Some(10));
    assert_eq!(s.find("3").unwrap().access, Some(1));
    let t = s.find("49").unwrap();
    assert_eq!(t.description, "to core");
    assert!(t.allowed.as_ref().is_some_and(|a| a.members().contains(&10) && a.members().contains(&20)));
    assert_eq!(s.find("Vlan10").unwrap().addrs.len(), 1);
}

const JUNOS_BRACES: &str = "## Last commit: 2026-01-01 by admin\nsystem {\n    host-name edge-sw1;\n}\ninterfaces {\n    ge-0/0/0 {\n        description \"to core1 xe-0/0/1\";\n        unit 0 {\n            family inet {\n                address 10.1.1.1/30;\n            }\n        }\n    }\n    ge-0/0/1 {\n        description \"printer\";\n        unit 0 {\n            family ethernet-switching {\n                interface-mode access;\n                vlan {\n                    members users;\n                }\n            }\n        }\n    }\n    xe-0/0/2 {\n        native-vlan-id 1;\n        unit 0 {\n            family ethernet-switching {\n                interface-mode trunk;\n                vlan {\n                    members [ users voice 30-35 ];\n                }\n            }\n        }\n    }\n    irb {\n        unit 10 {\n            family inet {\n                address 10.10.0.1/24;\n            }\n        }\n    }\n    lo0 {\n        unit 0 {\n            family inet {\n                address 192.168.255.1/32;\n            }\n        }\n    }\n}\nvlans {\n    users {\n        vlan-id 10;\n        l3-interface irb.10;\n    }\n    voice {\n        vlan-id 20;\n    }\n}\nrouting-options {\n    static {\n        route 0.0.0.0/0 next-hop 10.1.1.2;\n    }\n}\n";

#[test]
fn juniper_braces_form_gives_ports_vlans_addresses_and_routes() {
    let d = parse(JUNOS_BRACES, "");
    let s = dev(&d, "edge-sw1");
    let up = s.find("ge-0/0/0").unwrap();
    assert!(up.routed && up.addrs.len() == 1 && up.description == "to core1 xe-0/0/1");
    assert_eq!(s.find("ge-0/0/1").unwrap().access, Some(10), "a VLAN named in members is looked up by name");
    let t = s.find("xe-0/0/2").unwrap();
    assert_eq!(t.native, Some(1));
    let allowed = t.allowed.as_ref().unwrap().members();
    assert!(allowed.contains(&10) && allowed.contains(&20) && allowed.contains(&32), "{allowed:?}");
    assert_eq!(s.find("Vlan10").unwrap().addrs.len(), 1);
    assert_eq!(s.vlans.get(&10).map(String::as_str), Some("users"));
    assert!(s.find("lo0").is_some());
}

#[test]
fn juniper_set_form_reads_the_same_as_the_braces_form() {
    let set = "set system host-name edge-sw1\nset interfaces ge-0/0/0 description \"to core1 xe-0/0/1\"\nset interfaces ge-0/0/0 unit 0 family inet address 10.1.1.1/30\nset interfaces ge-0/0/1 unit 0 family ethernet-switching interface-mode access\nset interfaces ge-0/0/1 unit 0 family ethernet-switching vlan members users\nset vlans users vlan-id 10\nset routing-options static route 0.0.0.0/0 next-hop 10.1.1.2\n";
    let d = parse(set, "");
    let s = dev(&d, "edge-sw1");
    assert_eq!(s.find("ge-0/0/1").unwrap().access, Some(10));
    assert_eq!(s.find("ge-0/0/0").unwrap().addrs.len(), 1);
}

#[test]
fn mikrotik_export_gives_names_comments_addresses_bridge_vlans_and_routes() {
    let text = "# jan/02/2026 10:00:00 by RouterOS 7.13\n/interface bridge\nadd name=bridge1 vlan-filtering=yes\n/interface ethernet\nset [ find default-name=ether1 ] comment=\"to isp\" name=ether1-wan\nset [ find default-name=ether2 ] comment=\"to sw2 Gi1/0/1\"\nset [ find default-name=ether3 ] comment=pc\n/interface vlan\nadd interface=bridge1 name=vlan10 vlan-id=10\n/interface bridge port\nadd bridge=bridge1 interface=ether3 pvid=10\nadd bridge=bridge1 interface=ether2\n/interface bridge vlan\nadd bridge=bridge1 tagged=ether2,bridge1 vlan-ids=10,20\n/ip address\nadd address=203.0.113.2/30 interface=ether1-wan network=203.0.113.0\nadd address=10.10.0.1/24 interface=vlan10 network=10.10.0.0\n/ip route\nadd dst-address=0.0.0.0/0 gateway=203.0.113.1\n/system identity\nset name=mt-edge\n";
    let d = parse(text, "");
    let m = dev(&d, "mt-edge");
    let wan = m.find("ether1-wan").unwrap();
    assert_eq!((wan.description.as_str(), wan.addrs.len(), wan.routed), ("to isp", 1, true));
    assert_eq!(m.find("ether3").unwrap().access, Some(10));
    let trunk = m.find("ether2").unwrap();
    assert!(trunk.allowed.as_ref().is_some_and(|a| a.members().contains(&20)));
    assert_eq!(m.find("Vlan10").unwrap().addrs.len(), 1);
}

const FORTIGATE: &str = "#config-version=FGT60F-7.2.5-FW-build1517-230606:opmode=0:vdom=0\nconfig system global\n    set hostname \"fw-hq\"\nend\nconfig system interface\n    edit \"wan1\"\n        set vdom \"root\"\n        set ip 203.0.113.2 255.255.255.252\n        set alias \"ISP\"\n        set type physical\n        set speed 1000full\n    next\n    edit \"lan\"\n        set vdom \"root\"\n        set ip 10.0.0.1 255.255.255.0\n        set description \"to sw1 port48\"\n    next\n    edit \"users\"\n        set vdom \"root\"\n        set ip 10.10.0.1 255.255.255.0\n        set type vlan\n        set vlanid 10\n        set interface \"lan\"\n    next\nend\nconfig router static\n    edit 1\n        set gateway 203.0.113.1\n        set device \"wan1\"\n    next\n    edit 2\n        set dst 172.16.0.0 255.255.0.0\n        set gateway 10.0.0.254\n    next\nend\nconfig firewall policy\n    edit 1\n        set name \"allow\"\n    next\nend\n";

#[test]
fn fortigate_interfaces_vlans_and_routes() {
    let d = parse(FORTIGATE, "");
    let f = dev(&d, "fw-hq");
    assert_eq!(f.caps, "Firewall");
    let wan = f.find("wan1").unwrap();
    assert_eq!((wan.description.as_str(), wan.speed, wan.addrs.len()), ("ISP", Some(1000), 1));
    assert_eq!(f.find("lan").unwrap().description, "to sw1 port48");
    let v = f.find("users").unwrap();
    assert_eq!((v.tag, v.addrs.len()), (Some(10), 1));
    // The static routes reach the reachability reader too.
    assert!(!crate::reachability::read(FORTIGATE).is_empty());
}

#[test]
fn fortiswitch_ports_vlans_and_trunks() {
    let text = "#config-version=FS124E-7.2.0-FW-build1:opmode=0\nconfig system global\n    set hostname \"fsw-1\"\nend\nconfig switch vlan\n    edit 10\n        set description \"Users\"\n    next\n    edit 20\n        set description \"Voice\"\n    next\nend\nconfig switch interface\n    edit \"port1\"\n        set native-vlan 10\n        set description \"pc\"\n    next\n    edit \"port24\"\n        set native-vlan 1\n        set allowed-vlans 10,20\n        set description \"to fw-hq lan\"\n    next\n    edit \"port25\"\n        set allowed-vlans 10,20\n    next\nend\nconfig switch trunk\n    edit \"trunk1\"\n        set members \"port25\" \"port26\"\n    next\nend\nconfig system interface\n    edit \"mgmt\"\n        set ip 192.168.1.10 255.255.255.0\n    next\n    edit \"vlan10\"\n        set ip 10.10.0.3 255.255.255.0\n        set vlanid 10\n        set interface \"internal\"\n    next\nend\n";
    let d = parse(text, "");
    let s = dev(&d, "fsw-1");
    assert_eq!(s.caps, "Switch");
    assert_eq!(s.find("port1").unwrap().access, Some(10));
    let up = s.find("port24").unwrap();
    assert!(up.allowed.as_ref().is_some_and(|a| a.members().contains(&20)) && up.native == Some(1));
    assert_eq!(s.find("port25").unwrap().channel, Some(1));
    assert_eq!(s.find("Vlan10").unwrap().addrs.len(), 1);
    assert_eq!(s.vlans.get(&20).map(String::as_str), Some("Voice"));
}

#[test]
fn several_devices_of_different_vendors_pasted_together_are_all_read() {
    let text = format!("{FORTIGATE}\n{JUNOS_BRACES}\nhostname ios-sw\ninterface GigabitEthernet1/0/1\n description to fw-hq lan\n switchport mode access\n switchport access vlan 10\n");
    let d = parse(&text, "");
    for h in ["fw-hq", "edge-sw1", "ios-sw"] {
        assert!(d.iter().any(|x| x.hostname == h), "{h} missing from {:?}", d.iter().map(|x| &x.hostname).collect::<Vec<_>>());
    }
}

#[test]
fn links_are_drawn_between_devices_of_different_vendors_from_their_descriptions() {
    // The FortiGate's "lan" says it goes to sw1; sw1 (a Juniper) says its uplink goes to fw-hq.
    let fgt = "config system global\n    set hostname \"fw-hq\"\nend\nconfig system interface\n    edit \"lan\"\n        set ip 10.0.0.1 255.255.255.0\n        set description \"to sw1 ge-0/0/0\"\n    next\nend\nconfig firewall policy\nend\n";
    let jun = "set system host-name sw1\nset interfaces ge-0/0/0 description \"to fw-hq lan\"\nset interfaces ge-0/0/0 unit 0 family inet address 10.0.0.2/24\n";
    let mut topo = crate::topology::Topology::default();
    crate::runconfig::merge(&mut topo, parse(&format!("{fgt}\n{jun}"), ""));
    assert_eq!(topo.links.len(), 1, "{:?}", topo.links);
}

#[test]
fn text_that_is_not_another_vendors_passes_through_and_nonsense_does_not_panic() {
    let ios = "hostname r1\ninterface Gi0/0\n ip address 10.0.0.1 255.255.255.0\n";
    assert!(translate(ios).is_none());
    for junk in ["", "config", "config system interface\nedit", "interfaces {\n{\n}}}", "/interface\nadd =\n", "set interfaces", "set interfaces x unit", "vlan access", "\u{0}\u{1}\\\n\\\n", "set system host-name", "interface lag", "vlan 99999\n untagged 1-9999999999", "config switch trunk\nedit \"t\"\nset members"] {
        let _ = parse(junk, "");
    }
}

/// A huge paste of one vendor's config (many thousands of interfaces, VLANs or entries) must be read in a few seconds, not minutes.
#[test]
fn a_very_large_paste_of_each_vendor_is_read_quickly() {
    let n = 20_000;
    let mut junos = String::from("set system host-name big\n");
    let mut ros = String::from("/interface ethernet\n");
    let mut forti = String::from("config system global\n set hostname \"big\"\nend\nconfig system interface\n");
    let mut aruba = String::from("hostname big\n");
    let mut hp = String::from("hostname \"big\"\n");
    for i in 0..n {
        junos += &format!("set interfaces ge-0/{}/{} description \"to host{i}\"\nset interfaces ge-0/{}/{} unit 0 family inet address 10.{}.{}.1/24\n", i / 4000, i % 4000, i / 4000, i % 4000, i / 250 % 250, i % 250);
        ros += &format!("add name=ether{i} comment=host{i}\n");
        forti += &format!("edit \"port{i}\"\n set ip 10.{}.{}.1 255.255.255.0\n next\n", i / 250 % 250, i % 250);
        aruba += &format!("interface 1/1/{i}\n    description host{i}\n");
        hp += &format!("vlan {}\n   name \"v{i}\"\n   untagged {}\n", i % 4000 + 1, i % 900 + 1);
    }
    forti += "end\n";
    for (name, text) in [("junos", junos), ("mikrotik", ros), ("fortigate", forti), ("aruba cx", aruba), ("arubaos-switch", hp)] {
        let t = std::time::Instant::now();
        let _ = parse(&text, "");
        let secs = t.elapsed().as_secs_f32();
        assert!(secs < 10.0, "{name} took {secs} s for {n} entries");
    }
}

#[test]
fn a_huge_cisco_style_paste_is_read_in_bounded_time() {
    let mut text = String::from("hostname big\n");
    for i in 0..100_000 {
        text += &format!("interface GigabitEthernet{}/{}/{}\n description host{i}\n", i / 40_000, i / 400 % 100, i % 400);
    }
    let t = std::time::Instant::now();
    let d = parse(&text, "");
    let secs = t.elapsed().as_secs_f32();
    assert!(secs < 15.0, "took {secs} s");
    assert!(d[0].ifaces.len() <= crate::runconfig::MAX_INTERFACES + 1, "{} interfaces kept", d[0].ifaces.len());
}

#[test]
fn the_biggest_realistic_device_is_read_in_full() {
    // A 576-port chassis, every VLAN with its own routed interface (4,094), 300 port-channels, loopbacks and some sub-interfaces: nothing is lost.
    let mut text = String::from("hostname chassis\n");
    for i in 0..576 {
        text += &format!("interface Ethernet{}/{}\n description port{i}\n", i / 48 + 1, i % 48 + 1);
    }
    for v in 1..=4094 {
        text += &format!("interface Vlan{v}\n ip address 10.{}.{}.1 255.255.255.0\n", v / 250, v % 250);
    }
    for p in 1..=300 {
        text += &format!("interface Port-channel{p}\n");
    }
    for l in 0..20 {
        text += &format!("interface Loopback{l}\n");
    }
    let d = parse(&text, "");
    assert_eq!(d[0].ifaces.len(), 576 + 4094 + 300 + 20);
    assert!(d[0].ifaces.len() < crate::runconfig::MAX_INTERFACES, "room to spare");
}

#[test]
fn juniper_aggregated_ethernet_members_and_their_interface_become_a_port_channel() {
    // The set form, with the newer and the older name for the member option.
    let text = "set system host-name jx1\nset interfaces ge-0/0/0 gigether-options 802.3ad ae0\nset interfaces ge-0/0/1 ether-options 802.3ad ae0\nset interfaces ge-0/0/2 description to-server\nset interfaces ae0 description \"to core\"\nset interfaces ae0 aggregated-ether-options lacp active\nset interfaces ae0 unit 0 family ethernet-switching interface-mode trunk\nset interfaces ae0 unit 0 family ethernet-switching vlan members [ 10 20 ]\nset interfaces ae1 unit 0 family inet address 10.1.1.1/30\n";
    let d = parse(text, "");
    let j = dev(&d, "jx1");
    assert_eq!(j.find("ge-0/0/0").unwrap().channel, Some(1), "ae0 is port-channel 1: channels count from 1 here");
    assert_eq!(j.find("ge-0/0/1").unwrap().channel, Some(1));
    assert_eq!(j.find("ge-0/0/2").unwrap().channel, None);
    let ae = j.find("Po1").expect("ae0 is port-channel 1");
    assert_eq!(ae.description, "to core");
    assert!(ae.allowed.as_ref().is_some_and(|a| a.members().contains(&10) && a.members().contains(&20)), "the trunk's VLANs are on the channel");
    let ae1 = j.find("Po2").unwrap();
    assert_eq!((ae1.addrs.len(), ae1.description.as_str()), (1, "ae1"), "an aggregate with an address and no members is still a port-channel, and a bare one keeps its Junos name");
    // The braces form says the same.
    let braces = "system {\n    host-name jx2;\n}\ninterfaces {\n    ge-1/0/0 {\n        gigether-options {\n            802.3ad ae3;\n        }\n    }\n    ae3 {\n        description \"uplink\";\n    }\n}\n";
    let d = parse(braces, "");
    let j = dev(&d, "jx2");
    assert_eq!(j.find("ge-1/0/0").unwrap().channel, Some(4));
    assert_eq!(j.find("Po4").unwrap().description, "uplink");
}

#[test]
fn fortigate_aggregate_and_redundant_interfaces_become_port_channels() {
    let text = "config system global\n    set hostname \"fg1\"\nend\nconfig system interface\n    edit \"agg1\"\n        set vdom \"root\"\n        set type aggregate\n        set member \"port1\" \"port2\"\n        set ip 10.0.0.1 255.255.255.0\n        set alias \"to-core\"\n    next\n    edit \"port1\"\n        set type physical\n    next\n    edit \"port3\"\n        set type physical\n    next\n    edit \"red\"\n        set type redundant\n        set member \"port3\" \"port4\"\n    next\nend\nconfig firewall policy\nend\n";
    let d = parse(text, "");
    let f = dev(&d, "fg1");
    assert_eq!(f.find("port1").unwrap().channel, Some(1));
    assert_eq!(f.find("port2").unwrap().channel, Some(1));
    let po = f.find("Po1").expect("agg1 is port-channel 1");
    assert_eq!((po.addrs.len(), po.description.as_str()), (1, "to-core"));
    assert!(f.find("agg1").is_none(), "the aggregate is known by its channel, not by its old name");
    // A redundant interface without a number in its name takes the next free number, and its members are in it.
    assert_eq!(f.find("port3").unwrap().channel, f.find("port4").unwrap().channel);
    assert!(f.find("port3").unwrap().channel.is_some_and(|n| n != 1));
}
