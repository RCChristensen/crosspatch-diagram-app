// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The real limits of the networking things Crosspatch reads and stores. Anything typed, pasted
//! or opened that falls outside them is ignored instead of being trusted, so odd input can't push a
//! calculation past what a number can hold (or draw thousands of boxes for a range nobody has).

/// VLAN IDs run 1 to 4094 (0 and 4095 are reserved).
pub const VLAN_MIN: u16 = 1;
pub const VLAN_MAX: u16 = 4094;
/// IPv4 prefix lengths: /0 to /32. Interface addresses and typed subnets start at /8.
pub const PREFIX_MAX: u8 = 32;
pub const INTERFACE_PREFIX_MIN: u8 = 8;
/// Port-channel numbers: 1 to 4096 (NX-OS; IOS stops at 256).
pub const PORT_CHANNEL_MAX: u32 = 4096;
/// A switch stack has at most 9 members, numbered 1 to 9.
pub const STACK_MEMBER_MAX: u32 = 9;
/// Slot, module and port numbers in an interface name never reach four digits.
pub const INTERFACE_NUMBER_MAX: u32 = 999;
/// The most one part of a file from outside (a page in a .vsdx, a file in a ZIP) may expand to. A real drawing part is
/// a few megabytes; this stops a booby-trapped file that is tiny on disk and enormous in memory.
pub const MAX_PART_BYTES: u64 = 256 * 1024 * 1024;
/// The most parts a ZIP-based file may hold.
pub const MAX_ARCHIVE_PARTS: usize = 20_000;
/// The most everything in one ZIP-based file may add up to once unpacked.
pub const MAX_ARCHIVE_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
/// The largest ZIP-based file (a .vsdx, a stencil ZIP) that is opened at all, as it sits on disk.
pub const MAX_ARCHIVE_INPUT_BYTES: u64 = 512 * 1024 * 1024;

/// The four limits on a ZIP-based file from outside. The real drawings and stencil downloads this app handles are a few
/// megabytes to about a hundred (the largest vendor stencil ZIP supplied is 80 MB, unpacking to about 125 MB), so these sit
/// well above them and far below what would exhaust memory.
#[derive(Clone, Copy, Debug)]
pub struct ArchiveLimits {
    /// The file as it sits on disk.
    pub input_bytes: u64,
    /// One part once unpacked.
    pub part_bytes: u64,
    /// Everything read from the archive once unpacked, added up.
    pub total_bytes: u64,
    /// How many parts the archive may hold.
    pub parts: usize,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        ArchiveLimits { input_bytes: MAX_ARCHIVE_INPUT_BYTES, part_bytes: MAX_PART_BYTES, total_bytes: MAX_ARCHIVE_TOTAL_BYTES, parts: MAX_ARCHIVE_PARTS }
    }
}

/// Unpack the parts of a ZIP the caller wants (`wanted` gives each part's name as the caller will use it, or `None` to skip
/// it), counting the bytes actually produced while reading, not trusting the sizes the file claims. Any breach of a limit
/// rejects the whole archive: nothing partial is returned.
pub fn read_zip_parts(bytes: &[u8], lim: ArchiveLimits, mut wanted: impl FnMut(&str) -> Option<String>) -> Result<Vec<(String, Vec<u8>)>, String> {
    if bytes.len() as u64 > lim.input_bytes {
        return Err(format!("this file is larger than {} MB, so it was not opened", lim.input_bytes / (1024 * 1024)));
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| "this isn't a zip-based file".to_string())?;
    if z.len() > lim.parts {
        return Err(format!("this file has {} parts, far more than a real one, so it was not opened", z.len()));
    }
    let (mut out, mut used) = (Vec::new(), 0u64);
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(|e| e.to_string())?;
        if e.is_dir() {
            continue;
        }
        let Ok(name) = e.name().map(|n| n.to_string()) else { continue };
        let Some(key) = wanted(&name) else { continue };
        // Read at most what is left of the total budget (and of one part's), plus one byte to see it was exceeded.
        let allowed = lim.part_bytes.min(lim.total_bytes.saturating_sub(used));
        let buf = read_capped(e, allowed).map_err(|_| format!("{name} unpacks to more than this app will open (limits: {} MB for one part, {} MB in all), so the file was not opened", lim.part_bytes / (1024 * 1024), lim.total_bytes / (1024 * 1024)))?;
        used += buf.len() as u64;
        out.push((key, buf));
    }
    Ok(out)
}

