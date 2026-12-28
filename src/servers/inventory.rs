// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Server inventory from pasted output: what a host prints when asked about itself (`ip a`, `df -h`, `free`, `lscpu`, `/proc/meminfo`, `hostnamectl`,
//! `systemctl list-units`, `docker ps`, and on Windows `ipconfig`, `systeminfo`, `Get-Service`, `Get-PSDrive`), in any mixture, read line by line. Only what
//! is recognized is kept (names, addresses, sizes, counts, service names); everything else in the paste is dropped, so a paste with other things in it
//! (a prompt, a password someone typed, an environment variable) never reaches the drawing. The paste is wiped when the window closes.

use super::*;
use eframe::egui;

/// Most characters and lines of a paste that are read.
pub const MAX_PASTE_CHARS: usize = 1_000_000;
pub const MAX_PASTE_LINES: usize = 20_000;
/// Most of each list kept.
const MAX_IPS: usize = 16;
const MAX_DISKS: usize = 64;
const MAX_SERVICES: usize = 300;
const MAX_CONTAINERS: usize = 100;

/// What a paste said about one host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory {
    pub hostname: Option<String>,
    pub os: Option<String>,
    pub ips: Vec<String>,
    pub cpu_cores: Option<u32>,
    pub ram_gb: Option<f64>,
    /// (what it is mounted as, size in GB, used in GB)
    pub disks: Vec<(String, f64, f64)>,
    pub services: Vec<String>,
    /// "name (image)"
    pub containers: Vec<String>,
}

impl Inventory {
    pub fn is_empty(&self) -> bool {
        *self == Inventory::default()
    }

    pub fn disk_total_gb(&self) -> f64 {
        self.disks.iter().map(|d| d.1).sum()
    }

    pub fn disk_used_gb(&self) -> f64 {
        self.disks.iter().map(|d| d.2).sum()
    }

    /// One line saying what was found, for the window.
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(h) = &self.hostname {
            parts.push(format!("host {h}"));
        }
        if let Some(o) = &self.os {
            parts.push(o.clone());
        }
        if !self.ips.is_empty() {
            parts.push(format!("{} address{}", self.ips.len(), if self.ips.len() == 1 { "" } else { "es" }));
        }
        if let Some(c) = self.cpu_cores {
            parts.push(format!("{c} cores"));
        }
        if let Some(r) = self.ram_gb {
            parts.push(format!("{r:.1} GB RAM"));
        }
        if !self.disks.is_empty() {
            parts.push(format!("{} disk{} ({:.0} GB)", self.disks.len(), if self.disks.len() == 1 { "" } else { "s" }, self.disk_total_gb()));
        }
        if !self.services.is_empty() {
            parts.push(format!("{} running service{}", self.services.len(), if self.services.len() == 1 { "" } else { "s" }));
        }
        if !self.containers.is_empty() {
            parts.push(format!("{} container{}", self.containers.len(), if self.containers.len() == 1 { "" } else { "s" }));
        }
        if parts.is_empty() { crate::locale::t("Nothing recognized yet.").into_owned() } else { format!("Found: {}.", parts.join(", ")) }
    }
}

/// A size as gigabytes: "512M", "1.5G", "2T", "16Gi", or a bare number of `bare_unit_gb` gigabytes (a `df` size with no letter is in 1K blocks).
fn size_gb(tok: &str, bare_unit_gb: f64) -> Option<f64> {
    let t = tok.trim().replace(',', "");
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let n: f64 = t[..end].parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    let unit = t[end..].to_lowercase();
    let unit = unit.trim_end_matches('b').trim_end_matches('i').trim_end_matches('b');
    Some(match unit {
        "" => n * bare_unit_gb,
        "k" => n / (1024.0 * 1024.0),
        "m" => n / 1024.0,
        "g" => n,
        "t" => n * 1024.0,
        "p" => n * 1024.0 * 1024.0,
        _ => return None,
    })
}

