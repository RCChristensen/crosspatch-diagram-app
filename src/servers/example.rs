// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A ready-made example for trying the Servers tab without real servers: File > From Template > Example servers. A small made-up data center on two pages:
//! three virtualization hosts in one cluster (with their virtual machines inside their boxes), a few physical servers, and a disaster-recovery host. It has
//! deliberate problems for the checks to find: a host whose virtual machines want more memory than it has, a cluster that could not lose one particular host,
//! a cluster of one, a machine that runs nowhere, a circle of needs, a need that names nothing, and an inventory export that disagrees with the drawing in
//! four ways. `examples/` in the source folder also holds the same drawing as files, two host printouts for Read a Host and the inventory for Server Drift.

use super::*;
use eframe::egui::{Pos2, pos2, vec2};

struct Builder<'a> {
    doc: &'a mut Document,
    page: usize,
}

impl Builder<'_> {
    fn add(&mut self, mut s: Shape, fields: &[(&str, &str)]) -> u64 {
        let id = self.doc.alloc_id();
        s.id = id;
        s.data = fields.iter().filter(|f| !f.1.is_empty()).map(|(l, v)| DataField { label: (*l).into(), value: (*v).into() }).collect();
        self.doc.pages[self.page].shapes.push(s);
        id
    }

    /// A virtualization host: a box that its virtual machines sit inside.
    #[allow(clippy::too_many_arguments)] // the plain facts about one host
    fn host(&mut self, name: &str, cluster: &str, cores: &str, ram: &str, disk: &str, ip: &str, at: Pos2, size: (f32, f32)) {
        let mut s = Shape::new(0, ShapeKind::Container, at);
        s.size = vec2(size.0, size.1);
        s.text = name.into();
        self.add(s, &[(HOSTNAME, name), (CLUSTER, cluster), (CPU_CORES, cores), (RAM, ram), (DISK, disk), (IP, ip), ("OS", "VMware ESXi 8.0")]);
    }

    /// A virtual machine, placed inside its host's box (or given a `Host` field when it is drawn elsewhere).
    #[allow(clippy::too_many_arguments)] // the plain facts about one machine
    fn vm(&mut self, name: &str, vcpu: &str, ram: &str, disk: &str, ip: &str, os: &str, needs: &str, host: &str, at: Pos2) -> u64 {
        let mut s = Shape::new(0, ShapeKind::Rectangle, at);
        s.size = vec2(84.0, 44.0);
        s.text = name.into();
        s.style.fill = eframe::egui::Color32::from_rgb(0xDD, 0xEB, 0xF7);
        s.style.text_color = eframe::egui::Color32::from_gray(30);
        self.add(s, &[(HOSTNAME, name), (VCPU, vcpu), (RAM, ram), (DISK, disk), (IP, ip), ("OS", os), (DEPENDS_ON, needs), (HOST_OF, host)])
    }

    /// A physical server.
    #[allow(clippy::too_many_arguments)] // the plain facts about one server
    fn server(&mut self, name: &str, cores: &str, ram: &str, disk: &str, ip: &str, os: &str, needs: &str, at: Pos2) -> u64 {
        let mut s = Shape::new(0, ShapeKind::Server, at);
        s.text = name.into();
        s.size = vec2(70.0, 90.0);
        self.add(s, &[(HOSTNAME, name), (CPU_CORES, cores), (RAM, ram), (DISK, disk), (IP, ip), ("OS", os), (DEPENDS_ON, needs)])
    }

    fn note(&mut self, text: &str, at: Pos2, width: f32) {
        let mut s = Shape::new(0, ShapeKind::Text, at);
        s.size = vec2(width, 54.0);
        s.text = text.into();
        s.style.text_color = eframe::egui::Color32::from_gray(90);
        s.style.font_size = 11.0;
        self.add(s, &[]);
    }
}

