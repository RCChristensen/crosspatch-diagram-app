// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Host and VM capacity: what the virtual machines on each host add up to against what the host has, and whether the other hosts of the same cluster could
//! take over the machines of any one host that died (N+1). A VM is a shape with a `vCPU` data field (or a `Host` field); it runs on the host named in its `Host`
//! field, or else on the smallest host box it sits inside. A host is a shape with `CPU cores`, `RAM GB` or `Disk GB` that is not a VM.

use super::*;
use eframe::egui::{self, RichText};
use std::collections::HashMap;

/// Virtual CPUs per physical core that a host is allowed to carry before the check complains (4:1 is a common rule for general servers).
pub const MAX_VCPU_PER_CORE: f64 = 4.0;
/// The share of a host's memory or disk above which the check warns.
pub const WARN_SHARE: f64 = 0.85;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostLoad {
    pub page: usize,
    pub shape: u64,
    pub name: String,
    pub cluster: String,
    pub cores: Option<f64>,
    pub ram_gb: Option<f64>,
    pub disk_gb: Option<f64>,
    pub vms: Vec<String>,
    pub vcpu: f64,
    pub vm_ram: f64,
    pub vm_disk: f64,
}

impl HostLoad {
    pub fn ram_share(&self) -> Option<f64> {
        self.ram_gb.filter(|r| *r > 0.0).map(|r| self.vm_ram / r)
    }
    pub fn disk_share(&self) -> Option<f64> {
        self.disk_gb.filter(|r| *r > 0.0).map(|r| self.vm_disk / r)
    }
    pub fn vcpu_ratio(&self) -> Option<f64> {
        self.cores.filter(|c| *c > 0.0).map(|c| self.vcpu / c)
    }
    /// What is wrong with this host's load, in words (empty when nothing).
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        if let Some(s) = self.ram_share() {
            if s > 1.0 {
                w.push(format!("memory over-committed: VMs have {:.0} GB, the host {:.0} GB", self.vm_ram, self.ram_gb.unwrap_or(0.0)));
            } else if s > WARN_SHARE {
                w.push(format!("memory {:.0}% allocated", s * 100.0));
            }
        }
        if let Some(r) = self.vcpu_ratio()
            && r > MAX_VCPU_PER_CORE
        {
            w.push(format!("{:.1} vCPUs per core (over {MAX_VCPU_PER_CORE:.0}:1)", r));
        }
        if let Some(s) = self.disk_share() {
            if s > 1.0 {
                w.push(format!("disk over-committed: VMs have {:.0} GB, the host {:.0} GB", self.vm_disk, self.disk_gb.unwrap_or(0.0)));
            } else if s > WARN_SHARE {
                w.push(format!("disk {:.0}% allocated", s * 100.0));
            }
        }
        w
    }
}

