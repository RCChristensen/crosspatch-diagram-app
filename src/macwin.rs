//! Mac window housekeeping that keeps the app from leaving stray desktops (Spaces) behind:
//! the window is never restored by macOS (a window restored in full screen opens in a desktop
//! of its own), and a window that is closed while in full screen first leaves full screen so its
//! desktop goes away with it.

/// What to do about a close request, given whether the window is full screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseStep {
    /// Nothing special: let the window close (or keep running).
    Nothing,
    /// Full screen and being closed: cancel it, leave full screen, and close once that is done.
    LeaveFullScreenFirst,
    /// Left full screen as asked: close now.
    CloseNow,
}

pub fn close_step(fullscreen: bool, close_requested: bool, closing_after_leaving: bool) -> CloseStep {
    match (fullscreen, close_requested, closing_after_leaving) {
        (true, true, _) => CloseStep::LeaveFullScreenFirst,
        (false, _, true) => CloseStep::CloseNow,
        _ => CloseStep::Nothing,
    }
}

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// Does any open drawing have unsaved changes? (Kept up to date every frame for the quit guard below.)
static UNSAVED: AtomicBool = AtomicBool::new(false);
/// macOS asked the app to quit (Cmd-Q, the Dock menu, AppleScript, logging out) while work was unsaved.
static QUIT_ASKED: AtomicBool = AtomicBool::new(false);
static REPAINT: OnceLock<eframe::egui::Context> = OnceLock::new();

pub fn note_state(ctx: &eframe::egui::Context, unsaved: bool) {
    REPAINT.get_or_init(|| ctx.clone());
    UNSAVED.store(unsaved, Ordering::Relaxed);
}

/// True once if a quit was asked for and held back; the app then asks about unsaved drawings.
pub fn take_quit_request() -> bool {
    QUIT_ASKED.swap(false, Ordering::Relaxed)
}

/// A waiting list of files the system asked the app to open.
struct OpenQueue(std::sync::Mutex<Vec<std::path::PathBuf>>);

/// How many waiting file requests are kept (a runaway sender can't fill memory).
const MAX_OPEN_REQUESTS: usize = 64;

impl OpenQueue {
    const fn new() -> Self {
        OpenQueue(std::sync::Mutex::new(Vec::new()))
    }

    fn push(&self, path: std::path::PathBuf) {
        if let Ok(mut q) = self.0.lock()
            && q.len() < MAX_OPEN_REQUESTS {
                q.push(path);
            }
    }

    fn take(&self) -> Vec<std::path::PathBuf> {
        self.0.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }
}

/// Files that Finder (double-click, Open With, a drop on the Dock icon) or another program asked this app to open, waiting for the app to take them.
static OPEN_REQUESTS: OpenQueue = OpenQueue::new();

/// Note that the system wants `path` opened.
pub fn push_open_request(path: std::path::PathBuf) {
    OPEN_REQUESTS.push(path);
    if let Some(c) = REPAINT.get() {
        c.request_repaint();
    }
}

/// The files the system has asked the app to open since the last call, oldest first.
pub fn take_open_requests() -> Vec<std::path::PathBuf> {
    OPEN_REQUESTS.take()
}

/// What the quit does: with unsaved work it is held back (and the app asks), otherwise it goes ahead.
pub fn quit_decision(unsaved: bool) -> bool {
    // true = quit now
    if unsaved {
        QUIT_ASKED.store(true, Ordering::Relaxed);
        // Straight away, here: a full-screen window on another desktop isn't drawn, so waiting for its next frame
        // would mean waiting until you are already looking at it.
        bring_to_front();
        if let Some(c) = REPAINT.get() {
            c.request_repaint();
        }
    }
    !unsaved
}

#[cfg(target_os = "macos")]
extern "C" fn should_terminate(_this: *mut objc2::runtime::AnyObject, _sel: objc2::runtime::Sel, _sender: *mut objc2::runtime::AnyObject) -> usize {
    // NSTerminateNow = 1, NSTerminateCancel = 0
    if quit_decision(UNSAVED.load(Ordering::Relaxed)) { 1 } else { 0 }
}

/// `application:openFiles:` on the app delegate: the files Finder wants opened (a double-click, Open With, a drop on the Dock icon).
#[cfg(target_os = "macos")]
extern "C" fn open_files(_this: *mut objc2::runtime::AnyObject, _sel: objc2::runtime::Sel, sender: *mut objc2::runtime::AnyObject, files: *mut objc2::runtime::AnyObject) {
    use objc2::msg_send;
    if !files.is_null() {
        // SAFETY: `files` is the NSArray of NSString paths the system passes to this method; it is valid for the duration of the call, and each
        // element is an NSString whose UTF8String stays valid until the call returns (the text is copied out before that).
        unsafe {
            let count: usize = msg_send![&*files, count];
            for i in 0..count.min(MAX_OPEN_REQUESTS) {
                let item: *mut objc2::runtime::AnyObject = msg_send![&*files, objectAtIndex: i];
                if item.is_null() {
                    continue;
                }
                let utf8: *const std::ffi::c_char = msg_send![&*item, UTF8String];
                if !utf8.is_null() {
                    push_open_request(std::path::PathBuf::from(std::ffi::CStr::from_ptr(utf8).to_string_lossy().into_owned()));
                }
            }
        }
    }
    // Tell the system the files were taken (NSApplicationDelegateReplySuccess = 0), so it doesn't report that they could not be opened.
    if !sender.is_null() {
        // SAFETY: `sender` is the NSApplication that called us; replyToOpenOrPrint: takes the reply code.
        unsafe {
            let _: () = msg_send![&*sender, replyToOpenOrPrint: 0usize];
        }
    }
}

