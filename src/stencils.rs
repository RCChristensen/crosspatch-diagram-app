//! Your own stencils ("My Shapes"): imported Visio stencils (.vssx) and icon pictures,
//! saved under Application Support so they're there next time the app starts.

use crate::model::*;
use crate::vsdx_read::{self, StencilItem};
use base64::Engine;
use eframe::egui::{Pos2, vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomStencil {
    pub name: String,
    pub items: Vec<StencilItem>,
    /// Built into the app (from the bundled-stencils folder); not removable or re-saved.
    #[serde(default, skip_serializing)]
    pub bundled: bool,
}

/// The most a dropped stencil shape may measure on the page (pixels); bigger ones are scaled down, keeping their proportions.
pub const MAX_DROP_SIZE: f32 = 240.0;

/// A dropped shape's size: as it is, unless it is bigger than the page would want, or has no size at all.
pub fn dropped_size(size: eframe::egui::Vec2) -> eframe::egui::Vec2 {
    let size = if size.x.is_finite() && size.y.is_finite() { size } else { eframe::egui::vec2(MAX_DROP_SIZE / 2.0, MAX_DROP_SIZE / 2.0) };
    let biggest = size.x.max(size.y);
    let size = if biggest > MAX_DROP_SIZE { size * (MAX_DROP_SIZE / biggest) } else { size };
    size.max(eframe::egui::vec2(6.0, 6.0))
}

/// What a stencil drag carries onto the page.
#[derive(Clone, Copy, Debug)]
pub enum StencilDrop {
    Builtin(ShapeKind),
    Custom(usize, usize),
}

pub fn dir() -> PathBuf {
    crate::privacy::app_support_dir().join("Stencils")
}

/// Where stencils were kept before the app was renamed; still read so nothing is lost.
fn old_dir() -> PathBuf {
    #[cfg(test)]
    return std::env::temp_dir().join("diagramplusplus-test-support").join("old-stencils");
    #[cfg(not(test))]
    old_dir_real()
}

#[cfg(not(test))]
fn old_dir_real() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Library/Application Support/Diagram Studio/Stencils")
}

fn file_name_for(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    format!("{}.json", safe.trim())
}

/// A saved stencil is packed (deflate) before it is written: the vendor stencils with their pictures are over a gigabyte as plain text and about a seventh of that
/// packed. The older plain `.json` files are still read, and a stencil saved again replaces its plain file with a packed one.
fn packed_file_name_for(name: &str) -> String {
    format!("{}.z", file_name_for(name))
}

/// The most a packed stencil may unpack to (the largest vendor stencil is about 350 MB of text).
pub const MAX_STENCIL_UNPACKED_BYTES: usize = 1024 * 1024 * 1024;

fn read_saved_stencil(path: &Path) -> Option<CustomStencil> {
    read_saved_stencil_within(path, MAX_STENCIL_UNPACKED_BYTES)
}

fn read_saved_stencil_within(path: &Path, unpacked_limit: usize) -> Option<CustomStencil> {
    let bytes = crate::limits::read_file_capped(path, crate::limits::MAX_ARCHIVE_INPUT_BYTES).ok()?;
    if path.extension().is_some_and(|x| x == "z") {
        let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes, unpacked_limit).ok()?;
        serde_json::from_slice(&json).ok()
    } else {
        serde_json::from_slice(&bytes).ok()
    }
}

/// Your saved stencils, and the names of any saved files that couldn't be read (so they aren't lost without a word).
pub fn load_all_checked() -> (Vec<CustomStencil>, Vec<String>) {
    load_from(&[dir(), old_dir()])
}

fn load_from(dirs: &[PathBuf]) -> (Vec<CustomStencil>, Vec<String>) {
    let mut out: Vec<CustomStencil> = Vec::new();
    let mut unreadable: Vec<String> = Vec::new();
    for d in dirs {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let path = e.path();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if !(name.ends_with(".json") || name.ends_with(".json.z")) {
                continue;
            }
            match read_saved_stencil(&path) {
                Some(mut st) => {
                    // A copy saved before version stamps were left out of imports (see `vsdx_read::is_version_stamp`) loses them here.
                    st.items.retain(|i| !crate::vsdx_read::is_version_stamp(&i.name));
                    out.push(st);
                }
                None => unreadable.push(name.trim_end_matches(".z").trim_end_matches(".json").to_string()),
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name);
    (out, unreadable)
}

/// Keep a stencil on this Mac so it is there next time. It is written to a side file and renamed into place, so a
/// crash or a full disk can't leave half a stencil behind or damage the copy that was already saved.
pub fn save(st: &CustomStencil) -> Result<(), String> {
    save_in(&dir(), st)
}

fn save_in(folder: &Path, st: &CustomStencil) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(st).map_err(|e| e.to_string())?;
    let packed = miniz_oxide::deflate::compress_to_vec(json.as_bytes(), 3);
    drop(json);
    let name = packed_file_name_for(&st.name);
    let tmp = folder.join(format!("{name}.saving"));
    std::fs::write(&tmp, packed).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, folder.join(&name)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    // The packed copy is in place: an older plain file of the same stencil is not needed any more.
    let _ = std::fs::remove_file(folder.join(file_name_for(&st.name)));
    Ok(())
}

