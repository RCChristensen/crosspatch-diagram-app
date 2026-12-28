// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Server drift check: the drawn hosts against an inventory export (a CMDB, a vCenter or hypervisor export, any spreadsheet with a name column). Lists the hosts
//! drawn but not in the inventory, the hosts in the inventory but not drawn, and the ones where the address, the CPU count or the memory differ. The
//! network Drift Check does the same for devices and cables; this one is for servers. The file is only read.

use super::*;
use eframe::egui::{self, RichText};

/// Most inventory rows read.
pub const MAX_ROWS: usize = 20_000;

/// One row of an inventory export.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InvRow {
    pub name: String,
    pub ip: Option<String>,
    pub cpu: Option<f64>,
    pub ram_gb: Option<f64>,
}

/// What differs between the drawing and the inventory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drift {
    /// Hosts drawn that the inventory does not list: (page, shape, name).
    pub drawn_only: Vec<(usize, u64, String)>,
    /// Hosts the inventory lists that are not drawn.
    pub inventory_only: Vec<InvRow>,
    /// Hosts in both with something different: (page, shape, name, what).
    pub different: Vec<(usize, u64, String, String)>,
    /// How many hosts matched exactly (so the answer can say "12 of 14 agree").
    pub agree: usize,
}

impl Drift {
    pub fn is_clean(&self) -> bool {
        self.drawn_only.is_empty() && self.inventory_only.is_empty() && self.different.is_empty()
    }
}

fn find_col(headers: &[String], wants: &[&str]) -> Option<usize> {
    let h: Vec<String> = headers.iter().map(|x| x.trim().to_lowercase()).collect();
    // An exact header first, then one that contains the word.
    for w in wants {
        if let Some(i) = h.iter().position(|x| x == w) {
            return Some(i);
        }
    }
    for w in wants {
        if let Some(i) = h.iter().position(|x| x.contains(w)) {
            return Some(i);
        }
    }
    None
}

/// The hosts of an inventory table (headers and rows): a name column is needed; address, CPU and memory columns are used when there are any.
pub fn read_table(headers: &[String], rows: &[Vec<String>]) -> Result<Vec<InvRow>, String> {
    let name_col = find_col(headers, &["name", "hostname", "host name", "vm name", "vm", "server", "server name", "dns name", "computer", "computer name", "host"]).ok_or("the table has no column for the host's name (a header such as Name, Hostname, VM or Server)")?;
    let ip_col = find_col(headers, &["ip address", "ip", "primary ip", "ipv4", "ipv4 address", "address"]);
    let cpu_col = find_col(headers, &["vcpu", "vcpus", "num cpu", "cpu count", "cpu cores", "cores", "cpus", "cpu"]);
    let ram_col = find_col(headers, &["memory gb", "ram gb", "memory (gb)", "ram (gb)", "memory mb", "ram mb", "memory (mb)", "memorymb", "memory size", "memory", "ram"]);
    let ram_in_mb = ram_col.is_some_and(|c| {
        let h = headers[c].to_lowercase();
        h.contains("mb") || h.contains("mib")
    });
    let mut out = Vec::new();
    for r in rows.iter().take(MAX_ROWS) {
        let name = r.get(name_col).map(|s| s.trim()).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let ip = ip_col.and_then(|c| r.get(c)).map(|s| s.trim().split([',', ';', ' ']).next().unwrap_or("").split('/').next().unwrap_or("").to_string()).filter(|s| !s.is_empty());
        let cpu = cpu_col.and_then(|c| r.get(c)).and_then(|s| number(s));
        let ram_gb = ram_col.and_then(|c| r.get(c)).and_then(|s| {
            let has_unit = s.chars().any(|ch| ch.is_ascii_alphabetic());
            if ram_in_mb && !has_unit { number(s).map(|n| n / 1024.0) } else { gigabytes(s) }
        });
        out.push(InvRow { name: name.chars().take(120).collect(), ip, cpu, ram_gb });
    }
    if out.is_empty() {
        return Err("the table has no rows with a host name".into());
    }
    Ok(out)
}

/// The hosts of pasted inventory text (CSV, or tab-separated as copied from a spreadsheet).
pub fn read_text(text: &str) -> Result<Vec<InvRow>, String> {
    let text: String = text.chars().take(inventory::MAX_PASTE_CHARS).collect();
    let mut rows = crate::datalink::parse_csv(&text);
    if rows.first().is_some_and(|r| r.len() <= 1) && text.contains('\t') {
        rows = text.lines().map(|l| l.split('\t').map(str::to_string).collect()).collect();
    }
    if rows.len() < 2 {
        return Err("paste the table with its header row first".into());
    }
    let headers: Vec<String> = rows.remove(0).into_iter().map(|h| h.trim().to_string()).collect();
    read_table(&headers, &rows)
}

