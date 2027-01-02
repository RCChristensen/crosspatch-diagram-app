// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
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
    /// One of the sets the app draws itself (built in); not removable, renamable or re-saved.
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

/// The file a stencil is saved in. A saved stencil is packed (deflate) before it is written: with their pictures, big vendor stencils are hundreds of
/// megabytes as plain text and about a seventh of that packed.
fn file_name_for(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    format!("{}.json.z", safe.trim())
}

/// The most a packed stencil may unpack to (the largest vendor stencils are about 350 MB of text).
pub const MAX_STENCIL_UNPACKED_BYTES: usize = 1024 * 1024 * 1024;

fn read_saved_stencil(path: &Path) -> Option<CustomStencil> {
    read_saved_stencil_within(path, MAX_STENCIL_UNPACKED_BYTES)
}

fn read_saved_stencil_within(path: &Path, unpacked_limit: usize) -> Option<CustomStencil> {
    let bytes = crate::limits::read_file_capped(path, crate::limits::MAX_ARCHIVE_INPUT_BYTES).ok()?;
    unpack_saved_stencil(&bytes, unpacked_limit)
}

/// The contents of a saved stencil file, unpacked and read: `None` if it is damaged or would unpack to more than the limit.
pub(crate) fn unpack_saved_stencil(bytes: &[u8], unpacked_limit: usize) -> Option<CustomStencil> {
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, unpacked_limit).ok()?;
    serde_json::from_slice(&json).ok()
}

/// Your saved stencils, and the names of any saved files that couldn't be read (so they aren't lost without a word).
pub fn load_all_checked() -> (Vec<CustomStencil>, Vec<String>) {
    load_from(&[dir()])
}

/// The stencils saved in one folder (and the names of files in it that could not be read). For development builds only (see `App::with_ctx`).
#[cfg(all(debug_assertions, not(test)))]
pub fn load_folder_checked(dir: &Path) -> (Vec<CustomStencil>, Vec<String>) {
    load_from(&[dir.to_path_buf()])
}

