// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests for the network checks.

use super::*;
use eframe::egui::pos2;

/// A page of devices by name, and lines as (a, port at a, b, port at b, speed).
fn page(devices: &[&str], links: &[(&str, &str, &str, &str, &str)]) -> Page {
    let mut p = Page::new("n".to_string());
    for (i, d) in devices.iter().enumerate() {
        let mut s = Shape::new(i as u64 + 1, ShapeKind::Switch, pos2(100.0 * i as f32, 100.0));
        s.text = (*d).into();
        p.shapes.push(s);
    }
    let id = |p: &Page, n: &str| p.shapes.iter().find(|s| s.text == n).unwrap().id;
    let mut conns = Vec::new();
    for (k, (a, pa, b, pb, speed)) in links.iter().enumerate() {
        let mut c = Connector::new(100 + k as u64, End::Shape { shape: id(&p, a) }, End::Shape { shape: id(&p, b) }, Routing::Straight);
        c.start_label = (*pa).into();
        c.end_label = (*pb).into();
        if !speed.is_empty() {
            c.data.push(DataField { label: "Speed".into(), value: (*speed).into() });
        }
        conns.push(c);
    }
    p.connectors = conns;
    p
}

fn doc_of(pages: Vec<Page>) -> Document {
    let mut d = Document::blank();
    d.pages = pages;
    d
}

fn one(p: Page) -> (Document, Net) {
    let d = doc_of(vec![p]);
    let n = Net::build(&d, None);
    (d, n)
}

fn texts(f: &[Finding]) -> Vec<&str> {
    f.iter().map(|x| x.text.as_str()).collect()
}