/// Is this shape a host? A server shape, or anything carrying host data.
pub fn is_host(s: &Shape) -> bool {
    s.kind == ShapeKind::Server || [HOSTNAME, CPU_CORES, VCPU, RAM, "OS"].iter().any(|l| field(s, l).is_some())
}

fn drawn_ips(s: &Shape) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in [IP, IPS] {
        if let Some(t) = field(s, l) {
            v.extend(t.split([',', ';', ' ']).map(|x| x.split('/').next().unwrap_or("").trim().to_string()).filter(|x| !x.is_empty()));
        }
    }
    v
}

/// Compare the drawn hosts with an inventory.
pub fn compare(doc: &Document, inv: &[InvRow]) -> Drift {
    let mut drift = Drift::default();
    let mut drawn: Vec<(usize, &Shape, String)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (pi, s, name) in named_shapes(doc) {
        if is_host(s) && seen.insert(host_key(&name)) {
            drawn.push((pi, s, name));
        }
    }
    let mut by_key: std::collections::HashMap<String, &InvRow> = std::collections::HashMap::new();
    for r in inv {
        by_key.entry(host_key(&r.name)).or_insert(r);
    }
    for (pi, s, name) in &drawn {
        let Some(row) = by_key.get(&host_key(name)) else {
            drift.drawn_only.push((*pi, s.id, name.clone()));
            continue;
        };
        let mut diffs: Vec<String> = Vec::new();
        let ips = drawn_ips(s);
        if let Some(ip) = &row.ip
            && !ips.is_empty()
            && !ips.iter().any(|d| d == ip)
        {
            diffs.push(format!("address: drawn {}, inventory {ip}", ips.join(" / ")));
        }
        let drawn_cpu = field(s, CPU_CORES).or_else(|| field(s, VCPU)).and_then(number);
        if let (Some(a), Some(b)) = (drawn_cpu, row.cpu)
            && (a - b).abs() > 0.5
        {
            diffs.push(format!("CPUs: drawn {a}, inventory {b}"));
        }
        if let (Some(a), Some(b)) = (field(s, RAM).and_then(gigabytes), row.ram_gb)
            && (a - b).abs() > 0.5
        {
            diffs.push(format!("memory: drawn {a:.1} GB, inventory {b:.1} GB"));
        }
        if diffs.is_empty() {
            drift.agree += 1;
        } else {
            drift.different.push((*pi, s.id, name.clone(), diffs.join("; ")));
        }
    }
    let drawn_keys: std::collections::HashSet<String> = drawn.iter().map(|(_, _, n)| host_key(n)).collect();
    let mut listed: std::collections::HashSet<String> = std::collections::HashSet::new();
    for r in inv {
        let k = host_key(&r.name);
        if !drawn_keys.contains(&k) && listed.insert(k) {
            drift.inventory_only.push(r.clone());
        }
    }
    drift
}

impl App {
    /// Compare the drawing with the pasted inventory and keep the answer for the window.
    pub fn run_server_drift(&mut self) {
        match read_text(&self.feat.servers.drift_text) {
            Ok(inv) => {
                let d = compare(&self.doc, &inv);
                self.status = if d.is_clean() { format!("Server drift: the drawing and the inventory agree ({} hosts)", d.agree) } else { format!("Server drift: {} drawn only, {} in the inventory only, {} different", d.drawn_only.len(), d.inventory_only.len(), d.different.len()) };
                self.feat.servers.drift = Some(d);
                self.feat.servers.drift_error.clear();
            }
            Err(e) => {
                self.feat.servers.drift = None;
                self.feat.servers.drift_error = e;
            }
        }
    }

