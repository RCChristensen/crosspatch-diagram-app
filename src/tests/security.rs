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
    let mut h = crate::tests::ui::Harness::new();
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
    let mut h = crate::tests::ui::Harness::new();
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
    let (stencils, report) = crate::stencils::import(std::slice::from_ref(&evil));
    assert!(stencils.is_empty(), "{report}");
    assert!(report.contains("outside itself"), "{report}");
    // Other ways of pointing outside: a relative path, a web address, `href` without the namespace.
    for href in ["canary.png", "https://example.com/x.png", "file:///etc/hosts"] {
        assert!(crate::stencils::svg_outside_reference(format!("<svg><image href=\"{href}\"/></svg>").as_bytes()).is_some(), "{href}");
    }
    // Even if one got past the check, rendering won't load it.
    let tree = resvg::usvg::Tree::from_data(std::fs::read_to_string(&evil).unwrap().as_bytes(), &crate::export::svg_options(), &crate::export::svg_resolvers()).unwrap();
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

/// The SVG library's own default WOULD load a picture from a path (checked here, so the test cannot pass by accident); the program's settings never do, by
/// absolute path, relative path (even with a folder given), or through an SVG embedded in an SVG.
#[test]
fn the_svg_library_is_set_so_that_no_outside_file_is_ever_loaded() {
    use resvg::usvg::{Node, Options, Resolvers, Tree};
    fn has_image(n: &resvg::usvg::Group) -> bool {
        n.children().iter().any(|c| match c {
            Node::Image(_) => true,
            Node::Group(g) => has_image(g),
            _ => false,
        })
    }
    let dir = temp("svg_lock");
    std::fs::create_dir_all(&dir).unwrap();
    let canary = dir.join("canary.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([250, 10, 20, 255])).save(&canary).unwrap();
    let svg_abs = format!("<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='20' height='20'><image xlink:href='{}' width='20' height='20'/></svg>", canary.display());
    let svg_rel = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='20' height='20'><image xlink:href='canary.png' width='20' height='20'/></svg>";
    // Control: the library's default settings do load the file.
    let loose = Options { resources_dir: Some(dir.clone()), ..Options::default() };
    assert!(has_image(Tree::from_str(&svg_abs, &loose, &Resolvers::default()).unwrap().root()), "the control did not load the file, so this test proves nothing");
    assert!(has_image(Tree::from_str(svg_rel, &loose, &Resolvers::default()).unwrap().root()), "the control (relative path) did not load the file");
    // The program's settings never do, even with the folder given.
    let tight = Options { resources_dir: Some(dir.clone()), ..crate::export::svg_options() };
    for (name, svg) in [("absolute", svg_abs.as_str()), ("relative", svg_rel)] {
        assert!(!has_image(Tree::from_str(svg, &tight, &crate::export::svg_resolvers()).unwrap().root()), "{name} path was loaded");
        assert!(!has_image(Tree::from_str(svg, &tight, &crate::export::svg_resolvers_with_fonts()).unwrap().root()), "{name} path was loaded (with fonts)");
    }
    // An SVG inside an SVG (a data address) is read, but its own outside pictures are not.
    let inner = svg_abs.replace('\'', "\"");
    let b64 = {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(inner.as_bytes())
    };
    let outer = format!("<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='20' height='20'><image xlink:href='data:image/svg+xml;base64,{b64}' width='20' height='20'/></svg>");
    let loose_tree = Tree::from_str(&outer, &loose, &Resolvers::default()).unwrap();
    let tight_tree = Tree::from_str(&outer, &tight, &crate::export::svg_resolvers()).unwrap();
    fn deepest_image_has_file(g: &resvg::usvg::Group) -> bool {
        g.children().iter().any(|c| match c {
            Node::Image(i) => matches!(i.kind(), resvg::usvg::ImageKind::SVG(t) if has_image(t.root())),
            Node::Group(g) => deepest_image_has_file(g),
            _ => false,
        })
    }
    // (The library already refuses outside files inside an embedded SVG, even with its default settings; the check is that this stays true.)
    assert!(!deepest_image_has_file(loose_tree.root()), "the library started loading files inside an embedded SVG");
    assert!(!deepest_image_has_file(tight_tree.root()), "a picture inside an embedded SVG was loaded from a file");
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


#[test]
fn a_bitmap_cannot_claim_a_palette_bigger_than_its_bit_depth_allows() {
    // A 1x1, 8-bit bitmap header whose colour count says 4 billion: before the cap this tried to build a 12 GB palette.
    let mut dib = vec![0u8; 40];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&1i32.to_le_bytes());
    dib[8..12].copy_from_slice(&1i32.to_le_bytes());
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&8u16.to_le_bytes());
    dib[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
    dib.extend_from_slice(&[0u8; 1100]);
    let t = std::time::Instant::now();
    let _ = crate::emf::decode_dib(&dib, 0, 40 + 256 * 4);
    let _ = crate::emf::dib_to_png(&dib);
    assert!(t.elapsed().as_secs_f32() < 2.0, "{:?}", t.elapsed());
}

#[test]
fn groups_nested_thousands_deep_are_cut_off_instead_of_overflowing_the_stack() {
    let depth = 20_000;
    let xml = format!("<Shape ID=\"1\">{}{}</Shape>", "<Shapes><Shape ID=\"2\">".repeat(depth), "</Shape></Shapes>".repeat(depth));
    // Run on a small stack, as a worker thread would have: the old code needed far more than this for 20,000 levels.
    let handle = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        let doc = roxmltree::Document::parse(&xml).expect("the parser itself copes with deep nesting");
        crate::limits::take_nesting_cut();
        let levels = crate::vsdx_read::parse_shape_for_tests(doc.root_element());
        (levels, crate::limits::take_nesting_cut())
    });
    let (levels, warned) = handle.unwrap().join().expect("no stack overflow");
    assert!(levels <= 66, "the tree was cut at {levels} levels");
    assert!(warned, "and the cut is noted so the person is told");
    // The old .vdx converter is cut off the same way.
    let vdx = format!("<VisioDocument><Pages><Page ID=\"0\"><Shapes>{}{}</Shapes></Page></Pages></VisioDocument>", "<Shape ID=\"2\"><Shapes>".repeat(depth), "</Shapes></Shape>".repeat(depth));
    let h = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        crate::limits::take_nesting_cut();
        let _ = crate::vdx::to_vsdx(vdx.as_bytes());
        crate::limits::take_nesting_cut()
    }).unwrap();
    assert!(h.join().expect("no stack overflow in the .vdx converter"), "and it notes the cut");
}

#[test]
fn a_vdx_with_entity_definitions_is_refused() {
    let bomb = "<?xml version=\"1.0\"?><!DOCTYPE VisioDocument [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\">]><VisioDocument><Pages><Page ID=\"0\" Name=\"&b;\"/></Pages></VisioDocument>";
    let err = crate::vdx::to_vsdx(bomb.as_bytes()).expect_err("refused");
    assert!(err.contains("not a Visio XML file"), "{err}");
}