/// The example drawing.
pub fn example_servers() -> Document {
    let mut doc = Document::blank();
    doc.pages[0].name = "Production".into();
    doc.pages[0].custom_size = Some(vec2(1400.0, 860.0));
    doc.pages[0].landscape = true;
    let mut b = Builder { doc: &mut doc, page: 0 };
    let none = "";
    // Three hosts of the "prod" cluster. esx2 is given more virtual machine memory than it has; esx3 is a smaller host, so the cluster cannot lose esx2.
    b.host("esx1", "prod", "32", "256", "8192", "10.0.1.11", pos2(230.0, 200.0), (420.0, 230.0));
    b.host("esx2", "prod", "32", "256", "8192", "10.0.1.12", pos2(690.0, 200.0), (420.0, 230.0));
    b.host("esx3", "prod", "16", "128", "4096", "10.0.1.13", pos2(1150.0, 200.0), (420.0, 230.0));
    // (web01 and cache01 sit side by side so the line between them is short)
    b.vm("app01", "16", "64", "200", "10.0.5.31", "Ubuntu 22.04", "db01; dc01", none, pos2(80.0, 215.0));
    b.vm("web02", "8", "16", "100", "10.0.5.22", "Ubuntu 22.04", "app01; dc01", none, pos2(180.0, 215.0));
    let w1 = b.vm("web01", "8", "16", "100", "10.0.5.21", "Ubuntu 22.04", "app01; dc01", none, pos2(280.0, 215.0));
    let cache = b.vm("cache01", "4", "8", "50", "10.0.5.41", "Ubuntu 22.04", none, none, pos2(380.0, 215.0));
    b.vm("app02", "16", "64", "200", "10.0.5.32", "Ubuntu 22.04", "db01; dc01", none, pos2(590.0, 215.0));
    b.vm("db01", "24", "192", "1000", "10.0.5.51", "Red Hat 9", "san01; dc01", none, pos2(690.0, 215.0));
    b.vm("mail01", "4", "16", "200", "10.0.5.61", "Windows Server 2022", "dc01", none, pos2(790.0, 215.0));
    b.vm("report01", "8", "32", "300", "10.0.5.71", "Ubuntu 22.04", "db01; batch01", none, pos2(1050.0, 215.0));
    b.vm("batch01", "8", "16", "100", "10.0.5.72", "Ubuntu 22.04", "report01", none, pos2(1150.0, 215.0));
    b.vm("monitor01", "4", "8", "100", "10.0.5.81", "Ubuntu 22.04", "ghost-queue", none, pos2(1250.0, 215.0));
    // Physical servers.
    b.server("lb01", "4", "16", "240", "10.0.5.10", "Linux (HAProxy)", "web01; web02", pos2(250.0, 480.0));
    b.server("dc01", "4", "32", "500", "10.0.5.5", "Windows Server 2022", none, pos2(450.0, 480.0));
    b.server("san01", "16", "128", "200000", "10.0.2.5", "Storage appliance", none, pos2(650.0, 480.0));
    b.server("backup01", "8", "64", "50000", "10.0.2.9", "Ubuntu 22.04", "san01", pos2(850.0, 480.0));
    // A machine with no host in the drawing, and one that names its host (it is drawn away from the box).
    b.vm("orphan01", "2", "4", "40", "10.0.5.99", "Ubuntu 18.04", none, none, pos2(1000.0, 480.0));
    b.vm("tools01", "2", "8", "60", "10.0.5.91", "Ubuntu 22.04", "dc01", "esx3", pos2(1250.0, 480.0));
    b.note("The dashed line is a Depends On line (Servers > Depends On Line): web01 needs cache01", pos2(300.0, 620.0), 380.0);
    b.note("orphan01 is on no host (not inside a host box, no Host data): Host Capacity lists it", pos2(1000.0, 570.0), 200.0);
    b.note("tools01 is drawn away from its host but says Host = esx3", pos2(1250.0, 570.0), 180.0);
    // One line with the Depends On role, from web01 to cache01.
    let id = b.doc.alloc_id();
    let mut c = Connector::new(id, End::Shape { shape: w1 }, End::Shape { shape: cache }, Routing::Straight);
    c.style.pattern = LinePattern::Dash;
    c.data.push(DataField { label: crate::lineroles::FLOW_FIELD.into(), value: DEPENDS_FLOW.into() });
    b.doc.pages[0].connectors.push(c);
    // The disaster-recovery site: one host, so no spare.
    let mut page2 = Page::new("DR site".to_string());
    page2.custom_size = Some(vec2(1400.0, 860.0));
    page2.landscape = true;
    doc.pages.push(page2);
    let mut b = Builder { doc: &mut doc, page: 1 };
    b.host("dr-esx1", "dr", "16", "64", "2000", "10.9.1.11", pos2(400.0, 250.0), (440.0, 230.0));
    b.vm("dr-db01", "8", "32", "500", "10.9.5.51", "Red Hat 9", "dr-dc01", none, pos2(290.0, 265.0));
    b.vm("dr-app01", "8", "16", "100", "10.9.5.31", "Ubuntu 22.04", "dr-db01; dr-dc01", none, pos2(400.0, 265.0));
    b.vm("dr-dc01", "2", "8", "60", "10.9.5.5", "Windows Server 2022", none, none, pos2(510.0, 265.0));
    b.note("One host in its own cluster: Host Capacity says there is no spare (N+1 is not possible)", pos2(400.0, 420.0), 420.0);
    doc
}

