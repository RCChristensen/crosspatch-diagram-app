# Changed files (against the source the security team reviewed)

*Kept as the record, up to 2026-12-07, of what changed after the security team's review; later changes are in `CHANGELOG.md` and in
`security-remediation/CHANGELOG.md`. File names are as they were then (`DiagramCraft.entitlements` is now `Crosspatch.entitlements`,
the vendor stencil files and their checksum list are gone since 0.10.7, and the program-wide tests live in `src/tests/`). The patch files
it names are local working files and are not part of the repository.*

The patch is `patches/0001-security-remediation.patch` (a unified diff made with `diff -ruN` against the reviewed `source/`
folder; read it as a review diff, or apply it with `patch -p0` after adjusting the path prefix). The work is now in git; the changes are grouped here by what they are for.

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
| `src/app.rs`, `src/ribbon/`, `src/main.rs`, `src/vlanview.rs` | Wiring: new state, File > Saved Copies, quit clean-up, module list |
| `src/security_tests.rs` (new), `src/ui_tests.rs`, `src/topology_tests.rs` | Regression tests on synthetic data |
| `installer/build_installer.sh`, `installer/README-install.txt`, `deny.toml`, `Cargo.toml`, `Cargo.lock` | `--locked` release build with a lock-file check, release manifest, clean-rebuild comparison, dependency checks, hardened-runtime flag, optional Developer ID signing and notarization; `libc` (already in the lock file) for local time |
| `.gitignore`, `installer/bundled-stencils.sha256` | Repository settings; the pinned hashes of the vendor stencil inputs |
| `installer/DiagramCraft.entitlements`, `installer/container-migration.plist`, `src/sandboxcheck.rs` (new), `src/macwin.rs`, `src/main.rs`, `Cargo.toml` | App Sandbox: entitlements (sandbox + user-selected files, no network), migration of earlier settings, the `--sandbox-selftest` check, links and printing through `NSWorkspace` instead of starting `/usr/bin/open` |
| `CHANGELOG.md` | The change log |

Note on 0.1.1: the only source change from 0.1.0 is the version number (`Cargo.toml`, `Cargo.lock`, one test, the change log). The
review diff above was regenerated against the reviewed `source/` folder for 0.1.1, and `patches/0001-commit.patch` is regenerated
from the local git history. Neither the build nor the installer script reads the reviewed folder; only this diff does.

# Changed files from 0.1.1 to 0.3.0 (git tags `v0.1.1` and `v0.3.0`)

The patch is `patches/0002-0.1.1-to-0.3.0.patch` (`git diff v0.1.1 v0.3.0` over `src`, `installer`, `Cargo.toml`, `Cargo.lock`, `deny.toml`
and `build.rs`; the manifest hashes the same set). 99 source files changed. Grouped by what they are for:

| File | Why |
|---|---|
| `src/netcheck/` (new; `mod.rs` the network and weak points, `paths.rs` Trace Path, `stp.rs` the spanning tree, `checks.rs` the listing checks, `actions.rs` what the buttons do, `window.rs` the window and marks, `tests.rs`), `src/pathview.rs`, `src/genview.rs` (new) | Weak points, failure test, Trace Path (shortest and spanning tree, other paths), path pages, the generated-page strip |
| `src/resilience.rs`, `src/reachability.rs`, `src/netplan.rs` (new) | Resilience Map, offline reachability from pasted configs, IP planner, config lines, drift check |
| `src/routetable.rs`, `src/vlantable.rs` (new) | Readers for a pasted `show ip route` and `show vlan brief` (capped, only the routes and VLANs kept), and the window they share |
| `src/topology.rs`, `src/runconfig.rs` | From Config / From Neighbors redesign, Add to drawn devices, several files at once, port filter, resizable windows |
| `src/vlanview.rs`, `src/areaview.rs` | VLAN view with VLAN names, IP view lanes and colors, per-area views |
| `src/canvas/menu.rs`, `src/ribbon/`, `src/panels.rs`, `src/app.rs` | Device tools menu, Network tab, generated-page tabs, new state |
| `src/examples.rs` (new), `src/templates.rs`, `examples/` | The example network and template search (made-up data only) |
| `src/fuzzing.rs`, `fuzz/`, `fuzz.sh`, `fuzz_deep.sh` | Five more fuzz targets and the unattended deep run |
| `src/limit_tests.rs`, `src/security_tests.rs`, `src/ui_tests.rs`, `memguard.sh`, `check.sh` | Limit tests, regression tests for the five fuzz finds and five limit finds, the memory guard |
| `src/emf.rs`, `src/stencils.rs`, `src/sqlite.rs`, `src/limits.rs`, `src/model/`, `src/datalink.rs`, `src/ipcheck.rs` | Fixes found by fuzzing and limit tests (bounded values, guarded icon drawing, panic-safe spreadsheet reader) |
| `Cargo.toml`, `Cargo.lock`, `src/appicon.rs` | Version 0.3.0; release overflow checks; calamine exemption |