#[test]
fn a_compressed_drawio_body_is_not_unpacked_past_its_limit() {
    use base64::Engine;
    let zeros = vec![0u8; 3_000_000];
    let packed = miniz_oxide::deflate::compress_to_vec(&zeros, 6);
    assert!(packed.len() < 20_000, "a tiny file...");
    let body = base64::engine::general_purpose::STANDARD.encode(&packed);
    assert!(crate::drawio::inflate_body_for_tests(&body, 1_000_000).is_err(), "...that unpacks past the limit is refused");
    assert!(crate::drawio::inflate_body_for_tests(&body, 10_000_000).is_ok(), "within the limit it is fine");
}

#[test]
fn the_old_visio_decompressor_stops_at_its_cap() {
    // Flag byte 0: eight back-references of 18 bytes each; endless copies of the zero window.
    let mut input = Vec::new();
    for _ in 0..50_000 {
        input.push(0u8);
        input.extend_from_slice(&[0x00, 0x0F].repeat(8));
    }
    let out = crate::vss_read::decompress_within(&input, 100_000);
    assert!(out.len() > 100_000 && out.len() < 100_000 + 8 * 18 + 1, "{}", out.len());
    assert_eq!(crate::vss_read::decompress_within(&[0xFF, b'h', b'i'], 100_000), b"hi");
}


#[test]
fn a_reader_that_panics_gives_an_error_message_and_opening_a_deeply_nested_file_says_what_was_left_out() {
    let r: Result<u32, String> = crate::limits::guard_parse(|| {
        let v: Vec<u32> = Vec::new();
        Ok(v[3])
    });
    let e = r.expect_err("the panic became an error");
    assert!(e.contains("the reader failed on this file") && e.contains("index out of bounds"), "{e}");
    assert_eq!(crate::limits::guard_parse(|| Ok::<_, String>(7)), Ok(7));
    assert_eq!(crate::limits::guard_parse(|| Err::<u8, _>("plain error".to_string())), Err("plain error".to_string()));
    // Through the real Open: a .vdx nested far too deeply opens with a visible note.
    let mut h = crate::tests::ui::Harness::new();
    let depth = 200;
    let vdx = format!("<VisioDocument xmlns=\"http://schemas.microsoft.com/visio/2003/core\"><Pages><Page ID=\"0\" Name=\"P\"><PageSheet/><Shapes>{}{}</Shapes></Page></Pages></VisioDocument>", "<Shape ID=\"2\"><Shapes>".repeat(depth), "</Shapes></Shape>".repeat(depth));
    let path = std::env::temp_dir().join(format!("ds_sec_deep_{}.vdx", std::process::id()));
    std::fs::write(&path, vdx).unwrap();
    h.app.open_path(path.clone());
    assert!(h.app.status.starts_with("Opened ") && h.app.status.contains("some nested groups were not loaded"), "{}", h.app.status);
    let _ = std::fs::remove_file(path);
}


// ---- non-finite numbers in file attributes (Rust's float parser accepts "NaN", "inf" and "infinity")

/// Every number the drawing's shapes, lines and pages carry is a real, finite number.
fn all_finite(doc: &Document) -> Result<(), String> {
    let ok = |name: &str, v: f32| if v.is_finite() { Ok(()) } else { Err(format!("{name} is {v}")) };
    for (pi, p) in doc.pages.iter().enumerate() {
        let size = p.size();
        ok("page width", size.x)?;
        ok("page height", size.y)?;
        for s in &p.shapes {
            for (n, v) in [("size.x", s.size.x), ("size.y", s.size.y), ("x", s.center.x), ("y", s.center.y), ("angle", s.angle), ("font size", s.style.font_size), ("line width", s.style.line_width)] {
                ok(&format!("page {pi} shape {} {n}", s.id), v)?;
            }
            for path in &s.paths {
                for q in &path.pts {
                    ok(&format!("page {pi} shape {} outline", s.id), q.x)?;
                    ok(&format!("page {pi} shape {} outline", s.id), q.y)?;
                }
            }
            for q in &s.custom_points {
                ok("custom point", q.x)?;
                ok("custom point", q.y)?;
            }
        }
        for c in &p.connectors {
            for q in &c.waypoints {
                ok(&format!("page {pi} line {} bend", c.id), q.x)?;
                ok(&format!("page {pi} line {} bend", c.id), q.y)?;
            }
            ok("line width", c.style.line_width)?;
            ok("line font size", c.style.font_size)?;
        }
    }
    Ok(())
}

#[test]
fn the_shared_number_reader_refuses_nan_and_infinity_and_keeps_real_numbers() {
    // The premise: the language's own parser lets these through.
    assert!("NaN".parse::<f32>().is_ok() && "inf".parse::<f32>().is_ok() && "infinity".parse::<f32>().is_ok());
    for bad in ["NaN", "nan", "inf", "-inf", "infinity", "-Infinity", "+inf", "", "abc", "1e999"] {
        assert_eq!(crate::limits::finite_f32(bad), None, "{bad}");
    }
    assert_eq!(crate::limits::finite_f32(" 12.5 "), Some(12.5));
    assert_eq!(crate::limits::finite_f32("-3"), Some(-3.0));
    assert_eq!(crate::limits::finite_f32("1e3"), Some(1000.0));
}

/// A .vsdx file's parts, one changed.
fn change_part(bytes: &[u8], name: &str, f: impl Fn(String) -> String) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let n = e.name().unwrap().to_string();
        let mut buf = Vec::new();
        e.read_to_end(&mut buf).unwrap();
        if n == name {
            buf = f(String::from_utf8(buf).unwrap()).into_bytes();
        }
        out.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&buf).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// Replace the value of the first `<Cell N="name" V="...">` after `after` in the text.
fn poison(xml: &str, after: &str, name: &str, value: &str) -> String {
    let start = xml.find(after).unwrap_or_else(|| panic!("no {after}"));
    let key = format!("N=\"{name}\" V=\"");
    let at = start + xml[start..].find(&key).unwrap_or_else(|| panic!("no cell {name}")) + key.len();
    let end = at + xml[at..].find('"').unwrap();
    format!("{}{}{}", &xml[..at], value, &xml[end..])
}