/// Memory as gigabytes from a `free` or meminfo number: with a unit letter, as written; bare, a million or more is kilobytes, less is megabytes.
fn memory_gb(tok: &str) -> Option<f64> {
    let t = tok.trim().replace(',', "");
    if t.chars().any(|c| c.is_ascii_alphabetic()) {
        return size_gb(&t, 1.0);
    }
    let n: f64 = t.parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    Some(if n >= 1_000_000.0 { n / (1024.0 * 1024.0) } else { n / 1024.0 })
}

fn good_ip(ip: &str) -> bool {
    match ip.parse::<std::net::Ipv4Addr>() {
        Ok(a) => !a.is_loopback() && !a.is_link_local() && !a.is_unspecified() && !a.is_broadcast() && !a.is_multicast(),
        Err(_) => false,
    }
}

fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string()
}

/// Read a paste.
pub fn parse(text: &str) -> Inventory {
    let mut inv = Inventory::default();
    let text: String = text.chars().take(MAX_PASTE_CHARS).collect();
    let lines: Vec<&str> = text.lines().take(MAX_PASTE_LINES).collect();
    let mut cpu_processors = 0u32;
    let mut seen_devices: Vec<String> = Vec::new();
    let mut in_psdrive = false;
    let mut docker_cols: Option<(usize, usize, usize)> = None;
    for raw in &lines {
        let line = raw.trim_end();
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let lower = t.to_lowercase();
        // ---- who and what it runs
        if let Some(v) = lower.strip_prefix("static hostname:").map(|_| t.get(16..).unwrap_or("").trim()).or_else(|| lower.strip_prefix("host name:").map(|_| t.get(10..).unwrap_or("").trim())) {
            if inv.hostname.is_none() && !v.is_empty() && !v.contains(' ') {
                inv.hostname = Some(clean_name(v));
            }
            continue;
        }
        if let Some(v) = lower.strip_prefix("operating system:").map(|_| t.get(17..).unwrap_or("").trim()).or_else(|| lower.strip_prefix("os name:").map(|_| t.get(8..).unwrap_or("").trim())).or_else(|| lower.strip_prefix("pretty_name=").map(|_| t.get(12..).unwrap_or("").trim().trim_matches('"'))) {
            if inv.os.is_none() && !v.is_empty() {
                inv.os = Some(clean_name(v));
            }
            continue;
        }
        // A shell prompt "user@host:~$ command" names the host.
        if inv.hostname.is_none()
            && let Some((who, rest)) = t.split_once('@')
            && !who.contains(char::is_whitespace)
            && let Some(host) = rest.split([':', ' ', '~', '#', '$']).next()
            && !host.is_empty()
            && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
            && (rest.contains('$') || rest.contains('#'))
        {
            inv.hostname = Some(clean_name(host));
        }
        // ---- addresses: `ip a` ("inet 10.0.0.5/24 ... scope global eth0"), old ifconfig ("inet addr:10.0.0.5"), Windows ipconfig ("IPv4 Address. . . : 10.0.0.5")
        if lower.starts_with("inet ") && !lower.contains("scope host") {
            let tok = t.get(5..).unwrap_or("").split_whitespace().next().unwrap_or("").trim_start_matches("addr:");
            let ip = tok.split('/').next().unwrap_or("");
            if good_ip(ip) && !inv.ips.iter().any(|x| x == ip) && inv.ips.len() < MAX_IPS {
                inv.ips.push(ip.to_string());
            }
            continue;
        }
        if lower.starts_with("ipv4") && let Some((_, v)) = t.split_once(':') {
            let ip = v.trim().trim_end_matches("(Preferred)").trim();
            if good_ip(ip) && !inv.ips.iter().any(|x| x == ip) && inv.ips.len() < MAX_IPS {
                inv.ips.push(ip.to_string());
            }
            continue;
        }
        // ---- processors: lscpu "CPU(s): 8", /proc/cpuinfo "processor : 0", Windows "NumberOfLogicalProcessors : 8"
        if let Some(v) = lower.strip_prefix("cpu(s):").map(|_| t.get(7..).unwrap_or("").trim()) {
            if let Ok(n) = v.parse::<u32>() {
                inv.cpu_cores = Some(n.clamp(1, 4096));
            }
            continue;
        }
        if lower.starts_with("numberoflogicalprocessors") && let Some((_, v)) = t.split_once(':') {
            if let Ok(n) = v.trim().parse::<u32>() {
                inv.cpu_cores = Some(n.clamp(1, 4096));
            }
            continue;
        }
        if lower.starts_with("processor") && let Some((k, v)) = t.split_once(':') && k.trim().eq_ignore_ascii_case("processor") && v.trim().parse::<u32>().is_ok() {
            cpu_processors += 1;
            continue;
        }
        // ---- memory: free ("Mem: 15987 ..."), /proc/meminfo ("MemTotal: 16384000 kB"), systeminfo ("Total Physical Memory: 16,383 MB"), CIM bytes
        if lower.starts_with("mem:") {
            if let Some(tok) = t.get(4..).unwrap_or("").split_whitespace().next() {
                inv.ram_gb = memory_gb(tok);
            }
            continue;
        }
        if lower.starts_with("memtotal:") {
            let rest = t.get(9..).unwrap_or("").trim().to_lowercase();
            let tok = rest.replace(' ', "");
            inv.ram_gb = size_gb(&tok.replace("kb", "k"), 1.0 / (1024.0 * 1024.0));
            continue;
        }
        if lower.starts_with("total physical memory:") {
            inv.ram_gb = size_gb(&t.get(22..).unwrap_or("").trim().replace(' ', ""), 1.0);
            continue;
        }
        if lower.starts_with("totalphysicalmemory") && let Some((_, v)) = t.split_once(':') {
            if let Ok(bytes) = v.trim().parse::<f64>() {
                inv.ram_gb = Some(bytes / (1024.0 * 1024.0 * 1024.0));
            }
            continue;
        }
        // ---- disks: df ("/dev/sda1 100G 40G 55G 43% /"), Get-PSDrive ("C 50.00 150.00 ...")
        if lower.starts_with("name") && lower.contains("used") && lower.contains("free") {
            in_psdrive = true;
            continue;
        }
        if in_psdrive {
            let c: Vec<&str> = t.split_whitespace().collect();
            if c.len() >= 3 && c[0].len() == 1 && c[0].chars().all(|ch| ch.is_ascii_alphabetic()) && let (Ok(used), Ok(free)) = (c[1].replace(',', "").parse::<f64>(), c[2].replace(',', "").parse::<f64>()) {
                if inv.disks.len() < MAX_DISKS {
                    inv.disks.push((format!("{}:", c[0].to_uppercase()), used + free, used));
                }
                continue;
            }
            if !t.starts_with('-') {
                in_psdrive = false;
            }
        }
        if (t.starts_with("/dev/") || t.starts_with("//")) && !t.starts_with("/dev/loop") {
            let c: Vec<&str> = t.split_whitespace().collect();
            if c.len() >= 6 && !seen_devices.iter().any(|d| d == c[0]) {
                // Sizes with a letter (df -h) or bare (1K blocks).
                if let (Some(size), Some(used)) = (size_gb(c[1], 1.0 / (1024.0 * 1024.0)), size_gb(c[2], 1.0 / (1024.0 * 1024.0))) {
                    seen_devices.push(c[0].to_string());
                    if inv.disks.len() < MAX_DISKS {
                        inv.disks.push((clean_name(c[c.len() - 1]), size, used.min(size)));
                    }
                }
            }
            continue;
        }
        // ---- docker ps: the header gives the column starts
        if t.starts_with("CONTAINER ID") {
            let image = line.find("IMAGE");
            let command = line.find("COMMAND");
            let names = line.find("NAMES");
            docker_cols = match (image, command, names) {
                (Some(i), Some(c), Some(n)) => Some((i, c, n)),
                _ => None,
            };
            continue;
        }
        if let Some((i, c, n)) = docker_cols {
            let first = t.split_whitespace().next().unwrap_or("");
            if first.len() >= 12 && first.chars().all(|ch| ch.is_ascii_hexdigit()) && line.len() > n && line.is_char_boundary(i) && line.is_char_boundary(c) && line.is_char_boundary(n) {
                let image_name = line[i..c].trim();
                let name = line[n..].split_whitespace().next().unwrap_or("");
                if !name.is_empty() && inv.containers.len() < MAX_CONTAINERS {
                    inv.containers.push(clean_name(&if image_name.is_empty() { name.to_string() } else { format!("{name} ({image_name})") }));
                }
                continue;
            }
        }
        // ---- services: systemctl ("  nginx.service loaded active running Nginx"), Windows Get-Service ("Running  Spooler  Print Spooler")
        {
            let c: Vec<&str> = t.trim_start_matches(['\u{25cf}', '*']).split_whitespace().collect();
            if c.len() >= 4 && c[0].ends_with(".service") && c[2] == "active" && c[3] == "running" {
                let name = clean_name(c[0].trim_end_matches(".service"));
                if !name.is_empty() && inv.services.len() < MAX_SERVICES && !inv.services.contains(&name) {
                    inv.services.push(name);
                }
                continue;
            }
            if c.len() >= 2 && c[0] == "Running" && c[1].chars().all(|ch| ch.is_ascii_alphanumeric() || "_-.$".contains(ch)) {
                let name = clean_name(c[1]);
                if inv.services.len() < MAX_SERVICES && !inv.services.contains(&name) {
                    inv.services.push(name);
                }
            }
        }
    }
    if inv.cpu_cores.is_none() && cpu_processors > 0 {
        inv.cpu_cores = Some(cpu_processors.clamp(1, 4096));
    }
    inv
}

