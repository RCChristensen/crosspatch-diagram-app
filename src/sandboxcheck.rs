// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! `Crosspatch --sandbox-selftest`: checks, from inside the running program, what the macOS App Sandbox lets it do. It
//! prints one line per check and exits 0 if every line is as it should be inside the sandbox (or 1 if not). Run it on the
//! installed app: `Crosspatch.app/Contents/MacOS/Crosspatch --sandbox-selftest`.
//!
//! Inside the sandbox the app may use its own container, files you pick in an open or save panel, and nothing else: no
//! network, no other folders in your home. Run outside the sandbox (a plain `cargo run`) the "denied" checks show as
//! NOT DENIED, which is the point: they show the difference.

use std::path::{Path, PathBuf};

/// The real home folder of the signed-in user (not the sandbox container, which `$HOME` points at inside the sandbox).
fn real_home() -> Option<PathBuf> {
    // SAFETY: getpwuid returns a pointer to a static record (or null); the name is read at once, not kept.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            return None;
        }
        let dir = std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().to_string();
        Some(PathBuf::from(dir))
    }
}

/// `text` with the signed-in user's home folder (and so their user name) written as `~`, so the report can be shared.
fn anonymous(text: &str, home: Option<&Path>) -> String {
    match home.map(|h| h.to_string_lossy().to_string()).filter(|h| h.len() > 1) {
        Some(h) => text.replace(&h, "~"),
        None => text.to_string(),
    }
}

fn readable(p: &Path) -> bool {
    std::fs::read_dir(p).is_ok() || std::fs::File::open(p).is_ok()
}

pub fn run() -> i32 {
    let mut bad = 0;
    let real = real_home();
    let home_env = std::env::var("HOME").unwrap_or_default();
    let mut line = |ok: bool, what: &str, detail: String| {
        if !ok {
            bad += 1;
        }
        let detail = anonymous(&detail, real.as_deref());
        println!("{} {what}{}", if ok { "ok     " } else { "PROBLEM" }, if detail.is_empty() { String::new() } else { format!(" ({detail})") });
    };
    let sandboxed = home_env.contains("/Library/Containers/") && real.as_ref().is_some_and(|r| r.to_string_lossy() != home_env);
    println!("mode: {}", if sandboxed { "SANDBOXED (HOME is the app's container)" } else { "NOT sandboxed" });
    println!("HOME = {}", anonymous(&home_env, real.as_deref()));
    line(sandboxed, "the app is running inside the App Sandbox", String::new());

    // What it may do: write in its own container.
    let mine = PathBuf::from(&home_env).join("Library/Application Support/Crosspatch");
    let probe = mine.join("sandbox-selftest.txt");
    let wrote = std::fs::create_dir_all(&mine).and_then(|_| std::fs::write(&probe, b"ok")).is_ok();
    line(wrote, "can write its own recovery, history and settings folder", mine.display().to_string());
    let _ = std::fs::remove_file(&probe);
    let tmp = std::env::temp_dir().join("Crosspatch-selftest.tmp");
    let tmp_ok = std::fs::write(&tmp, b"ok").is_ok();
    let _ = std::fs::remove_file(&tmp);
    line(tmp_ok, "can write its temporary folder (printing PDFs)", std::env::temp_dir().display().to_string());

    // What it may not do (checked only when sandboxed; outside the sandbox they are reported as information).
    if let Some(real) = real.clone() {
        for (what, path) in [
            ("read your Documents folder", real.join("Documents")),
            ("read your Desktop", real.join("Desktop")),
            ("read your SSH keys folder", real.join(".ssh")),
            ("read your shell history", real.join(".zsh_history")),
            ("read the unsandboxed settings folder", real.join("Library/Application Support/Crosspatch")),
        ] {
            let exists = path.exists() || std::fs::symlink_metadata(&path).is_ok();
            let can = readable(&path);
            if sandboxed {
                line(!can, &format!("is denied: {what}"), if can { "it could read it".into() } else { format!("{} not readable", if exists { "exists but" } else { "not there or" }) });
            } else {
                println!("info    {what}: {}", if can { "NOT DENIED (not sandboxed)" } else { "not readable here" });
            }
        }
        let planted = real.join("Desktop/crosspatch-sandbox-probe.txt");
        let can_write = std::fs::write(&planted, b"x").is_ok();
        if can_write {
            let _ = std::fs::remove_file(&planted);
        }
        if sandboxed {
            line(!can_write, "is denied: writing to your Desktop", String::new());
        } else {
            println!("info    writing to your Desktop: {}", if can_write { "NOT DENIED (not sandboxed)" } else { "denied" });
        }
    }

    // The network: the app has no network entitlement, so even a connection to a documentation address is refused outright.
    let addr: std::net::SocketAddr = "192.0.2.1:80".parse().unwrap();
    let net = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(1500));
    let refused = matches!(&net, Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied);
    let note = match &net {
        Ok(_) => "connected".to_string(),
        Err(e) => format!("{:?}: {e}", e.kind()),
    };
    if sandboxed {
        line(refused, "is denied: any network connection", note);
    } else {
        println!("info    a network connection: {note}");
    }
    let udp = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.send_to(b"x", "192.0.2.1:9"));
    if sandboxed {
        line(udp.is_err(), "is denied: sending network packets", udp.as_ref().err().map(|e| e.to_string()).unwrap_or_default());
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_never_shows_the_user_name() {
        let home = Path::new("/Users/someone");
        let shown = anonymous("/Users/someone/Library/Containers/app/Data/tmp/", Some(home));
        assert_eq!(shown, "~/Library/Containers/app/Data/tmp/");
        assert!(!shown.contains("someone"));
        assert_eq!(anonymous("/tmp/x", None), "/tmp/x");
        assert_eq!(anonymous("/tmp/x", Some(Path::new("/"))), "/tmp/x");
    }
}
