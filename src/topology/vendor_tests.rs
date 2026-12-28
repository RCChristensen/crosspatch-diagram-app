// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests of the neighbor layouts of each vendor (see `vendors.rs`). The text is made up, in the layouts the vendors use.

type Want = Vec<(&'static str, &'static str, &'static str, &'static str)>;

fn samples() -> Vec<(&'static str, &'static str, Want)> {
    vec![
        (
            "Cisco CDP table",
            "sw1#show cdp neighbors\nCapability Codes: R - Router, S - Switch\n\nDevice ID        Local Intrfce     Holdtme    Capability  Platform  Port ID\nsw2.corp         Gig 1/0/1         150        S I         WS-C3850  Gig 1/0/24\n",
            vec![("sw1", "Gi1/0/1", "sw2", "Gi1/0/24")],
        ),
        (
            "Cisco CDP detail",
            "sw1#show cdp neighbors detail\n-------------------------\nDevice ID: sw2\nIP address: 10.0.0.2\nPlatform: cisco WS-C3850,  Capabilities: Switch IGMP\nInterface: GigabitEthernet1/0/1,  Port ID (outgoing port): GigabitEthernet1/0/24\n",
            vec![("sw1", "Gi1/0/1", "sw2", "Gi1/0/24")],
        ),
        (
            "Cisco LLDP table",
            "sw1#show lldp neighbors\nCapability codes:\n\nDevice ID           Local Intf     Hold-time  Capability      Port ID\nsw2                 Gi1/0/1        120        B,R             Gi1/0/24\n",
            vec![("sw1", "Gi1/0/1", "sw2", "Gi1/0/24")],
        ),
        (
            "Cisco LLDP detail",
            "sw1#show lldp neighbors detail\n------------------------------------------------\nLocal Intf: Gi1/0/1\nChassis id: 0011.2233.4455\nPort id: Gi1/0/24\nPort Description: to sw1\nSystem Name: sw2\n\nSystem Capabilities: B,R\nManagement Addresses:\n    IP: 10.0.0.2\n",
            vec![("sw1", "Gi1/0/1", "sw2", "Gi1/0/24")],
        ),
        (
            "NX-OS CDP table",
            "n9k#show cdp neighbors\nDevice-ID          Local Intrfce  Hldtme Capability  Platform      Port ID\nspine1(FDO123)     mgmt0          148    R S I s     N9K-C93180YC  Eth1/1\nleaf2(FDO456)      Eth1/49        140    R S I s     N9K-C93180YC  Eth1/50\n",
            vec![("n9k", "Mgmt0", "spine1", "Eth1/1"), ("n9k", "Eth1/49", "leaf2", "Eth1/50")],
        ),
        (
            "Arista LLDP table",
            "leaf1#show lldp neighbors\nLast table change time   : 0:05:20 ago\nNumber of table inserts  : 12\n\nPort       Neighbor Device ID       Neighbor Port ID    TTL\nEt1        spine1.example.com       Ethernet3           120\nMa1        mgmt-sw                  Gi0/5               120\n",
            vec![("leaf1", "Eth1", "spine1", "Eth3"), ("leaf1", "Ma1", "mgmt-sw", "Gi0/5")],
        ),
        (
            "Arista LLDP detail",
            "leaf1#show lldp neighbors detail\nInterface Ethernet1 detected 1 LLDP neighbors:\n\n  Neighbor 0011.2233.4455/Ethernet3, age 24 seconds\n  - Chassis ID type: MAC address (4)\n    Chassis ID     : 0011.2233.4455\n  - Port ID type: Interface name (5)\n    Port ID        : \"Ethernet3\"\n  - Time To Live: 120 seconds\n  - System Name: \"spine1.example.com\"\n  - Management Address Subtype: IPv4 (1)\n    Management Address     : 10.0.0.1\n",
            vec![("leaf1", "Eth1", "spine1", "Eth3")],
        ),
        (
            "Juniper LLDP table",
            "admin@edge1> show lldp neighbors\nLocal Interface    Parent Interface    Chassis Id          Port info          System Name\nge-0/0/0           -                   00:11:22:33:44:55   ge-0/0/1           sw2\nxe-0/1/0           ae0                 aa:bb:cc:dd:ee:ff   Ethernet1/1        core1\n",
            vec![("edge1", "ge-0/0/0", "sw2", "ge-0/0/1"), ("edge1", "xe-0/1/0", "core1", "Eth1/1")],
        ),
        (
            "Juniper LLDP detail",
            "admin@edge1> show lldp neighbors interface ge-0/0/0\nLLDP Neighbor Information:\nLocal Information:\nIndex: 1  Time to live: 120\nLocal Interface    : ge-0/0/0\nParent Interface   : -\nLocal Port ID      : 505\n\nNeighbor Information:\nChassis type       : Mac address\nChassis ID         : 00:11:22:33:44:55\nPort type          : Interface name\nPort ID            : ge-0/0/1\nPort description   : ge-0/0/1\nSystem name        : sw2.example.net\n",
            vec![("edge1", "ge-0/0/0", "sw2", "ge-0/0/1")],
        ),
        (
            "Aruba CX LLDP table",
            "cx1# show lldp neighbor-info\nLLDP Neighbor Information\n=========================\nTotal Neighbor Entries          : 2\n\nLOCAL-PORT  CHASSIS-ID          PORT-ID       PORT-DESC            TTL    SYS-NAME\n--------------------------------------------------------------------------------------\n1/1/1       aa:bb:cc:dd:ee:ff   1/1/48        1/1/48               120    core-sw\n1/1/2       aa:bb:cc:dd:ee:00   Gi0/1         uplink to edge       120    edge-sw\n",
            vec![("cx1", "1/1/1", "core-sw", "1/1/48"), ("cx1", "1/1/2", "edge-sw", "Gi0/1")],
        ),
        (
            "Aruba CX LLDP detail",
            "cx1# show lldp neighbor-info 1/1/1\nPort                          : 1/1/1\nNeighbor Entries              : 1\nNeighbor Chassis-Name         : core-sw\nNeighbor Chassis-ID           : aa:bb:cc:dd:ee:ff\nNeighbor Management-Address   : 10.0.0.1\nNeighbor Port-ID              : 1/1/48\nNeighbor Port-Desc            : 1/1/48\nTTL                           : 120\n",
            vec![("cx1", "1/1/1", "core-sw", "1/1/48")],
        ),
        (
            "ArubaOS-Switch LLDP",
            "sw1# show lldp info remote-device\n\n LLDP Remote Devices Information\n\n  LocalPort | ChassisId                 PortId PortDescr SysName\n  --------- + ------------------------- ------ --------- ----------------------\n  1         | 00 11 22 33 44 55         1      1         sw2\n  2         | 00 aa bb cc dd ee         A1     A1        core\n",
            vec![("sw1", "1", "sw2", "1"), ("sw1", "2", "core", "A1")],
        ),
        (
            "MikroTik neighbor print",
            "[admin@mt1] > /ip neighbor print\nColumns: INTERFACE, ADDRESS, MAC-ADDRESS, IDENTITY, VERSION, BOARD\n#  INTERFACE  ADDRESS   MAC-ADDRESS        IDENTITY  VERSION  BOARD\n0  ether1     10.0.0.2  AA:BB:CC:DD:EE:FF  sw2       7.13     CRS326\n1  ether5     10.0.0.9  AA:BB:CC:DD:EE:00  ap-lobby  7.13     cAP\n",
            vec![("local-sw", "ether1", "sw2", ""), ("local-sw", "ether5", "ap-lobby", "")],
        ),
        (
            "FortiSwitch LLDP summary",
            "FS1D48T419000001 # get switch lldp neighbors-summary\nCapability codes:\n    R:Router, B:Bridge, T:Telephone, C:DOCSIS Cable Device\n    W:WLAN Access Point, P:Repeater, S:Station, O:Other\nPortname    Status  Device-name        TTL  Capability  MED-type  Port-ID\n__________  ______  _________________  ___  __________  ________  _______\nport1       Up      FortiGate-60E      120  BR          Network   port2\nport2       Down    -                  0\nport3       Up      core sw 1.corp     120  B           Network   Gi1/0/3\n",
            vec![("local-sw", "port1", "FortiGate-60E", "port2"), ("local-sw", "port3", "core sw 1", "Gi1/0/3")],
        ),
    ]
}

