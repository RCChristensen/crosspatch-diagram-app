// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Right-click > Device tools > Network devices > Add VLAN table: paste a switch's `show vlan brief` and keep the VLANs on the device
//! ("VLANs", and "VLAN names" as `10=Users; 20=Voice`), the same fields From Config fills in from a running config. The VLAN view then
//! includes the switch in each of its VLANs, and the boxes carry the VLAN names. Only the numbers and names are read and kept.

use crate::model::*;

/// Most VLANs read from one paste (a switch has at most 4094).
pub const MAX_VLANS: usize = 4094;

/// Names the switch gives to VLANs it makes itself: not worth keeping.
const BUILT_IN: [&str; 5] = ["default", "fddi-default", "token-ring-default", "fddinet-default", "trnet-default"];

/// The VLANs in `show vlan brief` output: number and name. VLANs 1002 to 1005 (the old FDDI and Token Ring ones) are left out.
pub fn parse(text: &str) -> Vec<(u16, String)> {
    let mut out: Vec<(u16, String)> = Vec::new();
    for line in text.lines() {
        if out.len() >= MAX_VLANS {
            break;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        // "10   Users    active    Gi1/0/3": a number, a name, a status. Lines of ports that carry on from the line above start with a port name instead.
        let (Some(id), Some(name), Some(status)) = (words.first().and_then(|w| w.parse::<u16>().ok()), words.get(1), words.get(2)) else { continue };
        if !(1..=4094).contains(&id) || (1002..=1005).contains(&id) || !matches!(*status, "active" | "act/unsup" | "act/lshut" | "suspend" | "sus/lshut" | "unsup") {
            continue;
        }
        if !out.iter().any(|(i, _)| *i == id) {
            out.push((id, if BUILT_IN.contains(name) { String::new() } else { (*name).to_string() }));
        }
    }
    // Aruba and Juniper layouts (see `vendortables.rs`).
    for (id, name) in crate::vendortables::vlans(text) {
        if out.len() < MAX_VLANS && !out.iter().any(|(i, _)| *i == id) {
            out.push((id, name));
        }
    }
    out
}

pub fn summary(vlans: &[(u16, String)]) -> String {
    if vlans.is_empty() {
        return "No VLANs recognized yet. Paste the output of show vlan brief.".into();
    }
    let named = vlans.iter().filter(|(_, n)| !n.is_empty()).count();
    format!("Read {} VLAN{} ({named} with a name).", vlans.len(), if vlans.len() == 1 { "" } else { "s" })
}

fn put(shape: &mut Shape, label: &str, value: String) {
    match shape.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(label)) {
        Some(d) => d.value = value,
        None => shape.data.push(DataField { label: label.into(), value }),
    }
}

/// Keep the VLANs on a device: "VLANs" (as ranges such as 10,20,30-35) and "VLAN names".
pub fn put_vlans(shape: &mut Shape, vlans: &[(u16, String)]) {
    let ids: Vec<u16> = vlans.iter().map(|(i, _)| *i).collect();
    put(shape, "VLANs", ranges(&ids));
    let named: Vec<String> = vlans.iter().filter(|(_, n)| !n.is_empty()).map(|(i, n)| format!("{i}={n}")).collect();
    if named.is_empty() {
        shape.data.retain(|d| !d.label.eq_ignore_ascii_case("VLAN names"));
    } else {
        put(shape, "VLAN names", named.join("; "));
    }
}

/// 10,11,12,20 -> "10-12,20".
fn ranges(ids: &[u16]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i;
        while j + 1 < sorted.len() && sorted[j + 1] == sorted[j] + 1 {
            j += 1;
        }
        parts.push(if j > i { format!("{}-{}", sorted[i], sorted[j]) } else { sorted[i].to_string() });
        i = j + 1;
    }
    parts.join(",")
}

/// The names written on devices as `10=Users; 20=Voice` (any device on the page; the first name given for a VLAN wins).
pub fn names_on(page: &Page) -> std::collections::BTreeMap<u16, String> {
    let mut out = std::collections::BTreeMap::new();
    for s in &page.shapes {
        for d in s.data.iter().filter(|d| d.label.eq_ignore_ascii_case("VLAN names")) {
            for part in d.value.split([';', ',']) {
                if let Some((id, name)) = part.split_once('=')
                    && let (Some(id), name) = (id.trim().parse::<u16>().ok(), name.trim())
                    && (1..=4094).contains(&id)
                    && !name.is_empty()
                {
                    out.entry(id).or_insert_with(|| name.chars().take(40).collect());
                }
            }
        }
    }
    out
}