#[test]
fn a_vsdx_whose_cells_say_nan_or_infinity_never_puts_them_in_the_drawing() {
    let mut doc = Document::blank();
    let mut s = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
    s.text = "A".into();
    s.size = eframe::egui::vec2(120.0, 60.0);
    doc.pages[0].shapes.push(s);
    let path = std::env::temp_dir().join(format!("ds_sec_nan_{}.vsdx", std::process::id()));
    crate::vsdx_write::write(&doc, &path).unwrap();
    let good = std::fs::read(&path).unwrap();
    let before = crate::vsdx_read::read_bytes(&good).unwrap().doc;
    assert_eq!(before.pages[0].shapes.len(), 1);
    let bad = change_part(&good, "visio/pages/page1.xml", |x| {
        let mut x = poison(&x, "<Shape ", "PinX", "NaN");
        x = poison(&x, "<Shape ", "PinY", "inf");
        x = poison(&x, "<Shape ", "Width", "infinity");
        x = poison(&x, "<Shape ", "Height", "-inf");
        x = poison(&x, "<Shape ", "Angle", "NaN");
        // And a corner of its outline.
        poison(&x, "T=\"LineTo\"", "X", "inf")
    });
    let after = crate::vsdx_read::read_bytes(&bad).expect("the file still opens").doc;
    assert!(all_finite(&after).is_ok(), "{:?}", all_finite(&after));
    assert!(!after.pages.is_empty());
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_vdx_whose_numbers_say_nan_or_infinity_never_puts_them_in_the_drawing() {
    let vdx = "<VisioDocument xmlns=\"http://schemas.microsoft.com/visio/2003/core\"><Pages><Page ID=\"0\" Name=\"P\"><PageSheet><PageProps><PageWidth>inf</PageWidth><PageHeight>NaN</PageHeight></PageProps></PageSheet><Shapes>\
        <Shape ID=\"1\" Type=\"Shape\"><XForm><PinX>NaN</PinX><PinY>inf</PinY><Width>infinity</Width><Height>-inf</Height><Angle>NaN</Angle></XForm>\
        <Char IX=\"0\"><Size>NaN</Size></Char><Geom IX=\"0\"><MoveTo IX=\"1\"><X>NaN</X><Y>0</Y></MoveTo><LineTo IX=\"2\"><X>inf</X><Y>1</Y></LineTo></Geom></Shape>\
        <Shape ID=\"2\" Type=\"Shape\"><XForm><PinX>2</PinX><PinY>2</PinY><Width>1</Width><Height>1</Height></XForm><Geom IX=\"0\"><MoveTo IX=\"1\"><X>0</X><Y>0</Y></MoveTo><LineTo IX=\"2\"><X>1</X><Y>0</Y></LineTo><LineTo IX=\"3\"><X>1</X><Y>1</Y></LineTo></Geom></Shape>\
        </Shapes></Page></Pages></VisioDocument>";
    let vsdx = crate::vdx::to_vsdx(vdx.as_bytes()).expect("converts");
    let doc = crate::vsdx_read::read_bytes(&vsdx).expect("reads").doc;
    assert!(all_finite(&doc).is_ok(), "{:?}", all_finite(&doc));
    assert!(doc.pages[0].shapes.iter().any(|s| (s.center.x - 2.0 * crate::model::PX_PER_INCH).abs() < 1.0), "the ordinary shape next to it is read as usual");
}

#[test]
fn a_drawio_file_whose_attributes_say_nan_or_infinity_never_puts_them_in_the_drawing() {
    let xml = "<mxfile><diagram name=\"P\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/>\
        <mxCell id=\"a\" value=\"A\" style=\"rounded=0;fontSize=NaN;strokeWidth=inf;rotation=NaN;\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"NaN\" y=\"inf\" width=\"infinity\" height=\"-inf\" as=\"geometry\"/></mxCell>\
        <mxCell id=\"b\" value=\"B\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"200\" y=\"100\" width=\"80\" height=\"40\" as=\"geometry\"/></mxCell>\
        <mxCell id=\"e\" edge=\"1\" source=\"a\" target=\"b\" parent=\"1\" style=\"exitX=NaN;exitY=inf;entryX=inf;entryY=NaN;strokeWidth=NaN;\"><mxGeometry relative=\"1\" as=\"geometry\"><Array as=\"points\"><mxPoint x=\"NaN\" y=\"inf\"/><mxPoint x=\"150\" y=\"90\"/></Array></mxGeometry></mxCell>\
        </root></mxGraphModel></diagram></mxfile>";
    let doc = crate::drawio::read_text(xml).expect("the file opens");
    assert_eq!(doc.pages[0].shapes.len(), 2, "both shapes are kept");
    assert!(all_finite(&doc).is_ok(), "{:?}", all_finite(&doc));
    let b = doc.pages[0].shapes.iter().find(|s| s.text == "B").unwrap();
    assert!((b.size.x - 80.0).abs() < 0.01, "an ordinary shape is read as usual");
}


// ---- huge but finite numbers: 1e38 is a real number to the parser but becomes infinity once it is turned into page pixels

#[test]
fn the_magnitude_limit_holds_geometry_but_not_other_numbers() {
    assert_eq!(crate::limits::bounded_f32("1e38"), None);
    assert_eq!(crate::limits::bounded_f32("-1e38"), None);
    assert_eq!(crate::limits::bounded_f32("10000001"), None, "one past the limit");
    assert_eq!(crate::limits::bounded_f32("10000000"), Some(1.0e7), "the limit itself");
    assert_eq!(crate::limits::bounded_f32("-250.5"), Some(-250.5));
    assert_eq!(crate::limits::bounded_f32("NaN"), None);
    // The generic reader is unchanged: a big number is still a number there (flags, pattern numbers, transparency).
    assert_eq!(crate::limits::finite_f32("1e38"), Some(1.0e38));
}

fn one_shape_vsdx() -> Vec<u8> {
    let mut doc = Document::blank();
    let mut s = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
    s.text = "A".into();
    s.size = eframe::egui::vec2(120.0, 60.0);
    doc.pages[0].shapes.push(s);
    let path = std::env::temp_dir().join(format!("ds_sec_big_{}.vsdx", std::process::id()));
    crate::vsdx_write::write(&doc, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(path);
    bytes
}

#[test]
fn a_vsdx_with_cells_of_1e38_never_puts_infinity_in_the_drawing() {
    let good = one_shape_vsdx();
    for huge in ["1e38", "3e38", "-3e38", "10000001"] {
        let bad = change_part(&good, "visio/pages/page1.xml", |x| {
            let mut x = poison(&x, "<Shape ", "PinX", huge);
            x = poison(&x, "<Shape ", "PinY", huge);
            x = poison(&x, "<Shape ", "Width", huge);
            x = poison(&x, "<Shape ", "Height", huge);
            x = poison(&x, "<Shape ", "Angle", huge);
            poison(&x, "T=\"LineTo\"", "X", huge)
        });
        let doc = crate::vsdx_read::read_bytes(&bad).expect("the file still opens").doc;
        assert!(all_finite(&doc).is_ok(), "{huge}: {:?}", all_finite(&doc));
        assert!(doc.pages[0].shapes.iter().all(|s| s.size.x.abs() < 1.0e10 && s.center.x.abs() < 1.0e10), "{huge}");
    }
    // A value at the limit is kept, and an ordinary one is read as usual.
    let at_limit = change_part(&good, "visio/pages/page1.xml", |x| poison(&x, "<Shape ", "Width", "10000000"));
    let doc = crate::vsdx_read::read_bytes(&at_limit).unwrap().doc;
    assert!(all_finite(&doc).is_ok());
    let normal = crate::vsdx_read::read_bytes(&good).unwrap().doc;
    assert!((normal.pages[0].shapes[0].size.x - 120.0).abs() < 0.5 && (normal.pages[0].shapes[0].center.x - 300.0).abs() < 0.5, "{:?}", normal.pages[0].shapes[0].size);
}

#[test]
fn a_vdx_with_numbers_of_1e38_never_puts_infinity_in_the_drawing() {
    for huge in ["1e38", "-3e38", "10000001"] {
        let vdx = format!("<VisioDocument xmlns=\"http://schemas.microsoft.com/visio/2003/core\"><Pages><Page ID=\"0\" Name=\"P\"><PageSheet><PageProps><PageWidth>{huge}</PageWidth><PageHeight>{huge}</PageHeight></PageProps></PageSheet><Shapes>\
            <Shape ID=\"1\" Type=\"Shape\"><XForm><PinX>{huge}</PinX><PinY>{huge}</PinY><Width>{huge}</Width><Height>{huge}</Height><Angle>{huge}</Angle></XForm>\
            <Char IX=\"0\"><Size>{huge}</Size></Char><Geom IX=\"0\"><MoveTo IX=\"1\"><X>0</X><Y>0</Y></MoveTo><LineTo IX=\"2\"><X>{huge}</X><Y>1</Y></LineTo></Geom></Shape>\
            <Shape ID=\"2\" Type=\"Shape\"><XForm><PinX>2</PinX><PinY>2</PinY><Width>1</Width><Height>1</Height></XForm><Geom IX=\"0\"><MoveTo IX=\"1\"><X>0</X><Y>0</Y></MoveTo><LineTo IX=\"2\"><X>1</X><Y>0</Y></LineTo><LineTo IX=\"3\"><X>1</X><Y>1</Y></LineTo></Geom></Shape>\
            </Shapes></Page></Pages></VisioDocument>");
        let vsdx = crate::vdx::to_vsdx(vdx.as_bytes()).expect("converts");
        let doc = crate::vsdx_read::read_bytes(&vsdx).expect("reads").doc;
        assert!(all_finite(&doc).is_ok(), "{huge}: {:?}", all_finite(&doc));
        assert!(doc.pages[0].shapes.iter().any(|s| (s.center.x - 2.0 * crate::model::PX_PER_INCH).abs() < 1.0), "{huge}: the ordinary shape is read as usual");
    }
}

#[test]
fn a_drawio_file_with_numbers_of_1e38_keeps_them_out_of_the_drawing() {
    let xml = |huge: &str| {
        format!("<mxfile><diagram name=\"P\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/>\
            <mxCell id=\"a\" value=\"A\" style=\"fontSize={huge};strokeWidth={huge};rotation={huge};\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"{huge}\" y=\"{huge}\" width=\"{huge}\" height=\"{huge}\" as=\"geometry\"/></mxCell>\
            <mxCell id=\"b\" value=\"B\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"200\" y=\"100\" width=\"80\" height=\"40\" as=\"geometry\"/></mxCell>\
            <mxCell id=\"e\" edge=\"1\" source=\"a\" target=\"b\" parent=\"1\" style=\"strokeWidth={huge};exitX={huge};\"><mxGeometry relative=\"1\" as=\"geometry\"><Array as=\"points\"><mxPoint x=\"{huge}\" y=\"{huge}\"/></Array></mxGeometry></mxCell>\
            </root></mxGraphModel></diagram></mxfile>")
    };
    for huge in ["1e38", "-3e38", "20000000"] {
        let doc = crate::drawio::read_text(&xml(huge)).expect("opens");
        assert_eq!(doc.pages[0].shapes.len(), 2, "{huge}");
        assert!(all_finite(&doc).is_ok(), "{huge}: {:?}", all_finite(&doc));
        let a = doc.pages[0].shapes.iter().find(|s| s.text == "A").unwrap();
        assert!(a.size.x.abs() <= crate::limits::MAX_COORD && a.center.x.abs() <= crate::limits::MAX_COORD, "{huge}: kept within the limit ({:?})", a.size);
        assert!((doc.pages[0].shapes.iter().find(|s| s.text == "B").unwrap().size.x - 80.0).abs() < 0.01);
    }
}

#[test]
fn new_comments_and_title_blocks_never_take_the_mac_user_name() {
    // The macOS account name must not end up in a drawing the person shares.
    let me = std::env::var("USER").unwrap_or_default();
    let mut h = crate::tests::ui::Harness::new();
    h.app.add_comment();
    h.app.toggle_title_block();
    let page = h.app.cur();
    assert!(page.comments.last().is_some_and(|c| c.author.is_empty()), "an anonymous comment");
    assert!(page.title_block.as_ref().is_some_and(|t| t.author.is_empty()), "a blank author in the title block");
    if me.len() > 2 {
        let json = serde_json::to_string(&h.app.doc).unwrap();
        assert!(!json.contains(&me), "the drawing does not contain the account name");
    }
}

// ---- Found by fuzzing (see fuzz/README.md): each test is a regression for a real find.

#[test]
fn fuzz_find_an_svg_icon_that_makes_the_picture_code_panic_skips_that_icon_only() {
    // A circle with a radius of 800,000,000,000,000,000 made the third-party drawing code (tiny-skia) panic while an icon was imported.
    let svg = br##"<svg xmlns='http://www.w3.org/2000/svg' width='39' height='20'><rect width='20' height='19' fill='#c00'/><circle cx='10' cy='10' r='799999999999999999' fill='#fff'/></svg>"##;
    let path = std::path::Path::new("evil.svg");
    let _ = crate::stencils::picture_item(path, svg.to_vec()); // (an icon or nothing; never a panic)
    let ok = br##"<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20' fill='#c00'/></svg>"##;
    assert!(crate::stencils::picture_item(path, ok.to_vec()).is_some(), "a good icon still imports");
}

#[test]
fn fuzz_find_a_damaged_workbook_that_overflows_the_spreadsheet_reader_gives_a_message_not_a_panic() {
    // 2,309 bytes found by the fuzzer: a cell range name so long its column number overflowed inside the third-party reader (calamine).
    let hex = "504b030414000000080000002100a6d196000e010000a8020000130000005b436f6e74656e745f54797065735d2e786d6cad92314f03310c85777e4594b56ad23220847aed50600486f20342ce771735b1a3d82dd77f8fee5a1850294ba737d8ef7dcf9217ab3e45b587c281b0d27333cf0ad0531db0adf4fbe6797aaf158bc3da4542a8f40158af96378bcd2103ab3e45e44a7722f9c15af61d24c78632609f624325396143a5b5d9f9ad6bc1dece6677d6130aa04c65c8d0cbc523346e17453df502782c5220b256ebe3e2c0aab4cb3906ef2410da3dd6bf28d313c11488e30e7721f3a44f51dbb38461f237e0e47bdd4329a106f5e68abcb80495b67db49f54b61f445b7339e44c4b6a9ae0a126bf4b806238177035770092a219a8d52417707299cf7288c0d7a68fa1ff9087cb4703db51e6572ef193ffddc38e8fb6fc02504b0304140000000800000021000659c782b3000000280100000b0000005f72656c732f2e72656c738dcfb16ec23010c6f19da7b06e270e0c5585e2b02024d62a7d00e35c122bf69de533ad79fbae0531b07ffa7dfa77c71a83053ed361363f51694121391e3dcd06be87f3f61394144ba30d4c68e08e02c77ed37d61b0c533c9e293a81a038981a59474d05adc82d14ac309a9c630718eb648c379d6c9bad5cea8f76dfba1f37f03fa07535d4603f932ee400df784efd83c4ddee189dd2d229517174f0b5083cd33160335e85fceeb95796d6a0ca0fb4e3f04f67f504b0304140000000800000021008d4d8249be0000001d0100000f000000786c2f776f726b626f6f6b2e786d6c8d8fcd6ac3301084ef7d0ab1f75a760f2518cbb98440eee90328d23a16d1ee1aad92ba6f1fc8cfbda7810fe61b66d8ae94cd0d8b2661075dd382410e12139f1dfc1cf79f1b305a3d479f85d1c11f2a6cc78fe157cae52472312b65560773ad4b6fad8619c96b230bf24a799242be6a23e56c7529e8a3ce8895b2fd6adb6f4b3e313c0d7df98f43a62905dc49b812727d4a0a665f93b0ce69511887c782bed2b02774b0c35b0aa8601ef0101d74604a9fa28372881dd871b0ef9e7d5f1bef504b030414000000080000002100e042968ac9000000a80100001a000000786c2f5f72656c732f776f726b626f6f6b2e786d6c2e72656c73ad90bb6ac4301045fb7c85983e96bd450861e56d96c0b6c1f900218f6db1d28cd04c12fbef0309792c6c9122d5706f71ee61f6873527f38a55229383ae69c120051e23cd0e9e87c7db7b30a29e469f98d0c1860287fe66ff84c96b64922516316b4e240e16d5f260ad8405b397860bd29ad3c4357b9586eb6c8b0f673fa3ddb5ed9dadbf19d05f30cd6974504f630766d80afe85cdd314031e39bc6424bd3261dfb89e6541543083af33aa83ef4aecc7e99a3527b0d76576ff2923ba25941f93cffc356f2f1edcbf03504b030414000000080000002100367a67bd790100005c0300000d000000786c2f7374796c65732e786d6c95934d6fe3201086effd15887b439cdd46ab0ae821bb967a6e57da2b0e630769602ca095dd5f5f613b6ef650b5b9301f9ef799c11ae4c3e091bd424c8e82e2d566cb19842359173ac5ff3ed7b7bf384bd9046b9002283e42e20ffa46a63c223c9d00320b3c86a4f829e7fe5e88743c813769433d84c1634bd19b9c36143b91fa08c6a622f22876dbed5e78e302d7b2a590133bd24bc88aef968496e98dbd1a54bcaab8d032180f737c30e89ae84a52cc95f3d9886b3493495ab60e716dfea33477885af6266788a176886cf19fc71e140f1460c64c755f5477d18cd5eeeefb8244e86c99a23a105264b16b14afebdf893ffb7ac234cb07172c0c6015dfff9ce817c4b5d76492960d450b71bd65c5cf292d11da2cb48cae3b159ba92f3d2867f2424beb4c47c1606970562c4ed2f208884f6513feb5ffb6879685175ffbfc6815df7256fef4d975888b3b63e6a0f02f6933fb025bb6e27a2c1bda95ff99bafa50ef3e5133d3f738d634df6f891c96355b279f86161fef42bf03504b0304140000000800000021008f2d91cd8d0100004703000018000000786c2f776f726b7368656574732f7368656574312e786d6c9d534d6bdc3010bdf75788b9c7b20d2d659114362d4b0b3d84a66dce8a3d5e8b481a23cdae37fdf545f6764943a1a4177be4d1fb98274b5d9f8217474cd951d4d05435088c1df52eee357cffb6bb7a0f22b38dbdf51451c31366b8366fd44ce9318f882c4ec1c7ac61649e3652e66ec460734513c653f003a560395794f6324f096dbf8082976d5dbf93c1ba0846f52e602c0e44c241c365d9dcb4208d5af6fe7038e767b528d20f448f65f1b9d7508351938d289eee26ef5843038269fa82037f40ef356c5b10b66377c45b5b667820660aa5bfccc6a86148f41363d19417a1e7f56f03bb659edb247a1cecc1f3579a3fa1db8f45f56d8177e4f3f214c1954041047b5adeb3eb79d4d0d425e3ee9099c2fdf9d319b842da33a4fd2744ae628bb18f96ad518966914ad7a8ae14db06445e03d1e0a27711ef3881512e1bb51cdd264fb6430d53c28ce98860a20da8241a25cb26d994a96efe21ca4d7f12c944f3c5647b31d9be86b3a38457796efe66f1554425d5aaae5e10ad16d7835f32b507a69df38ce9c5df292f77c0fc02504b0102140314000000080000002100a6d196000e010000a8020000130000000000000000000000a481000000005b436f6e74656e745f54797065735d2e786d6c504b01021403140000000800000021000659c782b3000000280100000b0000000000000000000000a4813f0100005f72656c732f2e72656c73504b01021403140000000800000021008d4d8249be0000001d0100000f0000000000000000000000a4811b020000786c2f776f726b626f6f6b2e786d6c504b0102140314000000080000002100e042960000c98a00a80100001a0000000000000000000000a48106030000786c2f5f72656c732f776f726b626f6f6b2e786d6c2e72656c73504b0102140314000000080000002100357a67bd790100005c0300000d0000000000000000000000a48107040000786c2f7374796c65732e786d6c504b01021403140000000800000021008f2d91cd8d01000047030000180000000000000000000000a481ab050000786c2f776f726b7368656574732f7368656574312e786d6c504b05060000000006000600800100006e0700000000";
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    let path = std::env::temp_dir().join("ds_fuzz_find_workbook.xlsx");
    std::fs::write(&path, &bytes).unwrap();
    let r = crate::datalink::read_table_in(&path, "");
    assert!(r.is_err() || r.is_ok(), "(either answer is fine; a panic is not)");
}

#[test]
fn fuzz_find_a_picture_whose_height_is_the_most_negative_number_is_refused_not_allocated() {
    // A bitmap height of -2147483648 made `abs()` overflow: in a build without overflow checks it wrapped and the reader then tried to allocate
    // a picture billions of pixels tall; with them it panicked.
    let hex = "282823000000d0000000020000002718010000000000022effffff000000000000002718010000000000022effffff0000000000008000000000ffbfff26ffffffffff26";
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    let (a, b) = (bytes[0] as usize, bytes[1] as usize);
    assert!(crate::emf::decode_dib(&bytes[2..], a, b).is_none());
    let mut dib = vec![0u8; 60];
    dib[0] = 40;
    dib[4..8].copy_from_slice(&2i32.to_le_bytes());
    dib[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
    dib[12] = 1;
    dib[14] = 24;
    assert!(crate::emf::decode_dib(&dib, 0, 40).is_none());
    dib[4..8].copy_from_slice(&i32::MIN.to_le_bytes());
    assert!(crate::emf::decode_dib(&dib, 0, 40).is_none());
}

#[test]
fn fuzz_find_an_emf_with_a_polygon_far_outside_the_picture_does_not_panic_the_painter() {
    // 196 bytes found by the fuzzer: a polygon whose points are placed so far out that the painter's scan-line code asserted.
    let hex = "0100000064000000040000000000000063000000630000000000000000000000000000000000000020454d460000000000000000000000000000000000000020454d4600000000000000ff0000000000040100000401000000000000000000000000000027950000180000000100000000000000ff00000000000000250000000c00000001000000560000002800000000000000000000006300000063000000030000000a000a005a000a0033005c282a000000140000000000d8000000004d46000000";
    let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
    let _ = crate::emf::render(&bytes, 128);
    let _ = crate::emf::render(&bytes, 4);
}

#[test]
fn fuzz_find_drawio_colours_with_multi_byte_letters_do_not_panic() {
    // `fillColor=#a€€` has 7 bytes: slicing the first 6 cut the euro sign in half and panicked, outside the reader's panic guard.
    for colour in ["#a\u{20ac}\u{20ac}", "#\u{20ac}\u{20ac}\u{20ac}", "#+12345", "#12345\u{e9}", "#\u{e9}\u{e9}\u{e9}", "#abc", "#ABCDEF", "#12", "#"] {
        let text = format!("<mxfile><diagram name=\"d\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/><mxCell id=\"2\" value=\"x\" style=\"fillColor={colour};strokeColor={colour};fontColor={colour};\" vertex=\"1\" parent=\"1\"><mxGeometry width=\"10\" height=\"10\" as=\"geometry\"/></mxCell></root></mxGraphModel></diagram></mxfile>");
        // (called directly, without the panic guard, so a panic here fails the test)
        let doc = crate::drawio::read_text(&text).unwrap();
        assert_eq!(doc.pages[0].shapes.len(), 1, "{colour}");
    }
    // Real colours still work, short and long.
    let ok = "<mxfile><diagram name=\"d\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/><mxCell id=\"2\" style=\"fillColor=#f0c;\" vertex=\"1\" parent=\"1\"><mxGeometry width=\"10\" height=\"10\" as=\"geometry\"/></mxCell></root></mxGraphModel></diagram></mxfile>";
    assert_eq!(crate::drawio::read_text(ok).unwrap().pages[0].shapes[0].style.fill, eframe::egui::Color32::from_rgb(0xff, 0x00, 0xcc));
}

#[test]
fn fuzz_find_an_emf_pen_far_wider_than_the_picture_does_not_panic_the_painter() {
    // Found by fuzzing (the second find in the EMF picture reader): a pen width that scales to an outline far outside the picture made the
    // painter's scan-line code assert; the width and the corner spike are now held to sane sizes.
    let crash: [u8; 196] = [1, 0, 0, 0, 100, 0, 0, 0, 0, 0, 0, 1, 0, 1, 243, 0, 99, 0, 0, 0, 99, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 69, 77, 70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 40, 0, 0, 0, 0, 0, 0, 0, 232, 3, 0, 0, 232, 3, 0, 0, 4, 1, 0, 0, 4, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 252, 255, 38, 0, 0, 0, 24, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 255, 32, 0, 8, 0, 0, 0, 0, 37, 0, 0, 0, 12, 0, 0, 0, 1, 0, 0, 0, 86, 0, 0, 0, 40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 99, 0, 0, 0, 99, 0, 0, 0, 3, 0, 0, 0, 10, 0, 10, 1, 2, 0, 0, 0, 0, 0, 4, 0, 14, 0, 0, 0, 20, 0, 0, 0, 0, 0, 216, 0, 0, 0, 0, 77, 70, 0, 0, 0];
    let _ = crate::emf::render(&crash, 128);
    let _ = crate::emf::render(&crash, 1);
    crate::fuzzing::emf(&crash);
}

#[test]
fn xlsx_and_csv_open_and_a_renamed_or_damaged_file_gives_a_message() {
    // (The old .xls, .xlsb and .ods formats, once refused because of RUSTSEC-2026-0628, are read again and tested in `tests/legacy_sheets.rs`.)
    let dir = std::env::temp_dir().join("ds_legacy_sheets");
    std::fs::create_dir_all(&dir).unwrap();
    // A damaged or renamed file given an .xlsx name goes to the .xlsx reader and gives a message, not a crash.
    let fake = dir.join("renamed.xlsx");
    std::fs::write(&fake, b"\xD0\xCF\x11\xE0 an old file with a new name").unwrap();
    assert!(crate::datalink::read_table_in(&fake, "").is_err());
    // CSV and a real .xlsx (unpacked under the limits, packed again and read) still open.
    let real = dir.join("real.xlsx");
    crate::xlsx::write(&real, &[crate::xlsx::Sheet { name: "Devices".into(), rows: vec![vec!["name".into(), "ip".into()], vec!["core-sw1".into(), "10.0.0.1".into()]] }]).unwrap();
    let (h, r) = crate::datalink::read_table_in(&real, "").unwrap();
    assert_eq!((h, r), (vec!["name".to_string(), "ip".to_string()], vec![vec!["core-sw1".to_string(), "10.0.0.1".to_string()]]));
    let csv = dir.join("t.csv");
    std::fs::write(&csv, "name,ip\nsw1,10.0.0.1\n").unwrap();
    let (h, r) = crate::datalink::read_table_in(&csv, "").unwrap();
    assert_eq!((h.len(), r.len()), (2, 1));
}

#[test]
fn a_table_file_that_is_too_big_or_unpacks_to_far_too_much_is_refused_before_it_is_read() {
    use std::io::Write;
    let dir = std::env::temp_dir().join(format!("ds_sec_table_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // A CSV past the size limit (a sparse file: no disk space is used) is refused by size alone.
    let big = dir.join("huge.csv");
    std::fs::File::create(&big).unwrap().set_len(crate::datalink::MAX_TABLE_FILE_BYTES + 1).unwrap();
    let err = crate::datalink::read_table_in(&big, "").unwrap_err();
    assert!(err.contains("larger than"), "{err}");
    // A small .xlsx-named zip whose one part unpacks to 300 MB of zeros is stopped at the limit while being unpacked, never held whole.
    let bomb = dir.join("bomb.xlsx");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bomb).unwrap());
        z.start_file("xl/worksheets/sheet1.xml", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..300 {
            z.write_all(&chunk).unwrap();
        }
        z.finish().unwrap();
    }
    assert!(std::fs::metadata(&bomb).unwrap().len() < 2 * 1024 * 1024, "the test file should be small");
    let err = crate::datalink::read_table_in(&bomb, "").unwrap_err();
    assert!(err.contains("unpacks to more than"), "{err}");
    // The size the file CLAIMS does not matter: a part that lies about its size (small claim, real 300 MB) is stopped by counting what comes out.
    // (The zip writer cannot be told to lie, so the claim-free route is the one above: the limit is on the bytes actually produced.)
    std::fs::remove_dir_all(&dir).ok();
}

/// A picture file whose header claims a gigantic size (a "decompression bomb": a few bytes that would unpack to many gigabytes) is refused by the picture
/// decoder before it allocates anything, wherever the app decodes pictures (inserting, stencils, exports, Crop and Adjust).
#[test]
fn a_picture_that_claims_to_be_enormous_is_refused_without_allocating_it() {
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        // The CRC the PNG format wants (the decoder checks it before anything else).
        let mut crc = 0xFFFF_FFFFu32;
        for b in &body {
            crc ^= *b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        out.extend_from_slice(&(!crc).to_be_bytes());
        out
    }
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&60_000u32.to_be_bytes()); // width
    ihdr.extend_from_slice(&60_000u32.to_be_bytes()); // height: 14 GB of pixels at 4 bytes each
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    png.extend(chunk(b"IHDR", &ihdr));
    // A tiny, valid compressed run of zeros stands in for the pixel data.
    png.extend(chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&[0u8; 64], 6)));
    png.extend(chunk(b"IEND", &[]));
    let started = std::time::Instant::now();
    assert!(image::load_from_memory(&png).is_err(), "the decoder must refuse a 60000 x 60000 picture");
    assert!(started.elapsed().as_secs() < 5, "and do so at once");
    // Through the app: inserting it says it could not be read, and nothing is added.
    let mut app = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
    let before = app.cur().shapes.len();
    assert!(app.insert_picture("bomb.png", png, None).is_none());
    assert_eq!(app.cur().shapes.len(), before);
}