/// A small drawing for where the network and the servers meet (File > From Template > Demo Templates > Example network and servers): a network page with six
/// switches (one access switch with a single uplink) and a servers page with two virtualization hosts, each plugged into one access switch and written
/// (`Depends on`) as needing it, with the machines needing their host and each other. So Find Weak Points flags the single uplink and Dependencies shows
/// what stops with that switch, the host above it and every machine on the host.
pub fn example_network_and_servers() -> Document {
    let mut doc = Document::blank();
    crate::examples::overlap_network_page(&mut doc);
    let mut page2 = Page::new("Servers".to_string());
    page2.custom_size = Some(vec2(1400.0, 860.0));
    page2.landscape = true;
    doc.pages.push(page2);
    let mut b = Builder { doc: &mut doc, page: 1 };
    let none = "";
    b.host("esx1", "prod", "32", "256", "8192", "10.1.5.11", pos2(400.0, 240.0), (500.0, 220.0));
    b.host("esx2", "prod", "32", "256", "8192", "10.1.5.12", pos2(1000.0, 240.0), (380.0, 220.0));
    b.vm("web01", "8", "16", "100", "10.1.6.21", "Ubuntu 22.04", "app01; esx1", none, pos2(260.0, 255.0));
    b.vm("app01", "16", "64", "200", "10.1.6.31", "Ubuntu 22.04", "db01; esx1", none, pos2(400.0, 255.0));
    b.vm("db01", "24", "96", "1000", "10.1.6.51", "Red Hat 9", "esx1", none, pos2(540.0, 255.0));
    b.vm("web02", "8", "16", "100", "10.1.6.22", "Ubuntu 22.04", "app02; esx2", none, pos2(920.0, 255.0));
    b.vm("app02", "16", "64", "200", "10.1.6.32", "Ubuntu 22.04", "esx2", none, pos2(1080.0, 255.0));
    // Each host needs the access switch it plugs into (names on the Network page).
    for (host, switch) in [("esx1", "acc1"), ("esx2", "acc2")] {
        if let Some(s) = b.doc.pages[1].shapes.iter_mut().find(|s| s.text == host) {
            s.data.push(DataField { label: DEPENDS_ON.into(), value: switch.into() });
        }
    }
    // VLAN 20 for the hosts, VLAN 30 for the machines on them (the switches on the Network page carry both).
    for s in b.doc.pages[1].shapes.iter_mut().filter(|s| field(s, HOSTNAME).is_some()) {
        let vlan = if s.kind.is_container() { "20" } else { "30" };
        s.data.push(DataField { label: "VLANs".into(), value: vlan.into() });
        s.data.push(DataField { label: "VLAN names".into(), value: crate::examples::OVERLAP_VLAN_NAMES.into() });
    }
    b.note("esx1 plugs into acc1 and esx2 into acc2 (Network page); the hosts are on VLAN 20 and the machines on VLAN 30. Servers > Dependencies > If this fails: choose acc1 (or dist1) and see esx1, web01, app01 and db01 stop with it; choose acc2 and only esx2, web02 and app02 do.", pos2(700.0, 520.0), 560.0);
    let numbers = crate::fields::SimpleHf { page_on: true, page_slot: 4, page_style: crate::fields::PageNumberStyle::PageOf, ..Default::default() }.to_header_footer();
    for p in &mut doc.pages {
        p.header_footer = numbers.clone();
    }
    doc
}