#[test]
fn single_points_of_failure_are_found_and_redundant_designs_are_clean() {
    let (_, good) = one(page(&["core1", "core2", "acc1", "acc2"], &[("core1", "", "core2", "", ""), ("core1", "", "acc1", "", ""), ("core2", "", "acc1", "", ""), ("core1", "", "acc2", "", ""), ("core2", "", "acc2", "", "")]));
    let (f, more) = weak_findings(&good, 0);
    assert!(f.is_empty() && more == 0, "{:?}", texts(&f));
    let (_, bad) = one(page(&["core1", "core2", "acc1", "acc2", "lonely"], &[("core1", "", "core2", "", ""), ("core1", "", "acc1", "", ""), ("core2", "", "acc1", "", ""), ("core1", "", "acc2", "", ""), ("core2", "", "acc2", "", ""), ("core1", "", "lonely", "", "")]));
    let (f, _) = weak_findings(&bad, 0);
    let t = texts(&f);
    assert!(t.iter().any(|x| x.contains("If core1 fails, 1 device is cut off")), "{t:?}");
    assert!(t.iter().any(|x| x.contains("only link between core1 and lonely")), "{t:?}");
    assert!(!t.iter().any(|x| x.contains("If core2 fails") || x.contains("If acc1 fails")), "{t:?}");
    // A chain of 2,000: the middle devices and the links are all weak; the list is capped and the rest counted; no stack overflow.
    let names: Vec<String> = (0..2000).map(|i| format!("n{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let links: Vec<(&str, &str, &str, &str, &str)> = (0..1999).map(|i| (refs[i], "", refs[i + 1], "", "")).collect();
    let chain = doc_of(vec![page(&refs, &links)]);
    let (found, more) = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || weak_findings(&Net::build(&chain, None), 0)).unwrap().join().expect("a long chain overflowed the stack");
    assert_eq!(found.len() + more, 1998 + 1999);
    assert_eq!(found.len(), MAX_ITEMS);
}

#[test]
fn a_ring_has_no_weak_points_and_a_parallel_pair_of_links_is_not_a_bridge() {
    let (_, ring) = one(page(&["a", "b", "c", "d"], &[("a", "", "b", "", ""), ("b", "", "c", "", ""), ("c", "", "d", "", ""), ("d", "", "a", "", "")]));
    assert!(weak_findings(&ring, 0).0.is_empty());
    let (_, dual) = one(page(&["a", "b"], &[("a", "", "b", "", ""), ("a", "", "b", "", "")]));
    assert!(weak_findings(&dual, 0).0.is_empty(), "two links between the same pair: losing one is survivable");
    let (_, single) = one(page(&["a", "b"], &[("a", "", "b", "", "")]));
    assert!(texts(&weak_findings(&single, 0).0).iter().any(|t| t.contains("only link between a and b")));
}

#[test]
fn an_island_and_a_port_used_twice_are_reported() {
    let (_, n) = one(page(&["a", "b", "c", "d", "e"], &[("a", "Gi1/0/1", "b", "Gi1/0/1", ""), ("a", " gi1/0/1 ", "c", "Gi1/0/2", ""), ("d", "Te1", "e", "Te1", "")]));
    let (f, _) = weak_findings(&n, 0);
    let t = texts(&f);
    assert!(t.iter().any(|x| x.contains("a uses port") && x.contains("2 links")), "{t:?}");
    assert!(t.iter().any(|x| x.contains("not connected to the main network")), "{t:?}");
}

#[test]
fn a_path_lists_its_hops_ports_speeds_and_whether_it_has_a_backup() {
    let (d, n) = one(page(&["pc", "acc", "core", "dc"], &[("pc", "eth0", "acc", "Gi1/0/5", "1G"), ("acc", "Te1/1/1", "core", "Te1/0/1", "10G"), ("acc", "Te1/1/2", "core", "Te1/0/2", "10G"), ("core", "Te1/0/9", "dc", "eth1", "100M")]));
    let dev = |name: &str| n.index[name];
    let t = trace_path(&n, &d, dev("pc"), dev("dc"), false).unwrap();
    assert_eq!(t.hops.len(), 3);
    assert!(t.hops[0].text.contains("pc") && t.hops[0].text.contains("eth0 \u{2192} Gi1/0/5") && t.hops[0].text.contains("1G"), "{}", t.hops[0].text);
    assert_eq!(t.slowest_mbps, Some(100.0));
    assert!(!t.redundant);
    assert!(trace_path(&n, &d, dev("acc"), dev("core"), false).unwrap().redundant, "two parallel uplinks");
    assert_eq!(trace_path(&n, &d, dev("core"), dev("core"), false).map(|t| t.hops.len()), Some(0));
    let (_, empty) = one(page(&["x", "y"], &[]));
    assert_eq!(empty.device_count(), 0, "devices with no lines are not part of the network");
}

fn with_ip(p: &mut Page, name: &str, ip: &str) {
    let s = p.shapes.iter_mut().find(|s| s.text == name).unwrap();
    s.data.push(DataField { label: "IP Address".into(), value: ip.into() });
}

#[test]
fn doubts_about_which_shapes_are_one_device_are_listed() {
    // A clean two-page drawing: one shared name, the same IP address on both, nothing to say.
    let mut p1 = page(&["core", "dist1"], &[("core", "Te1/0/1", "dist1", "Te1/0/1", "10G")]);
    let mut p2 = page(&["dist1", "acc1"], &[("dist1", "Gi1/0/1", "acc1", "Gi1/0/48", "1G")]);
    with_ip(&mut p1, "dist1", "192.0.2.10/24");
    with_ip(&mut p2, "dist1", "192.0.2.10");
    let net = Net::build(&doc_of(vec![p1.clone(), p2.clone()]), None);
    assert!(net.warnings.is_empty(), "{:?}", net.warnings);
    // One of them has no IP written: that is not a doubt.
    p2.shapes.iter_mut().find(|s| s.text == "dist1").unwrap().data.clear();
    assert!(Net::build(&doc_of(vec![p1.clone(), p2.clone()]), None).warnings.is_empty());
    // Different IP addresses under one name: asked to check.
    with_ip(&mut p2, "dist1", "192.0.2.99");
    let net = Net::build(&doc_of(vec![p1.clone(), p2.clone()]), None);
    assert_eq!(net.warnings.len(), 1, "{:?}", net.warnings);
    assert!(net.warnings[0].contains("different IP addresses") && net.warnings[0].contains("192.0.2.10") && net.warnings[0].contains("192.0.2.99"), "{:?}", net.warnings);
    // The window's note carries it, for Trace Path and every other check.
    let mut h = crate::tests::harness::Harness::new();
    h.app.doc = doc_of(vec![p1.clone(), p2.clone()]);
    h.app.netcheck.all_pages = true;
    let note = h.app.scope_note(&net);
    assert!(note.lines().any(|l| l.starts_with(CHECK_MARK) && l.contains("different IP addresses")), "{note}");
    // Names that differ only by a dash or case (and nothing else) look like one device.
    let a = page(&["core", "Dist-1"], &[("core", "Te1/0/1", "Dist-1", "Te1/0/1", "10G")]);
    let b = page(&["dist1", "acc1"], &[("dist1", "Gi1/0/1", "acc1", "Gi1/0/48", "1G")]);
    let net = Net::build(&doc_of(vec![a, b]), None);
    assert_eq!(net.device_count(), 4, "they are two devices as far as the checks go");
    assert!(net.warnings.iter().any(|w| w.contains("look like the same device")), "{:?}", net.warnings);
    // Two shapes with one name on a page count as one device: said so.
    let mut twin = page(&["core", "sw", "sw2"], &[("core", "a", "sw", "a", ""), ("core", "b", "sw2", "a", "")]);
    twin.shapes.iter_mut().find(|s| s.text == "sw2").unwrap().text = "sw".into();
    let net = Net::build(&doc_of(vec![twin]), None);
    assert!(net.warnings.iter().any(|w| w.contains("both named") && w.contains("\"sw\"")), "{:?}", net.warnings);
    // A shape with a different Hostname is a different device even with the same label: no doubt.
    let mut ok = page(&["core", "sw", "sw2"], &[("core", "a", "sw", "a", ""), ("core", "b", "sw2", "a", "")]);
    ok.shapes.iter_mut().find(|s| s.text == "sw2").unwrap().text = "sw".into();
    ok.shapes.iter_mut().find(|s| s.id == 3).unwrap().data.push(DataField { label: "Hostname".into(), value: "sw-b".into() });
    assert!(Net::build(&doc_of(vec![ok]), None).warnings.iter().all(|w| !w.contains("both named")));
}

#[test]
fn a_device_with_an_ip_on_one_page_and_none_on_the_other_is_a_question_and_yes_copies_the_address() {
    let mut p1 = page(&["core", "dist1"], &[("core", "Te1/0/1", "dist1", "Te1/0/1", "10G")]);
    let p2 = page(&["dist1", "acc1"], &[("dist1", "Gi1/0/1", "acc1", "Gi1/0/48", "1G")]);
    with_ip(&mut p1, "dist1", "192.0.2.10/24");
    let doc = doc_of(vec![p1.clone(), p2.clone()]);
    let net = Net::build(&doc, None);
    assert!(net.warnings.is_empty(), "a question, not a warning: {:?}", net.warnings);
    assert_eq!(net.ip_offers.len(), 1);
    let o = net.ip_offers[0].clone();
    assert_eq!((o.name.as_str(), o.ip.as_str(), o.from_page, o.targets.len()), ("dist1", "192.0.2.10", 0, 1));
    assert_eq!(o.targets[0].page, 1);
    // No question when neither has an address, when both have, or when the two are on one page.
    assert!(Net::build(&doc_of(vec![page(&["core", "dist1"], &[("core", "a", "dist1", "a", "")]), p2.clone()]), None).ip_offers.is_empty());
    let mut both = p2.clone();
    with_ip(&mut both, "dist1", "192.0.2.10");
    assert!(Net::build(&doc_of(vec![p1.clone(), both]), None).ip_offers.is_empty());
    assert!(Net::build(&doc, Some(1)).ip_offers.is_empty(), "looking at one page alone, there is only one drawing of it");
    // Yes: the address is written into the shape that had none, as one undo step.
    let mut h = crate::tests::harness::Harness::new();
    h.app.doc = doc;
    h.app.netcheck.all_pages = true;
    let net = h.app.net_for_check();
    assert_eq!(h.app.ip_offers, net.ip_offers);
    let undo_before = h.app.undo.len();
    h.app.accept_ip_offer(&o);
    let target = h.app.doc.pages[1].shape(o.targets[0].shape).unwrap();
    assert!(target.data.iter().any(|d| d.label == "IP Address" && d.value == "192.0.2.10"), "{:?}", target.data);
    assert_eq!(h.app.undo.len(), undo_before + 1);
    assert!(h.app.ip_offers.is_empty());
    assert!(h.app.net_for_check().ip_offers.is_empty(), "now both have it: nothing to ask");
    h.app.do_undo();
    assert!(h.app.doc.pages[1].shape(o.targets[0].shape).unwrap().data.iter().all(|d| d.label != "IP Address"), "undo takes it back");
    // No: the two drawings become two devices, and a trace no longer crosses from one to the other.
    let undo_no = h.app.undo.len();
    h.app.net_for_check();
    assert_eq!(h.app.ip_offers.len(), 1);
    h.app.decline_ip_offer(&o);
    assert!(h.app.ip_offers.is_empty());
    assert_eq!(h.app.undo.len(), undo_no + 1, "one undo step");
    assert!(h.app.doc.apart.contains("dist1"));
    let apart = Net::build(&h.app.doc, None);
    assert!(apart.ip_offers.is_empty() && apart.warnings.is_empty(), "no more questions or doubts: {:?}", apart.warnings);
    assert_eq!(apart.device_count(), 4, "core and dist1 on page one; dist1 and acc1 on page two");
    assert!(apart.shared.is_empty());
    let acc1 = apart.find(1, h.app.doc.pages[1].shapes.iter().find(|s| s.text == "acc1").unwrap()).unwrap();
    let core = apart.find(0, h.app.doc.pages[0].shapes.iter().find(|s| s.text == "core").unwrap()).unwrap();
    assert!(trace_path(&apart, &h.app.doc, acc1, core, true).is_none(), "acc1 can no longer reach the core through a different dist1");
    // Joined (as before the answer), the same trace works.
    let joined = Net::build(&doc_of(h.app.doc.pages.clone()), None);
    let (acc1, core) = (joined.index["acc1"], joined.index["core"]);
    assert!(trace_path(&joined, &h.app.doc, acc1, core, true).is_some());
    // The answer is saved with the drawing and undo takes it back.
    let json = serde_json::to_string(&h.app.doc).unwrap();
    assert!(json.contains("\"apart\""));
    h.app.do_undo();
    assert!(h.app.doc.apart.is_empty());
    assert_eq!(h.app.net_for_check().ip_offers.len(), 1, "asked again once it is undone");
    // An empty IP Address field is filled in rather than a second one added.
    h.app.doc.pages[1].shape_mut(o.targets[0].shape).unwrap().data.push(DataField { label: "IP Address".into(), value: String::new() });
    h.app.accept_ip_offer(&o);
    let d = &h.app.doc.pages[1].shape(o.targets[0].shape).unwrap().data;
    assert_eq!(d.iter().filter(|f| f.label == "IP Address").count(), 1);
    assert_eq!(d.iter().find(|f| f.label == "IP Address").unwrap().value, "192.0.2.10");
}

#[test]
fn saying_the_devices_are_different_clears_the_path_on_show_so_draw_cannot_draw_it() {
    let mut h = crate::tests::harness::Harness::new();
    h.app.doc = crate::examples::example_network();
    h.app.netcheck.all_pages = true;
    // The demo drawing opens with the same address on every copy; clear dist1 and dist2 on the Building A page to get the question.
    for s in h.app.doc.pages[1].shapes.iter_mut().filter(|s| matches!(s.text.as_str(), "dist1" | "dist2")) {
        s.data.iter_mut().filter(|d| d.label.eq_ignore_ascii_case("ip address")).for_each(|d| d.value.clear());
    }
    let spot = |h: &crate::tests::harness::Harness, page: usize, name: &str| Spot { page, shape: h.app.doc.pages[page].shapes.iter().find(|s| s.text.lines().next() == Some(name)).unwrap().id };
    let (isp, acc) = (spot(&h, 0, "isp-edge"), spot(&h, 1, "acc-a1"));
    h.app.run_trace_between(isp, acc);
    assert!(h.app.netcheck.trace.is_some(), "the example has a path from the edge router to a switch in building A");
    let pages = h.app.doc.pages.len();
    // dist1 and dist2 are drawn with an address on page one and none in building A: "no, different devices" for each.
    let offers = h.app.ip_offers.clone();
    assert!(offers.iter().filter(|o| o.name.starts_with("dist")).count() >= 2, "{offers:?}");
    for o in offers.iter().filter(|o| o.name.starts_with("dist")) {
        h.app.answer_ip_offer(o, false);
    }
    assert!(h.app.netcheck.trace.is_none(), "the result on show was made again: no path now");
    assert!(h.app.netcheck.note.contains("no path"), "{}", h.app.netcheck.note);
    // The window says so in red instead of offering Draw (a window needs a couple of frames to settle).
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.find_text("There is no path from isp-edge to acc-a1, so there is nothing to draw on a new page.").is_some(), "the red message is on the screen");
    assert!(h.find_text("Draw this path on a new page").is_none(), "no Draw button");
    // Draw has nothing to draw.
    h.app.generate_path_page();
    assert_eq!(h.app.doc.pages.len(), pages, "no path page was made");
}