/// Make quitting from the menu, the Dock or AppleScript ask about unsaved drawings, like closing the window does.
/// (The window toolkit doesn't pass those quits on, so the app delegate gets the "should I quit?" answer added.)
/// Returns true once it is done (or can't be done) so it isn't tried again.
#[cfg(target_os = "macos")]
pub fn guard_quit() -> bool {
    use objc2::MainThreadMarker;
    use objc2::runtime::{AnyClass, AnyObject, Imp};
    use objc2::sel;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else { return false };
    let obj: *const AnyObject = objc2::rc::Retained::as_ptr(&delegate).cast();
    // SAFETY: `obj` points at the application delegate, which `delegate` (a retained reference held to the end of this function) keeps alive.
    let cls: &AnyClass = unsafe { &*obj }.class();
    // Files opened from Finder: the delegate gets `application:openFiles:` (the window toolkit doesn't pass those on either).
    let open_selector = sel!(application:openFiles:);
    if cls.instance_method(open_selector).is_none() {
        // SAFETY: `open_files` has exactly the shape of an `application:openFiles:` method (self, selector, sender, array) -> void, and `Imp` is a
        // function pointer of that shape.
        let imp: Imp = unsafe { std::mem::transmute::<extern "C" fn(*mut AnyObject, objc2::runtime::Sel, *mut AnyObject, *mut AnyObject), Imp>(open_files) };
        // SAFETY: adds one method to the delegate's class, which has none of that name (checked above); the encoding "v@:@@" matches `open_files`.
        unsafe {
            objc2::ffi::class_addMethod(cls as *const AnyClass as *mut AnyClass, open_selector, imp, c"v@:@@".as_ptr());
        }
    }
    let selector = sel!(applicationShouldTerminate:);
    if cls.instance_method(selector).is_some() {
        return true;
    }
    // SAFETY: `should_terminate` has exactly the shape of an `applicationShouldTerminate:` method (self, selector, sender) -> NSUInteger,
    // and `Imp` is a function pointer of that shape.
    let imp: Imp = unsafe { std::mem::transmute::<extern "C" fn(*mut AnyObject, objc2::runtime::Sel, *mut AnyObject) -> usize, Imp>(should_terminate) };
    // SAFETY: adds one method to the delegate's class, which has none of that name (checked above); the type encoding "Q@:@" matches `should_terminate`.
    unsafe {
        objc2::ffi::class_addMethod(cls as *const AnyClass as *mut AnyClass, selector, imp, c"Q@:@".as_ptr());
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn guard_quit() -> bool {
    true
}

/// Ask the system to open an address (a web page, an ssh:// link, a mail address) in whatever program handles it. This goes
/// through the system's own opener rather than starting another program, which is what the app sandbox allows. Returns
/// whether the system took it.
#[cfg(all(target_os = "macos", not(test)))] // only the real program opens links; tests only note what would have been opened
pub fn open_address(url: &str) -> bool {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    match NSURL::URLWithString(&NSString::from_str(url)) {
        Some(u) => NSWorkspace::sharedWorkspace().openURL(&u),
        None => false,
    }
}

/// Ask the system to open a file in its default program (the printing PDF, in Preview). Tests only note that it would have.
#[cfg(test)]
pub fn open_file(_path: &std::path::Path) -> bool {
    true
}

/// Ask the system to open a file in its default program (the printing PDF, in Preview).
#[cfg(all(target_os = "macos", not(test)))]
pub fn open_file(path: &std::path::Path) -> bool {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};
    let u = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace().openURL(&u)
}

#[cfg(all(not(target_os = "macos"), not(test)))]
pub fn open_address(url: &str) -> bool {
    std::process::Command::new("xdg-open").arg(url).spawn().is_ok()
}

#[cfg(all(not(target_os = "macos"), not(test)))]
pub fn open_file(path: &std::path::Path) -> bool {
    std::process::Command::new("xdg-open").arg(path).spawn().is_ok()
}

/// Make this app the active one and bring its window forward, so a question that appears while you are looking at
/// another desktop or app (a quit asked for from the Dock, say) is where you are taken, not hunted for.
/// Returns true if there was a window to bring forward.
#[cfg(target_os = "macos")]
pub fn bring_to_front() -> bool {
    use objc2::MainThreadMarker;
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let app = NSApplication::sharedApplication(mtm);
    let windows = app.windows();
    let mut any = false;
    // SAFETY: plain Objective-C messages to the shared application, a running-application object and its windows, sent on the main thread
    // (`mtm` proves it) with the argument types those methods declare.
    unsafe {
        let _: () = msg_send![&*app, unhide: std::ptr::null::<AnyObject>()];
        let _: () = msg_send![&*app, activateIgnoringOtherApps: Bool::YES];
        // Also ask the system itself to activate us with all our windows: that is what switches to the desktop a
        // full-screen window lives on.
        let me: Option<objc2::rc::Retained<AnyObject>> = msg_send![objc2::class!(NSRunningApplication), currentApplication];
        if let Some(me) = me {
            // NSApplicationActivateAllWindows (1) | NSApplicationActivateIgnoringOtherApps (2)
            let _: Bool = msg_send![&*me, activateWithOptions: 3usize];
        }
        for w in &windows {
            // Only real windows (the drawing's window), not menus or tool tips: they can become the main window.
            let can_main: Bool = msg_send![&*w, canBecomeMainWindow];
            if !can_main.as_bool() {
                continue;
            }
            let mini: Bool = msg_send![&*w, isMiniaturized];
            if mini.as_bool() {
                let _: () = msg_send![&*w, deminiaturize: std::ptr::null::<AnyObject>()];
            }
            let _: () = msg_send![&*w, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
            any = true;
        }
    }
    any
}

#[cfg(not(target_os = "macos"))]
pub fn bring_to_front() -> bool {
    true
}

/// Tell macOS not to save or restore this app's windows. Returns true once there was a window to tell.
#[cfg(target_os = "macos")]
pub fn stop_window_restoration() -> bool {
    use objc2::MainThreadMarker;
    use objc2::msg_send;
    use objc2::runtime::Bool;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let windows = NSApplication::sharedApplication(mtm).windows();
    for w in &windows {
        // SAFETY: `setRestorable:` takes one BOOL and is sent to a live window on the main thread.
        unsafe {
            let _: () = msg_send![&*w, setRestorable: Bool::NO];
        }
    }
    !windows.is_empty()
}

#[cfg(not(target_os = "macos"))]
pub fn stop_window_restoration() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_in_full_screen_leaves_full_screen_first_and_only_then_closes() {
        assert_eq!(close_step(false, false, false), CloseStep::Nothing);
        assert_eq!(close_step(false, true, false), CloseStep::Nothing, "a normal window just closes");
        assert_eq!(close_step(true, false, false), CloseStep::Nothing, "full screen alone is left alone");
        assert_eq!(close_step(true, true, false), CloseStep::LeaveFullScreenFirst);
        assert_eq!(close_step(true, false, true), CloseStep::Nothing, "still leaving: wait");
        assert_eq!(close_step(false, false, true), CloseStep::CloseNow, "left: close");
        assert_eq!(close_step(true, true, true), CloseStep::LeaveFullScreenFirst, "asking again while leaving doesn't loop");
    }

    #[test]
    fn files_the_system_asks_to_open_wait_in_order_are_taken_once_and_cannot_pile_up() {
        let q = OpenQueue::new();
        q.push("/tmp/a.vsdx".into());
        q.push("/tmp/b.diagram".into());
        assert_eq!(q.take(), [std::path::PathBuf::from("/tmp/a.vsdx"), std::path::PathBuf::from("/tmp/b.diagram")]);
        assert!(q.take().is_empty(), "taken once");
        for i in 0..(MAX_OPEN_REQUESTS + 30) {
            q.push(format!("/tmp/{i}.vsdx").into());
        }
        assert_eq!(q.take().len(), MAX_OPEN_REQUESTS);
    }

    #[test]
    fn the_app_declares_every_kind_of_file_it_opens_so_the_system_lists_it_under_open_with() {
        let plist = include_str!("../installer/Info.plist.template");
        assert!(plist.contains("CFBundleDocumentTypes"));
        for ext in ["vsdx", "vsdm", "vstx", "vsd", "vdx", "vtx", "vssx", "vssm", "vss", "vsx", "diagram", "drawio"] {
            assert!(plist.contains(&format!("<string>{ext}</string>")), "the app opens .{ext} files but does not declare them");
        }
        // Visio's own formats are offered, not claimed: another program that opens them stays the default until the person chooses.
        assert!(plist.matches("<string>Alternate</string>").count() >= 3 && plist.contains("<string>Owner</string>"));
    }

    #[test]
    fn a_quit_is_held_back_only_while_work_is_unsaved() {
        assert!(quit_decision(false), "nothing unsaved: quit");
        assert!(!take_quit_request());
        assert!(!quit_decision(true), "unsaved: held back");
        assert!(take_quit_request(), "and the app is told to ask");
        assert!(!take_quit_request(), "once");
    }

    #[test]
    fn telling_the_windows_not_to_restore_never_crashes_even_with_no_window() {
        let _ = stop_window_restoration();
    }

    #[test]
    fn bringing_the_app_forward_never_crashes_even_with_no_window() {
        let _ = bring_to_front();
    }
}