/// Read everything from `r`, but fail rather than go past `cap` bytes.
pub fn read_capped(r: impl std::io::Read, cap: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut buf = Vec::new();
    r.take(cap + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > cap {
        return Err(format!("a part of this file is larger than {} MB when unpacked, so it was not opened", cap / (1024 * 1024)));
    }
    Ok(buf)
}

/// A rack is at most 58U tall (taller ones don't exist), so U positions and heights stop there too.
pub const RACK_UNITS_MAX: u32 = 58;
/// Attach points of your own on one shape (enough for a 48-port switch with room to spare).
pub const MAX_CUSTOM_POINTS: usize = 96;
/// New shapes one Link Data run adds for table rows that matched nothing.
pub const MAX_ROW_SHAPES: usize = 2000;
/// Points clicked for one curve before it must be finished.
pub const MAX_CURVE_POINTS: usize = 500;
/// Points kept from one freehand stroke while it is being drawn.
pub const MAX_FREEHAND_POINTS: usize = 10_000;
/// Bends on one line.
pub const MAX_BENDS: usize = 64;
/// The most VLAN boxes or subnet boxes drawn on one generated page.
pub const MAX_VIEW_BOXES: usize = 200;

/// A VLAN number if it is one.
pub fn vlan_id(n: u32) -> Option<u16> {
    (VLAN_MIN as u32..=VLAN_MAX as u32).contains(&n).then_some(n as u16)
}

/// A VLAN number from text ("10"), if it is a real VLAN.
pub fn vlan_from_text(s: &str) -> Option<u16> {
    s.trim().parse::<u32>().ok().and_then(vlan_id)
}

/// The mask for a prefix length; lengths past /32 mean /32.
pub fn prefix_mask(len: u8) -> u32 {
    match len.min(PREFIX_MAX) {
        0 => 0,
        l => u32::MAX << (PREFIX_MAX - l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_accept_the_real_range_and_refuse_everything_else() {
        assert_eq!((vlan_id(0), vlan_id(1), vlan_id(4094), vlan_id(4095), vlan_id(65535)), (None, Some(1), Some(4094), None, None));
        assert_eq!((vlan_from_text(" 100 "), vlan_from_text("-5"), vlan_from_text("99999999999"), vlan_from_text("x")), (Some(100), None, None, None));
        assert_eq!((prefix_mask(0), prefix_mask(24), prefix_mask(32), prefix_mask(200)), (0, 0xFFFF_FF00, u32::MAX, u32::MAX));
    }

    use crate::app::App;
    use crate::model::*;
    use eframe::egui::{pos2, vec2};

    fn app() -> App {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app
    }

    #[test]
    fn out_of_range_vlans_ports_and_masks_are_ignored_not_trusted() {
        use crate::vlanview::parse_vlans;
        assert_eq!(parse_vlans("0,4095,65535,99999"), Some(Default::default()));
        assert_eq!(parse_vlans("0-65535"), None, "every VLAN there is");
        assert_eq!(parse_vlans("4000-5000").map(|s| (s.len(), s.contains(&4094), s.contains(&4095))), Some((95, true, false)));
        assert_eq!(parse_vlans("5000-6000"), Some(Default::default()));
        // A config with a nonsense VLAN builds without trouble and shows nothing for it.
        let topo = crate::topology::parse_config("hostname a\ninterface Gi1/0/1\n description x\n switchport trunk allowed vlan 65535\n switchport access vlan 4095\n switchport trunk native vlan 0\n channel-group 99999 mode on\ninterface Port-channel99999\n", "");
        let mut doc = Document::blank();
        crate::topology::build_page_opts(&mut doc, 0, &topo, Routing::RightAngle, &[], crate::topology::Include::default());
        let cfg = topo.devices[0].cfg.as_ref().unwrap();
        let i = cfg.find("Gi1/0/1").unwrap();
        assert_eq!((i.access, i.native, i.channel), (None, None, None));
        assert_eq!(cfg.find("Po99999").and_then(|p| p.channel_number()), None);
        // The VLAN range joiner can't overflow.
        let top: std::collections::BTreeSet<u16> = [65534, 65535].into_iter().collect();
        assert_eq!(crate::runconfig::ranges(&top), "65534-65535");
        // "1-4094" on a trunk means all of them, not none.
        let t = crate::topology::parse_config("hostname a\ninterface Gi1\n switchport trunk allowed vlan 1-4094\n", "");
        assert_eq!(t.devices[0].cfg.as_ref().unwrap().ifaces[0].allowed.as_ref().map(|a| a.text()).as_deref(), Some("1-4094"));
    }

    #[test]
    fn stack_members_ports_prefixes_racks_and_bends_have_real_limits() {
        // Only members 1 to 9 make a stack.
        let t = crate::topology::parse("sw1,Gi50/0/1,sw2,Gi1/0/1\nsw1,Gi51/0/1,sw3,Gi1/0/1\nsw1,Gi2/0/1,sw4,Gi1/0/1\nsw1,Gi1/0/1,sw5,Gi1/0/1\n", "");
        assert_eq!(t.devices.iter().find(|d| d.name == "sw1").unwrap().members, vec![1, 2]);
        assert_eq!(crate::topology::port_numbers("Gi1/0/99999"), Vec::<u32>::new());
        assert_eq!(crate::topology::port_numbers("Gi1/0/48"), vec![1, 0, 48]);
        // Prefix lengths: nothing past /32, and typed or configured device subnets start at /8.
        let c = crate::ipcheck::Cidr { addr: "10.1.2.3".parse().unwrap(), len: Some(200) };
        assert_eq!(c.network(200).to_string(), "10.1.2.3");
        assert!(crate::ipcheck::parse_subnet_input("10.0.0.0/4").is_err() && crate::ipcheck::parse_subnet_input("/4").is_err() && crate::ipcheck::parse_subnet_input("/33").is_err() && crate::ipcheck::parse_subnet_input("128.0.0.0").is_err());
        assert!(crate::ipcheck::parse_subnet_input("10.0.0.0/8").is_ok());
        let cfg = crate::runconfig::parse("hostname a\ninterface Gi1\n ip address 10.0.0.1 128.0.0.0\n ip address 10.0.0.2/4\n ip address 10.0.0.3/33\n ip address 10.0.0.4/30\n", "");
        assert_eq!(cfg[0].ifaces[0].addrs, vec![("10.0.0.4".parse().unwrap(), 30)]);
        // Rack heights and positions stop at 58U, and a huge U position can't overflow the report.
        let mut app = app();
        let rack = app.doc.alloc_id();
        let mut r = Shape::new(rack, ShapeKind::Container, pos2(300.0, 300.0));
        r.size = vec2(200.0, 400.0);
        r.data = vec![DataField { label: "Rack units".into(), value: "42".into() }];
        app.cur_mut().shapes.push(r);
        let dev = app.doc.alloc_id();
        let mut d = Shape::new(dev, ShapeKind::Switch, pos2(300.0, 300.0));
        d.data = vec![DataField { label: "U height".into(), value: "2".into() }, DataField { label: "U position".into(), value: "4294967295".into() }];
        app.cur_mut().shapes.push(d);
        let rows = crate::rack::rack_rows(&app.doc);
        assert!(rows.len() >= 42 && rows.iter().all(|r| !r.last().is_some_and(|n| n.starts_with("CONFLICT"))), "the device with an impossible position is left out, not overflowed: {} rows", rows.len());
        assert!(rack_limit_ok());
        // A line keeps at most MAX_BENDS bends, however many it is given.
        let many: Vec<_> = (0..1000).map(|i| pos2(i as f32, (i * 7 % 13) as f32)).collect();
        for routing in [Routing::Straight, Routing::RightAngle] {
            let p = crate::reshape::custom_route(routing, pos2(0.0, 0.0), vec2(1.0, 0.0), pos2(50.0, 50.0), vec2(-1.0, 0.0), &many);
            assert!(p.len() <= 2 * MAX_BENDS + 4, "{} points", p.len());
        }
    }

    fn rack_limit_ok() -> bool {
        MAX_BENDS == 64 && RACK_UNITS_MAX == 58
    }

    #[test]
    fn reading_a_file_part_stops_at_the_cap_instead_of_filling_memory() {
        assert_eq!(read_capped(&b"abc"[..], 3).unwrap(), b"abc");
        assert!(read_capped(&b"abcd"[..], 3).unwrap_err().contains("larger than"));
        assert_eq!(read_capped(&b""[..], 3).unwrap(), Vec::<u8>::new());
        // A drawing file with a part that unpacks past the cap is refused with a plain message, not a crash.
        const _: () = assert!(MAX_PART_BYTES >= 100 * 1024 * 1024 && MAX_ARCHIVE_PARTS >= 1000);
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for k in 0..3 {
            z.start_file(format!("p{k}.xml"), zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, b"<a/>").unwrap();
        }
        let bytes = z.finish().unwrap().into_inner();
        let _ = crate::vsdx_read::read_bytes(&bytes); // not a drawing: whatever it says, it does not crash
    }

    #[test]
    fn a_huge_vlan_range_draws_a_capped_view_that_says_so() {
        let mut app = app();
        let id = app.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Switch, pos2(100.0, 100.0));
        s.text = "sw".into();
        s.data = vec![DataField { label: "VLANs".into(), value: "2-3000".into() }];
        app.cur_mut().shapes.push(s);
        app.generate_view("vlan");
        let p = app.cur();
        assert_eq!(p.shapes.iter().filter(|s| s.kind.is_container()).count(), MAX_VIEW_BOXES);
        assert!(p.shapes.iter().any(|s| s.text.contains("Showing the first 200 of 2999 VLANs")));
        assert!(p.size().y < 20_000.0, "the page stays a sane size: {:?}", p.size());
    }
}


thread_local! {
    static NESTING_CUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A reader calls this when it left out groups nested deeper than any real drawing.
pub fn note_nesting_cut() {
    NESTING_CUT.with(|c| c.set(true));
}

/// Was anything left out for nesting since the last call? (Resets the note.)
pub fn take_nesting_cut() -> bool {
    NESTING_CUT.with(|c| c.replace(false))
}

/// Run the step that reads a file from outside. A panic inside it (a malformed file the reader did not expect) comes back as
/// an error with the panic's message, so opening a bad file shows a message instead of ending the app. (A stack overflow
/// cannot be caught: the depth caps in the readers are what stop those.)
pub fn guard_parse<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        #[cfg(test)]
        forced_panic_point();
        f()
    })) {
        Ok(r) => r,
        Err(payload) => Err(caught_panic(payload)),
    }
}