/// What happens to a cluster if one host fails.
#[derive(Clone, Debug, PartialEq)]
pub struct FailCase {
    pub failed: String,
    /// What would not fit on the others, as words (empty when everything fits).
    pub shortfalls: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterCheck {
    pub name: String,
    pub hosts: Vec<String>,
    pub cases: Vec<FailCase>,
}

impl ClusterCheck {
    /// Could the cluster lose any one host and still run everything?
    pub fn survives(&self) -> bool {
        self.hosts.len() >= 2 && self.cases.iter().all(|c| c.shortfalls.is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capacity {
    pub hosts: Vec<HostLoad>,
    pub clusters: Vec<ClusterCheck>,
    /// VMs that could not be put on a host: (page, shape, name).
    pub unplaced: Vec<(usize, u64, String)>,
}

fn is_vm(s: &Shape) -> bool {
    field(s, VCPU).is_some() || field(s, HOST_OF).is_some()
}

/// Work out the load of every host and the N+1 answer for every cluster.
pub fn analyze(doc: &Document) -> Capacity {
    let mut cap = Capacity::default();
    let mut vms: Vec<(usize, &Shape, String)> = Vec::new();
    for (pi, s, name) in named_shapes(doc) {
        if is_vm(s) {
            vms.push((pi, s, name));
        } else if [CPU_CORES, RAM, DISK].iter().any(|l| field(s, l).is_some()) {
            cap.hosts.push(HostLoad {
                page: pi,
                shape: s.id,
                name,
                cluster: field(s, CLUSTER).unwrap_or("").to_string(),
                cores: field(s, CPU_CORES).and_then(number),
                ram_gb: field(s, RAM).and_then(gigabytes),
                disk_gb: field(s, DISK).and_then(gigabytes),
                ..Default::default()
            });
        }
    }
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (i, h) in cap.hosts.iter().enumerate() {
        by_key.entry(host_key(&h.name)).or_insert(i);
        if let Some(s) = doc.pages.get(h.page).and_then(|p| p.shape(h.shape))
            && let Some(n) = field(s, HOSTNAME)
        {
            by_key.entry(host_key(n)).or_insert(i);
        }
    }
    // Per VM: the host named in its Host field, else the smallest host box it sits inside on its own page.
    let mut placed: Vec<(usize, f64, f64, f64, String)> = Vec::new();
    for (pi, s, name) in &vms {
        let named = field(s, HOST_OF).and_then(|h| by_key.get(&host_key(h)).copied());
        let inside = || {
            let page = &doc.pages[*pi];
            cap.hosts
                .iter()
                .enumerate()
                .filter(|(_, h)| h.page == *pi)
                .filter_map(|(i, h)| page.shape(h.shape).map(|hs| (i, hs)))
                .filter(|(_, hs)| hs.id != s.id && hs.bounds().contains(s.center) && hs.bounds().area() > s.bounds().area())
                .min_by(|a, b| a.1.bounds().area().total_cmp(&b.1.bounds().area()))
                .map(|(i, _)| i)
        };
        match named.or_else(inside) {
            Some(i) => placed.push((i, field(s, VCPU).and_then(number).unwrap_or(0.0), field(s, RAM).and_then(gigabytes).unwrap_or(0.0), field(s, DISK).and_then(gigabytes).unwrap_or(0.0), name.clone())),
            None => cap.unplaced.push((*pi, s.id, name.clone())),
        }
    }
    for (i, cpu, ram, disk, name) in placed {
        let h = &mut cap.hosts[i];
        h.vcpu += cpu;
        h.vm_ram += ram;
        h.vm_disk += disk;
        h.vms.push(name);
    }
    // Clusters: the hosts that share a Cluster value; hosts with none form one group of their own.
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, h) in cap.hosts.iter().enumerate() {
        let key = if h.cluster.is_empty() { "(no cluster named)".to_string() } else { h.cluster.clone() };
        match groups.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&key)) {
            Some(g) => g.1.push(i),
            None => groups.push((key, vec![i])),
        }
    }
    for (name, members) in groups {
        let mut cases = Vec::new();
        for &failed in &members {
            let others: Vec<&HostLoad> = members.iter().filter(|&&m| m != failed).map(|&m| &cap.hosts[m]).collect();
            let f = &cap.hosts[failed];
            let mut shortfalls = Vec::new();
            if others.is_empty() {
                if !f.vms.is_empty() {
                    shortfalls.push("no other host to take its machines".to_string());
                }
            } else {
                // Memory is a hard limit; CPU is judged at the allowed vCPU-per-core ratio; disk counts when every host states it.
                let free_ram: f64 = others.iter().filter_map(|h| h.ram_gb.map(|r| r - h.vm_ram)).sum();
                let have_ram = others.iter().all(|h| h.ram_gb.is_some());
                if have_ram && f.vm_ram > free_ram + 1e-9 {
                    shortfalls.push(format!("memory: {:.0} GB to move, {:.0} GB free on the others", f.vm_ram, free_ram.max(0.0)));
                }
                let free_cpu: f64 = others.iter().filter_map(|h| h.cores.map(|c| c * MAX_VCPU_PER_CORE - h.vcpu)).sum();
                let have_cpu = others.iter().all(|h| h.cores.is_some());
                if have_cpu && f.vcpu > free_cpu + 1e-9 {
                    shortfalls.push(format!("CPU: {:.0} vCPUs to move, room for {:.0} at {MAX_VCPU_PER_CORE:.0}:1", f.vcpu, free_cpu.max(0.0)));
                }
                let free_disk: f64 = others.iter().filter_map(|h| h.disk_gb.map(|d| d - h.vm_disk)).sum();
                let have_disk = others.iter().all(|h| h.disk_gb.is_some());
                if have_disk && f.vm_disk > free_disk + 1e-9 {
                    shortfalls.push(format!("disk: {:.0} GB to move, {:.0} GB free on the others", f.vm_disk, free_disk.max(0.0)));
                }
            }
            cases.push(FailCase { failed: f.name.clone(), shortfalls });
        }
        cap.clusters.push(ClusterCheck { name, hosts: members.iter().map(|&m| cap.hosts[m].name.clone()).collect(), cases });
    }
    cap
}

impl App {
    pub fn open_capacity(&mut self) {
        self.feat.servers.cap_open = true;
    }

