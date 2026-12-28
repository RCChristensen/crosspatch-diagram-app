// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The tests that look across the whole program, one file for each area (the small tests of one piece of code sit next to that code, in a `mod tests` at the
//! bottom of its file, or in a `tests.rs` beside it for the bigger pieces). Run one area with `cargo test tests::<area>` (through `./memguard.sh`, as
//! `./check.sh` does), for example `cargo test tests::ui`.
//!
//! | Area | File | What it checks |
//! |---|---|---|
//! | `ui` | `ui.rs` | the real program driven by simulated mouse and keyboard: selecting, moving, text editing, undo, tabs, the drawing tools, file features, the close and recovery questions, every ribbon tab |
//! | `ui_lines` | `ui_lines.rs` | reshaping lines through the simulated window: dragging a stretch or the body of a line, bends, straight and right-angle lines, attaching to another side, custom paths that survive a Visio save |
//! | `ui_network` | `ui_network.rs` | the network tools through the simulated window: the From Neighbors and From Config builders, switch stacks, addresses under devices, a device's own page, the IP check and subnet windows, weak points, trace path, the right-click device tools, the cable list |
//! | `ui_workflows` | `ui_workflows.rs` | the newer features through the simulated window: tiny text, renaming and dragging pages, copy and paste between pages, the stack question for port channels |
//! | `ui_hunts` | `ui_hunts.rs` | windows that must settle to a steady size and fit the screen, windows poked and the ribbon clicked through, random use of the whole program, the language fit hunt (the driver they all use is `harness.rs`) |
//! | `languages`, `locale_files` | `languages.rs`, `locale_files.rs` | switching language never mixes things up; the language files agree with the program's text and with each other |
//! | `random_edits` | `random_edits.rs` | thousands of random edits with every newest feature, checking the drawing and every save format after each |
//! | `security` | `security.rs` | the security fixes on made-up data: secrets never leave a pasted config, files that try to read other files, zip and picture bombs, link addresses, private files |
//! | `limits` | `limits.rs` | extreme, odd and hostile values pushed through the features: every size, count and depth limit, and the biggest realistic input read in full |
//! | `guards` | `guards.rs` | every way a file can come in runs its reader under the panic guard (a forced panic ends as a message), the size limits for text drawings, settings files and clipboard pictures, and a linked picture cannot pull in the app's own files |
//! | `older_files` | `older_files.rs` | Visio drawings saved under the program's earlier names (Diagram++, DiagramCraft) read the same: glue spots on a shape's side and the maker's name |
//! | `pictures` | `pictures.rs` | every built-in page still draws the way it did (coarse picture signatures) |
//! | `compat` | `compat.rs` | the rules Visio for the web enforces, learned by comparing our files with ones real Visio wrote |
//! | `legacy_sheets` | `legacy_sheets.rs` | the old spreadsheet formats (.xls, .xlsb, .ods): real small files open, crafted bad ones (RUSTSEC-2026-0628) end as a message, size limits hold |
//! | `line_looks` | `line_looks.rs` | how lines and ports look: direct links, the box behind a line's text, the dot on a port, which way a port lets a line leave |
//! | `vendor_readers` | `vendor_readers.rs` | which vendors' pasted output each reader understands, named by vendor |
//! | `parity_batch` | `parity_batch.rs` | the features from the draw.io write-up and the Visio parity list: attached-line selection, editable PNGs, command-line export, adjust handles, tags and the rest, each under its own heading |
//! | `finishing` | `finishing.rs` | the extra line ends (circle with a plus, half circle, double arrow, cross, half arrow) and Fit Page Width |
//! | `sketch` | `sketch.rs` | the hand-drawn look, a view setting that changes only how shapes and lines are drawn on screen |
//!
//! The harness that drives the program is `harness.rs`; the window, ribbon and random-use hunts are `ui_hunts.rs`.
//! The language hunts (`every_language_fits_the_ribbon_and_the_windows` in `ui_hunts.rs`; `languages_do_not_mix_when_switching` and `an_open_window_stays_put_when_the_language_changes` in `languages.rs`) switch the whole program to each language, so they run by hand and one at a time: `cargo test languages -- --ignored --test-threads=1 --nocapture`.
//! The longer hunts are marked `#[ignore]` and run by hand: `cargo test poke_every_window_long -- --ignored` (and `click_through_the_ribbon_long`,
//! `use_the_program_long`, `monkey_long`). None of this is built into the program: this module exists only for `cargo test`, which `./audit.sh` checks.
//! Where the other tests are: the vendor layouts are in `topology/vendor_tests.rs` and `vendortables.rs`; the mouse handling in `canvas/mouse_tests.rs`;
//! the chart wizards in `wizards/tests.rs`; the network checks in `netcheck/tests.rs`; the config readers in `runconfig/tests.rs` and `vendorconfig/tests.rs`.

pub(crate) mod compat;
pub(crate) mod finishing;
pub(crate) mod guards;
pub(crate) mod harness;
pub(crate) mod languages;
pub(crate) mod locale_files;
pub(crate) mod legacy_sheets;
pub(crate) mod line_looks;
pub(crate) mod older_files;
pub(crate) mod limits;
pub(crate) mod parity_batch;
pub(crate) mod pictures;
pub(crate) mod random_edits;
pub(crate) mod security;
pub(crate) mod sketch;
pub(crate) mod ui;
pub(crate) mod ui_hunts;
pub(crate) mod ui_lines;
pub(crate) mod ui_network;
pub(crate) mod ui_workflows;
pub(crate) mod vendor_readers;