fn load_from(dirs: &[PathBuf]) -> (Vec<CustomStencil>, Vec<String>) {
    let mut out: Vec<CustomStencil> = Vec::new();
    let mut unreadable: Vec<String> = Vec::new();
    for d in dirs {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let path = e.path();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if !name.ends_with(".json.z") {
                continue;
            }
            match read_saved_stencil(&path) {
                Some(st) => out.push(st),
                // A file that was removed while the folder was being read (another window deleted that stencil) is gone, not damaged.
                None if !path.exists() => {}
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
    let name = file_name_for(&st.name);
    let tmp = folder.join(format!("{name}.saving"));
    std::fs::write(&tmp, packed).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, folder.join(&name)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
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

/// Whether two stencil names would be saved in the same file, so that saving one would overwrite the other. The Mac's disk treats capital and
/// small letters in a file name as the same, and so does this ("Cisco.Switches" and "cisco_switches" are both "cisco_switches.json.z" to it).
pub fn same_saved_file(a: &str, b: &str) -> bool {
    file_name_for(a).to_lowercase() == file_name_for(b).to_lowercase()
}

/// `name`, or `name (2)`, `name (3)`... whichever gets a saved file of its own, apart from the files of the stencils in `taken`. The very same
/// name keeps its name: importing a stencil a second time replaces the copy already there.
pub fn name_with_own_file(name: &str, taken: &[String]) -> String {
    let clashes = |n: &str| taken.iter().any(|t| t != n && same_saved_file(t, n));
    if !clashes(name) {
        return name.to_string();
    }
    (2..).map(|k| format!("{name} ({k})")).find(|n| !clashes(n) && !taken.contains(n)).unwrap_or_else(|| name.to_string())
}

/// Save a stencil that has just been renamed under its new name, and only then take the file of the old name away (a failure leaves the old copy where it was).
pub fn rewrite_renamed(st: &CustomStencil, old_name: &str) -> Result<(), String> {
    save(st)?;
    if file_name_for(&st.name) != file_name_for(old_name) {
        remove(old_name);
    }
    Ok(())
}

pub fn remove(name: &str) {
    let _ = std::fs::remove_file(dir().join(file_name_for(name)));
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

/// The most one import reads from disk in all. A folder of every vendor download a person has is well under it; choosing a big folder by
/// mistake (Downloads, a whole disk) stops here instead of filling the memory.
pub const MAX_IMPORT_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Whether the importer has any use for a file, judged by its name. Anything else in a chosen folder is skipped without being opened.
fn importable(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["zip", "vss", "vst", "vsd", "vsx"].contains(&ext.as_str()) || VISIO.contains(&ext.as_str()) || PICTURES.contains(&ext.as_str())
}

/// Import files and/or folders. Visio stencils become one stencil each; loose pictures
/// are grouped per folder. Returns the new stencils plus a short report.
pub fn import(paths: &[PathBuf]) -> (Vec<CustomStencil>, String) {
    import_within(paths, MAX_IMPORT_TOTAL_BYTES)
}

fn import_within(paths: &[PathBuf], total_limit: u64) -> (Vec<CustomStencil>, String) {
    let mut files = Vec::new();
    for p in paths {
        walk(p, &mut files, 0);
    }
    let mut sources: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    let mut read_so_far: u64 = 0;
    for f in files.into_iter().filter(|f| importable(f)) {
        let size = std::fs::metadata(&f).map_or(0, |m| m.len());
        // A file too large to be a real stencil or icon pack is not even read into memory.
        if size > crate::limits::MAX_ARCHIVE_INPUT_BYTES {
            refused.push(format!("{}: larger than {} MB, so it was not imported", pretty_name(&f), crate::limits::MAX_ARCHIVE_INPUT_BYTES / (1024 * 1024)));
            continue;
        }
        if read_so_far.saturating_add(size) > total_limit {
            refused.push(format!("{}: not read, because this import had already read {} MB (import it on its own)", pretty_name(&f), total_limit / (1024 * 1024)));
            continue;
        }
        let Ok(bytes) = crate::limits::read_file_capped(&f, crate::limits::MAX_ARCHIVE_INPUT_BYTES) else { continue };
        read_so_far += bytes.len() as u64;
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
    let (out, mut report) = import_sources(sources);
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

/// The sets the app draws itself in code (not read from any file).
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

/// The built-in sets, sorted by name: the ones the app draws itself.
pub fn built_in_sets() -> Vec<CustomStencil> {
    let mut out = code_drawn();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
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

fn import_sources(sources: Vec<(PathBuf, Vec<u8>)>) -> (Vec<CustomStencil>, String) {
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
        let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if VISIO.contains(&ext.as_str()) {
            match crate::limits::guard_parse(|| vsdx_read::read_bytes(&bytes)) {
                Ok(v) if !v.masters.is_empty() => out.push(CustomStencil { name: pretty_name(f), items: v.masters, bundled: false }),
                Ok(_) => problems.push(format!("{} has no shapes", pretty_name(f))),
                Err(e) => problems.push(format!("{}: {e}", pretty_name(f))),
            }
        } else if ext == "vsx" {
            // Visio XML 2003 stencil.
            match crate::limits::guard_parse(|| crate::vdx::to_vsdx(&bytes).and_then(|z| vsdx_read::read_bytes(&z))) {
                Ok(v) if !v.masters.is_empty() => out.push(CustomStencil { name: pretty_name(f), items: v.masters, bundled: false }),
                Ok(_) => problems.push(format!("{} has no shapes", pretty_name(f))),
                Err(e) => problems.push(format!("{}: {e}", pretty_name(f))),
            }
        } else if ext == "vss" || ext == "vst" || ext == "vsd" {
            // Old binary Visio stencils (Visio 2003-2010 format).
            match crate::limits::guard_parse(|| crate::vss_convert::convert(&bytes)) {
                Ok(v) if !v.masters.is_empty() => out.push(CustomStencil { name: pretty_name(f), items: v.masters, bundled: false }),
                Ok(_) if ext == "vsd" => {}
                Ok(_) => problems.push(format!("{} has no shapes", pretty_name(f))),
                Err(e) => problems.push(format!("{}: {e}", pretty_name(f))),
            }
        } else if PICTURES.contains(&ext.as_str()) {
            let stem = f.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext != "svg" && svgs.contains(&(f.parent().and_then(|p| p.parent()).unwrap_or(Path::new("")).to_path_buf(), stem.clone())) {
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
                    // Files from a ZIP (relative paths) group by their top folder.
                    let group = if f.is_relative() && f.components().count() > 1 {
                        f.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default()
                    } else {
                        f.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "My Shapes".into())
                    };
                    pictures.push((group.replace(['_', '-'], " "), item));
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
    fn saved_stencils_come_back_after_a_restart_and_a_damaged_file_is_reported_not_lost() {
        let folder = std::env::temp_dir().join(format!("ds_stencil_persist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (items, _) = import_sources(vec![(PathBuf::from("My Icons/a.svg"), b"<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20' fill='red'/></svg>".to_vec())]);
        assert_eq!(items.len(), 1, "an imported picture makes one stencil");
        save_in(&folder, &items[0]).unwrap();
        save_in(&folder, &items[0]).unwrap();
        std::fs::write(folder.join("Broken one.json.z"), "{ not a stencil").unwrap();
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
    fn saved_stencils_are_packed_and_a_bad_or_bloated_file_is_refused() {
        let folder = scratch_dir("packed").join("Stencils");
        let st = sample("Cisco: Switches", false);
        save_in(&folder, &st).unwrap();
        assert!(folder.join(file_name_for(&st.name)).exists());
        assert!(file_name_for(&st.name).ends_with(".json.z"));
        let packed_len = std::fs::metadata(folder.join(file_name_for(&st.name))).unwrap().len() as usize;
        assert!(packed_len < serde_json::to_string(&st).unwrap().len() / 3, "{packed_len}");
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        assert_eq!((back.len(), bad.len()), (1, 0));
        assert_eq!(back[0].name, "Cisco: Switches");
        assert_eq!(back[0].items[0].images["k"], st.items[0].images["k"]);
        assert!(!back[0].bundled);
        // Only packed files are stencils: a plain .json file in the folder is ignored.
        std::fs::write(folder.join("Plain.json"), serde_json::to_string(&st).unwrap()).unwrap();
        assert_eq!(load_from(std::slice::from_ref(&folder)).0.len(), 1);
        // A damaged packed file is reported by name, not loaded and not a crash; one that unpacks past the limit is refused too.
        std::fs::write(folder.join("Broken.json.z"), b"not packed at all").unwrap();
        let (back, bad) = load_from(std::slice::from_ref(&folder));
        assert_eq!((back.len(), bad.clone()), (1, vec!["Broken".to_string()]));
        assert!(read_saved_stencil_within(&folder.join(file_name_for(&st.name)), 1000).is_none(), "unpacks to more than 1000 bytes");
        assert!(read_saved_stencil_within(&folder.join(file_name_for(&st.name)), 100_000_000).is_some());
    }

    #[test]
    fn an_import_opens_only_the_files_it_can_use_and_stops_at_its_total_limit() {
        assert!(importable(Path::new("a/Switches.VSSX")) && importable(Path::new("pack.zip")) && importable(Path::new("icon.svgz")) && importable(Path::new("old.vss")));
        assert!(!importable(Path::new("movie.mp4")) && !importable(Path::new("notes.txt")) && !importable(Path::new("README")));
        let dir = scratch_dir("budget");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["arouter.png", "bswitch.png"] {
            image::RgbaImage::from_pixel(8, 8, image::Rgba([20, 90, 160, 255])).save(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join("movie.mp4"), vec![0u8; 4096]).unwrap();
        let first = std::fs::metadata(dir.join("arouter.png")).unwrap().len();
        // Everything fits: both pictures come in, and the film is never opened (so not even mentioned).
        let (all, report) = import_within(std::slice::from_ref(&dir), MAX_IMPORT_TOTAL_BYTES);
        assert_eq!(all.iter().map(|s| s.items.len()).sum::<usize>(), 2, "{report}");
        assert!(!report.contains("movie"), "{report}");
        // A total limit that holds only the first picture: the second is refused by name, with the reason.
        let (some, report) = import_within(std::slice::from_ref(&dir), first + 1);
        assert_eq!(some.iter().map(|s| s.items.len()).sum::<usize>(), 1, "{report}");
        assert!(report.contains("bswitch") && report.contains("not read"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_names_the_disk_would_save_in_one_file_are_kept_apart() {
        assert!(same_saved_file("Cisco/Switches", "Cisco_Switches"));
        assert!(same_saved_file("Cisco.A", "cisco_a"), "the disk ignores capitals");
        assert!(same_saved_file("Équipe", "équipe"), "and not only in English letters");
        assert!(!same_saved_file("Cisco A", "Cisco B"));
        let taken = vec!["Cisco_Switches".to_string(), "Mine".to_string()];
        assert_eq!(name_with_own_file("Cisco/Switches", &taken), "Cisco/Switches (2)");
        assert_eq!(name_with_own_file("cisco_switches", &taken), "cisco_switches (2)");
        assert_eq!(name_with_own_file("Mine", &taken), "Mine", "the same name again replaces that stencil, as before");
        assert_eq!(name_with_own_file("Other", &taken), "Other");
        let more = vec!["Cisco_Switches".to_string(), "Cisco/Switches (2)".to_string()];
        assert_eq!(name_with_own_file("Cisco/Switches", &more), "Cisco/Switches (3)");
    }
}