    pub fn capacity_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.servers.cap_open;
        let cap = analyze(&self.doc);
        let mut go: Option<(usize, u64)> = None;
        let red = egui::Color32::from_rgb(0xC6, 0x28, 0x28);
        let amber = egui::Color32::from_rgb(0xB2, 0x6A, 0x00);
        let green = egui::Color32::from_rgb(0x2E, 0x7D, 0x32);
        crate::app::window("Host Capacity").open(&mut open).default_width(560.0).default_height(520.0).default_pos(egui::pos2(300.0, 120.0)).show(ctx, |ui| {
            if cap.hosts.is_empty() {
                ui.label(&*crate::locale::t("No hosts found. Give a host shape CPU cores, RAM GB and Disk GB data fields (paste a host's output with Servers > Read a Host), and give each VM a vCPU, RAM GB and Disk GB and either a Host field or a place inside the host's box."));
                return;
            }
            ui.label(RichText::new(format!("Judged at {MAX_VCPU_PER_CORE:.0} virtual CPUs per core and warning above {:.0}% of memory or disk. A host with a Cluster field is judged with the others of that cluster.", WARN_SHARE * 100.0)).size(11.0).weak());
            egui::ScrollArea::vertical().id_salt("cap_scroll").max_height(420.0).show(ui, |ui| {
                for c in &cap.clusters {
                    let (mark, color) = if c.hosts.len() < 2 { ("\u{26A0}", amber) } else if c.survives() { ("\u{2713}", green) } else { ("\u{2717}", red) };
                    ui.label(RichText::new(format!("{mark} {}: {}", c.name, if c.hosts.len() < 2 { "one host, so no spare (N+1 is not possible)".to_string() } else if c.survives() { format!("survives the loss of any one of its {} hosts (N+1)", c.hosts.len()) } else { "cannot lose one host and run everything".to_string() })).strong().color(color));
                    for case in c.cases.iter().filter(|c| !c.shortfalls.is_empty() && c_hosts(&cap, &c.failed) > 0) {
                        ui.label(RichText::new(format!("      if {} fails: {}", case.failed, case.shortfalls.join("; "))).size(11.5).color(red));
                    }
                    for h in cap.hosts.iter().filter(|h| c.hosts.contains(&h.name)) {
                        let text = format!(
                            "    {}   {} VMs   vCPU {:.0}/{}   RAM {:.0}/{} GB   disk {:.0}/{} GB",
                            h.name,
                            h.vms.len(),
                            h.vcpu,
                            h.cores.map(|c| format!("{c:.0} cores")).unwrap_or_else(|| "?".into()),
                            h.vm_ram,
                            h.ram_gb.map(|r| format!("{r:.0}")).unwrap_or_else(|| "?".into()),
                            h.vm_disk,
                            h.disk_gb.map(|r| format!("{r:.0}")).unwrap_or_else(|| "?".into()),
                        );
                        if ui.add(egui::Button::new(RichText::new(text).monospace().size(11.5)).frame(false)).on_hover_text(&*crate::locale::t("Go to this host")).clicked() {
                            go = Some((h.page, h.shape));
                        }
                        for w in h.warnings() {
                            ui.label(RichText::new(format!("        \u{26A0} {w}")).size(11.5).color(amber));
                        }
                    }
                    ui.add_space(4.0);
                }
                if !cap.unplaced.is_empty() {
                    ui.label(RichText::new(format!("{} VM(s) are on no host (no Host field that matches, and not inside a host's box):", cap.unplaced.len())).strong().color(amber));
                    for (p, id, name) in cap.unplaced.iter().take(100) {
                        if ui.add(egui::Button::new(format!("    {name}")).frame(false)).on_hover_text(&*crate::locale::t("Go to it")).clicked() {
                            go = Some((*p, *id));
                        }
                    }
                }
            });
        });
        self.feat.servers.cap_open = open;
        if let Some((p, id)) = go {
            self.go_to_shape(p, id);
        }
    }
}