/// What an inventory export (a vCenter or CMDB CSV) says about the same hosts and machines, with four planted differences: `orphan01` is drawn but is not
/// in the inventory, `app07` and `pilot01` are in the inventory but not drawn, `app01` has half the memory, and `web02` another address.
pub fn example_inventory() -> String {
    let doc = example_servers();
    let mut out = String::from("Name,IP Address,Num CPU,Memory MB\n");
    for (_, s, name) in named_shapes(&doc) {
        if !is_host(s) || name == "orphan01" {
            continue;
        }
        let cpu = field(s, CPU_CORES).or_else(|| field(s, VCPU)).unwrap_or("");
        let gb = field(s, RAM).and_then(gigabytes).unwrap_or(0.0);
        let (mut ip, mut mb) = (field(s, IP).unwrap_or("").to_string(), (gb * 1024.0).round() as u64);
        if name == "app01" {
            mb /= 2;
        }
        if name == "web02" {
            ip = "10.0.5.122".into();
        }
        out.push_str(&format!("{name}.corp.local,{ip},{cpu},{mb}\n"));
    }
    out.push_str("app07.corp.local,10.0.5.37,4,8192\npilot01.corp.local,10.0.5.201,2,4096\n");
    out
}

/// What a Linux host printed (hostnamectl, ip a, lscpu, free, df, systemctl, docker ps): paste into Read a Host.
pub fn example_linux_printout() -> String {
    let docker = {
        let row = |a: &str, b: &str, c: &str, d: &str, e: &str, f: &str, g: &str| format!("{a:<15}{b:<17}{c:<15}{d:<14}{e:<13}{f:<10}{g}\n");
        row("CONTAINER ID", "IMAGE", "COMMAND", "CREATED", "STATUS", "PORTS", "NAMES") + &row("a1b2c3d4e5f6", "nginx:1.25", "\"nginx -g\"", "3 weeks ago", "Up 3 weeks", "80/tcp", "shop-web") + &row("0f9e8d7c6b5a", "redis:7", "\"redis-server\"", "3 weeks ago", "Up 3 weeks", "6379/tcp", "shop-cache")
    };
    format!(
        "admin@web01:~$ hostnamectl\n   Static hostname: web01\n  Operating System: Ubuntu 22.04.4 LTS\n            Kernel: Linux 5.15.0-101-generic\nadmin@web01:~$ ip a\n1: lo: <LOOPBACK,UP,LOWER_UP> mtu 65536\n    inet 127.0.0.1/8 scope host lo\n2: ens192: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500\n    inet 10.0.5.21/24 brd 10.0.5.255 scope global ens192\n3: docker0: <NO-CARRIER,BROADCAST,MULTICAST,UP> mtu 1500\n    inet 172.17.0.1/16 brd 172.17.255.255 scope global docker0\nadmin@web01:~$ lscpu\nArchitecture:                    x86_64\nCPU(s):                          8\nModel name:                      Intel(R) Xeon(R) Gold 6338 CPU @ 2.00GHz\nadmin@web01:~$ free -m\n               total        used        free      shared  buff/cache   available\nMem:           16008        4310        6200         120        5498       11300\nSwap:           2047           0        2047\nadmin@web01:~$ df -h\nFilesystem      Size  Used Avail Use% Mounted on\ntmpfs           1.6G  1.2M  1.6G   1% /run\n/dev/sda2        98G   41G   53G  44% /\n/dev/sdb1       200G   88G  102G  47% /var/www\nadmin@web01:~$ systemctl list-units --type=service\n  nginx.service              loaded active running A high performance web server\n  ssh.service                loaded active running OpenBSD Secure Shell server\n  cron.service               loaded active running Regular background program processing daemon\n  docker.service             loaded active running Docker Application Container Engine\nadmin@web01:~$ docker ps\n{docker}"
    )
}