type SaveJob = Box<dyn FnOnce() + Send>;

/// Run a job that writes a saved stencil on a background thread, one job at a time in the order they were given, so that two quick changes to one stencil are
/// written in the order they were made (the later one is the one that stays) and never at the same moment.
pub fn save_in_order(job: impl FnOnce() + Send + 'static) {
    static QUEUE: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<SaveJob>>> = std::sync::OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<SaveJob>();
        std::thread::spawn(move || {
            for job in rx {
                job();
            }
        });
        std::sync::Mutex::new(tx)
    });
    if let Ok(tx) = queue.lock() {
        let _ = tx.send(Box::new(job));
    }
}

/// The name of the file a stencil is saved in: two stencils whose names give the same file would overwrite each other.
pub fn saved_file_name(name: &str) -> String {
    packed_file_name_for(name)
}

/// Save a stencil that has just been renamed under its new name, and only then take the file of the old name away (a failure leaves the old copy where it was).
pub fn rewrite_renamed(st: &CustomStencil, old_name: &str) -> Result<(), String> {
    save(st)?;
    if packed_file_name_for(&st.name) != packed_file_name_for(old_name) {
        remove(old_name);
    }
    Ok(())
}

pub fn remove(name: &str) {
    for folder in [dir(), old_dir()] {
        let _ = std::fs::remove_file(folder.join(file_name_for(name)));
        let _ = std::fs::remove_file(folder.join(packed_file_name_for(name)));
    }
}

fn pretty_name(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Icon".into());
    stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first thing in an SVG that points outside the SVG itself (a file on this Mac, a web address): an `href` that is
/// not an embedded `data:` picture or a `#` reference to something in the same file. Such a picture is refused, so it
/// can never pull a file from this Mac into a stencil.
pub fn svg_outside_reference(raw: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(raw);
    let lower = text.to_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("href") {
        let start = from + at + 4;
        from = start;
        let rest = lower[start..].trim_start();
        let Some(after_eq) = rest.strip_prefix('=') else { continue };
        let after_eq = after_eq.trim_start();
        let Some(quote) = after_eq.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
        let value = after_eq[1..].split(quote).next().unwrap_or("").trim();
        if !value.is_empty() && !value.starts_with("data:") && !value.starts_with('#') {
            return Some(value.chars().take(60).collect());
        }
    }
    None
}

/// Turn picture bytes into a stencil item; SVGs are drawn into a PNG first.
pub(crate) fn picture_item(path: &Path, raw: Vec<u8>) -> Option<StencilItem> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let bytes = if ext == "svg" || ext == "svgz" {
        // The picture drawing code is someone else's, and a crafted SVG (a circle with a radius of 1e17, found by fuzzing) makes it panic: that
        // must skip the one icon, not end the program.
        std::panic::catch_unwind(|| -> Option<Vec<u8>> {
            let tree = resvg::usvg::Tree::from_data(&raw, &crate::export::svg_options(), &crate::export::svg_resolvers()).ok()?;
            let size = tree.size();
            let scale = 256.0 / size.width().max(size.height()).max(1.0);
            let (w, h) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
            let mut pix = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
            resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
            pix.encode_png().ok()
        })
        .ok()??
    } else {
        raw
    };
    let img = crate::limits::decode_picture(&bytes)?;
    let (w, h) = (img.width().max(1) as f32, img.height().max(1) as f32);
    let key = vsdx_read::image_key(&bytes);
    let mut s = Shape::new(0, ShapeKind::Custom, Pos2::ZERO);
    let k = 72.0 / w.max(h);
    s.size = vec2(w * k, h * k);
    s.text.clear();
    s.text_below = true;
    s.style.no_fill = true;
    s.style.no_line = true;
    s.style.text_color = eframe::egui::Color32::from_gray(30);
    s.images = vec![ImagePart { key: key.clone(), rect: [-0.5, -0.5, 0.5, 0.5] }];
    let mut images = std::collections::BTreeMap::new();
    images.insert(key, base64::engine::general_purpose::STANDARD.encode(&bytes));
    Some(StencilItem { name: pretty_name(path), shape: s, images })
}

const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "bmp", "svg", "svgz"];
const VISIO: [&str; 6] = ["vssx", "vssm", "vsdx", "vsdm", "vstx", "vstm"];

