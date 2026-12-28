// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Export from the command line, for scripts and nightly documentation builds:
//!
//! `crosspatch --export <drawing> <output> [--page N] [--scale S] [--embed]`
//!
//! The drawing is any file the program opens (.vsdx, .vsd, .diagram, .drawio, or a PNG with a drawing inside). The output format follows the output
//! name: .pdf (every page), .png, .jpg, .gif, .tiff, .svg, .html, .vsdx, .diagram, .drawio, .dxf, .ics. It uses the very same code as the File >
//! Export menu, so fields are filled in, background pages are underneath and Visio and draw.io files are checked the same way. No window opens.
//!
//! Exit code: 0 done, 1 could not be done (the reason is printed), 2 the command line was wrong.

use crate::app::App;
use std::path::Path;

pub const USAGE: &str = "Usage: crosspatch --export <drawing> <output> [--page N] [--scale S] [--embed]\n  output: .pdf .png .jpg .gif .tiff .svg .html .vsdx .diagram .drawio .dxf .ics\n  --page N   which page for a single-page format (1 is the first; default 1)\n  --scale S  picture size for .png .jpg .gif .tiff: 1 is screen size, default 2, up to 8\n  --embed    put the whole drawing inside a .png so it reopens as a drawing (anyone with the picture can then read the drawing's details)";

/// The index of the save format (see `App::save_formats`) for an output file name.
pub fn format_index(output: &Path) -> Option<usize> {
    Some(match output.extension()?.to_string_lossy().to_lowercase().as_str() {
        "vsdx" => 0,
        "diagram" => 1,
        "png" => 2,
        "svg" => 3,
        "pdf" => 4,
        "jpg" | "jpeg" => 5,
        "gif" => 6,
        "tiff" | "tif" => 7,
        "html" | "htm" => 8,
        "drawio" => 9,
        "dxf" => 10,
        "ics" => 11,
        _ => return None,
    })
}

struct Request {
    input: String,
    output: String,
    page: usize,
    scale: f32,
    embed: bool,
}

fn parse(args: &[String]) -> Result<Request, String> {
    let (mut input, mut output, mut page, mut scale, mut embed) = (None, None, 1usize, 2.0f32, false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--page" | "--scale" => {
                let v = args.get(i + 1).ok_or_else(|| format!("{} needs a number", args[i]))?;
                if args[i] == "--page" {
                    page = v.parse::<usize>().ok().filter(|p| *p >= 1).ok_or_else(|| format!("--page needs a whole number from 1, not {v:?}"))?;
                } else {
                    scale = v.parse::<f32>().ok().filter(|s| s.is_finite() && (0.1..=8.0).contains(s)).ok_or_else(|| format!("--scale needs a number from 0.1 to 8, not {v:?}"))?;
                }
                i += 1;
            }
            "--embed" => embed = true,
            a if a.starts_with("--") => return Err(format!("unknown option {a}")),
            a if input.is_none() => input = Some(a.to_string()),
            a if output.is_none() => output = Some(a.to_string()),
            a => return Err(format!("unexpected {a:?}")),
        }
        i += 1;
    }
    match (input, output) {
        (Some(input), Some(output)) => Ok(Request { input, output, page, scale, embed }),
        _ => Err("needs a drawing and an output file".into()),
    }
}