/// What a Windows host printed (systeminfo, ipconfig, Get-Service, Get-PSDrive): paste into Read a Host.
pub fn example_windows_printout() -> String {
    "PS C:\\> systeminfo\nHost Name:                 DC01\nOS Name:                   Microsoft Windows Server 2022 Standard\nTotal Physical Memory:     32,767 MB\nPS C:\\> ipconfig\nEthernet adapter Ethernet0:\n   IPv4 Address. . . . . . . . . . . : 10.0.5.5(Preferred)\nPS C:\\> Get-CimInstance Win32_ComputerSystem | Select NumberOfLogicalProcessors\nNumberOfLogicalProcessors : 4\nPS C:\\> Get-PSDrive -PSProvider FileSystem\nName           Used (GB)     Free (GB)\n----           ---------     ---------\nC                  61.20        178.80\nD                 212.50        287.50\nPS C:\\> Get-Service\nStatus   Name               DisplayName\n------   ----               -----------\nRunning  DNS                DNS Server\nRunning  NTDS               Active Directory Domain Services\nRunning  Kdc                Kerberos Key Distribution Center\nStopped  Fax                Fax\nRunning  W32Time            Windows Time\n".to_string()
}

#[cfg(test)]
pub const README: &str = "Crosspatch example servers
============================

A made-up small data center for trying the Servers tab without real servers.