/// Write what a paste said onto a host: its `OS`, `CPU cores`, `RAM GB`, `Disk GB`, `Disk used GB`, `IP addresses`, `Services` and `Containers`; its
/// `Hostname` and `IP address` only when it has none of its own. Returns how many fields changed.
pub fn apply(inv: &Inventory, s: &mut Shape) -> usize {
    use crate::multifield::set_field;
    let mut changed = 0;
    let mut set = |s: &mut Shape, label: &str, value: String| {
        if !value.is_empty() && set_field(s, label, &value) {
            changed += 1;
        }
    };
    if field(s, HOSTNAME).is_none() && let Some(h) = &inv.hostname {
        set(s, HOSTNAME, h.clone());
    }
    if field(s, IP).is_none() && let Some(ip) = inv.ips.first() {
        set(s, IP, ip.clone());
    }
    if inv.ips.len() > 1 {
        set(s, IPS, inv.ips.join(", "));
    }
    if let Some(o) = &inv.os {
        set(s, "OS", o.clone());
    }
    if let Some(c) = inv.cpu_cores {
        set(s, CPU_CORES, c.to_string());
    }
    if let Some(r) = inv.ram_gb {
        set(s, RAM, format!("{}", (r * 10.0).round() / 10.0));
    }
    if !inv.disks.is_empty() {
        set(s, DISK, format!("{:.0}", inv.disk_total_gb()));
        set(s, "Disk used GB", format!("{:.0}", inv.disk_used_gb()));
    }
    if !inv.services.is_empty() {
        set(s, "Services", inv.services.join(", "));
    }
    if !inv.containers.is_empty() {
        set(s, "Containers", inv.containers.join(", "));
    }
    changed
}

