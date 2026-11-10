# Changed files (against the source the security team reviewed)

The patch is `patches/0001-security-remediation.patch` (a unified diff made with `diff -ruN` against the reviewed `source/`
folder; read it as a review diff, or apply it with `patch -p0` after adjusting the path prefix). There is no git history to
turn into commits (see REMAINING-ISSUES.md), so the changes are grouped here by what they are for.

| File | Why |
|---|---|
| `src/privacy.rs` (new) | The Saved Copies window and settings (crash recovery on, Version History off), delete all / one drawing's copies, owner-only file helpers, the print-file folder, text wiping |
| `src/recovery.rs` | Don't Save keeps no copy; copies an earlier build kept for Don't Save are deleted; 14-day expiry for all copies; private files; crash-recovery switch |
| `src/history.rs` | History only when enabled; 20 versions / 90 days; pruned at start-up; private files; in-process time instead of `date`; delete one drawing's versions |
| `src/tabs.rs`, `src/ops.rs` | Don't Save rewrites the recovery state; History only when enabled; links checked when a file is opened |
| `src/pagelinks.rs` | One strict address validator (no telnet, no passwords, no leading dash, real host and port); confirm-before-open for stored links; links checked on load; absolute `/usr/bin/open` |
| `src/vsdx_write.rs`, `src/drawio_write.rs` | Invalid links are never written to exports |
| `src/vsdx_read.rs`, `src/limits.rs`, `src/stencils.rs` | Shared archive budget (size on disk, part count, per-part and total unpacked bytes counted while reading); stencil ZIPs refused whole; SVG outside references refused |
| `src/export.rs` | The SVG reader never loads files |
| `src/topology.rs`, `src/runconfig.rs` | The Include switches (IP addresses, ports, descriptions, VLANs) govern the stored data on shapes and links; the "what will be kept" list; paste and undo-state wiping |
| `src/printing.rs` | Unique owner-only print PDF, opened through the system (no program started) |
| `src/app.rs`, `src/ribbon.rs`, `src/main.rs`, `src/vlanview.rs` | Wiring: new state, File > Saved Copies, quit clean-up, module list |
| `src/security_tests.rs` (new), `src/ui_tests.rs`, `src/topology_tests.rs` | Regression tests on synthetic data |
| `installer/build_installer.sh`, `installer/README-install.txt`, `deny.toml`, `Cargo.toml`, `Cargo.lock` | `--locked` release build with a lock-file check, release manifest, clean-rebuild comparison, dependency checks, hardened-runtime flag, optional Developer ID signing and notarization; `libc` (already in the lock file) for local time |
| `.gitignore`, `installer/bundled-stencils.sha256` | Repository settings; the pinned hashes of the vendor stencil inputs |
| `installer/DiagramCraft.entitlements`, `installer/container-migration.plist`, `src/sandboxcheck.rs` (new), `src/macwin.rs`, `src/main.rs`, `Cargo.toml` | App Sandbox: entitlements (sandbox + user-selected files, no network), migration of earlier settings, the `--sandbox-selftest` check, links and printing through `NSWorkspace` instead of starting `/usr/bin/open` |
| `CHANGELOG.md` | The change log |

Note on 0.1.1: the only source change from 0.1.0 is the version number (`Cargo.toml`, `Cargo.lock`, one test, the change log). The
review diff above was regenerated against the reviewed `source/` folder for 0.1.1, and `patches/0001-commit.patch` is regenerated
from the local git history. Neither the build nor the installer script reads the reviewed folder; only this diff does.
