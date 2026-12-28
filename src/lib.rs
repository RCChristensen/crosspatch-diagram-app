// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Crosspatch: a diagram editor. The program itself is `src/main.rs`, which only calls [`run`]; everything else lives here so
//! that the file readers can also be exercised by the fuzz targets in `fuzz/`.

// Every `unsafe` block says why it is sound.
#![warn(clippy::undocumented_unsafe_blocks)]

mod access;
#[cfg(test)]
mod appicon;
#[cfg(test)]
mod tests;
mod app;
mod background;
mod recent;
mod canvas;
mod connpoints;
mod drawio;
mod examples;
mod drawio_check;
mod drawio_write;
mod emf;
mod export;
mod fields;
pub mod fuzzing;
mod findlayers;
mod datalink;
mod datatypes;
mod netdocs;
mod linkedpic;
mod masters;
mod looks;
mod pictureio;
mod planning;
mod pngdoc;
mod runbook;
mod schedules;
mod sequencefx;
mod tags;
mod textlayout;
mod folders;
mod areaview;
mod arrange;
mod curves;
mod floorplan;
mod effects;
mod fonts;
mod wizards;
mod validate;
mod sqlite;
mod macros;
mod shapesheet;
mod pivot;
mod richtext;
mod dxf;
mod colorcopy;
mod importfolder;
mod stencilrename;
mod portchannel;
mod compare;
mod deltatabs;
mod help;
mod ics;
mod namedstyles;
mod genview;
mod ifstatus;
mod netcheck;
mod pathview;
mod netplan;
mod reachability;
mod routetable;
mod vlantable;
mod resilience;
mod pagesetup;
mod presentation;
mod textdiagram;
mod watermark;
mod shapeops;
mod datavisuals;
mod freehand;
mod history;
mod icons;
mod ipcheck;
mod limits;
mod locale;
mod macwin;
mod recovery;
mod model;
mod multifield;
mod ops;
mod printing;
mod autowire;
mod cli;
mod crossfunc;
mod diskcheck;
mod edittools;
mod engdocs;
mod filegraph;
mod floorplus;
mod pagelinks;
mod privacy;
mod sandboxcheck;
mod panels;
mod pdf;
mod rack;
mod render;
mod reshape;
mod ribbon;
mod routing;
mod runconfig;
mod pagetheme;
mod scale;
mod smartguides;
mod diagramtools;
mod vendortables;
mod dialog;
mod arrayshapes;
mod rulerguides;
mod blockselect;
mod linelabels;
mod lanes;
mod servers;
mod shapetools;
mod savepanel;
mod spell;
mod stencils;
mod tabs;
mod appearance;
mod commands;
mod msproject;
mod picadjust;
mod gridsettings;
mod docinfo;
mod numbering;
mod lineroles;
mod vendorconfig;
mod erd;
mod viewmarks;
mod cropping;
mod svgshapes;
mod editpoints;
mod undolist;
mod templates;
mod topology;
mod vdx;
mod vlanview;
mod vss_convert;
mod vss_read;
mod vsdx_check;
mod vsdx_read;
mod vsdx_write;
mod xlsx;

use eframe::egui;

/// The program: the command-line diagnostics, or the window.
/// The app's name where people see it (the window's title bar, the menu bar). A development build, the one run while the program is being worked
/// on, says so, so that it is never mistaken for the installed app when both are open; the installed app (a release build) just says Crosspatch.
#[cfg(debug_assertions)]
pub fn app_title() -> &'static str {
    "Crosspatch - Test Build"
}

#[cfg(not(debug_assertions))]
pub fn app_title() -> &'static str {
    "Crosspatch"
}

