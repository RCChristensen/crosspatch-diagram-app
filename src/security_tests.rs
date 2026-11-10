//! Tests for the security remediation, all on synthetic data (made-up names, addresses and marker words; nothing real).

use crate::app::App;
use crate::model::*;
use crate::topology::{Include, build_page_opts, parse_config};
use eframe::egui;
use eframe::egui::pos2;
use std::path::PathBuf;

/// A made-up config with marker words: secrets that must never be kept, and a description, an address, a VLAN name and a
/// port description that are kept only if the person leaves them in.
const CONFIG: &str = "hostname core-sw1
enable secret 5 $1$SECRETMARKER$abcdef
username admin privilege 15 password 7 PASSWORDMARKER
snmp-server community COMMUNITYMARKER RO
tacacs-server key KEYMARKER
vlan 10
 name USERS-VLANNAME
vlan 20
 name VOICE-VLANNAME
interface GigabitEthernet1/0/1
 description to dist-sw2 Gi1/0/1 DESCMARKER
 switchport mode trunk
 switchport trunk allowed vlan 10,20
 switchport trunk native vlan 10
interface Vlan10
 ip address 10.9.8.7 255.255.255.0
hostname dist-sw2
interface GigabitEthernet1/0/1
 description to core-sw1 Gi1/0/1 FARDESCMARKER
 switchport mode trunk
 switchport trunk allowed vlan 10
interface GigabitEthernet1/0/5
 description server-farm PORTDESCMARKER
 switchport mode access
 switchport access vlan 10
interface Vlan10
 ip address 10.9.8.8 255.255.255.0
";

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ds_sec_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn drawn(include: Include) -> Document {
    let topo = parse_config(CONFIG, "");
    let mut doc = Document::blank();
    build_page_opts(&mut doc, 0, &topo, Routing::RightAngle, &[], include);
    doc
}

fn json(doc: &Document) -> String {
    serde_json::to_string(doc).unwrap()
}