#[test]
fn a_path_runs_across_pages_through_a_device_drawn_on_both() {
    // Page 1: the core and two distribution switches. Page 2: one distribution switch and the access switches below it.
    let p1 = page(&["core", "dist1", "dist2"], &[("core", "Te1/0/1", "dist1", "Te1/0/1", "10G"), ("core", "Te1/0/2", "dist2", "Te1/0/1", "10G")]);
    let p2 = page(&["Dist1", "acc1", "acc2"], &[("Dist1", "Gi1/0/1", "acc1", "Gi1/0/48", "1G"), ("Dist1", "Gi1/0/2", "acc2", "Gi1/0/48", "1G")]);
    let doc = doc_of(vec![p1, p2]);
    let all = Net::build(&doc, None);
    assert_eq!(all.shared, vec!["dist1".to_string()]);
    assert_eq!(all.device_count(), 5, "dist1 is one device though drawn twice (case ignored)");
    let (acc1, core) = (all.index["acc1"], all.index["core"]);
    let t = trace_path(&all, &doc, acc1, core, true).expect("acc1 reaches the core through the other page");
    assert_eq!(t.hops.len(), 2);
    assert_eq!(t.pages, vec![1, 0], "the path runs from page 2 onto page 1");
    assert!(t.hops[0].text.starts_with("[n] ") && t.hops[0].text.contains("acc1"), "{}", t.hops[0].text);
    assert_eq!(t.slowest_mbps, Some(1000.0));
    assert!(!t.redundant);
    // Looking at page 2 alone, the core is not even there.
    let here = Net::build(&doc, Some(1));
    assert!(!here.index.contains_key("core"));
    // Weak points across both pages: dist1 is the single way to the access switches, and the link from the core to it is a bridge.
    let (f, _) = weak_findings(&all, 0);
    let t2 = texts(&f);
    assert!(t2.iter().any(|x| x.contains("If dist1 fails, 2 devices are cut off")), "{t2:?}");
    // Going to a finding goes to the page where the device is drawn.
    let finding = f.iter().find(|x| x.text.contains("If dist1 fails")).unwrap();
    assert!(doc.pages[finding.spot.page].shape(finding.spot.shape).is_some());
}