/// A picture deleted from the page does not travel in the saved drawing (.diagram or .vsdx): Undo can still bring it back in the program, but the file the
/// person shares does not carry it.
#[test]
fn a_deleted_picture_is_not_kept_in_the_saved_drawing() {
    let mut app = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
    let img = image::RgbaImage::from_pixel(6, 6, image::Rgba([1, 2, 3, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let id = app.insert_picture("secret.png", png.into_inner(), None).unwrap();
    let key = app.cur().shape(id).unwrap().images[0].key.clone();
    app.selection = vec![crate::app::Sel::Shape(id)];
    app.delete_selection();
    assert!(app.doc.images.contains_key(&key), "kept in the program so Undo can bring it back");
    let mut saved = app.doc.clone();
    assert_eq!(saved.prune_unused_images(), 1);
    assert!(!serde_json::to_string(&saved).unwrap().contains(&key) && saved.images.is_empty(), "the saved .diagram has no trace of it");
    // The Visio file only ever writes the pictures in use.
    let path = std::env::temp_dir().join("ds_deleted_picture.vsdx");
    crate::vsdx_write::write(&app.doc, &path).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    assert!(!(0..z.len()).any(|i| z.by_index(i).unwrap().name().is_ok_and(|n| n.starts_with("visio/media/"))), "no picture in the .vsdx");
    // A picture still on the page is kept.
    app.do_undo();
    let mut keep = app.doc.clone();
    assert_eq!(keep.prune_unused_images(), 0);
    assert!(keep.images.contains_key(&key));
}

/// Saving writes the new file in one step, keeps the old file's permissions, and leaves no temporary file behind.
#[test]
fn saving_replaces_the_file_in_one_step_and_leaves_nothing_behind() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("ds_replace_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("drawing.vsdx");
    std::fs::write(&file, b"old contents").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    crate::privacy::write_replacing(&file, b"new contents").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"new contents");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640, "permissions kept");
    let leftovers: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n != "drawing.vsdx").collect();
    assert!(leftovers.is_empty(), "no temporary file left: {leftovers:?}");
    // A file that does not exist yet is simply created; a failed vsdx build leaves the old file alone.
    let fresh = dir.join("fresh.vsdx");
    crate::privacy::write_replacing(&fresh, b"x").unwrap();
    assert_eq!(std::fs::read(&fresh).unwrap(), b"x");
    std::fs::remove_dir_all(&dir).ok();
}