#[test]
fn secrets_in_a_pasted_config_never_reach_the_drawing_a_saved_file_a_recovery_copy_or_history() {
    let doc = drawn(Include::default());
    let all = json(&doc);
    for secret in ["SECRETMARKER", "PASSWORDMARKER", "COMMUNITYMARKER", "KEYMARKER"] {
        assert!(!all.contains(secret), "{secret} reached the drawing");
    }
    // What was left in is there (so the test would notice a parser that read nothing).
    for kept in ["USERS-VLANNAME", "10.9.8.7", "DESCMARKER", "PORTDESCMARKER"] {
        assert!(all.contains(kept), "{kept} should be in the drawing when everything is included");
    }
    // A saved Visio file, read back.
    let path = std::env::temp_dir().join(format!("ds_sec_{}.vsdx", std::process::id()));
    crate::vsdx_write::write(&doc, &path).unwrap();
    let back = json(&crate::vsdx_read::read(&path).unwrap().doc);
    assert!(!back.contains("PASSWORDMARKER") && !back.contains("SECRETMARKER") && !back.contains("COMMUNITYMARKER") && !back.contains("KEYMARKER"));
    let _ = std::fs::remove_file(&path);
    // A draw.io export and its check.
    let out = std::env::temp_dir().join(format!("ds_sec_{}.drawio", std::process::id()));
    crate::drawio_write::write(&doc, &out).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).to_string();
    assert!(!text.contains("PASSWORDMARKER") && !text.contains("SECRETMARKER") && !text.contains("COMMUNITYMARKER") && !text.contains("KEYMARKER"));
    let _ = std::fs::remove_file(&out);
    // A recovery copy and a saved version.
    let dir = temp("secrets");
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    app.doc = doc.clone();
    app.dirty = true;
    app.recov.dir = Some(dir.join("Recovery"));
    app.recov.session = "s".into();
    app.autosave_now();
    for e in std::fs::read_dir(dir.join("Recovery")).unwrap().flatten() {
        let t = String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()).to_string();
        assert!(!t.contains("PASSWORDMARKER") && !t.contains("KEYMARKER") && t.contains("core-sw1"));
    }
    let file = dir.join("d.vsdx");
    let v = crate::history::snapshot(&dir.join("History"), &file, &doc, "").unwrap().unwrap();
    assert!(!json(&crate::history::load(&v).unwrap()).contains("PASSWORDMARKER"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every piece of shape and connector data in a drawing, as text.
fn stored_data(doc: &Document) -> String {
    let mut out = String::new();
    for p in &doc.pages {
        for s in &p.shapes {
            for d in &s.data {
                out += &format!("S|{}|{}\n", d.label, d.value);
            }
        }
        for c in &p.connectors {
            for d in &c.data {
                out += &format!("C|{}|{}\n", d.label, d.value);
            }
            out += &format!("L|{}|{}\n", c.start_label, c.end_label);
        }
    }
    out
}

#[test]
fn each_include_choice_removes_the_data_it_names_from_shapes_and_links_not_just_from_the_screen() {
    let full = stored_data(&drawn(Include::default()));
    assert!(full.contains("10.9.8.7") && full.contains("USERS-VLANNAME") && full.contains("DESCMARKER") && full.contains("Gi1/0/1"));
    // IP addresses and subnets off: no address and no Subnet field anywhere, on shapes or on links.
    let no_ips = stored_data(&drawn(Include { ips: false, ..Include::default() }));
    assert!(!no_ips.contains("10.9.8.") && !no_ips.contains("|Subnet|") && !no_ips.contains("|IP address|"), "{no_ips}");
    assert!(no_ips.contains("USERS-VLANNAME") && no_ips.contains("DESCMARKER"), "the other choices are unaffected");
    // Interface descriptions off: not on a shape's port fields, not on a link.
    let no_desc = stored_data(&drawn(Include { descriptions: false, ..Include::default() }));
    assert!(!no_desc.contains("DESCMARKER") && !no_desc.contains("|Description|") && !no_desc.contains("|Far description|") && !no_desc.contains("|Port Gi"), "{no_desc}");
    assert!(no_desc.contains("10.9.8.7") && no_desc.contains("USERS-VLANNAME"));
    // VLANs off: no VLAN numbers, names, allowed/native/access lists, and none inside port fields.
    let no_vlans = stored_data(&drawn(Include { vlans: false, ..Include::default() }));
    for gone in ["USERS-VLANNAME", "VOICE-VLANNAME", "|VLANs|", "|VLANs defined|", "|VLAN names|", "|Allowed VLANs|", "|Native VLAN|", "|Access VLAN|", "access VLAN"] {
        assert!(!no_vlans.contains(gone), "{gone} should be gone: {no_vlans}");
    }
    assert!(no_vlans.contains("DESCMARKER") && no_vlans.contains("10.9.8.7"));
    // Port names off: no port label on any line.
    let no_ports = stored_data(&drawn(Include { ports: false, ..Include::default() }));
    assert!(!no_ports.lines().any(|l| l.starts_with("L|") && l.contains("Gi1/0/1")), "{no_ports}");
    // And the drawing still draws its devices and links with everything left out.
    let bare = drawn(Include { ips: false, ports: false, descriptions: false, vlans: false, stack: false });
    assert_eq!(bare.pages.last().unwrap().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Hostname")).count(), 2);
    assert_eq!(bare.pages.last().unwrap().connectors.len(), 1);
    // What survives a save and reopen is what was kept, not what was left out.
    let path = std::env::temp_dir().join(format!("ds_sec_inc_{}.vsdx", std::process::id()));
    crate::vsdx_write::write(&bare, &path).unwrap();
    let back = stored_data(&crate::vsdx_read::read(&path).unwrap().doc);
    assert!(!back.contains("DESCMARKER") && !back.contains("10.9.8.") && !back.contains("VLANNAME"), "{back}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn closing_a_builder_window_wipes_the_paste_the_cache_and_the_text_boxes_memory() {
    let mut h = crate::ui_tests::Harness::new();
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = CONFIG.to_string();
    h.app.net.cfg.extra_text = "core-sw1#show cdp neighbors\nNEIGHBORMARKER".to_string();
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.cfg.read_cache.is_some());
    // Closing the window empties everything it held.
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    let c = &h.app.net.cfg;
    assert!(c.text.is_empty() && c.extra_text.is_empty() && c.read_cache.is_none() && c.local.is_empty());
    // The text box's own memory (its undo history keeps earlier versions of the text) is reset too.
    for id in [egui::Id::unique(("topo-paste", true)), egui::Id::unique(("topo-paste-extra", true))] {
        let state = egui::text_edit::TextEditState::load(&h.ctx, id);
        assert!(state.is_none_or(|s| s.cursor.char_range().is_none()), "the text box still remembers an edit");
    }
    // Drawing from a paste clears it the same way.
    let mut h = crate::ui_tests::Harness::new();
    h.app.net.cfg.open = true;
    h.app.net.cfg.text = CONFIG.to_string();
    for _ in 0..3 {
        h.frame();
    }
    let topo = parse_config(&h.app.net.cfg.text, "");
    build_page_opts(&mut h.app.doc, 0, &topo, Routing::RightAngle, &[], Include::default());
    h.app.net.cfg.open = false;
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.app.net.cfg.text.is_empty());
    // After Undo the drawing may come back, but the raw paste never does.
    h.app.do_undo();
    assert!(!json(&h.app.doc).contains("PASSWORDMARKER") && h.app.net.cfg.text.is_empty());
}

#[test]
fn links_are_checked_when_loaded_confirmed_before_a_launch_and_never_exported_when_invalid() {
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    app.doc = Document::blank();
    let mk = |app: &mut App, url: &str, x: f32| {
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 100.0));
        s.link_url = Some(url.to_string());
        app.cur_mut().shapes.push(s);
        id
    };
    let good = mk(&mut app, "ssh://admin@core-sw1", 100.0);
    let creds = mk(&mut app, "ssh://admin:hunter2@core-sw1", 200.0);
    let dash = mk(&mut app, "ssh://-oProxyCommand=id", 300.0);
    let telnet = mk(&mut app, "telnet://core-sw1", 400.0);
    let empty_host = mk(&mut app, "https://", 500.0);
    // 1. A file with these links: the bad ones are removed on load (here from a saved native document).
    let path = std::env::temp_dir().join(format!("ds_sec_links_{}.diagram", std::process::id()));
    std::fs::write(&path, serde_json::to_string(&app.doc).unwrap()).unwrap();
    let mut loaded = App::with_ctx(&egui::Context::default(), None, vec![], false);
    loaded.open_path(path.clone());
    let urls: Vec<Option<String>> = loaded.cur().shapes.iter().map(|s| s.link_url.clone()).collect();
    assert_eq!(urls.iter().filter(|u| u.is_some()).count(), 1, "{urls:?}");
    assert!(loaded.status.contains("4 links"), "{}", loaded.status);
    assert!(!loaded.status.contains("hunter2"), "a credential is never echoed");
    let _ = std::fs::remove_file(&path);
    // 2. Imported (not typed this session): the destination is shown and nothing opens until the person agrees.
    assert!(loaded.open_link_of(loaded.cur().shapes.iter().find(|s| s.link_url.is_some()).unwrap().id));
    assert_eq!(loaded.link_confirm.as_ref().map(|c| c.url.as_str()), Some("ssh://admin@core-sw1"));
    assert!(loaded.launched_links.is_empty(), "nothing opened without a yes");
    // 3. A bad link on a live drawing never reaches the opener, and nothing credential-bearing is echoed.
    for id in [creds, dash, telnet, empty_host] {
        app.link_confirm = None;
        assert!(!app.open_link_of(id));
        assert!(app.link_confirm.is_none() && app.launched_links.is_empty(), "{:?}", app.launched_links);
        assert!(!app.status.contains("hunter2"));
    }
    // 4. Typed in this session: it opens without asking, as one argument.
    app.set_link_url(good, Some("ssh://admin@core-sw1".into()));
    assert!(app.open_link_of(good));
    assert_eq!(app.launched_links, vec!["ssh://admin@core-sw1"]);
    // 5. Exports leave invalid links out (a file with one in it still saves, without it).
    let vsdx = std::env::temp_dir().join(format!("ds_sec_links_{}.vsdx", std::process::id()));
    crate::vsdx_write::write(&app.doc, &vsdx).unwrap();
    let back = crate::vsdx_read::read(&vsdx).unwrap().doc;
    let links: Vec<&str> = back.pages[0].shapes.iter().filter_map(|s| s.link_url.as_deref()).collect();
    assert_eq!(links, vec!["ssh://admin@core-sw1"], "{links:?}");
    let _ = std::fs::remove_file(&vsdx);
    let out = std::env::temp_dir().join(format!("ds_sec_links_{}.drawio", std::process::id()));
    crate::drawio_write::write(&app.doc, &out).unwrap();
    let text = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).to_string();
    assert!(!text.contains("hunter2") && !text.contains("oProxyCommand") && !text.contains("telnet://"));
    let _ = std::fs::remove_file(&out);
    // 6. A link that came inside a Visio file is checked too.
    let mut evil = Document::blank();
    let id = evil.alloc_id();
    let mut s = Shape::new(id, ShapeKind::Switch, pos2(100.0, 100.0));
    s.link_url = Some("ssh://admin:hunter2@host".into());
    evil.pages[0].shapes.push(s);
    let raw = std::env::temp_dir().join(format!("ds_sec_evil_{}.vsdx", std::process::id()));
    crate::vsdx_write::write(&evil, &raw).unwrap();
    assert!(crate::vsdx_read::read(&raw).unwrap().doc.pages[0].shapes[0].link_url.is_none());
    let _ = std::fs::remove_file(&raw);
}

