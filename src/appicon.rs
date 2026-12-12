//! A developer tool, not part of the app: draws the app icon (installer/AppIcon.svg) at every size macOS wants into
//! installer/AppIcon.iconset, ready for `iconutil`. Run it with
//! `cargo test make_app_icon -- --ignored`, then `iconutil -c icns installer/AppIcon.iconset`.

#[test]
#[ignore]
fn make_app_icon() {
    use resvg::{tiny_skia, usvg};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("installer");
    let svg = std::fs::read_to_string(root.join("AppIcon.svg")).unwrap();
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap();
    let out = root.join("AppIcon.iconset");
    std::fs::create_dir_all(&out).unwrap();
    for (name, px) in [("icon_16x16", 16u32), ("icon_16x16@2x", 32), ("icon_32x32", 32), ("icon_32x32@2x", 64), ("icon_128x128", 128), ("icon_128x128@2x", 256), ("icon_256x256", 256), ("icon_256x256@2x", 512), ("icon_512x512", 512), ("icon_512x512@2x", 1024)] {
        let mut pix = tiny_skia::Pixmap::new(px, px).unwrap();
        resvg::render(&tree, tiny_skia::Transform::from_scale(px as f32 / 1024.0, px as f32 / 1024.0), &mut pix.as_mut());
        pix.save_png(out.join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn the_installer_files_agree_with_the_app_version() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("installer");
    let plist = std::fs::read_to_string(root.join("Info.plist.template")).unwrap();
    assert!(plist.matches("__VERSION__").count() >= 2, "both version keys come from the one number");
    assert!(std::fs::read_to_string(root.join("README-install.txt")).unwrap().contains("__VERSION__"));
    let script = std::fs::read_to_string(root.join("build_installer.sh")).unwrap();
    assert!(script.contains("Cargo.toml") && script.contains("codesign") && script.contains("hdiutil"));
    assert!(root.join("AppIcon.icns").exists() && root.join("AppIcon.svg").exists());
    // The picture the running app gives the Dock is the same one that is inside the .icns the Applications folder shows.
    let png = std::fs::read(root.join("AppIcon-512.png")).unwrap();
    assert!(eframe::icon_data::from_png_bytes(&png).is_ok_and(|i| i.width == 512 && i.height == 512));
    assert!(std::fs::read_to_string(env!("CARGO_MANIFEST_DIR").to_string() + "/src/lib.rs").unwrap().contains("with_icon"), "the window sets the Dock icon");
    // The sandbox: switched on, files you choose allowed, and no network entitlement of any kind.
    let ent = std::fs::read_to_string(root.join("DiagramCraft.entitlements")).unwrap();
    assert!(ent.contains("com.apple.security.app-sandbox") && ent.contains("com.apple.security.files.user-selected.read-write"));
    let keys: Vec<&str> = ent.lines().filter(|l| l.contains("<key>")).collect();
    assert_eq!(keys.len(), 2, "only the sandbox and user-selected files: {keys:?}");
    assert!(!ent.replace("<!--", "").lines().any(|l| l.trim_start().starts_with("<key>com.apple.security.network")), "no network entitlement");
    assert!(script.contains("--entitlements") && script.contains("--sandbox-selftest"));
    assert!(std::fs::read_to_string(root.join("container-migration.plist")).unwrap().contains("${ApplicationSupport}/DiagramCraft"));
    // The number in the app is the Cargo.toml one (0.6.2: 0.6.1 plus every library and the Rust compiler brought up to date, the old spreadsheet formats readable again).
    assert_eq!(crate::app::VERSION, "0.6.2");
}