    /// Draw the hosts the inventory lists and the drawing does not, as server shapes in a grid at the middle of the view, with the data the inventory gave.
    pub fn add_missing_hosts(&mut self) -> usize {
        let Some(d) = self.feat.servers.drift.clone() else { return 0 };
        let rows: Vec<InvRow> = d.inventory_only.into_iter().take(200).collect();
        if rows.is_empty() {
            return 0;
        }
        self.checkpoint();
        let c = self.view_center_page();
        let mut ids = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            let at = eframe::egui::pos2(c.x - 300.0 + (i % 6) as f32 * 140.0, c.y - 120.0 + (i / 6) as f32 * 120.0);
            let id = self.add_shape(ShapeKind::Server, at);
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.text = r.name.clone();
                use crate::multifield::set_field;
                if let Some(ip) = &r.ip {
                    set_field(s, IP, ip);
                }
                if let Some(cpu) = r.cpu {
                    set_field(s, CPU_CORES, &format!("{cpu}"));
                }
                if let Some(ram) = r.ram_gb {
                    set_field(s, RAM, &format!("{}", (ram * 10.0).round() / 10.0));
                }
            }
            ids.push(id);
        }
        self.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        self.status = format!("Added {} host{} from the inventory", rows.len(), if rows.len() == 1 { "" } else { "s" });
        // The answer is out of date now.
        self.run_server_drift();
        rows.len()
    }

    pub fn drift_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.servers.drift_open;
        let (mut compare_now, mut add_missing, mut load_file) = (false, false, false);
        let mut go: Option<(usize, u64)> = None;
        crate::app::window("Server Drift").open(&mut open).default_width(560.0).default_height(520.0).default_pos(egui::pos2(300.0, 120.0)).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Paste an inventory export (CSV, or cells copied from a spreadsheet, with its header row) or load a file. It needs a host name column; address, CPU and memory columns are compared when they are there.")).size(11.0).weak());
            if self.feat.servers.drift_text.trim().is_empty()
                && ui.button(&*crate::locale::t("Try the example inventory")).on_hover_text(&*crate::locale::t("Fills the box with a made-up vCenter export that goes with File > From Template > Demo Templates > Example servers")).clicked()
            {
                self.feat.servers.drift_text = crate::servers::example_inventory();
            }
            egui::ScrollArea::vertical().id_salt("drift_paste").max_height(150.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.feat.servers.drift_text).font(egui::TextStyle::Monospace).desired_rows(6).desired_width(f32::INFINITY));
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.feat.servers.drift_text.trim().is_empty(), crate::app::primary_button(&*crate::locale::t("Compare"))).clicked() {
                    compare_now = true;
                }
                if ui.button(&*crate::locale::t("Load a file...")).on_hover_text(&*crate::locale::t("A .csv or .xlsx inventory file")).clicked() {
                    load_file = true;
                }
            });
            if !self.feat.servers.drift_error.is_empty() {
                ui.label(RichText::new(&self.feat.servers.drift_error).color(egui::Color32::from_rgb(0xC6, 0x28, 0x28)));
            }
            if let Some(d) = &self.feat.servers.drift {
                ui.separator();
                if d.is_clean() {
                    ui.label(RichText::new(format!("\u{2713} The drawing and the inventory agree ({} hosts).", d.agree)).color(egui::Color32::from_rgb(0x2E, 0x7D, 0x32)));
                }
                egui::ScrollArea::vertical().id_salt("drift_result").max_height(260.0).show(ui, |ui| {
                    if !d.drawn_only.is_empty() {
                        ui.label(RichText::new(format!("Drawn, not in the inventory ({})", d.drawn_only.len())).strong());
                        for (p, id, name) in &d.drawn_only {
                            if ui.add(egui::Button::new(RichText::new(format!("\u{2212}  {name}")).color(egui::Color32::from_rgb(0xC6, 0x28, 0x28))).frame(false)).on_hover_text(&*crate::locale::t("Go to it")).clicked() {
                                go = Some((*p, *id));
                            }
                        }
                    }
                    if !d.inventory_only.is_empty() {
                        ui.label(RichText::new(format!("In the inventory, not drawn ({})", d.inventory_only.len())).strong());
                        for r in d.inventory_only.iter().take(300) {
                            ui.label(RichText::new(format!("+  {}{}", r.name, r.ip.as_ref().map(|i| format!("  ({i})")).unwrap_or_default())).color(egui::Color32::from_rgb(0x2E, 0x7D, 0x32)));
                        }
                        if ui.button(format!("Draw these {} host(s)", d.inventory_only.len().min(200))).on_hover_text(&*crate::locale::t("Add them to the page as server shapes with the address, CPUs and memory the inventory gave")).clicked() {
                            add_missing = true;
                        }
                    }
                    if !d.different.is_empty() {
                        ui.label(RichText::new(format!("Different ({})", d.different.len())).strong());
                        for (p, id, name, what) in &d.different {
                            if ui.add(egui::Button::new(RichText::new(format!("~  {name}: {what}")).color(egui::Color32::from_rgb(0xB2, 0x6A, 0x00))).frame(false)).on_hover_text(&*crate::locale::t("Go to it")).clicked() {
                                go = Some((*p, *id));
                            }
                        }
                    }
                });
            }
        });
        self.feat.servers.drift_open = open;
        if load_file
            && let Some(p) = crate::dialog::FileDialog::new().set_title("Choose an inventory file").add_filter("Inventory", &["csv", "xlsx", "xls", "xlsb", "ods"]).pick_file()
        {
            match crate::datalink::read_table_in(&p, "").and_then(|(h, r)| read_table(&h, &r)) {
                Ok(inv) => {
                    let d = compare(&self.doc, &inv);
                    self.feat.servers.drift = Some(d);
                    self.feat.servers.drift_error.clear();
                    self.status = format!("Server drift: compared with {} host(s) from the file", inv.len());
                }
                Err(e) => {
                    self.feat.servers.drift = None;
                    self.feat.servers.drift_error = e;
                }
            }
        }
        if compare_now {
            self.run_server_drift();
        }
        if add_missing {
            self.add_missing_hosts();
        }
        if let Some((p, id)) = go {
            self.go_to_shape(p, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(a: &mut App, name: &str, ip: &str, cpu: &str, ram: &str, x: f32) -> u64 {
        let id = a.add_shape(ShapeKind::Server, eframe::egui::pos2(x, 300.0));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.text = name.into();
        use crate::multifield::set_field;
        set_field(s, IP, ip);
        if !cpu.is_empty() {
            set_field(s, CPU_CORES, cpu);
        }
        if !ram.is_empty() {
            set_field(s, RAM, ram);
        }
        id
    }

    #[test]
    fn the_drawing_is_compared_with_an_inventory_export() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        host(&mut a, "web01", "10.0.5.20", "8", "16", 100.0);
        host(&mut a, "db01", "10.0.5.30", "16", "64", 300.0);
        host(&mut a, "old-ftp", "10.0.5.99", "2", "4", 500.0);
        // A vCenter-style export: names with domains, memory in MB, one host not drawn, db01 changed.
        let csv = "Name,IP Address,Num CPU,Memory MB\nweb01.corp.local,10.0.5.20,8,16384\nDB01.corp.local,10.0.5.31,16,65536\napp07.corp.local,10.0.5.40,4,8192\n";
        a.feat.servers.drift_text = csv.into();
        a.run_server_drift();
        let d = a.feat.servers.drift.clone().unwrap();
        assert_eq!(d.agree, 1, "web01 agrees: {d:?}");
        assert_eq!(d.drawn_only.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), ["old-ftp"]);
        assert_eq!(d.inventory_only.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["app07.corp.local"]);
        assert_eq!(d.different.len(), 1);
        assert!(d.different[0].3.contains("address: drawn 10.0.5.30, inventory 10.0.5.31"), "{}", d.different[0].3);
        // Tab-separated cells from a spreadsheet work too, and the missing host can be drawn with its data.
        a.feat.servers.drift_text = csv.replace(',', "\t");
        a.run_server_drift();
        assert_eq!(a.feat.servers.drift.as_ref().unwrap().inventory_only.len(), 1);
        let before = a.cur().shapes.len();
        assert_eq!(a.add_missing_hosts(), 1);
        assert_eq!(a.cur().shapes.len(), before + 1);
        let new = a.cur().shapes.iter().find(|s| s.text == "app07.corp.local").unwrap();
        assert_eq!((field(new, IP), field(new, CPU_CORES), field(new, RAM)), (Some("10.0.5.40"), Some("4"), Some("8")));
        assert_eq!(a.feat.servers.drift.as_ref().unwrap().inventory_only.len(), 0, "the answer is refreshed once it is drawn");
        a.do_undo();
        assert_eq!(a.cur().shapes.len(), before);
    }

    #[test]
    fn a_table_without_a_name_column_or_rows_is_refused_with_a_reason() {
        assert!(read_text("ip,cpu\n10.0.0.1,4\n").unwrap_err().contains("name"));
        assert!(read_text("name\n").is_err());
        assert!(read_text("").is_err());
        assert!(read_text("garbage").is_err());
        assert_eq!(read_text("Hostname;Cores\nweb;4\n").map(|r| (r[0].name.clone(), r[0].cpu)).ok(), Some(("web".to_string(), Some(4.0))), "a semicolon-separated export (as Excel writes in some countries) is read too");
        let rows = read_text("Server,RAM (GB)\nweb,16\ndb,64 GB\n").unwrap();
        assert_eq!(rows.iter().map(|r| r.ram_gb).collect::<Vec<_>>(), [Some(16.0), Some(64.0)]);
    }
}