fn zip_of(parts: &[(&str, usize)]) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, len) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        z.write_all(&vec![b'a'; *len]).unwrap();
    }
    z.finish().unwrap().into_inner()
}

#[test]
fn archives_are_held_to_input_part_count_and_total_budgets_and_refused_whole() {
    use crate::limits::{ArchiveLimits, read_zip_parts};
    let all = |_: &str| Some(String::new());
    let lim = ArchiveLimits { input_bytes: 10_000, part_bytes: 300, total_bytes: 500, parts: 4 };
    let ok = zip_of(&[("a.xml", 200), ("b.xml", 200)]);
    assert_eq!(read_zip_parts(&ok, lim, all).unwrap().len(), 2);
    // Total: three parts of 200 bytes pass the part limit but cross the 500-byte total, so nothing is returned.
    let over_total = zip_of(&[("a.xml", 200), ("b.xml", 200), ("c.xml", 200)]);
    assert!(read_zip_parts(&over_total, lim, all).unwrap_err().contains("unpacks to more"));
    // One part over its limit.
    assert!(read_zip_parts(&zip_of(&[("big.xml", 301)]), lim, all).is_err());
    // Too many parts.
    assert!(read_zip_parts(&zip_of(&[("1", 1), ("2", 1), ("3", 1), ("4", 1), ("5", 1)]), lim, all).unwrap_err().contains("parts"));
    // Too large on disk.
    assert!(read_zip_parts(&ok, ArchiveLimits { input_bytes: 10, ..lim }, all).unwrap_err().contains("larger than"));
    // Not a zip.
    assert!(read_zip_parts(b"not a zip", lim, all).is_err());
    // The same budgets guard a Visio drawing and a stencil ZIP.
    let vsdx = zip_of(&[("visio/pages/page1.xml", 200), ("visio/pages/page2.xml", 200), ("visio/pages/page3.xml", 200)]);
    assert!(crate::vsdx_read::load_parts_for_tests(&vsdx, lim).is_err());
    let stencils = zip_of(&[("one.svg", 200), ("two.svg", 200), ("three.svg", 200)]);
    assert!(crate::stencils::unzip_for_tests("pack", &stencils, lim).is_err(), "a stencil ZIP over budget imports nothing");
    assert_eq!(crate::stencils::unzip_for_tests("pack", &zip_of(&[("one.svg", 200), ("notes.txt", 200)]), lim).unwrap().len(), 1, "unwanted parts aren't read or counted");
    // The real limits are far above real files.
    let real = ArchiveLimits::default();
    assert!(real.total_bytes >= 512 * 1024 * 1024 && real.parts >= 5000 && real.part_bytes >= 100 * 1024 * 1024);
}