/// Is a VLAN list valid text for the VLANs field (used by tests of the views).
#[cfg(test)]
pub fn ids_of(shape: &Shape) -> Vec<u16> {
    use crate::vlanview::parse_vlans;
    shape.data.iter().find(|d| d.label == "VLANs").and_then(|d| parse_vlans(&d.value)).map(|s| s.into_iter().collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRIEF: &str = "sw1#show vlan brief

VLAN Name                             Status    Ports
---- -------------------------------- --------- -------------------------------
1    default                          active    Gi1/0/1, Gi1/0/2, Gi1/0/3
                                                Gi1/0/4
10   Users                            active    Gi1/0/5, Gi1/0/6
11   Users-2                          active
20   Voice                            active    Gi1/0/7
99   Mgmt                             active
1002 fddi-default                     act/unsup
1003 token-ring-default               act/unsup
";

    #[test]
    fn show_vlan_brief_is_read_into_numbers_and_names() {
        let v = parse(BRIEF);
        assert_eq!(v, vec![(1, String::new()), (10, "Users".into()), (11, "Users-2".into()), (20, "Voice".into()), (99, "Mgmt".into())]);
        assert!(summary(&v).contains("5 VLANs (4 with a name)"), "{}", summary(&v));
        assert!(parse("hello\n12 \u{0} x\n99999 big active\n10 name unknown-status\n").is_empty());
        assert!(summary(&[]).contains("No VLANs"));
    }

    #[test]
    fn the_vlans_go_on_the_device_as_ranges_and_names_and_replace_the_earlier_ones() {
        let mut s = Shape::new(1, ShapeKind::Switch, eframe::egui::pos2(0.0, 0.0));
        s.text = "sw1".into();
        put_vlans(&mut s, &parse(BRIEF));
        assert_eq!(s.data.iter().find(|d| d.label == "VLANs").map(|d| d.value.as_str()), Some("1,10-11,20,99"));
        assert_eq!(ids_of(&s), vec![1, 10, 11, 20, 99]);
        let mut page = Page::new("p".into());
        page.shapes.push(s.clone());
        let names = names_on(&page);
        assert_eq!(names.get(&10).map(String::as_str), Some("Users"));
        assert!(!names.contains_key(&1), "the built-in name is not kept");
        put_vlans(&mut s, &[(30, String::new())]);
        assert_eq!(s.data.iter().filter(|d| d.label == "VLANs").count(), 1);
        assert!(!s.data.iter().any(|d| d.label == "VLAN names"), "names that are gone are removed");
    }

    #[test]
    fn the_example_network_now_has_vlans_so_its_vlan_view_has_boxes_with_names() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.new_from_template(crate::templates::Template::Example);
        h.app.switch_page(0);
        h.app.generate_view("vlan");
        let page = h.app.cur();
        assert!(page.generated.as_ref().is_some_and(|g| g.kind == "vlan"), "{}", h.app.status);
        let titles: Vec<&str> = page.shapes.iter().filter(|s| s.kind.is_container()).map(|s| s.text.as_str()).collect();
        for want in ["VLAN 10 \u{2014} Users", "VLAN 20 \u{2014} Voice", "VLAN 30 \u{2014} Servers", "VLAN 40 \u{2014} Storage"] {
            assert!(titles.iter().any(|t| t.starts_with(want)), "{want} in {titles:?}");
        }
        // The data center switches are only in the server and storage VLANs.
        let boxed = |name: &str| titles.iter().filter(|t| t.contains(name)).count();
        assert_eq!(boxed("Users"), 1);
        assert!(!page.connectors.is_empty(), "the trunks carry VLANs");
    }

    #[test]
    fn the_vlan_table_window_adds_vlans_to_the_device_and_forgets_the_paste() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let id = h.app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, eframe::egui::pos2(400.0, 200.0));
        s.text = "sw1".into();
        h.app.cur_mut().shapes.push(s);
        h.app.open_vlans_for(id);
        h.app.paste.text = BRIEF.into();
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.paste.open);
        let vlans = parse(&h.app.paste.text);
        h.app.checkpoint();
        put_vlans(h.app.cur_mut().shape_mut(id).unwrap(), &vlans);
        assert_eq!(ids_of(h.app.cur().shape(id).unwrap()), vec![1, 10, 11, 20, 99]);
        h.app.paste.open = false;
        for _ in 0..3 {
            h.frame();
        }
        assert!(h.app.paste.text.is_empty() && h.app.paste.device.is_none());
    }

    #[test]
    fn set_as_spanning_tree_root_moves_rivals_and_follows_the_device_across_pages() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.new_from_template(crate::templates::Template::Example);
        let find = |h: &crate::tests::ui::Harness, name: &str| -> Vec<(usize, u64)> { h.app.doc.pages.iter().enumerate().flat_map(|(pi, p)| p.shapes.iter().filter(move |s| s.text == name).map(move |s| (pi, s.id))).collect() };
        let prio = |h: &crate::tests::ui::Harness, at: (usize, u64)| h.app.doc.pages[at.0].shape(at.1).and_then(|s| s.data.iter().find(|d| d.label == "STP priority").map(|d| d.value.clone()));
        let dist1 = find(&h, "dist1");
        assert!(dist1.len() >= 2, "dist1 is drawn on more than one page");
        let core1 = find(&h, "core1")[0];
        h.app.switch_page(core1.0);
        h.app.set_stp_root(core1.1);
        assert_eq!(prio(&h, core1).as_deref(), Some("4096"));
        // Another device is made the root: the first is moved up, and every drawing of the new one has the field.
        h.app.switch_page(dist1[0].0);
        assert!(!h.app.has_stp_priority(dist1[0].1));
        h.app.set_stp_root(dist1[0].1);
        for d in &dist1 {
            assert_eq!(prio(&h, *d).as_deref(), Some("4096"), "{d:?}");
        }
        assert_eq!(prio(&h, core1).as_deref(), Some("8192"), "the old root is moved up so the new one wins");
        // Trace Path with spanning-tree logic now uses it.
        h.app.netcheck.all_pages = true;
        h.app.net_logic = crate::netcheck::Logic::SpanningTree;
        let a = find(&h, "acc-a1")[0];
        let b = find(&h, "acc-b1")[0];
        h.app.run_trace_between(crate::netcheck::Spot { page: a.0, shape: a.1 }, crate::netcheck::Spot { page: b.0, shape: b.1 });
        let how = h.app.netcheck.trace.as_ref().map(|t| t.how.clone()).unwrap_or_default();
        assert!(how.contains("root bridge dist1") && !how.contains("guessed"), "{how}");
        h.app.switch_page(dist1[0].0);
        h.app.clear_stp_priority(dist1[0].1);
        for d in &dist1 {
            assert!(prio(&h, *d).is_none());
        }
        h.app.do_undo();
        assert_eq!(prio(&h, dist1[0]).as_deref(), Some("4096"), "one undo puts it back");
    }
}