#[test]
fn a_line_drawn_on_two_pages_counts_once_but_parallel_lines_on_one_page_do_not_merge() {
    let p1 = page(&["core", "dist1"], &[("core", "Te1", "dist1", "Te1", ""), ("core", "Te2", "dist1", "Te2", "")]);
    let p2 = page(&["core", "dist1", "acc"], &[("core", "te1", "dist1", " TE1 ", ""), ("dist1", "Gi1", "acc", "Gi48", "")]);
    let net = Net::build(&doc_of(vec![p1, p2]), None);
    assert_eq!(net.line_count(), 3, "two uplinks and the access link: the repeated core to dist1 line is the same line");
    // A port name used twice is not invented by the repeated line.
    assert!(weak_findings(&net, 0).0.iter().all(|f| f.kind != Kind::PortTwice));
    // Hostname data beats the label: two shapes labeled differently are one device.
    let mut q1 = page(&["router-A", "x"], &[("router-A", "", "x", "", "")]);
    q1.shapes[0].data.push(DataField { label: "Hostname".into(), value: "R1".into() });
    let mut q2 = page(&["the router", "y"], &[("the router", "", "y", "", "")]);
    q2.shapes[0].data.push(DataField { label: "Hostname".into(), value: "r1".into() });
    let net = Net::build(&doc_of(vec![q1, q2]), None);
    assert_eq!(net.device_count(), 3);
}

#[test]
fn generated_and_background_pages_are_left_out_of_the_whole_drawing_view() {
    let p1 = page(&["a", "b"], &[("a", "", "b", "", "")]);
    let mut generated = page(&["a", "z"], &[("a", "", "z", "", "")]);
    generated.generated = Some(crate::vlanview::GeneratedView { kind: "vlan".into(), source: "x".into(), gantt: None });
    let mut bg = page(&["a", "w"], &[("a", "", "w", "", "")]);
    bg.is_background = true;
    let net = Net::build(&doc_of(vec![p1, generated, bg]), None);
    assert_eq!(net.device_count(), 2);
}

#[test]
fn a_failure_test_lists_who_loses_the_way_to_the_root_and_the_root_is_guessed() {
    let (_, n) = one(page(&["internet", "core", "dist1", "dist2", "acc1", "acc2"], &[("internet", "", "core", "", ""), ("core", "", "dist1", "", ""), ("core", "", "dist2", "", ""), ("dist1", "", "acc1", "", ""), ("dist1", "", "acc2", "", ""), ("dist2", "", "acc2", "", "")]));
    let root = guess_root(&n).unwrap();
    assert_eq!(n.name(root), "internet");
    let f = failure_test(&n, root, Some(n.index["dist1"]), None, 0);
    assert_eq!(texts(&f), vec!["acc1 loses its way to internet"], "acc2 still has dist2");
    let f = failure_test(&n, root, Some(n.index["core"]), None, 0);
    assert_eq!(f.len(), 4, "the failed device itself is not listed; the four below it are");
    // A line instead of a device.
    let i = n.edges.iter().position(|e| n.name(e.a) == "internet").unwrap();
    assert_eq!(failure_test(&n, root, None, Some(i), 0).len(), 5);
    // No lines named like a root: the busiest device is the guess.
    let (_, m) = one(page(&["a", "b", "c"], &[("a", "", "b", "", ""), ("b", "", "c", "", "")]));
    assert_eq!(m.name(guess_root(&m).unwrap()), "b");
}

#[test]
fn speeds_in_the_ways_people_write_them() {
    for (t, v) in [("1G", 1000.0), ("10g", 10_000.0), ("100M", 100.0), ("1000", 1000.0), ("1 Gbps", 1000.0), ("10 Gb/s", 10_000.0), ("2.5G", 2500.0), ("400G", 400_000.0), ("1T", 1_000_000.0)] {
        assert_eq!(parse_mbps(t), Some(v), "{t}");
    }
    for bad in ["", "fast", "-5", "0", "G", "NaN", "inf", "10 parsecs"] {
        assert_eq!(parse_mbps(bad), None, "{bad}");
    }
}

#[test]
fn uplink_oversubscription_compares_the_links_below_a_device_with_the_ones_above_it() {
    // core -(2 x 10G)- dist; dist has five 1G access switches below it (0.25:1); acc has five 1G hosts below one 1G uplink (5:1).
    let doc = doc_of(vec![page(
        &["core", "dist", "acc", "a1", "a2", "a3", "a4", "a5", "h1", "h2", "h3", "h4", "h5"],
        &[
            ("core", "", "dist", "", "10G"),
            ("core", "", "dist", "", "10G"),
            ("dist", "", "acc", "", "1G"),
            ("dist", "", "a1", "", "1G"),
            ("dist", "", "a2", "", "1G"),
            ("dist", "", "a3", "", "1G"),
            ("dist", "", "a4", "", "1G"),
            ("acc", "", "h1", "", "1G"),
            ("acc", "", "h2", "", "1G"),
            ("acc", "", "h3", "", "1G"),
            ("acc", "", "h4", "", "1G"),
            ("acc", "", "h5", "", "1G"),
        ],
    )]);
    let net = Net::build(&doc, Some(0));
    let root = net.find_by_name("core").unwrap();
    let (found, judged, unknown) = oversubscription(&net, root, 4.0, 0);
    assert_eq!(unknown, 0, "every link has a speed");
    assert_eq!(judged, 2, "dist and acc have links above and below");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].text.starts_with("acc: 5 links below (5 Gbit/s) share 1 uplink (1 Gbit/s): 5:1"), "{}", found[0].text);
    // A lower limit flags both; a link with no speed counts as 1G; a lone chain has nothing to compare.
    assert_eq!(oversubscription(&net, root, 0.2, 0).0.len(), 2);
    assert!(oversubscription(&net, root, 100.0, 0).0.is_empty());
    let chain = doc_of(vec![page(&["a", "b"], &[("a", "", "b", "", "")])]);
    let n2 = Net::build(&chain, Some(0));
    // Links with no speed written are counted, and said so on the finding.
    let bare = doc_of(vec![page(&["core", "sw", "h1", "h2"], &[("core", "", "sw", "", "10G"), ("sw", "", "h1", "", ""), ("sw", "", "h2", "", "")])]);
    let nb = Net::build(&bare, Some(0));
    let (f, _, unknown) = oversubscription(&nb, nb.find_by_name("core").unwrap(), 0.1, 0);
    assert_eq!(unknown, 2);
    assert!(f[0].text.contains("no speed written on 2 of its links"), "{}", f[0].text);
    assert_eq!(oversubscription(&n2, 0, 1.0, 0), (Vec::new(), 0, 0));
}

