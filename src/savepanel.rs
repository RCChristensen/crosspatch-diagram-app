// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Save dialog with a "File Format" menu, like other Mac apps.
//!
//! On macOS this is a native NSSavePanel with a format pop-up in its accessory view;
//! picking a format switches the file's extension right in the name field.
//! Elsewhere it falls back to the cross-platform dialog with one filter per format.

use std::path::PathBuf;

pub struct Format {
    pub label: &'static str,
    pub ext: &'static str,
}

/// Ask where to save. Returns the chosen path and the index of the chosen format.
#[cfg(target_os = "macos")]
pub fn smoke() -> String {
    mac::smoke()
}

pub fn save(title: &str, stem: &str, formats: &[Format], default: usize) -> Option<(PathBuf, usize)> {
    let default = default.min(formats.len().saturating_sub(1));
    #[cfg(target_os = "macos")]
    {
        if let Some(r) = mac::save(title, stem, formats, default) {
            return r;
        }
    }
    fallback(title, stem, formats, default)
}

fn fallback(title: &str, stem: &str, formats: &[Format], default: usize) -> Option<(PathBuf, usize)> {
    let mut d = crate::dialog::FileDialog::new().set_title(title).set_file_name(format!("{stem}.{}", formats[default].ext));
    // The default format goes first so it's preselected.
    let order: Vec<usize> = std::iter::once(default).chain((0..formats.len()).filter(|i| *i != default)).collect();
    for i in &order {
        d = d.add_filter(formats[*i].label, &[formats[*i].ext]);
    }
    let mut p = d.save_file()?;
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase());
    let idx = ext.as_deref().and_then(|e| formats.iter().position(|f| f.ext == e)).unwrap_or(default);
    if p.extension().is_none() {
        p.set_extension(formats[idx].ext);
    }
    Some((p, idx))
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Format;
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{NSModalResponseOK, NSPopUpButton, NSSavePanel, NSTextField, NSView};
    use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString};
    use std::cell::RefCell;
    use std::path::PathBuf;

    thread_local! {
        static EXTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// The panel being shown (the pop-up may sit in a helper window, so we keep it here).
        static PANEL: RefCell<Option<Retained<NSSavePanel>>> = const { RefCell::new(None) };
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "DiagramStudioSaveFormatTarget"]
        struct FormatTarget;

        impl FormatTarget {
            #[unsafe(method(formatChanged:))]
            fn format_changed(&self, sender: &NSPopUpButton) {
                let idx = sender.indexOfSelectedItem();
                let Some(ext) = EXTS.with(|e| e.borrow().get(idx.max(0) as usize).cloned()) else { return };
                if let Some(panel) = PANEL.with(|p| p.borrow().clone()) {
                    apply(&panel, &ext);
                }
            }
        }
    );

    impl FormatTarget {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: `init` is NSObject's initializer, sent once to the object just allocated with its (empty) ivars set.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Limit the panel to one extension and swap it in the name field.
    fn apply(panel: &NSSavePanel, ext: &str) {
        #[allow(deprecated)]
        panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(ext)])));
        let name = panel.nameFieldStringValue().to_string();
        let stem = match name.rfind('.') {
            Some(i) if i > 0 => &name[..i],
            _ => name.as_str(),
        };
        panel.setNameFieldStringValue(&NSString::from_str(&format!("{stem}.{ext}")));
    }

    /// Self-test: build the panel and switch formats without showing it.
    pub fn smoke() -> String {
        let Some(mtm) = MainThreadMarker::new() else { return "no main thread".into() };
        let panel = NSSavePanel::savePanel(mtm);
        PANEL.with(|p| *p.borrow_mut() = Some(panel.clone()));
        EXTS.with(|e| *e.borrow_mut() = vec!["vsdx".into(), "png".into()]);
        let view = NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(380.0, 48.0)));
        let popup = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(130.0, 10.0), NSSize::new(220.0, 28.0)), false);
        popup.addItemWithTitle(&NSString::from_str("Visio"));
        popup.addItemWithTitle(&NSString::from_str("PNG"));
        let target = FormatTarget::new(mtm);
        // SAFETY: `formatChanged:` is a one-argument method of `FormatTarget`; the target is a local that outlives the panel's use of it
        // (a control does not keep its target alive).
        unsafe {
            popup.setTarget(Some(&target));
            popup.setAction(Some(sel!(formatChanged:)));
        }
        view.addSubview(&popup);
        panel.setAccessoryView(Some(&view));
        panel.setNameFieldStringValue(&NSString::from_str("Drawing1.vsdx"));
        let before = panel.nameFieldStringValue().to_string();
        popup.selectItemAtIndex(1);
        // SAFETY: calls the `formatChanged:` method defined above, with a pop-up button as its one argument.
        let _: () = unsafe { msg_send![&*target, formatChanged: &*popup] };
        let after = panel.nameFieldStringValue().to_string();
        PANEL.with(|p| *p.borrow_mut() = None);
        format!("{before} -> {after}")
    }

    /// Outer None: no main thread (use the fallback). Inner None: the person canceled.
    pub fn save(title: &str, stem: &str, formats: &[Format], default: usize) -> Option<Option<(PathBuf, usize)>> {
        let mtm = MainThreadMarker::new()?;
        let panel = NSSavePanel::savePanel(mtm);
        panel.setTitle(Some(&NSString::from_str(title)));
        panel.setCanCreateDirectories(true);
        panel.setExtensionHidden(false);
        PANEL.with(|p| *p.borrow_mut() = Some(panel.clone()));
        EXTS.with(|e| *e.borrow_mut() = formats.iter().map(|f| f.ext.to_string()).collect());

        let view = NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(380.0, 48.0)));
        let label = NSTextField::labelWithString(&NSString::from_str("File Format:"), mtm);
        label.sizeToFit();
        label.setFrameOrigin(NSPoint::new(40.0, 16.0));
        let popup = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::new(NSPoint::new(130.0, 10.0), NSSize::new(220.0, 28.0)), false);
        for f in formats {
            popup.addItemWithTitle(&NSString::from_str(f.label));
        }
        popup.selectItemAtIndex(default as isize);
        let target = FormatTarget::new(mtm);
        // SAFETY: `formatChanged:` is a one-argument method of `FormatTarget`; the target is a local that outlives the panel's use of it
        // (a control does not keep its target alive).
        unsafe {
            popup.setTarget(Some(&target));
            popup.setAction(Some(sel!(formatChanged:)));
        }
        view.addSubview(&label);
        view.addSubview(&popup);
        panel.setAccessoryView(Some(&view));
        panel.setNameFieldStringValue(&NSString::from_str(&format!("{stem}.{}", formats[default].ext)));
        apply(&panel, formats[default].ext);

        let resp = panel.runModal();
        let idx = (popup.indexOfSelectedItem().max(0) as usize).min(formats.len() - 1);
        // The popup stays alive inside the panel, so it must not be left pointing at the target that is about to go.
        // SAFETY: clears the target before it is dropped, so the pop-up never points at a freed object.
        unsafe { popup.setTarget(None) };
        drop(target);
        PANEL.with(|p| *p.borrow_mut() = None);
        if resp != NSModalResponseOK {
            return Some(None);
        }
        let path = panel.URL().and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()));
        Some(path.map(|mut p| {
            if p.extension().is_none() {
                p.set_extension(formats[idx].ext);
            }
            (p, idx)
        }))
    }
}