Files in this folder
  example-servers.vsdx / .diagram   the drawing (two pages): open it from the File tab, or use File > From Template > Example servers.
  example-servers-inventory.csv     what a vCenter or CMDB export says about the same machines: paste it into Servers > Server Drift.
  example-host-linux.txt            what a Linux web server printed: paste into Servers > Read a Host.
  example-host-windows.txt          what a Windows domain controller printed: paste into Servers > Read a Host.
  (No files needed: the Read a Host and Server Drift windows have \"Try the example\" buttons that fill their boxes.)

Things to try
  Host Capacity           esx2: its virtual machines add up to 272 GB of memory on a 256 GB host (flagged). The prod cluster cannot lose esx1 (48 GB free on the
                          others, 104 GB to move) or esx2 (216 GB free, 272 GB to move); it could lose esx3. The DR host is a cluster of one, so no spare;
                          orphan01 is on no host; tools01 is drawn away from its host but says Host = esx3.
  Dependencies            choose db01: what stops if it fails (app01, app02, web01, web02, lb01, report01...); choose san01: the whole chain above it, and backup01.
                          Order: dc01 and san01 first, then db01, app01, web01, lb01 last, and the other way for a shut-down. report01 and batch01 need each other:
                          a circle, so there is no start-up order until one of them is changed; monitor01 needs \"ghost-queue\", which is not drawn (listed as a name
                          that matches nothing). The line from web01 to cache01 is the Depends On line role.
  Server Drift            paste example-servers-inventory.csv: orphan01 is drawn and not in the inventory; app07 and pilot01 are in the inventory and not drawn (the
                          window can draw them); app01 has 64 GB drawn and 32 GB in the inventory; web02's address differs.
  Read a Host             click a host, then paste example-host-linux.txt: its name, addresses, CPUs, memory, disks, services and containers fill in. Or with nothing
                          selected, to add a new host. Try example-host-windows.txt the same way. A password typed in the paste would never be kept.
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_network_and_servers_demo_shows_a_network_weak_point_and_what_stops_with_it() {
        let doc = example_network_and_servers();
        assert_eq!(doc.pages.len(), 2);
        // The network side: six switches, and acc1 is found as having a single uplink.
        let net = crate::netcheck::Net::build(&doc, None);
        assert_eq!(net.device_count(), 7, "the hosts and machines are not network devices");
        assert!(net.ip_offers.is_empty() && net.warnings.is_empty(), "{:?} {:?}", net.ip_offers, net.warnings);
        let (found, _) = crate::netcheck::weak_findings(&net, 0);
        assert!(found.iter().any(|f| f.text.contains("acc1")), "{:?}", found.iter().map(|f| &f.text).collect::<Vec<_>>());
        assert!(!found.iter().any(|f| f.text.contains("acc2")), "acc2 has two uplinks");
        // The servers side: what stops with each switch, across the two pages.
        let map = deps::DepMap::build(&doc);
        assert!(map.unresolved.is_empty(), "{:?}", map.unresolved);
        assert!(map.circles().is_empty());
        let stops = |name: &str| -> Vec<String> {
            let i = map.nodes.iter().position(|n| n.name == name).unwrap();
            let mut v: Vec<String> = map.blast_radius(i).into_iter().map(|(w, _)| map.name(w).to_string()).collect();
            v.sort();
            v
        };
        assert_eq!(stops("acc1"), ["app01", "db01", "esx1", "web01"]);
        assert_eq!(stops("dist1"), ["acc1", "app01", "db01", "esx1", "web01"]);
        assert_eq!(stops("acc2"), ["app02", "esx2", "web02"]);
        // Nobody wrote that acc1 needs dist1, or that everything needs the edge router: it is worked out from the lines (acc2 has two ways up, so it needs no one switch).
        assert_eq!(map.exit, ["isp-edge"]);
        let needs = |name: &str| -> Vec<String> {
            let i = map.nodes.iter().position(|n| n.name == name).unwrap();
            let mut v: Vec<String> = map.needs[i].iter().map(|&w| map.name(w).to_string()).collect();
            v.sort();
            v
        };
        assert_eq!(needs("acc1"), ["dist1"]);
        assert_eq!(needs("dist1"), ["isp-edge"]);
        assert_eq!(needs("acc2"), ["isp-edge"]);
        assert_eq!(needs("esx1"), ["acc1"], "what the person wrote stays as it was written");
        assert_eq!(stops("isp-edge"), ["acc1", "acc2", "app01", "app02", "db01", "dist1", "esx1", "esx2", "web01", "web02"]);
        // VLANs: the hosts are on 20 and the machines on 30, and the trunks between the switches carry both.
        let vlans = |s: &Shape| field(s, "VLANs").map(str::to_string);
        assert!(doc.pages[1].shapes.iter().filter(|s| s.kind.is_container()).all(|s| vlans(s).as_deref() == Some("20")));
        assert!(doc.pages[1].shapes.iter().filter(|s| field(s, HOSTNAME).is_some() && !s.kind.is_container()).all(|s| vlans(s).as_deref() == Some("30")));
        assert!(doc.pages[0].connectors.iter().all(|c| crate::vlanview::link_vlans(c).allowed.is_some_and(|a| a.iter().copied().collect::<Vec<_>>() == [20, 30])));
        let mut app = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        app.doc = doc.clone();
        app.generate_view("vlan");
        let titles: Vec<String> = app.cur().shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.clone()).collect();
        assert!(titles.iter().any(|t| t.starts_with("VLAN 20")) && titles.iter().any(|t| t.starts_with("VLAN 30")), "{titles:?}");
        // The hosts still read as hosts for Host Capacity, and every page carries the page number.
        let cap = analyze(&doc);
        assert_eq!(cap.hosts.len(), 2);
        assert_eq!(cap.hosts.iter().map(|h| h.vms.len()).sum::<usize>(), 5);
        assert!(doc.pages.iter().all(|p| p.header_footer.footer.iter().any(|f| f.contains("{page}"))));
    }

    #[test]
    fn the_example_drawing_has_the_machines_and_every_planted_problem_is_found() {
        let doc = example_servers();
        assert_eq!(doc.pages.len(), 2);
        // Capacity: esx2 is over-committed on memory, the prod cluster cannot lose esx2, the DR host has no spare, orphan01 is on no host, tools01 is on esx3.
        let cap = analyze(&doc);
        let esx2 = cap.hosts.iter().find(|h| h.name == "esx2").unwrap();
        assert!(esx2.warnings().iter().any(|w| w.contains("memory over-committed")), "{:?}", esx2.warnings());
        assert_eq!(esx2.vms.len(), 3);
        let prod = cap.clusters.iter().find(|c| c.name == "prod").unwrap();
        assert!(!prod.survives());
        assert!(prod.cases.iter().any(|c| c.failed == "esx2" && !c.shortfalls.is_empty()));
        assert!(prod.cases.iter().any(|c| c.failed == "esx1" && !c.shortfalls.is_empty()), "esx2's overload also leaves too little for esx1's machines");
        assert!(prod.cases.iter().any(|c| c.failed == "esx3" && c.shortfalls.is_empty()), "esx3 could be lost");
        let dr = cap.clusters.iter().find(|c| c.name == "dr").unwrap();
        assert_eq!(dr.hosts, vec!["dr-esx1".to_string()]);
        assert!(!dr.survives());
        assert_eq!(cap.unplaced.iter().map(|u| u.2.as_str()).collect::<Vec<_>>(), vec!["orphan01"]);
        let esx3 = cap.hosts.iter().find(|h| h.name == "esx3").unwrap();
        assert!(esx3.vms.contains(&"tools01".to_string()), "named by its Host field: {:?}", esx3.vms);
        // Dependencies: what stops with db01 and san01, the order, the circle and the name that matches nothing.
        let map = DepMap::build(&doc);
        let idx = |n: &str| map.nodes.iter().position(|x| x.name == n).unwrap();
        let stops = |n: &str| -> Vec<&str> { map.blast_radius(idx(n)).into_iter().map(|(i, _)| map.name(i)).collect() };
        let db = stops("db01");
        for want in ["app01", "app02", "web01", "web02", "lb01", "report01"] {
            assert!(db.contains(&want), "{want} stops with db01: {db:?}");
        }
        assert!(stops("san01").contains(&"db01") && stops("san01").contains(&"backup01"));
        assert!(stops("cache01").contains(&"web01"), "the Depends On line counts");
        assert_eq!(map.unresolved.iter().map(|u| u.1.as_str()).collect::<Vec<_>>(), vec!["ghost-queue"]);
        let circle: Vec<&str> = map.circles().into_iter().map(|i| map.name(i)).collect();
        assert!(circle.contains(&"report01") && circle.contains(&"batch01") && circle.len() == 2, "{circle:?}");
        assert!(map.startup_order().is_err(), "the circle blocks an order");
        // Without the circle there is a start-up order with dc01 and san01 before db01, and db01 before web01.
        let mut fixed = doc.clone();
        for s in fixed.pages[0].shapes.iter_mut().filter(|s| s.text == "batch01") {
            s.data.retain(|d| d.label != DEPENDS_ON);
        }
        let ok = DepMap::build(&fixed);
        let layers = ok.startup_order().expect("an order once the circle is broken");
        let step = |n: &str| layers.iter().position(|l| l.iter().any(|i| ok.name(*i) == n)).unwrap();
        assert!(step("san01") < step("db01") && step("dc01") < step("db01") && step("db01") < step("app01") && step("app01") < step("web01") && step("web01") < step("lb01"));
    }

    #[test]
    fn the_example_inventory_disagrees_with_the_drawing_in_the_four_planted_ways() {
        let rows = read_text(&example_inventory()).expect("the example inventory reads");
        let d = compare(&example_servers(), &rows);
        assert_eq!(d.drawn_only.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), vec!["orphan01"]);
        let mut only: Vec<&str> = d.inventory_only.iter().map(|r| r.name.split('.').next().unwrap()).collect();
        only.sort();
        assert_eq!(only, vec!["app07", "pilot01"]);
        let different: Vec<(&str, &str)> = d.different.iter().map(|x| (x.2.as_str(), x.3.as_str())).collect();
        assert!(different.iter().any(|(n, w)| *n == "app01" && w.contains("memory: drawn 64.0 GB, inventory 32.0 GB")), "{different:?}");
        assert!(different.iter().any(|(n, w)| *n == "web02" && w.contains("10.0.5.122")), "{different:?}");
        assert_eq!(d.different.len(), 2, "nothing else differs: {different:?}");
        assert!(d.agree >= 15, "the rest agree: {}", d.agree);
    }

    #[test]
    fn the_example_printouts_fill_in_a_host() {
        let linux = parse(&example_linux_printout());
        assert_eq!(linux.hostname.as_deref(), Some("web01"));
        assert_eq!(linux.os.as_deref(), Some("Ubuntu 22.04.4 LTS"));
        assert_eq!((linux.cpu_cores, linux.ips.clone()), (Some(8), vec!["10.0.5.21".to_string(), "172.17.0.1".to_string()]));
        assert!(linux.ram_gb.is_some_and(|r| (r - 15.6).abs() < 0.2));
        assert_eq!(linux.disks.len(), 2);
        assert_eq!(linux.services, vec!["nginx", "ssh", "cron", "docker"]);
        assert_eq!(linux.containers, vec!["shop-web (nginx:1.25)", "shop-cache (redis:7)"]);
        let win = parse(&example_windows_printout());
        assert_eq!((win.hostname.as_deref(), win.cpu_cores), (Some("DC01"), Some(4)));
        assert_eq!(win.ips, vec!["10.0.5.5"]);
        assert_eq!(win.services, vec!["DNS", "NTDS", "Kdc", "W32Time"]);
        assert!((win.disk_total_gb() - 740.0).abs() < 0.5);
    }

    #[test]
    fn the_example_drawing_saves_reads_back_and_has_no_stray_text() {
        let doc = example_servers();
        let path = std::env::temp_dir().join("ds_example_servers.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        assert_eq!(crate::vsdx_read::read(&path).unwrap().doc.pages.len(), 2);
        // Round trip through the native file too.
        let back: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(named_shapes(&back).len(), named_shapes(&doc).len());
        for (_, s, _) in named_shapes(&doc) {
            assert!(s.data.iter().all(|d| !d.value.trim().is_empty()), "no empty data fields on {}", s.text);
        }
    }

    /// Draws both pages to pictures in the temporary folder, to look at (run by hand: `cargo test preview_server_example -- --ignored`).
    #[test]
    #[ignore = "writes pictures to the temporary folder"]
    fn preview_server_example() {
        let doc = example_servers();
        for (i, page) in doc.pages.iter().enumerate() {
            let img = crate::export::render_page(page, &doc.images, 1.0).unwrap();
            img.save(std::env::temp_dir().join(format!("ds_example_servers_{}.png", i + 1))).unwrap();
        }
    }

    /// Writes the example files into `examples/` (run by hand: `cargo test make_server_example_files -- --ignored`).
    #[test]
    #[ignore = "writes the example files into the examples folder"]
    fn make_server_example_files() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        std::fs::create_dir_all(&dir).unwrap();
        let doc = example_servers();
        crate::vsdx_write::write(&doc, &dir.join("example-servers.vsdx")).unwrap();
        std::fs::write(dir.join("example-servers.diagram"), serde_json::to_string_pretty(&doc).unwrap()).unwrap();
        std::fs::write(dir.join("example-servers-inventory.csv"), example_inventory()).unwrap();
        std::fs::write(dir.join("example-host-linux.txt"), example_linux_printout()).unwrap();
        std::fs::write(dir.join("example-host-windows.txt"), example_windows_printout()).unwrap();
        std::fs::write(dir.join("README-servers-example.txt"), README).unwrap();
    }
}
