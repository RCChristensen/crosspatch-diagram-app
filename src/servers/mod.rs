// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Servers: the server and infrastructure side of a drawing, as the Network tab is for switches and routers. Everything works offline, on text you paste or
//! files you choose, and keeps its answers in the same shape data fields the rest of the program uses.
//!   - `inventory`: paste what a host prints (`ip a`, `df -h`, `free`, `lscpu`, `systemctl`, `docker ps`, `ipconfig`, `systeminfo`, `Get-Service`) onto a host;
//!   - `drift`: compare the drawn hosts with an inventory export (CMDB, vCenter) and list what is missing, extra or different;
//!   - `deps`: "A needs B": what breaks if a host fails, and the order to start things up and shut them down;
//!   - `capacity`: what each host's VMs add up to against what the host has, and whether the others could take over if one host died (N+1).
//!
//! The data fields used (a field label is not case sensitive):
//!   host: `Hostname`, `IP address`, `IP addresses`, `OS`, `CPU cores`, `RAM GB`, `Disk GB`, `Disk used GB`, `Services`, `Containers`, `Cluster`;
//!   VM:   `vCPU`, `RAM GB`, `Disk GB`, `Host` (the host it runs on; or it simply sits inside the host's box);
//!   any:  `Depends on` (names, separated by `;` or `,`).

use crate::app::*;
use crate::model::*;

mod capacity;
mod depmap;
mod deps;
mod drift;
mod example;
mod inventory;

pub use capacity::*;
pub use deps::*;
pub use drift::*;
pub use example::{example_inventory, example_network_and_servers, example_linux_printout, example_servers, example_windows_printout};
pub use inventory::*;

/// What the Servers windows keep between frames: their open flags, the pasted text and the last answers.
#[derive(Default)]
pub struct ServersState {
    pub inv_open: bool,
    pub inv_text: String,
    pub drift_open: bool,
    pub drift_text: String,
    pub drift_error: String,
    pub drift: Option<Drift>,
    pub deps_open: bool,
    /// The shape the dependency window is asked about: (page, shape).
    pub deps_focus: Option<(usize, u64)>,
    pub cap_open: bool,
}

pub const HOSTNAME: &str = "Hostname";
pub const IP: &str = "IP address";
pub const IPS: &str = "IP addresses";
pub const CPU_CORES: &str = "CPU cores";
pub const RAM: &str = "RAM GB";
pub const DISK: &str = "Disk GB";
pub const VCPU: &str = "vCPU";
pub const HOST_OF: &str = "Host";
pub const CLUSTER: &str = "Cluster";
pub const DEPENDS_ON: &str = "Depends on";

/// The value of a shape's data field (any capitals), if it has one that is not empty.
pub fn field<'a>(s: &'a Shape, label: &str) -> Option<&'a str> {
    s.data.iter().find(|d| d.label.eq_ignore_ascii_case(label) && !d.value.trim().is_empty()).map(|d| d.value.trim())
}

/// A number from text like "16", "1,024", "16 GB" or "2 TB" as gigabytes (a bare number is taken as it stands). None if there is no number in it.
pub fn gigabytes(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', "");
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let n: f64 = t[..end].parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    let unit = t[end..].trim().to_lowercase();
    let scale = match unit.trim_end_matches('b').trim_end_matches('i').trim_end_matches('b') {
        "t" => 1024.0,
        "m" => 1.0 / 1024.0,
        "k" => 1.0 / (1024.0 * 1024.0),
        _ => 1.0,
    };
    Some(n * scale)
}

/// A plain count or amount from text (a leading number; "8 cores" is 8).
pub fn number(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', "");
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    t[..end].parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0)
}

/// The key a host is matched by: lower case, with any domain taken off ("Web01.corp.local" is "web01").
pub fn host_key(name: &str) -> String {
    let n = name.trim().to_lowercase();
    if n.parse::<std::net::Ipv4Addr>().is_ok() {
        return n;
    }
    n.split('.').next().unwrap_or("").to_string()
}

/// Every shape on the drawing's real pages (not background pages) that has a name, as (page number, shape, its name).
pub fn named_shapes(doc: &Document) -> Vec<(usize, &Shape, String)> {
    let mut out = Vec::new();
    for (pi, p) in doc.pages.iter().enumerate().filter(|(_, p)| !p.is_background && p.generated.is_none()) {
        for s in p.shapes.iter().filter(|s| !s.kind.is_container() || field(s, HOSTNAME).is_some()) {
            let name = name_of(s);
            // A shape with no text and no hostname is only named after its kind: not a name worth matching.
            if s.text.trim().is_empty() && field(s, HOSTNAME).is_none() {
                continue;
            }
            out.push((pi, s, name));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_names_are_read_from_the_ways_people_write_them() {
        assert_eq!(gigabytes("16"), Some(16.0));
        assert_eq!(gigabytes("16 GB"), Some(16.0));
        assert_eq!(gigabytes("1,024GiB"), Some(1024.0));
        assert_eq!(gigabytes("2 TB"), Some(2048.0));
        assert_eq!(gigabytes("2 Ti"), Some(2048.0), "free -h writes Gi and Ti");
        assert_eq!(gigabytes("512Mi"), Some(0.5));
        assert_eq!(gigabytes("512 MB"), Some(0.5));
        assert_eq!(gigabytes("lots"), None);
        assert_eq!(gigabytes("-4"), None);
        assert_eq!(number("8 cores"), Some(8.0));
        assert_eq!(number(""), None);
        assert_eq!(host_key("Web01.corp.local"), "web01");
        assert_eq!(host_key(" 10.0.0.5 "), "10.0.0.5");
    }
}