/// Run `--export` with the words after it. Returns the exit code.
pub fn export(args: &[String]) -> i32 {
    let req = match parse(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return 2;
        }
    };
    let (input, output) = (Path::new(&req.input), Path::new(&req.output));
    let Some(idx) = format_index(output) else {
        eprintln!("can't tell the format from {:?}\n{USAGE}", req.output);
        return 2;
    };
    match run(&req, input, output, idx) {
        Ok(said) => {
            println!("{said}");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn run(req: &Request, input: &Path, output: &Path, idx: usize) -> Result<String, String> {
    let meta = std::fs::metadata(input).map_err(|e| format!("can't read {}: {e}", req.input))?;
    if meta.len() > crate::limits::MAX_ARCHIVE_INPUT_BYTES {
        return Err(format!("{} is larger than any drawing", req.input));
    }
    // Never write over the drawing it was read from.
    if let (Ok(a), Ok(b)) = (input.canonicalize(), output.canonicalize())
        && a == b
    {
        return Err("the output is the drawing itself: choose another name".into());
    }
    let ext = input.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (doc, _note) = App::load_file(input, &ext).map_err(|e| format!("can't open {}: {e}", req.input))?;
    if let crate::limits::SizeVerdict::TooBig(n) = crate::limits::size_verdict(&doc) {
        return Err(format!("{} has {n} shapes and lines, more than this program opens", req.input));
    }
    if req.page > doc.pages.len() {
        return Err(format!("{} has {} page(s); there is no page {}", req.input, doc.pages.len(), req.page));
    }
    let mut app = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
    app.doc = doc;
    app.page = req.page - 1;
    app.png_scale = req.scale;
    app.png_embed = req.embed && idx == 2;
    app.export_headless(output.to_path_buf(), idx);
    let said = app.status.clone();
    if said.starts_with("Saved") || said.starts_with("Exported") {
        Ok(said)
    } else {
        Err(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn the_output_name_picks_the_format() {
        for (name, idx) in [("a.pdf", 4), ("a.PNG", 2), ("a.jpeg", 5), ("a.svg", 3), ("a.vsdx", 0), ("a.drawio", 9), ("a.tif", 7)] {
            assert_eq!(format_index(Path::new(name)), Some(idx), "{name}");
        }
        assert_eq!(format_index(Path::new("a.exe")), None);
        assert_eq!(format_index(Path::new("noextension")), None);
    }

    #[test]
    fn options_are_read_and_wrong_ones_are_refused() {
        let r = parse(&words("in.vsdx out.png --page 3 --scale 1.5 --embed")).unwrap();
        assert_eq!((r.input.as_str(), r.output.as_str(), r.page, r.scale, r.embed), ("in.vsdx", "out.png", 3, 1.5, true));
        for bad in ["in.vsdx", "a b c", "a b --page 0", "a b --page x", "a b --scale 99", "a b --scale nan", "a b --page", "a b --frobnicate"] {
            assert!(parse(&words(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_real_drawing_exports_to_pdf_png_and_svg_and_never_over_itself_and_bad_pages_are_errors() {
        let dir = std::env::temp_dir();
        let src = dir.join("dpp_cli_src.diagram");
        std::fs::write(&src, serde_json::to_string(&crate::model::Document::sample()).unwrap()).unwrap();
        let s = src.to_string_lossy().to_string();
        for (ext, magic) in [("pdf", &b"%PDF"[..]), ("png", &b"\x89PNG"[..]), ("svg", &b"<svg"[..]), ("drawio", &b"<mxfile"[..])] {
            let out = dir.join(format!("dpp_cli_out.{ext}"));
            let code = export(&[s.clone(), out.to_string_lossy().to_string(), "--scale".into(), "1".into()]);
            assert_eq!(code, 0, "{ext}");
            let bytes = std::fs::read(&out).unwrap();
            assert!(bytes.windows(magic.len()).take(64).any(|w| w == magic), "{ext} starts like a {ext}");
        }
        assert_eq!(export(&[s.clone(), s.clone()]), 1, "never over the drawing itself");
        assert_eq!(export(&[s.clone(), dir.join("dpp_cli_out.png").to_string_lossy().to_string(), "--page".into(), "9".into()]), 1, "no such page");
        assert_eq!(export(&[s.clone(), "out.unknown".into()]), 2, "unknown format");
        assert_eq!(export(&["/no/such/drawing.vsdx".into(), dir.join("dpp_cli_x.pdf").to_string_lossy().to_string()]), 1);
    }
}