impl App {
    /// Open the inventory window.
    pub fn open_inventory(&mut self) {
        self.feat.servers.inv_open = true;
    }

    /// Add the pasted text to the one selected shape, or as a new host when none is selected (named after the host in the paste).
    pub fn add_inventory(&mut self, text: &str) -> Option<u64> {
        let inv = parse(text);
        if inv.is_empty() {
            self.status = "Server inventory: nothing in that text was recognized (paste the output of ip a, df -h, free, lscpu, systemctl, docker ps, ipconfig or systeminfo)".into();
            return None;
        }
        let ids = self.selected_shapes();
        let target = if ids.len() == 1 && self.selection.len() == 1 { ids.first().copied() } else { None };
        self.checkpoint();
        let id = match target {
            Some(id) => id,
            None => {
                let c = self.view_center_page();
                let id = self.add_shape(ShapeKind::Server, c);
                if let Some(s) = self.cur_mut().shape_mut(id) {
                    s.text = inv.hostname.clone().unwrap_or_else(|| inv.ips.first().cloned().unwrap_or_else(|| "Server".into()));
                }
                id
            }
        };
        let n = self.cur_mut().shape_mut(id).map(|s| apply(&inv, s)).unwrap_or(0);
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Server inventory: {n} field{} set. {}", if n == 1 { "" } else { "s" }, inv.summary());
        Some(id)
    }