#[test]
fn the_uplink_load_window_runs_changes_its_limit_and_draws() {
    let mut h = crate::tests::ui::Harness::new();
    h.app.new_from_template(crate::templates::Template::Example);
    h.app.netcheck.all_pages = true;
    h.app.run_oversub(None);
    for _ in 0..3 {
        h.frame();
    }
    assert!(matches!(h.app.netcheck.last, Some(Action::Oversub { .. })) && h.app.netcheck.open);
    let at_four = h.app.netcheck.findings.len();
    h.app.net_oversub_limit = 0.1;
    h.app.rerun_netcheck();
    assert!(h.app.netcheck.findings.len() >= at_four && !h.app.netcheck.findings.is_empty(), "a tiny limit flags the devices that have links both ways");
    for p in 0..h.app.doc.pages.len() {
        h.app.switch_page(p);
        h.frame();
        h.frame();
    }
}

fn data(doc: &mut Document, a: &str, b: &str, fields: &[(&str, &str)]) {
    let p = &mut doc.pages[0];
    let id = |n: &str| p.shapes.iter().find(|s| s.text == n).unwrap().id;
    let (ia, ib) = (id(a), id(b));
    let c = p.connectors.iter_mut().find(|c| (c.from.glued_shape(), c.to.glued_shape()) == (Some(ia), Some(ib)) || (c.from.glued_shape(), c.to.glued_shape()) == (Some(ib), Some(ia))).unwrap();
    for (l, v) in fields {
        c.data.push(DataField { label: (*l).into(), value: (*v).into() });
    }
}

#[test]
fn a_trace_for_one_vlan_goes_round_a_trunk_that_does_not_allow_it_or_names_the_trunk_that_blocks_it() {
    // a - b - d, and a - c - d. The a-b trunk allows only 10; the c-d trunk allows 10 and 20.
    let mut doc = doc_of(vec![page(&["a", "b", "c", "d"], &[("a", "", "b", "", ""), ("b", "", "d", "", ""), ("a", "", "c", "", ""), ("c", "", "d", "", "")])]);
    data(&mut doc, "a", "b", &[("Mode", "trunk"), ("Allowed VLANs", "10")]);
    data(&mut doc, "b", "d", &[("Mode", "trunk"), ("Allowed VLANs", "10,20")]);
    data(&mut doc, "a", "c", &[("Mode", "trunk"), ("Allowed VLANs", "10,20")]);
    data(&mut doc, "c", "d", &[("Mode", "trunk"), ("Allowed VLANs", "10,20")]);
    let net = Net::build(&doc, Some(0));
    let (a, d) = (net.find_by_name("a").unwrap(), net.find_by_name("d").unwrap());
    // Any VLAN, and VLAN 10: either way. VLAN 20: only through c.
    let t20 = trace_path_vlan(&net, &doc, a, d, false, Logic::Shortest, Some(20)).expect("a path for VLAN 20 through c");
    assert!(t20.hops.iter().any(|h| h.text.contains("c")) && t20.hops.iter().all(|h| !h.text.starts_with("a \u{2192} b")), "{:?}", t20.hops);
    assert!(t20.how.contains("Only VLAN 20"), "{}", t20.how);
    assert!(trace_path_vlan(&net, &doc, a, d, false, Logic::Shortest, Some(10)).is_some());
    // With the spanning tree too.
    assert!(trace_path_vlan(&net, &doc, a, d, false, Logic::SpanningTree, Some(20)).is_some());
    // A VLAN no trunk allows: no path, and the window names the lines on the way that do not carry it.
    data(&mut doc, "c", "d", &[]);
    let mut h = crate::tests::ui::Harness::new();
    h.app.doc = doc;
    h.app.page = 0;
    h.app.netcheck.all_pages = false;
    h.app.net_trace_vlan = "30".into();
    let (sa, sd) = (h.app.doc.pages[0].shapes.iter().find(|s| s.text == "a").unwrap().id, h.app.doc.pages[0].shapes.iter().find(|s| s.text == "d").unwrap().id);
    h.app.run_trace_between(Spot { page: 0, shape: sa }, Spot { page: 0, shape: sd });
    assert!(h.app.netcheck.trace.is_none() && !h.app.netcheck.findings.is_empty(), "{}", h.app.netcheck.note);
    assert!(h.app.netcheck.findings.iter().all(|f| f.kind == Kind::LinkProblem && f.text.contains("not VLAN 30")), "{:?}", h.app.netcheck.findings);
    assert!(h.app.netcheck.note.contains("VLAN 30 can't get from a to d"), "{}", h.app.netcheck.note);
    for _ in 0..3 {
        h.frame();
    }
    // Not a number, or out of range: any VLAN.
    h.app.net_trace_vlan = "banana".into();
    h.app.run_trace_between(Spot { page: 0, shape: sa }, Spot { page: 0, shape: sd });
    assert!(h.app.netcheck.trace.is_some());
}

#[test]
fn the_trunk_check_lists_disagreeing_ends_empty_trunks_and_native_vlans_outside_the_list() {
    let mut doc = doc_of(vec![page(&["a", "b", "c", "d"], &[("a", "Gi1", "b", "Gi1", ""), ("b", "Gi2", "c", "Gi1", ""), ("c", "Gi2", "d", "Gi1", ""), ("a", "Gi2", "d", "Gi2", "")])]);
    data(&mut doc, "a", "b", &[("Mode", "trunk"), ("Mismatch", "native VLAN: a 1, b 99")]);
    data(&mut doc, "b", "c", &[("Mode", "trunk"), ("Allowed VLANs", "none")]);
    data(&mut doc, "c", "d", &[("Mode", "trunk"), ("Allowed VLANs", "10,20"), ("Native VLAN", "99")]);
    data(&mut doc, "a", "d", &[("Mode", "trunk"), ("Allowed VLANs", "10,20"), ("Native VLAN", "10")]);
    let (found, judged) = trunk_findings(&doc, &[0]);
    let text: Vec<&str> = found.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(judged, 4);
    assert_eq!(found.len(), 3, "{text:?}");
    assert!(text.iter().any(|t| t.contains("a Gi1") && t.contains("the two ends disagree (native VLAN: a 1, b 99)")), "{text:?}");
    assert!(text.iter().any(|t| t.contains("b Gi2") && t.contains("allowed to carry no VLAN")), "{text:?}");
    assert!(text.iter().any(|t| t.contains("c Gi2") && t.contains("native VLAN 99 is not in its allowed list")), "{text:?}");
    assert!(found.iter().all(|f| f.kind == Kind::LinkProblem && f.conn.is_some()));
    // The window runs it, draws it and a click goes to the line's device.
    let mut h = crate::tests::ui::Harness::new();
    h.app.doc = doc;
    h.app.page = 0;
    h.app.netcheck.all_pages = false;
    h.app.run_trunk_check();
    for _ in 0..3 {
        h.frame();
    }
    assert!(matches!(h.app.netcheck.last, Some(Action::Trunks)) && h.app.netcheck.findings.len() == 3);
    // Nothing written, nothing judged.
    let bare = doc_of(vec![page(&["x", "y"], &[("x", "", "y", "", "")])]);
    assert_eq!(trunk_findings(&bare, &[0]), (Vec::new(), 0));
}