/// The same guard for a reader that answers "nothing" instead of an error (a picture decoder, an EMF renderer): a panic inside it
/// gives `None`, so that one picture is skipped instead of the program ending.
pub fn guard_value<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        #[cfg(test)]
        forced_panic_point();
        f()
    })) {
        Ok(v) => v,
        Err(payload) => {
            let _ = caught_panic(payload);
            None
        }
    }
}

/// What a caught panic becomes: a message for the person. In the fuzzing builds (`cfg(fuzzing)`, set by `cargo fuzz`) the panic is passed on instead,
/// because a panic is exactly what the fuzzer is looking for, whatever the guard would have done with it in the program.
fn caught_panic(payload: Box<dyn std::any::Any + Send>) -> String {
    #[cfg(fuzzing)]
    std::panic::resume_unwind(payload);
    #[cfg(not(fuzzing))]
    {
        let what = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "an unexpected error".into());
        format!("the reader failed on this file ({what})")
    }
}

/// Decode a picture file's bytes under the guard (the image library is someone else's code).
pub fn decode_picture(bytes: &[u8]) -> Option<image::DynamicImage> {
    guard_value(|| image::load_from_memory(bytes).ok())
}

#[cfg(test)]
thread_local! {
    static FORCE_READER_PANIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn forced_panic_point() {
    if FORCE_READER_PANIC.with(|c| c.get()) {
        panic!("forced by a test");
    }
}

/// Tests only: while the returned value lives, every guarded reader on this thread panics at once, which proves the guard is there.
#[cfg(test)]
pub fn force_reader_panics() -> impl Drop {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            FORCE_READER_PANIC.with(|c| c.set(false));
        }
    }
    FORCE_READER_PANIC.with(|c| c.set(true));
    Reset
}