/// The picture the Dock shows while the program runs: the app's icon. A development build lays an orange band across the bottom of it, so the two
/// are told apart in the Dock when both are open.
pub fn dock_icon() -> egui::IconData {
    #[allow(unused_mut)]
    let mut icon = eframe::icon_data::from_png_bytes(include_bytes!("../installer/AppIcon-512.png")).expect("the app icon is a valid picture");
    #[cfg(debug_assertions)]
    {
        let (w, h) = (icon.width as usize, icon.height as usize);
        for y in (h * 78 / 100)..h {
            for x in 0..w {
                let px = &mut icon.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
                // Only where the icon itself is (its rounded corners and shadow stay as they were).
                if px[3] > 0 {
                    px[..3].copy_from_slice(&[0xF5, 0x9E, 0x0B]);
                }
            }
        }
    }
    icon
}

pub fn run() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    // Export a drawing to PDF, PNG, SVG, a Visio or draw.io file and more from the command line, with no window.
    if args.get(1).map(|a| a == "--export").unwrap_or(false) {
        std::process::exit(cli::export(&args[2..]));
    }
    // Developer diagnostics (picture, stencil and old-Visio-format dumps). They read files without the size checks and guards the program uses, so they are
    // built only into development builds, never into the installed app (`audit.sh` checks the signed app does not contain them).
    #[cfg(debug_assertions)]
    {
        // Diagnostics: draw an EMF picture to a PNG.
        if args.get(1).map(|a| a == "--emf-to-png").unwrap_or(false) && args.len() >= 4 {
            let data = std::fs::read(&args[2]).unwrap_or_default();
            match emf::render(&data, 512) {
                Some(img) => {
                    // Flatten onto dark gray so light artwork is easy to judge.
                    let mut bg = image::RgbaImage::from_pixel(img.width(), img.height(), image::Rgba([60, 60, 70, 255]));
                    image::imageops::overlay(&mut bg, &img, 0, 0);
                    let _ = bg.save(&args[3]);
                    println!("ok {}x{}", img.width(), img.height());
                }
                None => println!("not an EMF"),
            }
            return Ok(());
        }
        // Diagnostics: structure of an old binary Visio file.
        if args.get(1).map(|a| a == "--vss-dump").unwrap_or(false) && args.len() >= 3 {
            let bytes = std::fs::read(&args[2]).unwrap_or_default();
            match vss_read::parse(&bytes) {
                Ok(f) => {
                    let mut s = String::new();
                    vss_read::dump(&f.root, 0, &mut s);
                    println!("version {}\n{s}", f.version);
                }
                Err(e) => println!("error {e}"),
            }
            return Ok(());
        }
        // Diagnostics: convert an old stencil and lay its shapes out on a sheet (saved as a .diagram file).
        if args.get(1).map(|a| a == "--vss-sheet").unwrap_or(false) && args.len() >= 4 {
            let bytes = std::fs::read(&args[2]).unwrap_or_default();
            match vss_convert::convert(&bytes) {
                Ok(c) => {
                    println!("{} shapes, {} pictures not shown, {} pages", c.masters.len(), c.skipped_pictures, c.doc.pages.len());
                    let mut doc = model::Document::blank();
                    doc.pages[0].custom_size = Some(egui::vec2(17.0, 11.0) * model::PX_PER_INCH);
                    let (mut x, mut y, mut row_h) = (40.0f32, 40.0f32, 0.0f32);
                    for m in c.masters.iter().take(60) {
                        println!("  {} ({} outlines, {} pictures)", m.name, m.shape.paths.len(), m.shape.images.len());
                        let mut s = m.shape.clone();
                        let k = (200.0 / s.size.x.max(s.size.y)).min(1.0);
                        s.size *= k;
                        if x + s.size.x > 1600.0 {
                            x = 40.0;
                            y += row_h + 40.0;
                            row_h = 0.0;
                        }
                        s.center = egui::pos2(x + s.size.x / 2.0, y + s.size.y / 2.0);
                        s.text = m.name.chars().take(24).collect();
                        s.text_below = true;
                        s.id = doc.alloc_id();
                        doc.images.extend(m.images.clone());
                        doc.pages[0].shapes.push(s);
                        x += 220.0f32.max(0.0) ;
                        row_h = row_h.max(200.0);
                    }
                    let _ = std::fs::write(&args[3], serde_json::to_string(&doc).unwrap_or_default());
                }
                Err(e) => println!("error {e}"),
            }
            return Ok(());
        }
        // Diagnostics: how stencil files convert (shapes, pictures that can't be shown).
        if args.get(1).map(|a| a == "--stencil-report").unwrap_or(false) {
            for p in &args[2..] {
                match vsdx_read::read(std::path::Path::new(p)) {
                    Ok(v) => {
                        let pics: usize = v.masters.iter().map(|m| m.shape.images.len()).sum();
                        let unsupported: usize = v.masters.iter().map(|m| m.shape.images.iter().filter(|i| i.key == "unsupported" || i.key == "missing").count()).sum();
                        let paths: usize = v.masters.iter().map(|m| m.shape.paths.len()).sum();
                        println!("{p}: {} shapes, {paths} outlines, {pics} pictures ({unsupported} not shown)", v.masters.len());
                    }
                    Err(e) => println!("{p}: error {e}"),
                }
            }
            return Ok(());
        }
    }
    // Prints what the App Sandbox allows and refuses, from inside the running program; exit code 1 if anything is wrong.
    if args.iter().any(|a| a == "--sandbox-selftest") {
        std::process::exit(sandboxcheck::run());
    }
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a == "--save-panel-selftest") {
        println!("{}", savepanel::smoke());
        return Ok(());
    }
    let mut screenshot = None;
    let mut open: Vec<std::path::PathBuf> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--screenshot" && i + 1 < args.len() {
            screenshot = Some(std::path::PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--dark" {
            // A look at the dark appearance for one run (not kept as a setting).
            app::set_dark(true);
        } else if args[i] == "--screenshot" {
            eprintln!("--screenshot needs a file name, e.g. --screenshot shots/now.png");
            std::process::exit(2);
        } else if args[i].starts_with("--") {
            // Never open a window for an option we don't know: it would just sit there.
            eprintln!("Unknown option {}. Usage: crosspatch [files to open] [--screenshot out.png] [--dark]\n       crosspatch --export <drawing> <output> [--page N] [--scale S] [--embed]", args[i]);
            std::process::exit(2);
        } else {
            open.push(std::path::PathBuf::from(&args[i]));
        }
        i += 1;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(app_title())
            // The Dock shows this picture while the app runs; it is the very picture inside the app's own icon (installer/AppIcon.icns), so the Dock and
            // the Applications folder agree. (Without it the window library shows its own default icon in the Dock.)
            .with_icon(std::sync::Arc::new(dock_icon()))
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 560.0]),
        // The window always opens at its normal size, in a normal window. eframe reads the window state saved
        // last time even with this off, and a saved full-screen state made the window open in a desktop of its
        // own: that was the extra, empty desktop. A new state file leaves that old state behind.
        persist_window: false,
        persistence_path: Some(privacy::app_support_dir().join("state-2.ron")),
        ..Default::default()
    };
    if screenshot.is_some() {
        // Never hang: give up cleanly if the picture can't be taken.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(75));
            eprintln!("screenshot timed out");
            std::process::exit(2);
        });
    }
    // So that a file Finder starts the app with is handed over in time (see `macwin::prepare_open_files`).
    macwin::prepare_open_files();
    #[cfg(debug_assertions)]
    macwin::name_the_process(app_title());
    eframe::run_native(
        "Crosspatch",
        options,
        Box::new(move |cc| {
            // The app delegate learns to take files from Finder now, before the first frame, so a double-clicked file that launched the app is not missed.
            let _ = macwin::guard_quit();
            Ok(Box::new(app::App::new(cc, screenshot, open)))
        }),
    )
}
