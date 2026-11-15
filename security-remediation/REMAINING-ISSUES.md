# Remaining issues and decisions

1. **Commit and tag are local only.** The source is committed in the local repository in the `app` folder and tagged `v0.1.1` (an earlier `v0.1.0` tag is superseded)
   (nothing was pushed anywhere). Decide where the repository should live; the release manifest cites the commit.
2. **`bundled-stencils/` inputs.** The ten files are pinned by SHA-256 in `installer/bundled-stencils.sha256`; the release script
   refuses to build unless the folder matches it exactly, and the manifest lists the hashes. The files are kept out of the
   repository. Whether the Cisco, Fortinet and Palo Alto files may be redistributed (and so whether they should be stored with
   the code or supplied separately) is for you to confirm.
3. **Dependency checks run once; keep running them.** `cargo deny` (advisories, bans, licences, sources) passes on the locked
   dependencies, after two triaged licence findings (our own crate marked private; the Ubuntu Font Licence on egui's fonts
   allowed deliberately, notice in the installer read-me). The script runs it on every release, and advisories change over
   time, so a future finding must be triaged then. `cargo audit` was not run (cargo-deny covers the advisory database).
4. **Signing and notarization.** Release builds are ad hoc signed with the hardened-runtime flag and the sandbox entitlements. A
   Developer ID signature and notarization (`SIGN_IDENTITY` and `NOTARY_PROFILE` in the script, untried here) are separate decisions.
   The app **is now sandboxed** (own container, files you choose, no network entitlement); see CHANGELOG section 6.
   **Manual test reported by the person (9 Nov 2026):** they opened the app from the Craft Anything UI and were able to import
   stencils, open .vsdx files and save files. This is the person's own report, not a recorded test run, and it doesn't say whether
   the build launched was the signed, sandboxed one; confirm that when the test plan is run. Open points: the migration of the
   earlier unsandboxed settings is untested; drag and drop, printing to Preview and clicking a link were not reported as tried
   inside the sandbox, so try each once on the sandboxed build; and a sandboxed app signed ad hoc can't be tested through
   Gatekeeper or the Mac App Store.
   Apple may also want `com.apple.security.print` if printing through the system print panel is ever added (it isn't used now).
5. **Reproducibility.** One clean rebuild on this Mac gave a byte-identical executable. That is one observation on one machine and
   toolchain, not a guarantee; the DMG itself (compression, time stamps) is not claimed to be identical.
6. **Behaviour change to confirm.** Don't Save now keeps nothing, which removes the earlier "bring back a drawing I closed without
   saving" safety net. Crash recovery (default on) and the hand-made File > Save a Version remain.
7. **Version History is off by default.** People who relied on it must turn it on in File > Saved Copies.
8. **Confirm-before-open applies per link per session**, including links in drawings the person made themselves in an earlier
   session. A "trust this file" memory was deliberately not added.
9. **Author name.** Comments and the title block take the macOS user name (`$USER`) as the author (review item 2f). Not changed;
   decide whether it should be blank by default.
10. **Hidden developer switches** (`DIAGRAMCRAFT_SEARCH`, `VSS_*`, `--vss-dump`, `--to-pdf`...) remain in the release program. They
    are local and unprivileged, and can be removed from release builds if the team asks.
11. **Size limits are generous on purpose** (1 GB unpacked in all, 256 MB per part, 512 MB on disk) so real vendor stencil packs
    still import; a smaller budget needs a look at the largest real files. Excel and CSV imports go through a third-party reader
    (`calamine`) with its own limits and were not changed.
12. **`ssh://user@host`** keeps working (a user name is allowed; a password is not). Whether the registered handler treats an odd
    host safely still needs the handler test in TEST-PLAN-APPROVED-MAC.md.
13. **Telnet links** are no longer allowed. Existing ones are removed when a drawing is opened, and the count is shown.
14. **New file readers and interpreters (added after the review; need a look).** (a) A read-only SQLite file reader (`sqlite.rs`) parses an untrusted database file by hand: every offset and length is checked and it is tested with cut-short, scrambled and self-referencing files, but it has not had an outside review or fuzzing run. (b) The ShapeSheet formula evaluator (`shapesheet.rs`) and (c) the macro runner (`macros.rs`) are the app's own small interpreters: no outside code, files, network or processes are reachable from them (formulas can only read and change shapes on the page; macros only call the app's own editing commands), expressions are depth- and length-limited, and a macro file in the settings folder is size-limited and ignored if damaged. Drawings from other people can carry formulas, which run when the drawing is opened; if that is not wanted, a switch to ignore formulas in opened files is a small change.
15. **No new outside components.** None of the additions in this round added a crate to `Cargo.lock`, so the dependency review and `cargo deny` result stand. No network code was added; the app's entitlements are unchanged.
16. **Fonts (added after the review).** A font list was added (`FONT-LICENSING.md`). The app still ships only the fonts inside egui; Mac system fonts are read at run time to draw on screen and never copied or embedded in the app, drawings or exports. System font files are parsed by the toolkit's font code (trusted Apple files, size-limited). Confirm the licence wording for the Monotype/Microsoft-named system fonts if the app is ever distributed beyond your own Macs.
17. **Licensing checklist (added after the review).** `LICENSING.md` lists what to comply with. Done: third-party licence texts are generated and put in the disk image; `cargo deny check licenses bans sources` passes; no GPL-family package is used (dual-licensed ones are used under their permissive choice). For you to decide: whether the Cisco, Fortinet and Palo Alto stencil files may be redistributed (item 2 above), the source licence for the project's own code, and a one-time legal look at the system-font and trademark wording if the app is ever shared beyond your own Macs.
18. **Security audit of 2026-11-15: what was fixed and what was left.** Fixed, each with a test in `security_tests.rs` (or `shapesheet.rs`):
    F1 a formula can no longer build text over 10,000 characters (checked on every formula result and when stored); F2 a bitmap's palette in an
    EMF picture is capped to its bit depth; F3 groups nested deeper than 64 levels are cut off when a .vsdx or .vdx is read, and the open
    message says "some nested groups were not loaded"; F4 the .vdx reader no longer accepts a DTD (entity definitions); F5 a compressed
    draw.io body cannot unpack past 256 MB; F6 the old binary Visio reader caps each unpacked stream and the whole file; F7 one recalculation of
    formulas is held to a work budget, so a drawing with thousands of formulas cannot freeze the window; F10 the save panel's popup is
    detached from its target before the target is dropped; F11 the step that reads a file is wrapped, so a reader that panics shows
    "the reader failed on this file (message)" in the open message instead of ending the app.
    Not changed, on your instruction: F8 (Refresh Data reads the path stored in an opened drawing; the sandbox limits where that can reach),
    F9 (a crafted SQLite file can make Link Data slow by sharing overflow pages between rows), F12 (diagnostic command-line switches and
    environment variables remain in the release program) and F13 (each picture may briefly use up to 512 MB). A stack overflow cannot be caught,
    so F3's depth cap, not F11's guard, is what protects against deeply nested files.
19. **Follow-up to the audit (same day).** (a) Numbers read from .vsdx, .vdx and .drawio files no longer accept NaN or infinity (`limits::finite_f32`), and positions, sizes, angles, font sizes and line widths are also held to +/- 10,000,000 (`limits::bounded_f32`): a value like 1e38 used to pass and turn into infinity when converted to page pixels. (b) A formula answer that is infinite or NaN is refused. (c) The old binary .vsd reader no longer takes a NaN or infinite line width. Not changed: the .vsd page scale ratio (`vss_convert.rs`, page/drawing scale) can still be huge or tiny when both numbers are finite, and finite but enormous (1e300) values in .vsd geometry are only checked for being finite.
20. **.vsd follow-up (same day).** The old binary Visio reader now holds every position, size, angle and line width to +/- 10,000,000 (`fin` uses `limits::bounded_f64`), and the page scale ratio is 1 unless both scales are finite and above zero and their ratio is between 1/1,000,000 and 1,000,000. This closes the two gaps listed in item 19. Not checked beyond that: the file's own sizes inside pictures, and numbers in .vsd records the converter does not read.