/// How many VMs a named host carries (a failure of a host with none moves nothing, so its line is not worth showing).
fn c_hosts(cap: &Capacity, name: &str) -> usize {
    cap.hosts.iter().find(|h| h.name == name).map(|h| h.vms.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};
    use crate::multifield::set_field;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn host(a: &mut App, name: &str, cluster: &str, cores: &str, ram: &str, disk: &str, x: f32) -> u64 {
        let id = a.add_shape(ShapeKind::Server, pos2(x, 300.0));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.text = name.into();
        s.size = vec2(200.0, 200.0);
        for (l, v) in [(CLUSTER, cluster), (CPU_CORES, cores), (RAM, ram), (DISK, disk)] {
            if !v.is_empty() {
                set_field(s, l, v);
            }
        }
        id
    }

    fn vm(a: &mut App, name: &str, on: &str, vcpu: &str, ram: &str, disk: &str, at: Option<(f32, f32)>) {
        let (x, y) = at.unwrap_or((900.0, 900.0));
        let id = a.add_shape(ShapeKind::Rectangle, pos2(x, y));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.text = name.into();
        s.size = vec2(40.0, 30.0);
        set_field(s, VCPU, vcpu);
        set_field(s, RAM, ram);
        set_field(s, DISK, disk);
        if !on.is_empty() {
            set_field(s, HOST_OF, on);
        }
    }

    #[test]
    fn vms_are_added_up_against_their_host_and_over_commitment_is_flagged() {
        let mut a = app();
        host(&mut a, "esx1", "prod", "16", "128", "2 TB", 200.0);
        // Two VMs by name, one by sitting inside the host's box, one nowhere.
        vm(&mut a, "web", "ESX1.corp.local", "8", "32", "100", None);
        vm(&mut a, "db", "esx1", "24", "96", "500", None);
        vm(&mut a, "cache", "", "40", "8", "50", Some((200.0, 300.0)));
        vm(&mut a, "stray", "", "2", "2", "10", None);
        let c = analyze(&a.doc);
        assert_eq!(c.hosts.len(), 1);
        let h = &c.hosts[0];
        assert_eq!(h.vms.len(), 3, "{:?}", h.vms);
        assert_eq!((h.vcpu, h.vm_ram, h.vm_disk), (72.0, 136.0, 650.0));
        let w = h.warnings().join(" | ");
        assert!(w.contains("memory over-committed"), "{w}");
        assert!(w.contains("4.5 vCPUs per core"), "{w}");
        assert!(!w.contains("disk"), "650 of 2048 GB is fine: {w}");
        assert_eq!(c.unplaced.len(), 1);
        assert_eq!(c.unplaced[0].2, "stray");
    }

    #[test]
    fn n_plus_one_checks_that_the_others_could_take_the_machines_of_any_one_host() {
        let mut a = app();
        for (n, x) in [("h1", 200.0), ("h2", 500.0), ("h3", 800.0)] {
            host(&mut a, n, "prod", "16", "128", "", x);
        }
        host(&mut a, "solo", "dr", "8", "64", "", 1100.0);
        // 60 GB on each of the three: any one failing moves 60 onto 2 x 68 free. Fine.
        for (i, n) in ["h1", "h2", "h3"].iter().enumerate() {
            vm(&mut a, &format!("vm{i}"), n, "8", "60", "10", None);
        }
        vm(&mut a, "dr-vm", "solo", "2", "8", "10", None);
        let c = analyze(&a.doc);
        let prod = c.clusters.iter().find(|c| c.name == "prod").unwrap();
        assert!(prod.survives(), "{prod:?}");
        let dr = c.clusters.iter().find(|c| c.name == "dr").unwrap();
        assert!(!dr.survives());
        assert_eq!(dr.cases[0].shortfalls, ["no other host to take its machines"]);
        // Add a big machine to h1: failing h2 or h3 is fine, but failing h1 now needs 60+50 = 110 GB and only 136-120... compute: others free 68+68 = 136, fits;
        // so push it further until it does not fit.
        vm(&mut a, "big", "h1", "4", "80", "10", None);
        let c = analyze(&a.doc);
        let prod = c.clusters.iter().find(|c| c.name == "prod").unwrap();
        assert!(!prod.survives(), "h1 now carries 140 GB and the others have 136 free: {prod:?}");
        let h1 = prod.cases.iter().find(|x| x.failed == "h1").unwrap();
        assert!(h1.shortfalls[0].starts_with("memory: 140 GB to move, 136 GB free"), "{:?}", h1.shortfalls);
        // h2 and h3 fail badly too: h1 is already over-full (140 of 128 GB), so only h3's 68 GB are left to take 60.
        let h2 = prod.cases.iter().find(|x| x.failed == "h2").unwrap();
        assert!(h2.shortfalls[0].starts_with("memory: 60 GB to move, 56 GB free"), "{:?}", h2.shortfalls);
    }

    #[test]
    fn missing_numbers_are_not_guessed_and_the_window_state_opens() {
        let mut a = app();
        // Hosts that do not say their memory cannot be judged on memory, only on what they do say.
        host(&mut a, "a", "", "8", "", "", 200.0);
        host(&mut a, "b", "", "8", "", "", 500.0);
        vm(&mut a, "v", "a", "4", "999", "", None);
        let c = analyze(&a.doc);
        assert!(c.clusters[0].survives(), "{:?}", c.clusters);
        // No host at all.
        assert!(analyze(&Document::blank()).hosts.is_empty());
        a.open_capacity();
        assert!(a.feat.servers.cap_open);
    }
}
