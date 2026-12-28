// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Which vendors' output each pasted-text reader understands, as a table of made-up text in each vendor's layout. If a reader stops understanding a vendor, this
//! names the vendor and the reader. (The vendors' own table layouts are tested in `vendortables.rs`; neighbor output in `topology/vendor_tests.rs`.)

use crate::reachability::{Outcome, read, trace};

fn ip(s: &str) -> std::net::Ipv4Addr {
    s.parse().unwrap()
}

#[test]
fn every_supported_vendor_is_read_by_the_route_vlan_and_interface_readers() {
    let mut wrong = Vec::new();
    let routes: [(&str, &str, usize); 6] = [
        ("Cisco", "R1#show ip route\nS*    0.0.0.0/0 [1/0] via 10.0.0.1\nC        10.1.0.0/24 is directly connected, Vlan10\nO IA     10.4.0.0/24 [110/30] via 10.1.0.3, 2d03h, GigabitEthernet1/0/1\n", 3),
        ("Arista", "leaf1#show ip route\n S        0.0.0.0/0 [1/0] via 10.0.0.1, Ethernet1\n C        10.1.0.0/24 is directly connected, Vlan10\n O        10.4.0.0/24 [110/20] via 10.1.0.3, Vlan10\n", 3),
        ("Aruba CX", "cx1# show ip route\nPrefix              Nexthop          Interface     VRF(egress)       Origin/                    Distance/    Age\n----------------------------------------------------------------------------------------------------------------\n10.1.0.0/24         -                vlan10        -                 C                          [0/0]        00h:05m:06s\n0.0.0.0/0           10.0.0.1         1/1/1         -                 S                          [1/0]        00h:05m:06s\n", 2),
        ("Juniper", "admin@r1> show route\n\ninet.0: 2 destinations, 2 routes (2 active, 0 holddown, 0 hidden)\n+ = Active Route, - = Last Active, * = Both\n\n0.0.0.0/0          *[Static/5] 1d 02:03:04\n                    > to 10.0.0.1 via ge-0/0/0.0\n10.1.0.0/24        *[Direct/0] 1d 02:03:04\n                    > via ge-0/0/1.0\n", 2),
        ("MikroTik", "[admin@mt1] > /ip route print\n#      DST-ADDRESS        PREF-SRC        GATEWAY            DISTANCE\n0 A S  0.0.0.0/0                          10.0.0.1                  1\n1 ADC  10.1.0.0/24        10.1.0.1        bridge1                   0\n", 2),
        ("FortiGate", "fw1 # get router info routing-table all\nS*      0.0.0.0/0 [10/0] via 203.0.113.254, wan1\nC       10.0.0.0/24 is directly connected, lan\nO       10.4.0.0/24 [110/20] via 10.0.0.3, lan\n", 3),
    ];
    for (vendor, text, want) in routes {
        let got = crate::routetable::parse(text).len();
        if got != want {
            wrong.push(format!("routing table, {vendor}: {got} routes read, {want} expected"));
        }
    }
    let vlans: [(&str, &str, usize); 5] = [
        ("Cisco", "sw1#show vlan brief\nVLAN Name                             Status    Ports\n---- -------------------------------- --------- ----------------\n1    default                          active    Gi1/0/1\n10   Users                            active    Gi1/0/5\n", 2),
        ("Arista", "leaf1#show vlan\nVLAN  Name                             Status    Ports\n----- -------------------------------- --------- -------------------------------\n1     default                          active    Et1, Et2\n10    Users                            active    Et3\n", 2),
        ("Aruba CX", "VLAN  Name           Status   Reason          Reserved       Ports\n-------------------------------------------------------------------\n1     DEFAULT_VLAN_1 up       ok              static         1/1/1\n10    Users          up       ok              static         1/1/2\n", 2),
        ("ArubaOS-Switch", "  VLAN ID Name                             | Status     Voice Jumbo\n  ------- -------------------------------- + ---------- ----- -----\n  1       DEFAULT_VLAN                     | Port-based No    No\n  10      Users                            | Port-based No    No\n", 2),
        ("Juniper", "Routing instance        VLAN name             Tag          Interfaces\ndefault-switch          Users                 10\ndefault-switch          Voice                 20\n", 2),
    ];
    for (vendor, text, want) in vlans {
        let got = crate::vlantable::parse(text).len();
        if got != want {
            wrong.push(format!("VLAN table, {vendor}: {got} VLANs read, {want} expected"));
        }
    }
    let status: [(&str, &str, usize); 5] = [
        ("Cisco", "sw1#show interfaces status\nPort      Name               Status       Vlan       Duplex  Speed Type\nGi1/0/1   to dist1           connected    trunk      a-full  a-1000 10/100/1000BaseTX\nGi1/0/2                      notconnect   1          auto    auto  10/100/1000BaseTX\n", 2),
        ("Arista", "leaf1#show interfaces status\nPort       Name      Status       Vlan     Duplex Speed  Type            Flags Encapsulation\nEt1        uplink    connected    trunk    full   10G    10GBASE-SR\nEt2                  notconnect   1        unconf unconf 10GBASE-SR\n", 2),
        ("Aruba CX", "Port      Native  Mode   Type         Enabled Status  Reason                 Speed   Description\n-------------------------------------------------------------------------------------------\n1/1/1     1       access 1GbT         yes     up                             1000    uplink\n1/1/2     1       access --           no      down    Administratively down  --      spare\n", 2),
        ("ArubaOS-Switch", "  Port  Type      | Alert     Enabled Status Mode       Mode  Ctrl Limit\n  ----- --------- + --------- ------- ------ ---------- ----- ---- ------\n  1     100/1000T | No        Yes     Up     1000FDx    Auto  off  0\n  2     100/1000T | No        Yes     Down   1000FDx    Auto  off  0\n", 2),
        ("Juniper", "Interface               Admin Link Proto    Local                 Remote\nge-0/0/0                up    up\nge-0/0/1                up    down\n", 2),
    ];
    for (vendor, text, want) in status {
        let got: usize = crate::ifstatus::parse(text).iter().map(|d| d.ports.len()).sum();
        if got != want {
            wrong.push(format!("interface status, {vendor}: {got} ports read, {want} expected"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_juniper_link_that_is_down_is_not_reported_as_up() {
    let t = "admin@sw1> show interfaces terse\nInterface               Admin Link Proto    Local                 Remote\nge-0/0/0                up    up\nge-0/0/1                up    down\n";
    let d = crate::ifstatus::parse(t);
    let states: Vec<&str> = d[0].ports.iter().map(|p| p.status.as_str()).collect();
    assert_eq!(states, vec!["up", "down"], "this used to read both as up");
}

#[test]
fn reachability_reads_the_static_routes_and_protocols_of_juniper_fortigate_and_mikrotik() {
    let juniper = "set system host-name jr1\nset interfaces ge-0/0/0 unit 0 family inet address 10.1.0.1/24\nset routing-options static route 10.9.0.0/16 next-hop 10.1.0.254\nset protocols ospf area 0.0.0.0 interface ge-0/0/1.0\n";
    let d = read(juniper);
    assert_eq!((d[0].name.as_str(), d[0].addrs.len(), d[0].routes.len(), d[0].dynamic), ("jr1", 1, 1, true), "{d:?}");
    let forti = "config system global\n    set hostname \"fw1\"\nend\nconfig system interface\n    edit \"lan\"\n        set ip 10.1.0.1 255.255.255.0\n    next\nend\nconfig router static\n    edit 1\n        set gateway 10.1.0.254\n    next\n    edit 2\n        set dst 10.9.0.0 255.255.0.0\n        set gateway 10.1.0.253\n    next\nend\nconfig router bgp\n    set as 65000\nend\n";
    let d = read(forti);
    assert_eq!((d[0].name.as_str(), d[0].addrs.len(), d[0].routes.len(), d[0].dynamic), ("fw1", 1, 2, true), "{d:?}");
    assert_eq!(d[0].routes[0].len, 0, "no dst means the default route");
    let mikrotik = "/system identity\nset name=mt1\n/ip address\nadd address=10.1.0.1/24 interface=bridge1\n/ip route\nadd dst-address=0.0.0.0/0 gateway=10.1.0.254\n/routing ospf instance\nadd name=default\n";
    let d = read(mikrotik);
    assert_eq!((d[0].name.as_str(), d[0].routes.len(), d[0].dynamic), ("mt1", 1, true), "{d:?}");
    // Several devices of different vendors in one paste keep their own routes.
    let both = format!("{juniper}\n{forti}");
    let d = read(&both);
    assert_eq!(d.iter().map(|x| (x.name.as_str(), x.routes.len())).collect::<Vec<_>>(), vec![("jr1", 1), ("fw1", 2)]);
}

#[test]
fn a_trace_through_a_juniper_router_follows_its_static_route() {
    // jr1 has 10.1.0.0/24 on ge-0/0/0 and a static route to 10.9.0.0/16 via 10.1.0.254; ar1 owns 10.1.0.254 and 10.9.0.1.
    let cfg = "set system host-name jr1\nset interfaces ge-0/0/0 unit 0 family inet address 10.1.0.1/24\nset routing-options static route 10.9.0.0/16 next-hop 10.1.0.254\n\nhostname ar1\ninterface Ethernet1\n   no switchport\n   ip address 10.1.0.254/24\ninterface Ethernet2\n   no switchport\n   ip address 10.9.0.1/16\n";
    let devs = read(cfg);
    assert_eq!(devs.len(), 2, "{devs:?}");
    let p = trace(&devs, ip("10.1.0.50"), ip("10.9.0.77"));
    assert_eq!(p.outcome, Outcome::Reached, "{p:?}");
    assert_eq!(p.hops, vec!["jr1".to_string(), "ar1".to_string()]);
}