Renamed 2026-12-05 (no change in behavior): `features.rs` is now `findlayers.rs` (find and replace, shape data, comments, layers), `features2.rs` is `datalink.rs` (containers, data graphics, spreadsheet links), `features3.rs` is `netdocs.rs` (port labels, link types, legend, title block, cable and inventory reports) and `features4.rs` is `pictureio.rs` (pictures in and out, data editing, Excel workbook). Older entries in the change log and patches use the old names.

Added 2026-12-05 (0.4.0): `installer/AppIcon-512.png` (the Dock icon, from `AppIcon.icns`), set in `src/lib.rs`; `src/undolist.rs`, `src/commands.rs` (command search only), `src/appearance.rs` (light and dark colors, Match system, button names for screen readers; moved out of `app.rs` and `commands.rs`), `src/erd.rs`, `src/editpoints.rs`, `src/svgshapes.rs`, `src/cropping.rs`, `src/viewmarks.rs` (also Zoom to Selection, moved from `commands.rs`), `src/picture_tests.rs` with `src/testdata/picture_signatures.txt`, `installer/signing_check.sh`; changed: `src/datalink.rs` (list containers), `src/compare.rs` (merge), `src/app.rs` (appearance, button names), `src/privacy.rs` (four settings), `src/canvas.rs` and `src/canvas/draw.rs` (Edit Points, rulers), the ribbon tabs (new buttons).

Added 2026-12-05 (after 0.4.0, working copy): `src/vendorconfig.rs` (+ `vendorconfig/tests.rs`), `src/lineroles.rs`, `src/numbering.rs`, `src/docinfo.rs`, `src/gridsettings.rs`, `src/picadjust.rs`, `src/msproject.rs`, fuzz target `fuzz/fuzz_targets/msproject.rs` and `svg_shapes.rs`; changed: `src/shapeops.rs` (Trim, Offset), `src/pagelinks.rs` (more links), `src/model.rs` (document properties, arrow size, bullet look, more links, Bates), `src/printing.rs` (fit to sheets, page breaks), `src/pdf.rs` (rich text), `src/ops.rs` (move page), `src/fields.rs` (Bates), `src/templates.rs` (Venn), `src/validate.rs` (UML rules).

Added 2026-12-05 (audit): `audit.sh`, `security-remediation/AUDIT-RUNBOOK.md`, `security-remediation/build-script-crates.txt`; changed: `deny.toml` (network ban list), `check.sh`, `installer/build_installer.sh` (runs audit.sh on the signed app), `src/privacy.rs` (`write_replacing`), `src/vsdx_write.rs`, `src/drawio_write.rs`, `src/ops.rs` (saves), `src/model.rs` (`prune_unused_images`), `src/pagelinks.rs` (hint, scheme test), `src/runconfig.rs` and `src/vendorconfig.rs` (interface limit).

Split 2026-12-06 (no change in behavior): `src/model.rs`, `src/ops.rs`, `src/canvas.rs`, `src/runconfig.rs`, `src/vsdx_read.rs` and `src/wizards.rs` are now folders (`src/model/`, `src/ops/`, `src/canvas/`, `src/runconfig/`, `src/vsdx_read/`, `src/wizards/`). Older entries in the change log and patches use the old file names.

Added 2026-12-07 (Servers tab): `src/servers/` (`mod.rs`, `inventory.rs`, `drift.rs`, `deps.rs`, `capacity.rs`), `src/ribbon/servers.rs`, `fuzz/fuzz_targets/server_inventory.rs`; changed: `src/lineroles.rs` (Depends On role), `src/app.rs` and `src/ribbon/mod.rs` (Servers tab), `src/findlayers.rs` (window state), `src/commands.rs` (command search entries), `src/fuzzing.rs`, `fuzz/Cargo.toml`, `fuzz.sh`, `fuzz_deep.sh`, `src/ui_tests.rs` (tab lists), `ROADMAP.md`, `CHANGELOG.md`.

Added 2026-12-07 (after the Servers tab): `src/smartguides.rs`, `src/lanes.rs`, `src/rulerguides.rs`, `src/linelabels.rs`, `src/diagramtools.rs`, `src/arrayshapes.rs`, `src/blockselect.rs`, `src/servers/example.rs`, `src/monkey_tests.rs`, `src/canvas/mouse_tests.rs`, `src/ribbon/servers.rs`, `UI-REVIEW.md` (on hold), `examples/example-servers*`, `examples/example-host-*`; changed: `src/canvas/mouse.rs`, `hits.rs`, `draw.rs`, `src/render.rs`, `src/pdf.rs`, `src/export.rs`, `src/model/{style,connector,page}.rs`, `src/lineroles.rs`, `src/templates.rs`, `src/ops/{edit,shortcuts}.rs`, `src/vsdx_write.rs`, `src/help.rs`, `src/commands.rs`, `src/arrange.rs`, `src/viewmarks.rs`.

