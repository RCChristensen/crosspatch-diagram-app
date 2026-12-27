# Crosspatch security audit run book

How to audit the program, what is checked automatically every time, what is checked by a test, what is checked by hand, and what is still open. The dated results of each audit are the numbered entries in `REMAINING-ISSUES.md` (the latest full one is item 109, the assessment before publishing, with its figures in `AUDIT-2026-12-26-before-publishing.md`); this file is the checklist behind them.

## The posture being protected
The program has **no network code of any kind** and runs in the macOS App Sandbox with **no network permission**, able to touch only its own container and files the person picks. Anything that parses a file is an attack surface: every reader has a size limit, runs inside a panic guard, and has a fuzz target. Nothing may read a file without the person opening it in the app.

## Run it
| What | Command | When |
|---|---|---|
| Build, tests, clippy (app and fuzz project), `cargo deny`, then `audit.sh` | `./check.sh` | before every commit |
| The standing checks alone | `./audit.sh` (add the signed app's path to check it too) | any time |
| The signed app, as part of making an installer | `installer/build_installer.sh` runs `./audit.sh "$APP"` and **refuses to make an installer if it fails** | every release |
| Readiness for signing and notarizing | `installer/signing_check.sh` | before a real release |
| Fuzzing a reader | `./fuzz.sh <target> 600` (ten minutes) or `PLAN=$'name 600' ./fuzz_deep.sh 1` | after changing or adding a reader |
| Old build files | `installer/clean_old_builds.sh` | after a release |

## Checked automatically (a failure stops `./check.sh` or the installer)
- **Network libraries banned** in `deny.toml` (reqwest, hyper, tokio, mio, socket2, openssl, rustls, native-tls, ureq, h2, curl), enforced by `cargo deny`; `audit.sh` fails if the ban list is edited away.
- **No socket types in the program** (`TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`...) except the sandbox self-test, which uses them to prove the network is refused.
- **Entry points:** `Info.plist.template` declares no URL schemes, document types, services, extensions, Apple Events scripting or transport-security exceptions; the built bundle holds no plug-ins, XPC services, Quick Look or Spotlight importers.
- **Locked builds:** every `cargo build`, `test`, `clippy` and `deny` in `check.sh` and the installer uses `--locked`; `Cargo.lock` is in git.
- **Build scripts and proc-macros:** the crates that run code while building are exactly those in `build-script-crates.txt`; a new one fails the check until it has been looked at and added.
- **Overflow checks** are on in the release build (a number that overflows stops the program instead of wrapping), except in the spreadsheet library, which has a known overflow on damaged files and is guarded.
- **The signed app:** sandbox on; hardened runtime on; none of network.client, network.server, get-task-allow, a temporary exception, disabled library validation, unsigned executable memory, JIT or dyld environment variables; and an informational list of the system libraries it links (a networking library showing up is a warning; the installer's sandbox self-test, which shows connections being refused, is the proof).
- **Sandbox self-test** (the installer runs the app with `--sandbox-selftest`): denied are the network, sending packets, Documents, Desktop, SSH keys, shell history and the unsandboxed settings folder; allowed are only its own container and temporary folder.

- **Developer-only command-line options stay out of the app:** every one is inside the `#[cfg(debug_assertions)]` block in `src/lib.rs` (source check), the two test switches read from the environment (`CROSSPATCH_TEST_MINIMIZED`, `CROSSPATCH_SEARCH`) are read in development builds only, and the signed app, when given, holds none of the options' messages or the switches' names.
- **Test code stays out of the app:** every test module in `src/lib.rs` must be marked `#[cfg(test)]` (built only for `cargo test`), and the signed app, when given, must contain none of the test modules' names (checked with `strings`). The tests, the random-edit tests, the interface hunts and their test data are therefore never part of what is installed.

## Checked by a test (`cargo test`, so also by `./check.sh`)
- **Link addresses:** exactly which schemes are allowed (`http`, `https`, `ssh`, `sftp`, `mailto`) and a long list of refused ones (telnet, file, ftp, smb, afp, vnc, javascript, data, credentials, leading dashes), and that the link window's hint names only allowed schemes.
- **Secrets in pasted configs:** configs from all eight vendor forms (Cisco-style, Arista, Juniper, MikroTik, FortiGate, FortiSwitch, Aruba AOS-CX, ArubaOS-Switch) with made-up enable secrets, user passwords, SNMP communities, TACACS, VPN and routing keys and SSH keys are pasted; none appears in the topology, the `.diagram` file (and so the recovery copies), the `.vsdx`, draw.io, SVG, the web page, any report or the Excel workbook. *Known and by design:* an interface **description** is free text the person wrote and is copied as written.
- **XML:** a DOCTYPE with an external entity (a file on this Mac) or an expanding entity (a "billion laughs") is never resolved in draw.io, .vsdx parts, .vdx or Project XML (the reader refuses a DOCTYPE).
- **draw.io compression** (deflate, base64, percent-encoding): unpacking is limited to 256 MB and stops at the limit while unpacking, not after.
- **Zip files:** parts are counted as they unpack, not by what the file claims (a zip bomb stops at the limit); an `.xlsx` is unpacked and packed again under the same limits.
- **Pictures:** a picture whose header claims 60,000 by 60,000 pixels is refused before anything is allocated.
- **Deleted pictures:** a picture removed from the page is not in the saved `.diagram` file or the `.vsdx` (Undo still has it in the program).
- **Saving:** a `.vsdx` is built completely in memory, checked to be a readable archive, then moved into place in one step (permissions of the old file kept, no temporary file left behind); where the sandbox does not allow the temporary file beside the person's file it is written directly.
- **Size and count limits:** interfaces per device (8,192), config pastes of 60,000 entries per vendor read in seconds, Project tasks (5,000), Offset corners (80), database tables (150), SVG outlines and points, spreadsheet and CSV files (64 MB), the biggest realistic device read in full.
- **The panic guard:** every way a file comes in (File > Open, stencil import, Link Data, database and infrastructure readers, picture and EMF decoding) turns a reader panic into a message; the tests force a panic (`limits::force_reader_panics`) and check each way in (`tests/guards.rs`). Text drawings over 64 MB, a clipboard picture over 64 million pixels and oversized settings files are refused.
- **Settings:** a damaged settings file cannot give a zero, negative or non-finite grid or snap value.
- **Files the app keeps** (saved versions, recovery copies, print PDFs, settings, folder lists) are private to the account (0600 files, 0700 folders).

## Window and interface hunts (random use of the screen)
`cargo test` (in `./check.sh`, about 15 seconds together) opens every window the command search can open, clicks through every ribbon tab, and uses the whole program at random, checking after every action that nothing panics, the drawing is intact and every window settles to a steady size within the screen. Longer versions, run after adding a window, a ribbon button or an interaction: `cargo test poke_every_window_long -- --ignored`, `click_through_the_ribbon_long`, `use_the_program_long` (1 to 3 minutes each). A window that grows without end is reported with the pokes that caused it. File pickers do nothing under test and the saved-files folder is a throwaway, so these cannot touch real files.

## Monkey test (random edits)
`cargo test tests::random_edits` (in `./check.sh`, about 4 seconds) makes random edits with every newest feature on a drawing, checking after each step that every number is real and no line points at a missing shape or line, and every 60 steps saves to `.vsdx` (checked and read back), draw.io (well-formed), PDF, SVG, picture and the native file. `cargo test monkey_long -- --ignored` is the longer run (about a minute): run it after adding an editing feature, and add the new operation to `step()` in `src/tests/random_edits.rs`.

## Fuzzing (35 targets; each reader of outside data)
The full list is at the top of `fuzz.sh`; a test keeps it, `fuzz/Cargo.toml` and the plan in `fuzz_deep.sh` the same. Among them: `vsdx`, `vsdx_parts`, `vdx`, `vsd`, `vss_stream`, `drawio`, `emf`, `emf_dib`, `icon`, `sqlite` (also draws its ERD), `csv`, `workbook`, `legacy_sheets`, `stencil`, `saved_stencil` (a stencil saved in the app's own folder, then dropped on a page), `config_text` (every vendor), `diagram_json` (a native `.diagram` file taken through its link check, size check, drawing, routing and draw.io export), `server_inventory` (host printouts, inventory tables for the drift check, and the dependency and capacity readers over shape data) and the small text parsers. Latest runs: see the newest `AUDIT-*.md`. A new reader is not finished until it has a target, a seed and a ten-minute run.

## Checked by hand (not automated)
- Unsafe code: only the macOS window and save-panel glue, the clock call and the sandbox self-test, each with its reason (a lint requires one); none in new code.
- Reviewed by name, not line by line: the build scripts and proc-macros in `build-script-crates.txt`.
- The dependency tree for anything network-capable (last hand check, 2026-12-26: only `url` with `idna`, and `webbrowser`, the window toolkit's link-opener helpers, which the program never calls with a link of its own).
- **Test data is made up.** Output pasted from a real network (neighbor tables, configs, inventories) has its host names, serial numbers and addresses replaced before it becomes a test. Before publishing, and after tests are added from pasted output, search the tests and the whole history for real ones (the assessment of 2026-12-26 found a neighbor table copied from a real network, removed it and rewrote the history).

## Open
- **A closer reading of each crate's build script** (the list is enforced, the contents are not read).
- **Longer fuzz runs** on the newest readers; **real Visio and draw.io files as seeds** (needs files from you).
- **Checking saved files in desktop Visio** (needs Visio on Windows).
- **Developer ID signing and notarization** (needs an Apple Developer account); `installer/signing_check.sh` lists what is missing.
- **cargo vet / cargo geiger** (downloads; not approved; low value for window-toolkit and macOS-binding crates, which are unsafe by nature).
- **Typed text in a box** has no size limit of its own (loaded files do); the window's text box slows down long before a reader does.
- **Link schemes:** `mailto:` is allowed and `telnet://` is refused (it sends everything unencrypted); say so if either should change, and the scheme test will need the same change.