    pub fn inventory_window(&mut self, ctx: &egui::Context) {
        use eframe::egui::{self, RichText};
        let mut open = self.feat.servers.inv_open;
        let mut go = false;
        let summary = parse(&self.feat.servers.inv_text).summary();
        let selected = self.selected_shapes().len() == 1 && self.selection.len() == 1;
        crate::app::window("Server Inventory").open(&mut open).default_width(520.0).default_height(420.0).default_pos(egui::pos2(300.0, 140.0)).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Paste what the host printed: ip a, df -h, free, lscpu, hostnamectl, systemctl list-units --type=service, docker ps (Linux); ipconfig, systeminfo, Get-Service, Get-PSDrive (Windows). Any mixture, in any order.")).size(11.0).weak());
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.feat.servers.inv_text).font(egui::TextStyle::Monospace).desired_rows(10).desired_width(f32::INFINITY));
            });
            if self.feat.servers.inv_text.trim().is_empty() {
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Nothing to paste?"));
                    if ui.button(&*crate::locale::t("Try the example (Linux web server)")).on_hover_text(&*crate::locale::t("Fills the box with what a made-up Linux server printed")).clicked() {
                        self.feat.servers.inv_text = crate::servers::example_linux_printout();
                    }
                    if ui.button(&*crate::locale::t("Try the example (Windows server)")).on_hover_text(&*crate::locale::t("Fills the box with what a made-up Windows domain controller printed")).clicked() {
                        self.feat.servers.inv_text = crate::servers::example_windows_printout();
                    }
                });
            }
            ui.label(summary);
            ui.horizontal(|ui| {
                let label = if selected { "Add to the selected host" } else { "Add as a new host" };
                if ui.add_enabled(!self.feat.servers.inv_text.trim().is_empty(), crate::app::primary_button(crate::locale::t(label))).clicked() {
                    go = true;
                }
                if ui.button(&*crate::locale::t("Clear")).clicked() {
                    self.feat.servers.inv_text.clear();
                }
            });
            ui.label(RichText::new(&*crate::locale::t("Only the names, addresses, sizes and counts are kept; the rest of the paste is thrown away, and the paste is cleared when this window closes.")).size(11.0).weak());
        });
        if go {
            let text = std::mem::take(&mut self.feat.servers.inv_text);
            self.add_inventory(&text);
        }
        if !open {
            self.feat.servers.inv_text.clear();
        }
        self.feat.servers.inv_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: &str = "admin@web01:~$ hostnamectl\n   Static hostname: web01\n  Operating System: Ubuntu 22.04.3 LTS\nadmin@web01:~$ ip a\n1: lo: <LOOPBACK,UP>\n    inet 127.0.0.1/8 scope host lo\n2: eth0: <BROADCAST,UP>\n    inet 10.0.5.20/24 brd 10.0.5.255 scope global eth0\n3: docker0\n    inet 172.17.0.1/16 brd 172.17.255.255 scope global docker0\n    inet 169.254.1.1/16 scope link eth1\nadmin@web01:~$ lscpu\nCPU(s):                          8\nadmin@web01:~$ free -m\n              total        used        free\nMem:          15987        3000       10000\nSwap:          2047           0        2047\nadmin@web01:~$ df -h\nFilesystem      Size  Used Avail Use% Mounted on\nudev            7.8G     0  7.8G   0% /dev\ntmpfs           1.6G  1.2M  1.6G   1% /run\n/dev/sda2       100G   40G   55G  43% /\n/dev/sdb1       1.0T  300G  700G  30% /data\n/dev/sdb1       1.0T  300G  700G  30% /mnt/data-again\n/dev/loop0       56M   56M     0 100% /snap/core\nadmin@web01:~$ systemctl list-units --type=service\n  nginx.service      loaded active running A high performance web server\n  cron.service       loaded active running Regular background program processing\n  old.service        loaded inactive dead  Old thing\n\u{25cf} failed.service     loaded failed failed Broken\n";

    #[test]
    fn a_linux_paste_gives_the_host_its_name_os_addresses_cpu_memory_disks_services_and_containers() {
        let row = |a: &str, b: &str, c: &str, d: &str, e: &str, f: &str, g: &str| format!("{a:<15}{b:<15}{c:<15}{d:<14}{e:<13}{f:<10}{g}\n");
        let docker = "admin@web01:~$ docker ps\n".to_string() + &row("CONTAINER ID", "IMAGE", "COMMAND", "CREATED", "STATUS", "PORTS", "NAMES") + &row("abcdef123456", "nginx:latest", "\"nginx -g\"", "2 days ago", "Up 2 days", "80/tcp", "shop-web") + &row("0123456789ab", "redis:7", "\"redis\"", "2 days ago", "Up 2 days", "6379/tcp", "shop-cache");
        let inv = parse(&(LINUX.to_string() + &docker));
        assert_eq!(inv.hostname.as_deref(), Some("web01"));
        assert_eq!(inv.os.as_deref(), Some("Ubuntu 22.04.3 LTS"));
        assert_eq!(inv.ips, vec!["10.0.5.20", "172.17.0.1"], "loopback and link-local are left out");
        assert_eq!(inv.cpu_cores, Some(8));
        assert!((inv.ram_gb.unwrap() - 15.61).abs() < 0.05, "{:?}", inv.ram_gb);
        assert_eq!(inv.disks.len(), 2, "tmpfs, udev and loop devices are not real disks and a device mounted twice counts once: {:?}", inv.disks);
        assert!((inv.disk_total_gb() - (100.0 + 1024.0)).abs() < 0.5 && (inv.disk_used_gb() - 340.0).abs() < 0.5);
        assert_eq!(inv.services, vec!["nginx", "cron"]);
        assert_eq!(inv.containers, vec!["shop-web (nginx:latest)", "shop-cache (redis:7)"]);
        assert!(inv.summary().contains("2 containers"), "{}", inv.summary());
    }

    #[test]
    fn a_windows_paste_and_the_other_ways_linux_prints_the_same_things() {
        let win = "Host Name:                 FILESRV02\nOS Name:                   Microsoft Windows Server 2022 Standard\nTotal Physical Memory:     32,767 MB\nNumberOfLogicalProcessors : 12\nEthernet adapter Ethernet0:\n   IPv4 Address. . . . . . . . . . . : 10.0.9.30(Preferred)\nName           Used (GB)     Free (GB)\n----           ---------     ---------\nC                  60.50        139.50\nD                 800.00        200.00\nStatus   Name               DisplayName\n------   ----               -----------\nRunning  Spooler            Print Spooler\nStopped  Fax                Fax\nRunning  W32Time            Windows Time\n";
        let inv = parse(win);
        assert_eq!(inv.hostname.as_deref(), Some("FILESRV02"));
        assert_eq!(inv.os.as_deref(), Some("Microsoft Windows Server 2022 Standard"));
        assert_eq!(inv.cpu_cores, Some(12));
        assert!((inv.ram_gb.unwrap() - 32.0).abs() < 0.01);
        assert_eq!(inv.ips, vec!["10.0.9.30"]);
        assert_eq!(inv.disks.len(), 2);
        assert!((inv.disk_total_gb() - 1200.0).abs() < 0.01);
        assert_eq!(inv.services, vec!["Spooler", "W32Time"]);
        // /proc/meminfo and /proc/cpuinfo, and free in kilobytes and with units.
        let proc = parse("processor\t: 0\nmodel name\t: x\nprocessor\t: 1\nprocessor\t: 2\nprocessor\t: 3\nMemTotal:       16384000 kB\n");
        assert_eq!(proc.cpu_cores, Some(4));
        assert!((proc.ram_gb.unwrap() - 15.6).abs() < 0.1);
        assert!((parse("Mem:  16Gi  3Gi  10Gi\n").ram_gb.unwrap() - 16.0).abs() < 0.01);
        assert!((parse("Mem:  16777216  3000  1\n").ram_gb.unwrap() - 16.0).abs() < 0.01, "a bare number of a million or more is kilobytes");
    }

    #[test]
    fn what_is_not_recognized_is_dropped_and_odd_input_is_safe() {
        let inv = parse("export DB_PASSWORD=hunter2\nAKIAIOSFODNN7EXAMPLE\nsecret_key = abc123\nhostnamectl\n   Static hostname: db01\n");
        assert_eq!(inv.hostname.as_deref(), Some("db01"));
        let mut s = Shape::new(1, ShapeKind::Server, eframe::egui::pos2(0.0, 0.0));
        apply(&inv, &mut s);
        assert!(!format!("{s:?}").contains("hunter2") && !format!("{s:?}").contains("AKIA") && !format!("{s:?}").contains("abc123"), "nothing else from the paste reaches the shape");
        for junk in ["", "\u{0}\u{1}", "inet", "inet 999.1.1.1/8", "Mem:", "/dev/sda1", "CONTAINER ID", "CONTAINER ID IMAGE COMMAND NAMES\nabcdef123456", "  .service loaded active running", "Name Used Free\nC 1 2 3 4 5", &"x\n".repeat(50_000)] {
            let _ = parse(junk);
        }
        assert!(parse("").is_empty());
        // A huge paste is cut at its limits.
        let big = "inet 10.0.0.1/24\n".repeat(100) + &(0..1000).map(|i| format!("  svc{i}.service loaded active running x\n")).collect::<String>();
        let inv = parse(&big);
        assert!(inv.ips.len() <= 16 && inv.services.len() <= 300);
    }

    #[test]
    fn the_inventory_lands_on_the_selected_host_and_keeps_what_the_host_already_has() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let id = a.add_shape(ShapeKind::Server, eframe::egui::pos2(300.0, 300.0));
        crate::multifield::set_field(a.cur_mut().shape_mut(id).unwrap(), IP, "10.9.9.9");
        a.cur_mut().shape_mut(id).unwrap().text = "web01".into();
        a.selection = vec![Sel::Shape(id)];
        assert_eq!(a.add_inventory(LINUX), Some(id));
        let s = a.cur().shape(id).unwrap();
        assert_eq!(field(s, IP), Some("10.9.9.9"), "its own address is kept");
        assert_eq!(field(s, IPS), Some("10.0.5.20, 172.17.0.1"));
        assert_eq!((field(s, CPU_CORES), field(s, "OS")), (Some("8"), Some("Ubuntu 22.04.3 LTS")));
        assert_eq!(field(s, DISK), Some("1124"));
        // No host selected: a new one is made, named after the host in the paste. Undo takes it back.
        a.selection.clear();
        let before = a.cur().shapes.len();
        let new = a.add_inventory("hostnamectl\n   Static hostname: app07\nCPU(s): 4\n").unwrap();
        assert_eq!(a.cur().shapes.len(), before + 1);
        assert_eq!(a.cur().shape(new).unwrap().text, "app07");
        a.do_undo();
        assert_eq!(a.cur().shapes.len(), before);
        // Nothing recognized changes nothing.
        let undo = a.undo.len();
        assert!(a.add_inventory("hello world").is_none());
        assert_eq!(a.undo.len(), undo);
    }
}