#[test]
fn select_downstream_and_within_hops_choose_the_devices_that_depend_on_one_or_are_near_it() {
    // core - dist - acc1, acc2; core - dist2 - acc3. Downstream of dist is dist, acc1, acc2.
    let doc = doc_of(vec![page(&["core", "dist", "dist2", "acc1", "acc2", "acc3"], &[("core", "", "dist", "", ""), ("core", "", "dist2", "", ""), ("dist", "", "acc1", "", ""), ("dist", "", "acc2", "", ""), ("dist2", "", "acc3", "", "")])]);
    let mut h = crate::tests::ui::Harness::new();
    h.app.doc = doc;
    h.app.page = 0;
    h.app.netcheck.all_pages = false;
    let id = |h: &crate::tests::ui::Harness, n: &str| h.app.doc.pages[0].shapes.iter().find(|s| s.text == n).unwrap().id;
    let names = |h: &crate::tests::ui::Harness| -> Vec<String> {
        let mut v: Vec<String> = h.app.selection.iter().filter_map(|s| if let Sel::Shape(i) = s { h.app.cur().shape(*i).map(|s| s.text.clone()) } else { None }).collect();
        v.sort();
        v
    };
    h.app.select_around(id(&h, "dist"), None);
    assert_eq!(names(&h), vec!["acc1", "acc2", "dist"]);
    h.app.select_around(id(&h, "dist"), Some(1));
    assert_eq!(names(&h), vec!["acc1", "acc2", "core", "dist"]);
    h.app.select_around(id(&h, "dist"), Some(2));
    assert_eq!(names(&h), vec!["acc1", "acc2", "core", "dist", "dist2"], "acc3 is three hops away");
    h.app.select_around(id(&h, "acc3"), None);
    assert_eq!(names(&h), vec!["acc3"], "a leaf has nothing below it");
    // A device with no lines, or a text box, has nothing to follow and changes nothing.
    let lone = 9_001;
    let mut s = Shape::new(lone, ShapeKind::Switch, eframe::egui::pos2(0.0, 0.0));
    s.text = "lone".into();
    h.app.cur_mut().shapes.push(s);
    h.app.select_around(lone, Some(1));
    assert!(h.app.status.contains("no lines"), "a device with no lines: {}", h.app.status);
    let note = 9_002;
    h.app.cur_mut().shapes.push(Shape::new(note, ShapeKind::Text, eframe::egui::pos2(0.0, 0.0)));
    h.app.select_around(note, None);
    assert!(h.app.status.contains("no lines"), "{}", h.app.status);
}

#[test]
fn the_spanning_tree_view_gives_each_connected_part_a_root_and_lists_its_blocked_lines() {
    // A ring of four with a core, and a separate pair with no loop.
    let doc = doc_of(vec![page(&["core", "s1", "s2", "s3", "x", "y"], &[("core", "Gi1", "s1", "Gi1", ""), ("s1", "Gi2", "s2", "Gi1", ""), ("s2", "Gi2", "s3", "Gi1", ""), ("s3", "Gi2", "core", "Gi2", ""), ("x", "", "y", "", "")])]);
    let net = Net::build(&doc, Some(0));
    let (found, guessed) = stp_findings(&net, &doc, 0);
    let roots: Vec<&str> = found.iter().filter(|f| f.kind == Kind::StpRoot).map(|f| f.text.as_str()).collect();
    assert_eq!(roots.len(), 2, "one root for the ring, one for the pair: {roots:?}");
    assert!(roots.iter().any(|r| r.starts_with("core is the root bridge (guessed")), "{roots:?}");
    let blocked: Vec<&Finding> = found.iter().filter(|f| f.kind == Kind::StpBlocked).collect();
    assert_eq!(blocked.len(), 1, "a ring of four blocks one line");
    assert!(blocked[0].conn.is_some() && blocked[0].text.contains("is blocked by spanning tree (the root is core)"), "{}", blocked[0].text);
    assert_eq!(guessed, 1, "only the ring has a loop with a guessed root");
    // Writing a priority makes the root a fact.
    let mut doc2 = doc.clone();
    doc2.pages[0].shapes.iter_mut().find(|s| s.text == "s2").unwrap().data.push(DataField { label: "STP priority".into(), value: "4096".into() });
    let net2 = Net::build(&doc2, Some(0));
    let (f2, g2) = stp_findings(&net2, &doc2, 0);
    assert!(f2.iter().any(|f| f.kind == Kind::StpRoot && f.text == "s2 is the root bridge"), "{:?}", f2.iter().map(|f| &f.text).collect::<Vec<_>>());
    assert_eq!(g2, 0);
    // The window runs it and draws.
    let mut h = crate::tests::ui::Harness::new();
    h.app.doc = doc;
    h.app.page = 0;
    h.app.netcheck.all_pages = false;
    h.app.run_stp();
    for _ in 0..3 {
        h.frame();
    }
    assert!(matches!(h.app.netcheck.last, Some(Action::Stp)) && h.app.netcheck.note.contains("root is a guess"));
}

fn routed_drawing() -> Document {
    // pc1 - sw1 - r1 - sw2 - pc2, with r1 routing between 10.1.0.0/24 and 10.2.0.0/24.
    let mut doc = doc_of(vec![page(&["pc1", "sw1", "r1", "sw2", "pc2"], &[("pc1", "", "sw1", "", ""), ("sw1", "", "r1", "Gi0/0", ""), ("r1", "Gi0/1", "sw2", "", ""), ("sw2", "", "pc2", "", "")])]);
    let set = |doc: &mut Document, name: &str, fields: &[(&str, &str)]| {
        let s = doc.pages[0].shapes.iter_mut().find(|s| s.text == name).unwrap();
        for (l, v) in fields {
            s.data.push(DataField { label: (*l).into(), value: (*v).into() });
        }
    };
    set(&mut doc, "pc1", &[("IP address", "10.1.0.10/24")]);
    set(&mut doc, "pc2", &[("IP address", "10.2.0.20/24")]);
    set(&mut doc, "r1", &[("IP address", "10.1.0.1/24, 10.2.0.1/24"), ("Routing table", "C 10.1.0.0/24 connected Gi0/0\nC 10.2.0.0/24 connected Gi0/1")]);
    doc
}