fn walk(path: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 6 {
        return;
    }
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            walk(&e, out, depth + 1);
        }
    } else {
        out.push(path.to_path_buf());
    }
}

/// Import files and/or folders. Visio stencils become one stencil each; loose pictures
/// are grouped per folder. Returns the new stencils plus a short report.
pub fn import(paths: &[PathBuf]) -> (Vec<CustomStencil>, String) {
    let mut files = Vec::new();
    for p in paths {
        walk(p, &mut files, 0);
    }
    let mut sources: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for f in files {
        // A file too large to be a real stencil or icon pack is not even read into memory.
        if std::fs::metadata(&f).is_ok_and(|m| m.len() > crate::limits::MAX_ARCHIVE_INPUT_BYTES) {
            refused.push(format!("{}: larger than {} MB, so it was not imported", pretty_name(&f), crate::limits::MAX_ARCHIVE_INPUT_BYTES / (1024 * 1024)));
            continue;
        }
        let Ok(bytes) = std::fs::read(&f) else { continue };
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Stencils".into());
            match unzip(&stem, &bytes) {
                Ok(parts) => sources.extend(parts),
                Err(e) => refused.push(format!("{}: {e}", pretty_name(&f))),
            }
        } else {
            sources.push((f, bytes));
        }
    }
    let (out, mut report) = import_sources(sources, false);
    if !refused.is_empty() {
        report.push_str(&format!(" {} NOT imported: {}", crate::app::SYM_DASH, refused.join("; ")));
    }
    (out, report)
}

fn junk(path: &str) -> bool {
    path.split('/').any(|c| c.starts_with("__MACOSX") || c.starts_with("._") || c == ".DS_Store")
}

/// Usable files inside a ZIP, named "<zip name>/<path inside>".
fn unzip(stem: &str, bytes: &[u8]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    unzip_within(stem, bytes, crate::limits::ArchiveLimits::default())
}

#[cfg(test)]
pub(crate) fn unzip_for_tests(stem: &str, bytes: &[u8], lim: crate::limits::ArchiveLimits) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    unzip_within(stem, bytes, lim)
}

/// The stencils and pictures in a ZIP, as "<zip name>/<path inside>". A ZIP that breaks a limit is refused whole: no
/// part of it is imported.
fn unzip_within(stem: &str, bytes: &[u8], lim: crate::limits::ArchiveLimits) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let parts = crate::limits::read_zip_parts(bytes, lim, |name| {
        let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
        let wanted = !junk(name) && (VISIO.contains(&ext.as_str()) || PICTURES.contains(&ext.as_str()) || ext == "vss" || ext == "vst" || ext == "vsx");
        wanted.then(|| name.to_string())
    })?;
    Ok(parts.into_iter().map(|(name, buf)| (PathBuf::from(format!("{stem}/{name}")), buf)).collect())
}

include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

/// Stencils compiled into the app from the bundled-stencils folder (ZIPs are unpacked at build time).
/// The built-in sets that are drawn in code, not read from a stencil file (quick to make, unlike the vendor stencils).
pub fn code_drawn() -> Vec<CustomStencil> {
    vec![
        crate::icons::generic_icons(),
        crate::icons::labeling_icons(),
        crate::icons::power_icons(),
        crate::icons::cloud_icons(),
        crate::icons::cabling_icons(),
        crate::icons::wireless_icons(),
        crate::icons::security_icons(),
        crate::icons::datacenter_icons(),
        crate::icons::san_icons(),
        crate::icons::host_icons(),
        crate::icons::wan_icons(),
        crate::icons::voice_icons(),
        crate::icons::project_icons(),
        crate::icons::office_icons(),
        crate::icons::uml_icons(),
        crate::icons::er_icons(),
        crate::icons::bpmn_icons(),
        crate::icons::electrical_icons(),
        crate::icons::pid_icons(),
        crate::icons::hvac_icons(),
        crate::icons::floor_plan_icons(),
        crate::icons::piping_icons(),
        crate::icons::civil_icons(),
        crate::icons::plant_icons(),
        crate::icons::furniture_icons(),
    ]
}

/// The vendor stencils compiled into this copy of the app (from the bundled-stencils folder), marked built in.
pub fn vendor_stencils() -> Vec<CustomStencil> {
    let mut sources: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    if let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(BUNDLED_ZIP)) {
        use std::io::Read;
        for i in 0..z.len() {
            let Ok(mut e) = z.by_index(i) else { continue };
            let Ok(name) = e.name().map(|n| n.to_string()) else { continue };
            let mut buf = Vec::new();
            if e.read_to_end(&mut buf).is_ok() {
                sources.push((PathBuf::from(name), buf));
            }
        }
    }
    let (mut out, _) = import_sources(sources, true);
    for s in &mut out {
        s.bundled = true;
    }
    // The rack-vendor stencils (CommScope and friends) are no longer built in: Diagram++ draws its own racks.
    out.retain(|s| !crate::folders::is_removed_vendor(&s.name));
    out
}