#[test]
fn an_svg_that_points_at_a_file_is_refused_and_its_bytes_never_enter_a_stencil() {
    let dir = temp("svg");
    std::fs::create_dir_all(&dir).unwrap();
    // A canary picture on disk, and an SVG that points at it by path.
    let canary = dir.join("canary.png");
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([250, 10, 20, 255]));
    img.save(&canary).unwrap();
    let evil = dir.join("evil.svg");
    std::fs::write(&evil, format!("<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='20' height='20'><image xlink:href='{}' width='20' height='20'/></svg>", canary.display())).unwrap();
    let (stencils, report) = crate::stencils::import(&[evil.clone()]);
    assert!(stencils.is_empty(), "{report}");
    assert!(report.contains("outside itself"), "{report}");
    // Other ways of pointing outside: a relative path, a web address, `href` without the namespace.
    for href in ["canary.png", "https://example.com/x.png", "file:///etc/hosts"] {
        assert!(crate::stencils::svg_outside_reference(format!("<svg><image href=\"{href}\"/></svg>").as_bytes()).is_some(), "{href}");
    }
    // Even if one got past the check, rendering won't load it.
    let tree = resvg::usvg::Tree::from_data(std::fs::read_to_string(&evil).unwrap().as_bytes(), &crate::export::svg_options()).unwrap();
    assert!(tree.root().children().iter().all(|n| !matches!(n, resvg::usvg::Node::Image(_))), "the file was not loaded");
    // A normal SVG, and one with an inline picture, still import.
    let plain = dir.join("plain.svg");
    std::fs::write(&plain, "<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20' fill='blue'/></svg>").unwrap();
    assert_eq!(crate::stencils::import(&[plain]).0.len(), 1);
    let b64 = {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(std::fs::read(&canary).unwrap())
    };
    let inline = dir.join("inline.svg");
    std::fs::write(&inline, format!("<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><image href='data:image/png;base64,{b64}' width='20' height='20'/><rect width='5' height='5' fill='#112233'/></svg>")).unwrap();
    assert!(crate::stencils::svg_outside_reference(&std::fs::read(&inline).unwrap()).is_none());
    assert_eq!(crate::stencils::import(&[inline]).0.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn version_history_is_off_by_default_bounded_when_on_pruned_at_startup_and_kept_private() {
    use crate::privacy::{HISTORY_KEEP_COUNT, HISTORY_KEEP_DAYS};
    use std::os::unix::fs::PermissionsExt;
    let dir = temp("history");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("d.vsdx");
    // Off by default: a save keeps no copy.
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    app.doc = drawn(Include::default());
    app.history_root = dir.join("History");
    assert!(!app.privacy.keep_history);
    app.file = Some(file.clone());
    app.save(false);
    assert!(crate::history::list(&app.history_root, &file).is_empty(), "no automatic copy while Version History is off");
    // On: a copy per changed save, never more than the limit, owner-only.
    app.privacy.keep_history = true;
    for i in 0..(HISTORY_KEEP_COUNT + 6) {
        let id = app.doc.alloc_id();
        app.cur_mut().shapes.push(Shape::new(id, ShapeKind::Router, pos2(10.0 + i as f32, 10.0)));
        app.dirty = true;
        app.save(false);
    }
    let versions = crate::history::list(&app.history_root, &file);
    assert_eq!(versions.len(), HISTORY_KEEP_COUNT);
    let folder = std::fs::read_dir(&app.history_root).unwrap().flatten().next().unwrap().path();
    assert_eq!(std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
    for e in std::fs::read_dir(&folder).unwrap().flatten() {
        assert_eq!(std::fs::metadata(e.path()).unwrap().permissions().mode() & 0o777, 0o600, "{:?}", e.path());
    }
    // A saved-by-hand version still works while automatic history is off.
    app.privacy.keep_history = false;
    app.save_version("by hand");
    assert!(crate::history::list(&app.history_root, &file).iter().any(|v| v.note == "by hand"));
    // Old copies go at start-up: versions older than the age limit are removed, and a folder left empty goes too.
    let old_ms = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64) - (HISTORY_KEEP_DAYS + 5) * 24 * 3600 * 1000;
    let stale = app.history_root.join("old-drawing-0000abcd");
    crate::privacy::create_private_dir(&stale).unwrap();
    for i in 0..3u64 {
        std::fs::write(stale.join(format!("v-{}.z", old_ms + i)), b"x").unwrap();
        std::fs::write(stale.join(format!("v-{}.meta", old_ms + i)), "{\"saved\":\"2020-01-01 00:00\",\"note\":\"\",\"pages\":1,\"shapes\":1,\"hash\":1}").unwrap();
    }
    let removed = crate::history::prune_all(&app.history_root);
    assert_eq!(removed, 3, "the three out-of-date versions");
    assert!(!stale.exists(), "and the folder they left empty");
    assert!(folder.exists(), "recent versions stay");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_successful_save_removes_the_drawings_recovery_copy_at_once_and_a_restored_version_has_its_links_checked() {
    let dir = temp("savegone");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
    app.doc = drawn(Include::default());
    app.dirty = true;
    app.recov.dir = Some(dir.join("Recovery"));
    app.recov.session = "s".into();
    app.autosave_now();
    assert_eq!(std::fs::read_dir(dir.join("Recovery")).unwrap().count(), 1, "unsaved work is kept safe");
    app.file = Some(dir.join("d.vsdx"));
    app.save(false);
    assert!(!app.dirty);
    assert_eq!(std::fs::read_dir(dir.join("Recovery")).unwrap().count(), 0, "saved: the recovery copy goes straight away, not at the next tick");
    // A saved version with a bad link in it comes back without the link.
    let mut bad = Document::blank();
    let id = bad.alloc_id();
    let mut shape = Shape::new(id, ShapeKind::Switch, pos2(100.0, 100.0));
    shape.link_url = Some("ssh://-oProxyCommand=id".into());
    bad.pages[0].shapes.push(shape);
    let v = crate::history::snapshot(&dir.join("History"), &dir.join("bad.vsdx"), &bad, "x").unwrap().unwrap();
    assert!(crate::history::load(&v).unwrap().pages[0].shapes[0].link_url.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_approved_stencil_inputs_are_pinned_by_hash_and_the_list_matches_the_folder() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let pinned = std::fs::read_to_string(root.join("installer/bundled-stencils.sha256")).unwrap();
    let mut listed: Vec<&str> = pinned.lines().filter_map(|l| l.split_once("  ").map(|x| x.1)).collect();
    listed.sort();
    assert!(!listed.is_empty() && pinned.lines().all(|l| l.split_once("  ").is_some_and(|(h, _)| h.len() == 64)));
    // (The stencil files themselves are not part of a source copy; when they are here, the list must match them.)
    let dir = root.join("bundled-stencils");
    if dir.is_dir() {
        let mut found: Vec<String> = Vec::new();
        fn walk(d: &std::path::Path, base: &std::path::Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, base, out);
                } else if e.file_name() != ".DS_Store" {
                    out.push(format!("./{}", p.strip_prefix(base).unwrap().display()));
                }
            }
        }
        walk(&dir, &dir, &mut found);
        found.sort();
        assert_eq!(found, listed.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "installer/bundled-stencils.sha256 must list exactly the files in bundled-stencils/");
    }
}