/// A DOCTYPE in a draw.io file or in a part of a .vsdx (an entity that would be read from a file on this Mac, or one that expands to a huge text) is never
/// acted on: the XML reader refuses a DOCTYPE outright, so no entity is resolved and nothing is read from disk.
#[test]
fn a_doctype_with_an_external_or_expanding_entity_is_never_resolved_in_drawio_or_vsdx() {
    // draw.io: an external entity naming a file on this Mac.
    let xxe = "<?xml version=\"1.0\"?><!DOCTYPE mxfile [<!ENTITY secret SYSTEM \"file:///etc/passwd\">]><mxfile><diagram name=\"&secret;\"><mxGraphModel><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/><mxCell id=\"2\" value=\"&secret;\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"0\" y=\"0\" width=\"80\" height=\"40\" as=\"geometry\"/></mxCell></root></mxGraphModel></diagram></mxfile>";
    match crate::drawio::read_text(xxe) {
        Err(_) => {}
        Ok(d) => assert!(!d.pages.iter().flat_map(|p| &p.shapes).any(|s| s.text.contains("root:")), "the file's contents must never appear"),
    }
    // draw.io: an entity that expands to a lot of text.
    let bomb = format!("<?xml version=\"1.0\"?><!DOCTYPE mxfile [<!ENTITY a \"{}\"><!ENTITY b \"{}\">]><mxfile><diagram name=\"&b;\"/></mxfile>", "a".repeat(1000), "&a;".repeat(1000));
    let started = std::time::Instant::now();
    let _ = crate::drawio::read_text(&bomb);
    assert!(started.elapsed().as_secs() < 5, "no expansion");
    // .vsdx: take a real one and put the same DOCTYPE in front of its first page part.
    let mut doc = crate::model::Document::blank();
    let mut s = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
    s.text = "plain".into();
    doc.pages[0].shapes.push(s);
    let path = std::env::temp_dir().join("ds_doctype.vsdx");
    crate::vsdx_write::write(&doc, &path).unwrap();
    let mut src = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..src.len() {
        use std::io::{Read, Write};
        let mut f = src.by_index(i).unwrap();
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        if name == "visio/pages/page1.xml" {
            let text = String::from_utf8_lossy(&data).replace("plain", "&secret;");
            let text = text.replacen("?>", "?><!DOCTYPE PageContents [<!ENTITY secret SYSTEM \"file:///etc/passwd\">]>", 1);
            data = text.into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    let bytes = out.finish().unwrap().into_inner();
    match crate::vsdx_read::read_bytes(&bytes) {
        Err(_) => {}
        Ok(v) => assert!(!v.doc.pages.iter().flat_map(|p| &p.shapes).any(|s| s.text.contains("root:")), "the file's contents must never appear in the drawing"),
    }
}

/// Secrets in pasted configs (enable and user passwords, SNMP communities, TACACS and VPN keys, routing keys) must never reach the drawing, the saved files,
/// the exports or the reports: the readers keep only the fields they understand. A config from every vendor the program reads is pasted with made-up
/// secrets in all those places, and every output is searched for each of them. (A description is free text the person wrote and is copied as written; the
/// run book says so.)
#[test]
fn secrets_in_pasted_configs_never_reach_the_drawing_or_any_file() {
    const SECRETS: [&str; 9] = ["ENABLESECRET7777", "SNMPCOMM8888", "TACKEY9999", "FAKEHASHabcd1234", "VPNPSK5555", "LINEPASS1234", "OSPFKEY4444", "BGPPASS3333", "SSHKEYAAAAB3Nza"];
    let configs = [
        ("cisco", "hostname r-cisco\nenable secret 5 $1$abcd$FAKEHASHabcd1234\nusername admin privilege 15 secret 9 ENABLESECRET7777\nsnmp-server community SNMPCOMM8888 RW\ntacacs-server host 10.9.9.9 key TACKEY9999\ncrypto isakmp key VPNPSK5555 address 0.0.0.0\nrouter bgp 65000\n neighbor 10.0.0.2 password BGPPASS3333\nline vty 0 4\n password LINEPASS1234\nusername bob sshkey SSHKEYAAAAB3Nza\ninterface GigabitEthernet0/0\n description uplink\n ip address 10.0.0.1 255.255.255.0\n ip ospf message-digest-key 1 md5 OSPFKEY4444\n"),
        ("arista", "hostname r-arista\nusername admin privilege 15 secret sha512 $6$FAKEHASHabcd1234\nenable secret ENABLESECRET7777\nsnmp-server community SNMPCOMM8888 ro\ntacacs-server host 10.9.9.9 key 7 TACKEY9999\ninterface Ethernet1\n description uplink\n no switchport\n ip address 10.1.0.1/31\n ip ospf authentication-key LINEPASS1234\n"),
        ("juniper", "set system host-name r-junos\nset system root-authentication encrypted-password \"$6$FAKEHASHabcd1234\"\nset system login user admin authentication ssh-rsa \"SSHKEYAAAAB3Nza\"\nset snmp community SNMPCOMM8888 authorization read-write\nset system tacplus-server 10.9.9.9 secret TACKEY9999\nset protocols bgp group x authentication-key BGPPASS3333\nset security ike policy p pre-shared-key ascii-text VPNPSK5555\nset interfaces ge-0/0/0 description uplink\nset interfaces ge-0/0/0 unit 0 family inet address 10.2.0.1/24\n"),
        ("mikrotik", "# by RouterOS 7.13\n/user\nadd name=admin password=ENABLESECRET7777 group=full\n/snmp community\nadd name=SNMPCOMM8888 write-access=yes\n/ip ipsec identity\nadd peer=p secret=VPNPSK5555\n/routing bgp connection\nadd name=b tcp-md5-key=BGPPASS3333\n/interface ethernet\nset [ find default-name=ether1 ] comment=uplink name=ether1\n/ip address\nadd address=10.3.0.1/24 interface=ether1\n/system identity\nset name=r-mikrotik\n"),
        ("fortigate", "#config-version=FGT60F-7.2.5\nconfig system global\n    set hostname \"r-forti\"\nend\nconfig system admin\n    edit \"admin\"\n        set password ENC SH2FAKEHASHabcd1234ENABLESECRET7777\n    next\nend\nconfig system snmp community\n    edit 1\n        set name \"SNMPCOMM8888\"\n    next\nend\nconfig vpn ipsec phase1-interface\n    edit \"v\"\n        set psksecret ENC VPNPSK5555\n    next\nend\nconfig user tacacs+\n    edit \"t\"\n        set key ENC TACKEY9999\n    next\nend\nconfig system interface\n    edit \"wan1\"\n        set ip 10.4.0.1 255.255.255.0\n        set alias \"uplink\"\n    next\nend\nconfig firewall policy\nend\n"),
        ("fortiswitch", "config system global\n    set hostname \"r-fsw\"\nend\nconfig system admin\n    edit \"admin\"\n        set password ENC FAKEHASHabcd1234ENABLESECRET7777\n    next\nend\nconfig switch snmp community\n    edit 1\n        set name \"SNMPCOMM8888\"\n    next\nend\nconfig switch interface\n    edit \"port1\"\n        set native-vlan 10\n    next\nend\nconfig switch vlan\n    edit 10\n    next\nend\n"),
        ("aruba-cx", "!Version ArubaOS-CX FL.10.09\nhostname r-cx\nuser admin group administrators password ciphertext ENABLESECRET7777\nsnmp-server community SNMPCOMM8888\nradius-server host 10.9.9.9 key plaintext TACKEY9999\ninterface 1/1/1\n    description uplink\n    ip address 10.5.0.1/24\n"),
        ("aruba-os-switch", "; J9729A Configuration Editor\nhostname \"r-hp\"\npassword manager sha1 FAKEHASHabcd1234 ENABLESECRET7777\nsnmp-server community \"SNMPCOMM8888\" Unrestricted\ntacacs-server key TACKEY9999\nvlan 10\n   name \"Users\"\n   untagged 1-2\n   ip address 10.6.0.2 255.255.255.0\n"),
    ];
    let mut everything = String::new();
    for (vendor, text) in configs {
        let topo = crate::topology::parse_config(text, "");
        assert!(!topo.devices.is_empty(), "{vendor}: the config was read");
        let mut doc = crate::model::Document::blank();
        crate::topology::build_page(&mut doc, 0, &topo, crate::model::Routing::Straight);
        // Every place the drawing can end up.
        everything += &format!("{topo:?}");
        everything += &serde_json::to_string(&doc).unwrap(); // the .diagram file and the recovery copies
        everything += &crate::drawio_write::to_xml(&doc);
        for p in &doc.pages {
            everything += &crate::export::page_to_svg(p, &doc.images);
        }
        everything += &crate::pictureio::web_page(&doc);
        everything += &crate::pictureio::shape_data_csv(&doc);
        everything += &crate::netdocs::cable_csv(&doc).0;
        everything += &crate::netdocs::inventory_csv(&doc);
        everything += &crate::netdocs::expected_neighbours_csv(&doc).0;
        let path = std::env::temp_dir().join(format!("ds_secrets_{vendor}.vsdx"));
        crate::vsdx_write::write(&doc, &path).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        for i in 0..z.len() {
            use std::io::Read;
            let mut part = z.by_index(i).unwrap();
            let mut bytes = Vec::new();
            part.read_to_end(&mut bytes).unwrap();
            everything += &String::from_utf8_lossy(&bytes);
        }
        // The reports the Excel workbook carries.
        for sheet in crate::pictureio::workbook_sheets(&doc) {
            everything += &sheet.rows.iter().flatten().cloned().collect::<Vec<_>>().join(" ");
        }
    }
    for secret in SECRETS {
        assert!(!everything.contains(secret), "{secret} reached the drawing or one of its files");
    }
    // The readers did keep what they should: the names and addresses came through.
    for name in ["r-cisco", "r-junos", "r-mikrotik", "r-forti", "r-cx", "10.0.0.1"] {
        assert!(everything.contains(name), "{name} should be in the output");
    }
}