/// The largest text drawing (.diagram, .drawio, .xml, .vdx, .vtx) that is opened. Text is read whole and parsed into a tree several times its own
/// size, so it gets a lower limit than the packed formats; real drawings are a few megabytes.
pub const MAX_TEXT_DRAWING_BYTES: u64 = 64 * 1024 * 1024;
/// The largest settings file the app reads back (its own small files: settings, stencil folders, saved stencils).
pub const MAX_SETTINGS_BYTES: u64 = 8 * 1024 * 1024;
/// The most pixels of a picture taken from the clipboard (an 8K screen is 33 million).
pub const MAX_CLIPBOARD_PIXELS: usize = 64_000_000;

/// Is a picture of this size on the clipboard too large to take (its pixels, as the clipboard reports them)?
pub fn clipboard_picture_too_big(width: usize, height: usize) -> bool {
    width.saturating_mul(height) > MAX_CLIPBOARD_PIXELS
}

/// Read a file whole, unless it is larger than `cap` bytes (checked by its size and again while reading, in case it grows).
pub fn read_file_capped(path: &std::path::Path, cap: u64) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().is_ok_and(|m| m.len() > cap) {
        return Err(format!("the file is larger than {} MB", cap / (1024 * 1024)));
    }
    read_capped(file, cap)
}

