//! Bakes everything usable in `bundled-stencils/` into the app so it ships pre-installed.
//! ZIP downloads are unpacked here; only Visio stencils (.vssx, old .vss) and icon pictures are
//! kept. Files matching a line in `bundled-stencils/skip.txt` are left out.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

const EXTS: [&str; 16] = ["vssx", "vssm", "vss", "vst", "vsx", "vsdx", "vsdm", "vstx", "vstm", "png", "jpg", "jpeg", "gif", "bmp", "svg", "svgz"];

fn ext_of(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_lowercase()
}

fn usable(name: &str, skip: &[String]) -> bool {
    let junk = name.split('/').any(|c| c.starts_with("__MACOSX") || c.starts_with("._") || c == ".DS_Store");
    let lower = name.to_lowercase();
    !junk && EXTS.contains(&ext_of(name).as_str()) && !skip.iter().any(|s| lower.contains(s))
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            println!("cargo:rerun-if-changed={}", p.display());
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("bundled-stencils");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let unpacked = out_dir.join("unpacked");
    let _ = std::fs::create_dir_all(&unpacked);
    println!("cargo:rerun-if-changed={}", root.display());

    // Lines in skip.txt (ignoring blanks and # comments) are matched anywhere in a file's path.
    let skip_file = root.join("skip.txt");
    println!("cargo:rerun-if-changed={}", skip_file.display());
    let skip: Vec<String> = std::fs::read_to_string(&skip_file)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    let mut files = Vec::new();
    walk(&root, &mut files);
    // (name in the app, bytes on disk)
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        if ext_of(&rel) == "zip" {
            let stem = f.file_stem().unwrap().to_string_lossy().to_string();
            let Ok(file) = std::fs::File::open(f) else { continue };
            let Ok(mut z) = zip::ZipArchive::new(file) else { continue };
            for i in 0..z.len() {
                let Ok(mut e) = z.by_index(i) else { continue };
                let Ok(name) = e.name().map(|n| n.to_string()) else { continue };
                let full = format!("{stem}/{name}");
                if e.is_dir() || e.size() == 0 || !usable(&full, &skip) {
                    continue;
                }
                let mut buf = Vec::new();
                if e.read_to_end(&mut buf).is_err() {
                    continue;
                }
                let path = unpacked.join(format!("{}.bin", entries.len()));
                std::fs::write(&path, &buf).unwrap();
                entries.push((full, path));
            }
        } else if usable(&rel, &skip) && std::fs::metadata(f).map(|m| m.len() > 0).unwrap_or(false) {
            entries.push((rel, f.clone()));
        }
    }

    // When a stencil ships as both .vssx and old .vss, keep only the newer one.
    let modern: HashSet<String> = entries
        .iter()
        .filter(|(n, _)| matches!(ext_of(n).as_str(), "vssx" | "vssm"))
        .map(|(n, _)| n.rsplit_once('.').map(|x| x.0.to_lowercase()).unwrap_or_default())
        .collect();
    entries.retain(|(n, _)| !(matches!(ext_of(n).as_str(), "vss" | "vst") && modern.contains(&n.rsplit_once('.').map(|x| x.0.to_lowercase()).unwrap_or_default())));

    // Everything goes into one compressed archive inside the app.
    let bundle = out_dir.join("bundle.zip");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&bundle).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    for (name, path) in &entries {
        z.start_file(name.as_str(), opts).unwrap();
        std::io::Write::write_all(&mut z, &std::fs::read(path).unwrap()).unwrap();
    }
    z.finish().unwrap();
    let code = format!("static BUNDLED_ZIP: &[u8] = include_bytes!({:?});\n", bundle.display().to_string());
    std::fs::write(out_dir.join("bundled.rs"), code).unwrap();
}