#[test]
fn a_routed_trace_follows_the_routing_tables_through_the_switches_between_routers() {
    let doc = routed_drawing();
    let net = Net::build(&doc, Some(0));
    let (pc1, pc2) = (net.find_by_name("pc1").unwrap(), net.find_by_name("pc2").unwrap());
    let t = trace_path_with(&net, &doc, pc1, pc2, false, Logic::Routed).expect("routed through r1");
    let names: Vec<&str> = t.stops.iter().map(|s| doc.pages[0].shape(s.shape).unwrap().text.as_str()).collect();
    assert_eq!(names, vec!["pc1", "sw1", "r1", "sw2", "pc2"], "{:?}", t.hops);
    assert!(t.how.starts_with("Routed: 10.1.0.10 to 10.2.0.20 follows the routing tables of r1"), "{}", t.how);
    // Without r1's table the window says what is missing; with no IP on a device it says that.
    let mut bare = doc.clone();
    bare.pages[0].shapes.iter_mut().find(|s| s.text == "r1").unwrap().data.retain(|d| d.label != "Routing table");
    let nb = Net::build(&bare, Some(0));
    let e = routed_path(&nb, &bare, nb.find_by_name("pc1").unwrap(), nb.find_by_name("pc2").unwrap(), &HashSet::new()).unwrap_err();
    assert!(e.contains("No device on the drawing has a Routing table"), "{e}");
    let e2 = routed_path(&net, &doc, net.find_by_name("pc1").unwrap(), net.find_by_name("sw1").unwrap(), &HashSet::new()).unwrap_err();
    assert!(e2.contains("both need an IP address"), "{e2}");
    // A table that sends the packet somewhere with no table says where it stops.
    let mut away = doc.clone();
    {
        let r1 = away.pages[0].shapes.iter_mut().find(|s| s.text == "r1").unwrap();
        r1.data.iter_mut().find(|d| d.label == "IP address").unwrap().value = "10.1.0.1/24".into();
        r1.data.iter_mut().find(|d| d.label == "Routing table").unwrap().value = "C 10.1.0.0/24 connected Gi0/0\nS 10.2.0.0/24 via 10.9.9.9".into();
    }
    let na = Net::build(&away, Some(0));
    let e3 = routed_path(&na, &away, na.find_by_name("pc1").unwrap(), na.find_by_name("pc2").unwrap(), &HashSet::new()).unwrap_err();
    assert!(e3.contains("10.9.9.9") && e3.contains("r1"), "{e3}");
    // In the window: the logic is offered, the trace runs and a failure says where.
    let mut h = crate::tests::ui::Harness::new();
    h.app.doc = doc;
    h.app.page = 0;
    h.app.netcheck.all_pages = false;
    h.app.net_logic = Logic::Routed;
    let id = |h: &crate::tests::ui::Harness, n: &str| h.app.doc.pages[0].shapes.iter().find(|s| s.text == n).unwrap().id;
    let (a, b) = (id(&h, "pc1"), id(&h, "pc2"));
    h.app.run_trace_between(Spot { page: 0, shape: a }, Spot { page: 0, shape: b });
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.netcheck.trace.as_ref().is_some_and(|t| t.how.starts_with("Routed")));
    h.app.doc = away;
    h.app.run_trace_between(Spot { page: 0, shape: a }, Spot { page: 0, shape: b });
    assert!(h.app.netcheck.trace.is_none() && h.app.netcheck.note.contains("10.9.9.9"), "{}", h.app.netcheck.note);
}

#[test]
fn the_reachability_test_uses_the_routing_tables_on_the_drawing_and_prefers_them_to_pasted_configs() {
    let doc = routed_drawing();
    let mut devs = crate::reachability::read("");
    crate::reachability::merge_drawing(&mut devs, &doc);
    assert_eq!(devs.len(), 1, "only r1 has a table");
    let lines = crate::reachability::check(&devs, "10.1.0.10".parse().unwrap(), "10.2.0.20".parse().unwrap());
    assert!(lines.iter().any(|l| l.contains("reaches")), "{lines:?}");
    // Learned routes in the table count: a route by OSPF is a route, and one missing is a definite no.
    let mut doc2 = doc.clone();
    {
        let r1 = doc2.pages[0].shapes.iter_mut().find(|s| s.text == "r1").unwrap();
        r1.data.iter_mut().find(|d| d.label == "IP address").unwrap().value = "10.1.0.1/24".into();
        r1.data.iter_mut().find(|d| d.label == "Routing table").unwrap().value = "C 10.1.0.0/24 connected Gi0/0\nO 10.3.0.0/24 via 10.1.0.99".into();
    }
    let mut d2 = Vec::new();
    crate::reachability::merge_drawing(&mut d2, &doc2);
    assert!(d2[0].routes.iter().any(|r| r.len == 24 && r.next_hop.is_some()) && !d2[0].dynamic);
    let none = crate::reachability::check(&d2, "10.1.0.10".parse().unwrap(), "10.2.0.20".parse().unwrap());
    assert!(none.iter().any(|l| l.contains("NO ROUTE")), "{none:?}");
    // A pasted config for the same device is replaced by its table.
    let mut both = crate::reachability::read("hostname r1\ninterface Gi0/0\n ip address 10.1.0.1 255.255.255.0\nip route 10.7.0.0 255.255.255.0 10.1.0.5\n");
    assert!(!both[0].routes.is_empty());
    crate::reachability::merge_drawing(&mut both, &doc);
    assert_eq!(both.len(), 1);
    assert!(both[0].routes.is_empty(), "the table has only connected routes, so the pasted static route is gone");
}