/// Everything built in: the vendor stencils and the sets the app draws itself.
pub fn bundled() -> Vec<CustomStencil> {
    let mut out = vendor_stencils();
    out.extend(code_drawn());
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Where the note is kept that the vendor stencils have been moved into the person's own stencils.
pub fn moved_marker() -> PathBuf {
    dir().parent().map(|p| p.to_path_buf()).unwrap_or_else(dir).join("vendor-stencils-moved")
}

/// What the move of the built-in vendor stencils into the person's own stencils did.
#[derive(Clone, Debug, Default)]
pub struct MoveReport {
    pub moved: Vec<String>,
    pub failed: Vec<String>,
}

/// Start-up loading of the built-in stencils. The vendor stencils are a copy-protection question (they may leave the app one day), so the first time the app runs
/// they are copied into the person's own saved stencils (`folder`) and from then on they are the person's own: removable, renamable, and still there when the
/// app no longer carries them. `show` is given what to put in the panel at once (the moved stencils already marked as the person's own, and the sets the app
/// draws itself, which stay built in) together with the names that came from the built-in set; the copying to disk follows and is reported. A stencil the
/// person already has under the same name (leaving the vendor out of it) is left as it is. The move is noted (`marker`) only when every copy was written; otherwise
/// it is tried again next time, and the ones already written are simply found as the person's own.
pub fn startup_load(vendor: impl FnOnce() -> Vec<CustomStencil>, code: Vec<CustomStencil>, saved_plain: &std::collections::HashSet<String>, folder: &Path, marker: &Path, show: impl FnOnce(Vec<CustomStencil>, Vec<String>)) -> Option<MoveReport> {
    if marker.exists() {
        let mut shown = code;
        shown.sort_by_key(|a| a.name.to_lowercase());
        show(shown, Vec::new());
        return None;
    }
    let mut to_move: Vec<CustomStencil> = vendor().into_iter().filter(|s| !saved_plain.contains(&plain_name(&s.name))).collect();
    for s in &mut to_move {
        s.bundled = false;
    }
    let names: Vec<String> = to_move.iter().map(|s| s.name.clone()).collect();
    let mut shown: Vec<CustomStencil> = to_move.clone();
    shown.extend(code);
    shown.sort_by_key(|a| a.name.to_lowercase());
    show(shown, names);
    let mut report = MoveReport::default();
    for s in &to_move {
        match save_in(folder, s) {
            Ok(()) => report.moved.push(s.name.clone()),
            Err(e) => report.failed.push(format!("{} ({e})", s.name)),
        }
    }
    if report.failed.is_empty() {
        if let Some(dir) = marker.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::privacy::write_private(marker, b"1");
    }
    Some(report)
}

/// For each stencil: false if it is a saved copy of a built-in one (same name once the "Vendor: " part is dropped).
pub fn not_built_in_twice(all: &[CustomStencil]) -> Vec<bool> {
    let built_in: std::collections::HashSet<String> = all.iter().filter(|s| s.bundled).map(|s| plain_name(&s.name)).collect();
    all.iter().map(|s| s.bundled || !built_in.contains(&plain_name(&s.name))).collect()
}

/// A stencil's name without its vendor ("Cisco: Switches Catalyst 9000" -> "switches catalyst 9000"), for telling
/// whether two stencils are the same one.
pub fn plain_name(name: &str) -> String {
    name.split_once(": ").map_or(name, |x| x.1).trim().to_lowercase()
}

/// Vendor from a file's path, for naming built-in stencils.
fn vendor_of(path: &str) -> Option<&'static str> {
    let p = path.to_lowercase();
    if p.contains("forti") {
        Some("Fortinet")
    } else if p.contains("palo") || p.contains("panw") || p.contains("pan-") {
        Some("Palo Alto Networks")
    } else if p.contains("cisco") || p.contains("catalyst") || p.contains("nexus") || p.contains("switches") {
        Some("Cisco")
    } else if ["commscope", "systimax", "netconnect", "propel", "epx panels", "uniprise"].iter().any(|k| p.contains(k)) || p.starts_with("stencils/") {
        Some("CommScope")
    } else {
        None
    }
}

/// "FortiGate_Series_R23_2026Q2" -> "FortiGate Series" (drops release/quarter tags).
fn clean_name(stem: &str) -> String {
    let words: Vec<String> = stem
        .replace(['_', '-'], " ")
        .split_whitespace()
        .filter(|w| {
            let w = w.to_uppercase();
            let release = w.len() > 1 && w.starts_with('R') && w[1..].chars().all(|c| c.is_ascii_digit());
            let quarter = w.len() == 6 && w[..4].chars().all(|c| c.is_ascii_digit()) && &w[4..5] == "Q";
            // File-name noise: "visio-fiberguide-12in", "panw-vssx".
            let noise = matches!(w.as_str(), "VISIO" | "PANW" | "VSS" | "VSSX");
            !release && !quarter && !noise
        })
        .map(String::from)
        .collect();
    let s = words.join(" ");
    if s.is_empty() { "Shapes".to_string() } else { s }
}