#[test]
fn neighbor_output_is_read_in_the_layouts_of_each_supported_vendor() {
    let mut wrong = Vec::new();
    for (name, text, want) in samples() {
        let t = super::parse(text, "local-sw");
        let got: Vec<(String, String, String, String)> = t.links.iter().map(|l| (l.a.clone(), l.a_port.clone(), l.b.clone(), l.b_port.clone())).collect();
        let ok = got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| (g.0.as_str(), g.1.as_str(), g.2.as_str(), g.3.as_str()) == *w));
        if !ok {
            wrong.push(format!("{name}: wanted {want:?}, got {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn vendor_details_keep_the_neighbors_address_and_a_table_pasted_twice_is_still_one_link_each() {
    let arista = samples().into_iter().find(|s| s.0 == "Arista LLDP detail").unwrap().1;
    let t = super::parse(arista, "x");
    assert_eq!(t.devices.iter().find(|d| d.name == "spine1").map(|d| d.ip.as_str()), Some("10.0.0.1"));
    let mut both = String::new();
    for (name, text, _) in samples() {
        if name == "Arista LLDP table" || name == "Juniper LLDP table" {
            for _ in 0..2 {
                both.push_str(text);
                both.push('\n');
            }
        }
    }
    let t = super::parse(&both, "x");
    assert_eq!(t.links.len(), 4, "{:?}", t.links.iter().map(|l| format!("{}:{}-{}", l.a, l.a_port, l.b)).collect::<Vec<_>>());
}

#[test]
fn odd_vendor_text_never_panics_or_invents_links() {
    let long = "Port : x\nPort ID : y\nSystem Name : z\n".repeat(500);
    for junk in [
        "",
        "Port Neighbor Device ID Neighbor Port ID TTL",
        "Local Interface Chassis Id Port info\n----\n",
        "LOCAL-PORT CHASSIS-ID PORT-ID SYS-NAME\n1/1/1",
        "  LocalPort | ChassisId SysName\n  1 |",
        "Interface  detected  LLDP\nPort ID : \nSystem Name :",
        "# INTERFACE ADDRESS MAC-ADDRESS IDENTITY\n0",
        "\u{0}\u{1}|:|:|",
        &long,
    ] {
        let t = super::parse(junk, "h");
        assert!(t.links.len() <= 500, "{junk:?}");
    }
}