#[test]
fn a_switchs_port_count_comes_from_its_access_ports_data_or_its_model_and_uplink_load_can_count_them() {
    let shape = |fields: &[(&str, &str)]| {
        let mut s = Shape::new(1, ShapeKind::Switch, pos2(0.0, 0.0));
        for (l, v) in fields {
            s.data.push(DataField { label: (*l).into(), value: (*v).into() });
        }
        s
    };
    assert_eq!(access_ports(&shape(&[("Access ports", "48x1G")])), Some((48, 1000.0)));
    assert_eq!(access_ports(&shape(&[("Access ports", "24 x 10G")])), Some((24, 10_000.0)));
    assert_eq!(access_ports(&shape(&[("Access ports", "12")])), Some((12, 1000.0)));
    assert_eq!(access_ports(&shape(&[("Model", "C9300-48P")])), Some((48, 1000.0)));
    assert_eq!(access_ports(&shape(&[("Model", "WS-C3850-24P")])), Some((24, 1000.0)));
    assert_eq!(access_ports(&shape(&[("Model", "C2960X-24")])), Some((24, 1000.0)));
    assert_eq!(access_ports(&shape(&[("Model", "ISR4331")])), None);
    assert_eq!(access_ports(&shape(&[("Model", "N9K-C93180YC")])), None);
    assert_eq!(access_ports(&shape(&[("Access ports", "banana")])), None);
    assert_eq!(access_ports(&shape(&[("Access ports", "99999x1G")])), None);
    // core -(1 x 10G)- acc, with one 1G host drawn below acc; acc has 48 ports: 1 drawn + 47 undrawn = 48G below 10G.
    let doc = doc_of(vec![page(&["core", "acc", "h1"], &[("core", "", "acc", "", "10G"), ("acc", "", "h1", "", "1G")])]);
    let net = Net::build(&doc, Some(0));
    let root = net.find_by_name("core").unwrap();
    assert!(oversubscription(&net, root, 4.0, 0).0.is_empty(), "drawn links only: 1G over 10G");
    let acc = net.find_by_name("acc").unwrap();
    let ports: HashMap<usize, (u32, f64)> = HashMap::from([(acc, (48, 1000.0))]);
    let (found, _, _) = oversubscription_with(&net, root, 4.0, 0, &ports);
    assert_eq!(found.len(), 1);
    assert!(found[0].text.contains("48 links below") && found[0].text.contains(":1"), "{}", found[0].text);
    // The window's switch turns it on from the model.
    let mut h = crate::tests::ui::Harness::new();
    let mut d2 = doc.clone();
    d2.pages[0].shapes.iter_mut().find(|s| s.text == "acc").unwrap().data.push(DataField { label: "Model".into(), value: "C9300-48P".into() });
    h.app.doc = d2;
    h.app.page = 0;
    h.app.netcheck.all_pages = false;
    h.app.net_count_ports = true;
    h.app.run_oversub(Some("core".into()));
    assert_eq!(h.app.netcheck.findings.len(), 1, "{}", h.app.netcheck.note);
    assert!(h.app.netcheck.note.contains("undrawn access ports are counted"));
    h.app.net_count_ports = false;
    h.app.run_oversub(Some("core".into()));
    assert!(h.app.netcheck.findings.is_empty());
}

#[test]
fn spanning_tree_blocks_one_link_of_a_ring_and_the_path_goes_the_long_way_round() {
    use super::*;
    assert!(stp_cost(Some(10_000.0)) < stp_cost(Some(1_000.0)) && stp_cost(Some(1_000.0)) < stp_cost(Some(100.0)));
    assert_eq!(stp_cost(None), stp_cost(Some(1_000.0)));
    let doc = doc_of(vec![page(&["core", "s1", "s2", "s3"], &[("core", "", "s1", "", ""), ("s1", "", "s2", "", ""), ("s2", "", "s3", "", ""), ("s3", "", "core", "", "")])]);
    let net = Net::build(&doc, Some(0));
    let (s2, s3) = (net.find_by_name("s2").unwrap(), net.find_by_name("s3").unwrap());
    let shortest = trace_path_with(&net, &doc, s2, s3, false, Logic::Shortest).unwrap();
    assert_eq!(shortest.hops.len(), 1);
    let tree = trace_path_with(&net, &doc, s2, s3, false, Logic::SpanningTree).unwrap();
    assert_eq!(tree.hops.len(), 3, "s2 to s1 to core to s3: {:?}", tree.hops);
    assert_eq!(tree.blocked.len(), 1, "one link of a ring is blocked");
    assert!(tree.how.contains("root bridge core (guessed)"), "{}", tree.how);
    assert!(!tree.alternates.is_empty(), "the blocked link is the way round if the tree fails");
    // A device with a lower STP priority takes over as root.
    let mut doc2 = doc.clone();
    doc2.pages[0].shapes.iter_mut().find(|s| s.text == "s3").unwrap().data.push(DataField { label: "STP priority".into(), value: "4096".into() });
    let net2 = Net::build(&doc2, Some(0));
    let t2 = trace_path_with(&net2, &doc2, net2.find_by_name("s1").unwrap(), net2.find_by_name("s2").unwrap(), false, Logic::SpanningTree).unwrap();
    assert!(t2.how.contains("root bridge s3") && !t2.how.contains("guessed"), "{}", t2.how);
    // Devices that are not joined have no path either way.
    let apart = doc_of(vec![page(&["a", "b", "c", "d"], &[("a", "", "b", "", ""), ("c", "", "d", "", "")])]);
    let n3 = Net::build(&apart, Some(0));
    assert!(trace_path_with(&n3, &apart, n3.find_by_name("a").unwrap(), n3.find_by_name("c").unwrap(), false, Logic::SpanningTree).is_none());
}

#[test]
fn the_window_actions_work_across_pages_and_switch_pages_on_a_click() {
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    let p1 = page(&["core", "dist1"], &[("core", "", "dist1", "", "")]);
    let p2 = page(&["dist1", "acc1"], &[("dist1", "", "acc1", "", "")]);
    app.doc = doc_of(vec![p1, p2]);
    app.page = 1;
    app.find_weak_points();
    assert!(app.netcheck.open && app.netcheck.findings.iter().any(|f| f.text.contains("If dist1 fails")), "{:?}", app.netcheck.findings);
    // acc1 (on page 2) to core (page 1: not on this page, so trace from the selected shapes of the page on screen needs both): select acc1 and dist1.
    app.selection = vec![Sel::Shape(1)];
    app.trace_selected_path();
    assert!(matches!(app.net_pick, Some(Pick::TraceSecond(_))), "one device selected: it waits for the second click");
    app.net_pick = None;
    let acc1 = app.doc.pages[1].shapes.iter().find(|s| s.text == "acc1").unwrap().id;
    let dist1 = app.doc.pages[1].shapes.iter().find(|s| s.text == "dist1").unwrap().id;
    app.selection = vec![Sel::Shape(acc1), Sel::Shape(dist1)];
    app.trace_selected_path();
    assert_eq!(app.netcheck.trace.as_ref().map(|t| t.hops.len()), Some(1));
    // Failure test of dist1 with the root left to be guessed (core).
    app.selection = vec![Sel::Shape(dist1)];
    app.failure_test_selected();
    assert!(app.netcheck.findings.iter().any(|f| f.text.contains("acc1 loses its way to core")), "{:?}", app.netcheck.findings);
    // Switching to this page only drops the other page's devices, and re-running keeps the same question.
    app.netcheck.all_pages = false;
    app.rerun_netcheck();
    assert!(matches!(app.netcheck.last, Some(Action::Fail { .. })));
    assert!(app.status.contains("Failure test") || app.status.contains("no connections"), "{}", app.status);
}