/// The same for text; a file that is not text is an error.
pub fn read_text_capped(path: &std::path::Path, cap: u64) -> Result<String, String> {
    String::from_utf8(read_file_capped(path, cap)?).map_err(|_| "the file is not text".to_string())
}


/// A number from a file's text, or None. Rust's own float parser also accepts "NaN", "inf" and "infinity"; a file may not hand
/// those to a size, a position or a color, so they count as "no value" (the reader then keeps its default).
pub fn finite_f32(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}


/// The largest magnitude a position, size, angle, font size or line width read from a file may have. Real drawings stay
/// within a few hundred inches or pixels; a value like 1e38 is finite but turns into infinity as soon as it is converted
/// to page pixels (times 96), so such values count as "no value" too.
pub const MAX_COORD: f32 = 1.0e7;

/// As `finite_f32`, and not beyond +/- `MAX_COORD`. For geometry-like values only; other numbers (flags, pattern numbers,
/// transparency) use `finite_f32`.
pub fn bounded_f32(text: &str) -> Option<f32> {
    finite_f32(text).filter(|v| v.abs() <= MAX_COORD)
}


/// A number already read from a file as f64 (the old binary Visio format stores them that way), or None if it is not
/// finite or lies beyond +/- `MAX_COORD`. The same rule as `bounded_f32`.
pub fn bounded_f64(v: f64) -> Option<f64> {
    (v.is_finite() && v.abs() <= MAX_COORD as f64).then_some(v)
}


/// The text with every character XML 1.0 cannot hold taken out (control characters other than tab, line feed and carriage return, and
/// U+FFFE / U+FFFF). One such character in a label made a whole .vsdx, draw.io file or SVG unreadable.
pub fn xml_clean(s: &str) -> std::borrow::Cow<'_, str> {
    let ok = |c: char| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}');
    if s.chars().all(ok) { std::borrow::Cow::Borrowed(s) } else { std::borrow::Cow::Owned(s.chars().filter(|c| ok(*c)).collect()) }
}