fn import_sources(sources: Vec<(PathBuf, Vec<u8>)>, bundled: bool) -> (Vec<CustomStencil>, String) {
    let mut out: Vec<CustomStencil> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let mut pictures: Vec<(String, StencilItem)> = Vec::new();
    // Prefer SVG over PNG when a pack ships both.
    let svgs: std::collections::HashSet<(PathBuf, String)> = sources
        .iter()
        .filter(|(f, _)| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
        .filter_map(|(f, _)| Some((f.parent()?.parent().unwrap_or(Path::new("")).to_path_buf(), f.file_stem()?.to_string_lossy().to_lowercase())))
        .collect();
    for (f, bytes) in sources {
        let f = &f;
        let path_str = f.to_string_lossy().replace('\\', "/");
        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let vendor = if bundled { vendor_of(&path_str) } else { None };
        // "Vendor: rest" so the Shapes panel can group by vendor ("Fortinet Icons" -> "Fortinet: Icons").
        let named = |base: String| match vendor {
            Some(v) => {
                let rest = if base.to_lowercase().starts_with(&v.to_lowercase()) { base[v.len()..].trim().to_string() } else { base.clone() };
                if rest.is_empty() { format!("{v}: {base}") } else { format!("{v}: {rest}") }
            }
            None => base,
        };
        if VISIO.contains(&ext.as_str()) {
            let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match crate::limits::guard_parse(|| vsdx_read::read_bytes(&bytes)) {
                Ok(v) if !v.masters.is_empty() => out.push(CustomStencil { name: named(if bundled { clean_name(&stem) } else { pretty_name(f) }), items: v.masters, bundled: false }),
                Ok(_) => problems.push(format!("{} has no shapes", pretty_name(f))),
                Err(e) => problems.push(format!("{}: {e}", pretty_name(f))),
            }
        } else if ext == "vsx" {
            // Visio XML 2003 stencil.
            match crate::limits::guard_parse(|| crate::vdx::to_vsdx(&bytes).and_then(|z| vsdx_read::read_bytes(&z))) {
                Ok(v) if !v.masters.is_empty() => out.push(CustomStencil { name: named(pretty_name(f)), items: v.masters, bundled: false }),
                Ok(_) => problems.push(format!("{} has no shapes", pretty_name(f))),
                Err(e) => problems.push(format!("{}: {e}", pretty_name(f))),
            }
        } else if ext == "vss" || ext == "vst" || ext == "vsd" {
            // Old binary Visio stencils (Visio 2003-2010 format).
            let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match crate::limits::guard_parse(|| crate::vss_convert::convert(&bytes)) {
                Ok(v) if !v.masters.is_empty() => out.push(CustomStencil { name: named(if bundled { clean_name(&stem) } else { pretty_name(f) }), items: v.masters, bundled: false }),
                Ok(_) if ext == "vsd" => {}
                Ok(_) => problems.push(format!("{} has no shapes", pretty_name(f))),
                Err(e) => problems.push(format!("{}: {e}", pretty_name(f))),
            }
        } else if PICTURES.contains(&ext.as_str()) {
            let stem = f.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext != "svg" && svgs.contains(&(f.parent().and_then(|p| p.parent()).unwrap_or(Path::new("")).to_path_buf(), stem.clone())) {
                continue;
            }
            // Print-only color sets and white/negative logo variants are invisible on a white page.
            if bundled && (path_str.to_lowercase().contains("/cmyk/") || stem.contains("white") || stem.contains("negative")) {
                continue;
            }
            // A drawing that points at a file or address outside itself is refused, not drawn.
            if ext == "svg"
                && let Some(target) = svg_outside_reference(&bytes) {
                    problems.push(format!("{} refers to \"{target}\" outside itself, so it was not imported", pretty_name(f)));
                    continue;
                }
            match picture_item(f, bytes) {
                Some(item) => {
                    // Files from a ZIP or the bundle (relative paths) group by their top folder.
                    let group = if f.is_relative() && f.components().count() > 1 {
                        f.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default()
                    } else {
                        f.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "My Shapes".into())
                    };
                    let group = match vendor {
                        Some(v) => format!("{v}: Logos & Icons"),
                        None => group.replace(['_', '-'], " "),
                    };
                    pictures.push((group, item));
                }
                None => problems.push(format!("couldn't read {}", pretty_name(f))),
            }
        }
    }
    for (name, item) in pictures {
        match out.iter_mut().find(|s| s.name == name) {
            Some(s) => s.items.push(item),
            None => out.push(CustomStencil { name, items: vec![item], bundled: false }),
        }
    }
    let count: usize = out.iter().map(|s| s.items.len()).sum();
    let mut report = format!("Imported {count} shape(s) into {} stencil(s)", out.len());
    if !problems.is_empty() {
        report.push_str(&format!(" {} {}", crate::app::SYM_DASH, problems.into_iter().take(3).collect::<Vec<_>>().join("; ")));
    }
    (out, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_copy_of_a_stencil_loses_its_version_stamp_when_it_is_loaded() {
        let folder = std::env::temp_dir().join(format!("ds_stencil_stamp_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let item = |n: &str| StencilItem { name: n.into(), shape: Shape::new(0, ShapeKind::Rectangle, eframe::egui::pos2(0.0, 0.0)), images: Default::default() };
        let st = CustomStencil { name: "Old Dell copy".into(), items: vec![item("10-Nov-10"), item("DD140 Front"), item("07-May-25")], bundled: false };
        save_in(&folder, &st).unwrap();
        let (back, _) = load_from(std::slice::from_ref(&folder));
        assert_eq!(back[0].items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["DD140 Front"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn saved_stencils_come_back_after_a_restart_and_a_damaged_file_is_reported_not_lost() {
        let folder = std::env::temp_dir().join(format!("ds_stencil_persist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (items, _) = import_sources(vec![(PathBuf::from("My Icons/a.svg"), b"<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20' fill='red'/></svg>".to_vec())], false);
        assert_eq!(items.len(), 1, "an imported picture makes one stencil");
        save_in(&folder, &items[0]).unwrap();
        save_in(&folder, &items[0]).unwrap();
        std::fs::write(folder.join("Broken one.json"), "{ not a stencil").unwrap();
        // "Restart": read everything back from disk.
        let (back, unreadable) = load_from(std::slice::from_ref(&folder));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, items[0].name);
        assert_eq!(back[0].items.len(), items[0].items.len());
        assert_eq!(back[0].items[0].shape.images.len(), items[0].items[0].shape.images.len(), "the pictures come back too");
        assert_eq!(unreadable, ["Broken one"], "a file that can't be read is named");
        assert!(std::fs::read_dir(&folder).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".saving")), "no half-written leftovers");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_built_in_dell_stencils_load_with_their_servers_and_storage() {
        let all = bundled();
        let find = |name: &str| all.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("a built-in stencil called {name}: {:?}", all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()));
        let has = |set: &str, item: &str| find(set).items.iter().any(|i| i.name == item);
        assert!(find("Dell PowerEdge RackServers").items.len() > 300);
        assert!(has("Dell PowerEdge XR", "XR2 Front") && has("Dell EMC", "DD140 Front"));
        // The version-date stamp each Dell stencil starts with is not offered as a shape (it showed as a page-sized white box).
        assert!(all.iter().filter(|s| s.name.starts_with("Dell")).flat_map(|s| s.items.iter()).all(|i| !crate::vsdx_read::is_version_stamp(&i.name)));
        // Searching by the vendor and a model finds them: the words may be in the stencil's name or the shape's.
        let found = |q: &str| {
            let terms: Vec<String> = q.split_whitespace().map(String::from).collect();
            all.iter().flat_map(|s| s.items.iter().map(move |i| (&s.name, &i.name))).filter(|(st, it)| crate::panels::matches_search(st, it, &terms)).count()
        };
        assert!(found("dell") > 400, "every Dell shape: {}", found("dell"));
        assert!(found("dell r670 front") >= 5 && found("r670 front") >= 5 && found("poweredge xr2") >= 3);
        // The shapes are real pictures or outlines, not empty.
        assert!(find("Dell EMC").items.iter().filter(|i| i.name.ends_with("Front")).all(|i| !i.shape.paths.is_empty() || !i.shape.images.is_empty()));
    }

    #[test]
    fn the_built_in_catalyst_9000_stencil_has_the_9350_switches_front_and_rear() {
        let names: Vec<String> = bundled().into_iter().flat_map(|s| s.items).map(|i| i.name).collect();
        for want in ["C9350-48P Front", "C9350-24T Front", "C9350-48HX Front", "C9350-48 HXG Rear"] {
            assert!(names.iter().any(|n| n == want), "the Catalyst 9000 stencil should have {want}");
        }
        // The older 9300s are still there.
        assert!(names.iter().any(|n| n.starts_with("C9300-48")));
    }

    #[test]
    fn the_built_in_stencils_bring_their_own_anchor_points_along_inside_the_shape() {
        let all = bundled();
        let with: Vec<&StencilItem> = all.iter().flat_map(|st| st.items.iter()).filter(|i| !i.shape.custom_points.is_empty()).collect();
        assert!(with.len() > 20, "stencil shapes with anchor points of their own: {}", with.len());
        for i in &with {
            assert!(i.shape.custom_points.len() <= crate::limits::MAX_CUSTOM_POINTS);
            assert!(i.shape.custom_points.iter().all(|p| p.x.abs() <= 0.5 && p.y.abs() <= 0.5), "{}", i.name);
            assert!(i.shape.connection_points().len() > 4);
        }
    }

    #[test]
    fn a_saved_copy_of_a_built_in_stencil_is_not_listed_twice() {
        let st = |n: &str, bundled: bool| CustomStencil { name: n.into(), items: vec![], bundled };
        let all = vec![st("Cisco: Switches Industrial Ethernet 3x00 Rugged", true), st("Switches Industrial Ethernet 3x00 Rugged", false), st("My icons", false), st("Cisco: Switches Catalyst 9000", true)];
        assert_eq!(not_built_in_twice(&all), [true, false, true, true]);
    }

    #[test]
    fn imports_icons_and_they_survive_vsdx() {
        let dir = std::env::temp_dir().join("ds_stencil_test/Vendor_Icons");
        let _ = std::fs::create_dir_all(&dir);
        let img = image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 30, 30, 255]));
        img.save(dir.join("edge-router.png")).unwrap();
        std::fs::write(dir.join("firewall.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#e00"/></svg>"##).unwrap();
        let (st, report) = import(std::slice::from_ref(&dir));
        assert_eq!(st.len(), 1, "{report}");
        assert_eq!(st[0].name, "Vendor Icons");
        assert_eq!(st[0].items.len(), 2);
        assert_eq!(st[0].items[0].name, "edge router");
        assert!((st[0].items[0].shape.size.x / st[0].items[0].shape.size.y - 2.0).abs() < 0.01);

        // Put the icon on a page, save as Visio, read it back.
        let mut doc = Document::blank();
        let it = &st[0].items[1];
        doc.images.extend(it.images.clone());
        let mut s = it.shape.clone();
        s.id = doc.alloc_id();
        s.center = eframe::egui::pos2(300.0, 300.0);
        s.text = "FW-1".into();
        doc.pages[0].shapes.push(s);
        let path = std::env::temp_dir().join("ds_stencil_test/icons.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        let back = crate::vsdx_read::read(&path).unwrap();
        let b = &back.doc.pages[0].shapes[0];
        assert_eq!(b.images.len(), 1, "picture kept");
        assert!(back.doc.images.contains_key(&b.images[0].key));
        assert_eq!(b.text, "FW-1");
        assert!((b.center.x - 300.0).abs() < 0.5);
    }

    fn sample(name: &str, bundled: bool) -> CustomStencil {
        let mut item = StencilItem { name: "Front".into(), shape: Shape::new(0, ShapeKind::Rectangle, eframe::egui::pos2(0.0, 0.0)), images: Default::default() };
        item.images.insert("k".into(), "QUJD".repeat(2000));
        CustomStencil { name: name.into(), items: vec![item], bundled }
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dpp_move_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn saved_stencils_are_packed_old_plain_files_still_load_and_a_bad_or_bloated_file_is_refused() {
        let folder = scratch_dir("packed").join("Stencils");
        let st = sample("Cisco: Switches", false);
        // An older plain file is read as before.
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(file_name_for(&st.name)), serde_json::to_string(&st).unwrap()).unwrap();
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        assert_eq!((back.len(), bad.len()), (1, 0));
        // Saving it again packs it, takes the plain file away, and it comes back the same and much smaller.
        save_in(&folder, &st).unwrap();
        assert!(!folder.join(file_name_for(&st.name)).exists() && folder.join(packed_file_name_for(&st.name)).exists());
        let packed_len = std::fs::metadata(folder.join(packed_file_name_for(&st.name))).unwrap().len() as usize;
        assert!(packed_len < serde_json::to_string(&st).unwrap().len() / 3, "{packed_len}");
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        assert_eq!((back.len(), bad.len()), (1, 0));
        assert_eq!(back[0].name, "Cisco: Switches");
        assert_eq!(back[0].items[0].images["k"], st.items[0].images["k"]);
        assert!(!back[0].bundled);
        // A damaged packed file is reported by name, not loaded and not a crash; one that unpacks past the limit is refused too.
        std::fs::write(folder.join("Broken.json.z"), b"not packed at all").unwrap();
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        assert_eq!((back.len(), bad.clone()), (1, vec!["Broken".to_string()]));
        assert!(read_saved_stencil_within(&folder.join(packed_file_name_for(&st.name)), 1000).is_none(), "unpacks to more than 1000 bytes");
        assert!(read_saved_stencil_within(&folder.join(packed_file_name_for(&st.name)), 100_000_000).is_some());
    }

    #[test]
    fn the_built_in_vendor_stencils_are_copied_into_the_persons_own_once_and_the_apps_own_sets_stay_built_in() {
        let root = scratch_dir("first");
        let (folder, marker) = (root.join("Stencils"), root.join("vendor-stencils-moved"));
        let vendor = || vec![sample("Dell: Dell EMC", true), sample("Cisco: Switches", true), sample("Zebra: Printers", true)];
        let code = || vec![sample("Generic icons", true)];
        // The person already has Zebra Printers of their own (saved without the vendor in its name): theirs is left as it is, the built-in one is not copied.
        let saved: std::collections::HashSet<String> = ["printers".to_string()].into();
        let mut shown: Vec<(String, bool)> = Vec::new();
        let mut once_built_in: Vec<String> = Vec::new();
        let report = startup_load(vendor, code(), &saved, &folder, &marker, |all, names| {
            shown = all.iter().map(|s| (s.name.clone(), s.bundled)).collect();
            once_built_in = names;
        })
        .expect("the first start does the move");
        assert_eq!(shown, [("Cisco: Switches".to_string(), false), ("Dell: Dell EMC".to_string(), false), ("Generic icons".to_string(), true)], "the vendor ones are the person's own now, the app's own set stays built in");
        assert_eq!(once_built_in, ["Dell: Dell EMC", "Cisco: Switches"]);
        assert_eq!((report.moved.len(), report.failed.len()), (2, 0));
        assert!(marker.exists());
        // They are on disk as the person's own and come back after a restart; the app's own set and the one the person had are not written.
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        assert_eq!((back.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), bad.len()), (vec!["Cisco: Switches", "Dell: Dell EMC"], 0));
        assert!(back.iter().all(|s| !s.bundled));
        // The next start: the vendor stencils are not even read (the vendor list is not asked for), only the app's own sets are shown, nothing is moved.
        let mut asked = false;
        let mut shown_again: Vec<String> = Vec::new();
        let none = startup_load(
            || {
                asked = true;
                vendor()
            },
            code(),
            &saved,
            &folder,
            &marker,
            |all, names| {
                shown_again = all.iter().map(|s| s.name.clone()).collect();
                assert!(names.is_empty());
            },
        );
        assert!(none.is_none() && !asked && shown_again == ["Generic icons"]);
        // A stencil the person removed does not come back from the built-in set.
        std::fs::remove_file(folder.join(packed_file_name_for("Dell: Dell EMC"))).unwrap();
        assert_eq!(load_from(std::slice::from_ref(&folder)).0.len(), 1);
    }

    #[test]
    fn a_copy_that_cannot_be_written_is_reported_kept_built_in_for_now_and_tried_again_next_time() {
        let root = scratch_dir("fail");
        std::fs::create_dir_all(&root).unwrap();
        // The stencil folder is a file, so nothing can be written in it.
        let blocked = root.join("Stencils");
        std::fs::write(&blocked, b"in the way").unwrap();
        let marker = root.join("vendor-stencils-moved");
        let mut shown = 0;
        let report = startup_load(|| vec![sample("Dell: Dell EMC", true)], vec![], &Default::default(), &blocked, &marker, |all, _| shown = all.len()).unwrap();
        assert_eq!((shown, report.moved.len(), report.failed.len()), (1, 0, 1), "still shown, so nothing is lost");
        assert!(!marker.exists(), "not marked as done: the next start tries again");
    }

    /// By hand (about a minute and 2 GB of memory): the real vendor stencils are copied into a throwaway folder, packed, and read back as the same stencils.
    /// `cargo test real_vendor_stencils -- --ignored --nocapture`
    #[test]
    #[ignore = "heavy: the whole vendor set is unpacked, packed and read back"]
    fn real_vendor_stencils_move_into_the_persons_own_and_come_back_the_same() {
        let root = scratch_dir("real");
        let (folder, marker) = (root.join("Stencils"), root.join("vendor-stencils-moved"));
        let t = std::time::Instant::now();
        let mut shown_at = std::time::Duration::ZERO;
        let mut shown = 0;
        let report = startup_load(vendor_stencils, code_drawn(), &Default::default(), &folder, &marker, |all, _| {
            shown_at = t.elapsed();
            shown = all.len();
        })
        .unwrap();
        let total = t.elapsed();
        let bytes: u64 = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum();
        eprintln!("MOVE shown {shown} stencils after {shown_at:?}; wrote {} in {total:?}; {} MB on disk", report.moved.len(), bytes >> 20);
        assert!(report.failed.is_empty() && marker.exists() && report.moved.len() >= 10);
        let t = std::time::Instant::now();
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        eprintln!("MOVE read back {} stencils in {:?}", back.len(), t.elapsed());
        assert_eq!((back.len(), bad.len()), (report.moved.len(), 0));
    }
}
