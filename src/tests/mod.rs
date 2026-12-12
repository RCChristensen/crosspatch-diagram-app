//! The tests that look across the whole program, one file for each area (the small tests of one piece of code sit next to that code, in a `mod tests` at the
//! bottom of its file, or in a `tests.rs` beside it for the bigger pieces). Run one area with `cargo test tests::<area>` (through `./memguard.sh`, as
//! `./check.sh` does), for example `cargo test tests::ui`.
//!
//! | Area | File | What it checks |
//! |---|---|---|
//! | `ui` | `ui.rs` | the real program driven by simulated mouse and keyboard: selecting, moving, text editing, undo, tabs, every ribbon tab, windows that must settle to a steady size, random use of the whole program |
//! | `random_edits` | `random_edits.rs` | thousands of random edits with every newest feature, checking the drawing and every save format after each |
//! | `security` | `security.rs` | the security fixes on made-up data: secrets never leave a pasted config, files that try to read other files, zip and picture bombs, link addresses, private files |
//! | `limits` | `limits.rs` | extreme, odd and hostile values pushed through the features: every size, count and depth limit, and the biggest realistic input read in full |
//! | `pictures` | `pictures.rs` | every built-in page still draws the way it did (coarse picture signatures) |
//! | `compat` | `compat.rs` | the rules Visio for the web enforces, learned by comparing our files with ones real Visio wrote |
//! | `legacy_sheets` | `legacy_sheets.rs` | the old spreadsheet formats (.xls, .xlsb, .ods): real small files open, crafted bad ones (RUSTSEC-2026-0628) end as a message, size limits hold |
//! | `vendor_readers` | `vendor_readers.rs` | which vendors' pasted output each reader understands, named by vendor |
//!
//! The longer hunts are marked `#[ignore]` and run by hand: `cargo test poke_every_window_long -- --ignored` (and `click_through_the_ribbon_long`,
//! `use_the_program_long`, `monkey_long`). None of this is built into the program: this module exists only for `cargo test`, which `./audit.sh` checks.
//! Where the other tests are: the vendor layouts are in `topology/vendor_tests.rs` and `vendortables.rs`; the mouse handling in `canvas/mouse_tests.rs`;
//! the chart wizards in `wizards/tests.rs`; the network checks in `netcheck/tests.rs`; the config readers in `runconfig/tests.rs` and `vendorconfig/tests.rs`.

pub(crate) mod compat;
pub(crate) mod legacy_sheets;
pub(crate) mod limits;
pub(crate) mod pictures;
pub(crate) mod random_edits;
pub(crate) mod security;
pub(crate) mod ui;
pub(crate) mod vendor_readers;