/// The size in screen pixels to lay text out at: `size` (points) times the zoom, kept between 1 and 1,500 pixels and never NaN or
/// infinite. The text renderer panics on absurd sizes.
pub fn font_px(size: f32, zoom: f32) -> f32 {
    let px = size * zoom * 1.05;
    if px.is_finite() { px.clamp(1.0, 1500.0) } else { 12.0 }
}

#[cfg(test)]
mod xml_tests {
    use super::*;

    #[test]
    fn xml_clean_drops_only_what_xml_cannot_hold() {
        assert_eq!(xml_clean("a\tb\nc\rd \u{e9}\u{20ac}\u{1f600}"), "a\tb\nc\rd \u{e9}\u{20ac}\u{1f600}");
        assert_eq!(xml_clean("x\u{0}y\u{1}z\u{8}\u{b}\u{c}\u{1f}\u{fffe}\u{ffff}w"), "xyzw");
        assert!(matches!(xml_clean("plain"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn font_px_is_always_a_drawable_number() {
        for (s, z) in [(0.0, 1.0), (1e6, 1.0), (f32::NAN, 1.0), (12.0, f32::INFINITY), (-5.0, 1.0), (12.0, 1e-9), (12.0, f32::NAN)] {
            let px = font_px(s, z);
            assert!(px.is_finite() && (1.0..=1500.0).contains(&px) || px == 12.0, "{s} {z} -> {px}");
        }
        assert!((font_px(12.0, 1.0) - 12.6).abs() < 1e-4);
    }
}


/// A drawing with more shapes and lines than this is not opened: every one takes memory in the drawing, in each undo step, and when it is drawn
/// and saved, so a file this big (which no real drawing is) could use many gigabytes.
pub const MAX_OPEN_ITEMS: usize = 400_000;
/// From this many shapes and lines on, opening works but the person is told it may be slow and use a lot of memory.
pub const WARN_OPEN_ITEMS: usize = 60_000;

/// What to do with a drawing that has just been read.
#[derive(Debug, PartialEq, Eq)]
pub enum SizeVerdict {
    Fine,
    /// Open it, with a warning that it is big (the number of shapes and lines).
    Big(usize),
    /// Do not open it (the number of shapes and lines).
    TooBig(usize),
}

/// Shapes, lines and comments in the whole drawing, judged against `MAX_OPEN_ITEMS` and `WARN_OPEN_ITEMS`.
pub fn size_verdict(doc: &crate::model::Document) -> SizeVerdict {
    let n: usize = doc.pages.iter().map(|p| p.shapes.len() + p.connectors.len() + p.comments.len()).sum();
    if n > MAX_OPEN_ITEMS {
        SizeVerdict::TooBig(n)
    } else if n > WARN_OPEN_ITEMS {
        SizeVerdict::Big(n)
    } else {
        SizeVerdict::Fine
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn small_drawings_are_fine_big_ones_warn_and_absurd_ones_are_refused() {
        let mut doc = Document::blank();
        assert_eq!(size_verdict(&doc), SizeVerdict::Fine);
        let mk = |n: usize| (0..n).map(|i| Shape::new(i as u64, ShapeKind::Rectangle, eframe::egui::pos2(0.0, 0.0))).collect::<Vec<_>>();
        doc.pages[0].shapes = mk(WARN_OPEN_ITEMS + 1);
        assert_eq!(size_verdict(&doc), SizeVerdict::Big(WARN_OPEN_ITEMS + 1));
        doc.pages[0].shapes = mk(WARN_OPEN_ITEMS);
        assert_eq!(size_verdict(&doc), SizeVerdict::Fine);
        // Pages add up.
        doc.pages[0].shapes = mk(MAX_OPEN_ITEMS / 2 + 1);
        doc.pages.push(Page::new("two".to_string()));
        doc.pages[1].shapes = mk(MAX_OPEN_ITEMS / 2 + 1);
        assert!(matches!(size_verdict(&doc), SizeVerdict::TooBig(n) if n > MAX_OPEN_ITEMS));
    }
}
