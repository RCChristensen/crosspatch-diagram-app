# DiagramCraft change log

## Unreleased (after 0.5.0, 2026-12-06)

Code: `model.rs`, `ops.rs`, `canvas.rs`, `runconfig.rs`, `vsdx_read.rs` and `wizards.rs` are folders of smaller files (no change in behaviour). Libraries: `cargo update` in the app and the fuzz project (28 packages in the app, none new to the target; no advisory, no new build script). Five licences no dependency carries were taken off the allowed list in `deny.toml`. No new direct dependency.

## 0.5.0 (installer `dist/DiagramCraft-0.5.0.dmg`, tag `v0.5.0`, 2026-12-06)

0.4.0 plus the work below. **No new libraries, no network code, no new entitlement.** A patch of what changed since 0.4.0 is `patches/0009-0.4.0-to-0.5.0.patch`. Test count 589.

Security: `audit.sh` standing checks (network libraries banned, no entry points, locked builds, build-script list, signed-app entitlements) run by `check.sh` and the installer; a deleted picture is no longer saved in a `.diagram`; `.vsdx`, `.diagram` and draw.io saves replace the file in one step; the link window no longer offers `telnet://`; interface lists are limited to 8,192 per device; settings files are private; tests for secrets in pasted configs, DOCTYPE entities and picture bombs; audit run book.

Also: Trim and Offset Outline (Home > Operations); Number Shapes; File > Properties (document properties in .vsdx); several links per shape; Grid and Snap settings; arrowhead sizes; Adjust Picture; four bullet looks; move pages, page breaks view and fit-to-sheets printing; Microsoft Project XML files for the Gantt wizard. No new libraries, no network code.

From Config reads Arista, Aruba (AOS-CX and ArubaOS-Switch), Juniper (set and braces forms), MikroTik, FortiGate and FortiSwitch configs; PDF exports and prints draw rich text (bold, colour, size, underline, bullets, numbers, indent); Insert > Line Roles for sequence diagrams and BPMN (with Add Message between lifelines and a pool check). No new libraries, no network code. The `{bates}` field takes a prefix and a first number (Header & Footer); two- and four-set Venn templates; a UML basics rule preset; an Expected neighbours sheet in the Excel workbook and a CSV export. Test count 580.

## 0.4.0 (installer `dist/DiagramCraft-0.4.0.dmg`, tag `v0.4.0`, 2026-12-05)

0.3.5 plus the work below. **No new libraries, no network code, no new entitlement.** A patch of what changed since 0.3.5 is `patches/0008-0.3.5-to-0.4.0.patch`. Added: Undo List and Back to Saved; Cmd-K command search; Zoom to Selection; Overview map and named views; Edit Points; list containers; ERD from a database file; Take theirs / Bring in / Take all when comparing drawings; Insert > Picture, SVG as Shapes and Crop Picture; dark appearance with Match system; centimetre rulers; a welcome tour (once); names and focus outlines on hand-drawn buttons for VoiceOver and the keyboard; a permanent picture test; `installer/signing_check.sh`. Also (earlier the same day, committed): `.xls`, `.xlsb` and `.ods` are refused (RUSTSEC-2026-0628), spreadsheet and CSV files are size-limited and an `.xlsx` is unpacked under counted limits, `pin-project-lite` moved off a withdrawn release, and the four `features*` files were renamed (`findlayers`, `datalink`, `netdocs`, `pictureio`). The running app now gives the Dock the same picture that is inside its Applications-folder icon (`installer/AppIcon-512.png`, taken from `AppIcon.icns`), so the two agree. Test count 541.

## 0.3.5 (installer `dist/DiagramCraft-0.3.5.dmg`, tag `v0.3.5`)

0.3.4 plus updated libraries. **No change to the program's own code except the version number; no new direct dependency, no network code, no new entitlement.**
`cargo update` (the only download, from the public Rust registry, on the owner's request to check for updates) moved 49 packages to their newest compatible versions,
among them `zip` 9.2.2 to 9.9.0, `webbrowser` 1.2.6 to 1.2.8 (the window toolkit's link opener), `wgpu` and its parts 30.0.1 to 30.0.2, `uuid`, `toml_edit`, `zerocopy`,
`zlib-rs`, `syn`, `winnow` and others, added two small packages (`zeroize`, `zeroize_derive`) and dropped two (`wasip2`, `wit-bindgen`; WebAssembly only). The whole check
passed afterwards: the build, 511 tests, clippy with warnings as errors and `cargo deny` (no advisory, licences and sources fine). The software bill of materials in the disk
image and its hash in the release manifest are the record of exactly what is inside. A patch of what changed since 0.3.4 is `patches/0007-0.3.4-to-0.3.5.patch`
(`Cargo.lock` and the version).

## 0.3.4 (installer `dist/DiagramCraft-0.3.4.dmg`, tag `v0.3.4`)

0.3.3 plus window and ribbon changes only. **No network code, no new dependency, no new entitlement, nothing new stored or read.** Drawing code and layout only: the ribbon is
a flat white band like desktop Visio's (one word, `FLAT_RIBBON` in `ribbon.rs`, switches back); Shape Styles is one row of swatches with an Effects menu; the Home tab
fits a 1440-point window (Draw menu, Lock and Group in one column, Styles with Fill and Line) and the ribbon shows scroll arrows when a tab is still wider than the window;
the font colour button is a red A over a bar in the text's colour; a closed Shapes or Format Shape panel leaves a slim tab on its edge that opens it again. Tested by
`every_ribbon_tab_fits_a_1440_point_window_without_scrolling` and `a_closed_side_panel_leaves_a_tab_on_the_window_edge_that_opens_it_again` (511 tests in all).
A patch of what changed since 0.3.3 is `patches/0006-0.3.3-to-0.3.4.patch`.

## 0.3.3 (installer `dist/DiagramCraft-0.3.3.dmg`, tag `v0.3.3`)

0.3.2 plus the dependency fix. **No network code in the program, no new dependency (two were updated), no new entitlement.** The only change is `Cargo.lock`
(`url` 2.5.8 to 2.5.9 and `form_urlencoded` 1.2.2 to 1.2.3, fixing RUSTSEC-2026-0592; CHANGELOG 5.3 under 0.3.2) and the removal of the `deny.toml` exception
that had been written for it. `cargo deny` reports no advisory. A patch of what changed since 0.3.2 is `patches/0005-0.3.2-to-0.3.3.patch`.

## 0.3.2 (installer `dist/DiagramCraft-0.3.2.dmg`, tag `v0.3.2`)

0.3.1 plus a full fuzz run and one fix. **No network code, no new dependency, no new entitlement.** Source: the tag `v0.3.2`; the release manifest records the commit and the hashes. A patch of what changed since 0.3.1 is `patches/0004-0.3.1-to-0.3.2.patch`.

| # | What changed | Security relevance | Where | Tested by |
|---|---|---|---|---|
| 5.1 | **Full fuzz run** (24 targets, about 25 target-hours, 5 at a time): the 19 earlier targets plus five for the newer readers (`route_table`, `vlan_table`, `if_status`, `directory`, `reachability`), each started from good examples. **One find, fixed:** an EMF picture whose pen scales to an outline thousands of times wider than the picture made the painter (tiny-skia) assert, the same kind of failure as the fifth find of the last run but through the stroke path instead of the fill path. The pen width is now held to 4,000 pixels and a mitre spike to 20 widths. A 15-minute recheck of that target, and the fuzzer on both crash inputs, found nothing | A crafted EMF picture inside a drawing or stencil could end the program (the picture code is guarded, but the painter's assert is raised inside it); the new readers saw no find in 1,200 to 1,800 seconds each | `emf.rs`, `fuzzing.rs`, `fuzz/` | `security_tests::fuzz_find_an_emf_pen_far_wider...` (the fuzzer's own input) |
| 5.2 | **Root model search** in From Neighbors and From Config: typing part of a stencil name ("9500") now suggests the models that contain it (C9500-24Y4C), not only those that start with it; up to ten suggestions | None (a list of names the app already has) | `topology/build.rs` | `topology::tests::a_typed_model_that_misses...` |
| 5.3 | **Dependency advisory fixed (2026-11-23):** RUSTSEC-2026-0592, a stack overflow in `Url::origin()` of the `url` crate (2.5.8, pulled in by the link-opening library of the window toolkit). Neither the program nor that library calls that function, but `url` was updated to 2.5.9 (and `form_urlencoded` to 1.2.3, its own dependency) with `cargo update -p url`, the only download, from the public Rust registry, with the owner's go-ahead; the `deny.toml` exception that had been written for it was removed. `cargo deny` is clean again | Removes a crash in a library the program does not use in that way | `Cargo.lock`, `deny.toml` | `./check.sh` (cargo deny) |

## 0.3.1 (installer `dist/DiagramCraft-0.3.1.dmg`, tag `v0.3.1`)

0.3.0 plus the work since. **Still no network code, no new dependency, no new entitlement and no new place the app stores anything.** The exact
source is the tag `v0.3.1`; the release manifest records the commit and the hashes of the source tree, `Cargo.lock`, the program and the disk image.
A patch of what changed since 0.3.0 is `patches/0003-0.3.0-to-0.3.1.patch`.

| # | What changed | Security relevance | Where | Tested by |
|---|---|---|---|---|
| 4.1 | **New checks and readers:** Trace Path by VLAN, by spanning tree or by routing tables (and the Routing table of a device is read by Reachability too); Trunk Check, Spanning Tree view, Uplink Load (with link speeds from `show interfaces status`, hand-set speed and duplex in configs, and a right-click Set link speed); select downstream / within N hops; Set as spanning tree root; a Routing table, VLAN table and interface status paste window | The three pastes read only routes, VLAN numbers and names, and port, state and speed; capped (5,000 routes, 4,094 VLANs, 50,000 ports); wiped and forgotten when the window closes; read once per change of text, not on every refresh | `netcheck/`, `routetable.rs`, `vlantable.rs`, `ifstatus.rs`, `reachability.rs`, `runconfig.rs` | their own tests and `limit_tests.rs` (60,000-line pastes, 2 MB lines, junk, 2,000-device chains and rings, a 200-switch mesh) |
| 4.2 | **Compare Tabs** (planned, as-built and actual in tabs; a new tab shows the delta) and an **Active Directory diagram** from a table; virtual switch, port group and virtual NIC stencils | In memory only; the tabs compared are not changed; the directory reader is limited to 1,500 rows and tested with 3,000-part names | `deltatabs.rs`, `wizards.rs`, `icons/facilities.rs` | `deltatabs::tests`, `wizards::tests`, `limit_tests.rs` |
| 4.3 | **What survives in a Visio file:** a data value's line breaks, a page's network design and its watermark were lost in .vsdx; now kept (draw.io keeps the data, not those two) | Line breaks are written as character references, so a value can no longer break out of an attribute | `vsdx_write.rs` | `limit_tests::what_the_network_features_keep_survives...` |
| 4.4 | **Speed:** lines far from the screen are no longer routed (a lookup that walked the whole shape list for every line made a 20,000-device drawing take about 0.4 s a frame; now milliseconds), shapes off the screen are not drawn, port labels reuse the routed paths | None; drawing only | `model.rs`, `canvas.rs`, `features3.rs` | `limit_tests::a_big_drawing_zoomed_in...` |
| 4.5 | **Look and tidy:** pop-up windows are cards with a blue title bar; File tab regrouped (one Export menu); More Checks menu; `netcheck.rs` and `topology.rs` split into folders of smaller files | None | `app.rs`, `ribbon.rs`, `netcheck/`, `topology/` | the whole suite (508 tests) |

Not changed, and still open: see REMAINING-ISSUES.md items 36 to 39.

## 0.3.0 (network analysis release; installer `dist/DiagramCraft-0.3.0.dmg`, tag `v0.3.0`)

Version 0.1.1 plus the network analysis work. **No network code, no new dependency, no new entitlement, no new place the app stores
anything.** Everything in the 0.1.0 and 0.1.1 sections below still holds; the sandbox self-test on this build passes (see TEST-RESULTS.md).
The exact source is the tag `v0.3.0` (commit cited in the release manifest, which also records the hashes of the source tree, `Cargo.lock`,
the program and the disk image). A patch of everything that changed since 0.1.1 is `patches/0002-0.1.1-to-0.3.0.patch`; the changed
files and why are in CHANGED-FILES.md. Each item is **Done** (changed and tested) unless it says otherwise.

| # | What changed | Security relevance | Where | Tested by |
|---|---|---|---|---|
| 3.1 | **Network tab:** Find Weak Points, Failure Test, Resilience Map, Reachability, IP Planner, Config Lines, Drift Check | Read the drawing (and text already pasted) in memory only; iterative graph searches (no recursion); results capped at 300-400 lines; an analysis that fails shows a message instead of ending the program (`guarded`) | `netcheck.rs`, `resilience.rs`, `reachability.rs`, `netplan.rs` | `netcheck::tests`, `limit_tests` (2,000-device chain on a small stack, 10,000-device drawings) |
| 3.2 | **Trace Path:** click two devices; shortest or spanning-tree logic; up to three other paths that share no link; "Draw this path on a new page" | In memory; a path page is refused past 400 devices; the page is a copy of drawing data (device fields, link data) like any generated page | `netcheck.rs`, `pathview.rs` | `netcheck::tests`, `pathview::tests`, `limit_tests` (2,000-hop rings, 200-switch full mesh) |
| 3.3 | **Generated pages** (VLAN, IP / subnet, per-area, path) marked, with a strip to go back or remove them; IP view lanes | Drawing code only; removing generated pages is undoable | `genview.rs`, `vlanview.rs`, `areaview.rs`, `panels.rs` | `genview::tests`, `vlanview::tests`, `limit_tests` (120 routers x 300 subnets) |
| 3.4 | **From Config / From Neighbors redesign;** "Add to drawn devices" (configs go into the data of devices already drawn by hostname); several files at once | Same guarded config reader as before. Files are only the ones the person picks; each is limited to 16 MB; a paste is still wiped when the window closes. "Add to drawn devices" writes only the fields the Include switches allow | `topology.rs` | `ui_tests::from_config_can_put_configs_on_drawn_devices...`, existing include/wipe tests in `security_tests.rs`, `limit_tests` (300 configs onto 5,000 devices) |
| 3.5 | **Right-click > Device tools:** neighbors, running config, **routing table**, **VLAN table**, subnet, ports, stacks, **set spanning tree root**, rack equipment | Two new pasted-text readers (`show ip route`, `show vlan brief`): they read only route prefixes, next hops, exit interfaces, VLAN numbers and names; capped at 5,000 routes / 4,094 VLANs; the paste is overwritten when the window closes; nothing else in the paste is kept | `routetable.rs`, `vlantable.rs`, `canvas/menu.rs`, `netcheck.rs` | `routetable::tests`, `vlantable::tests`, `limit_tests` (60,000-line pastes, 2 MB lines, binary junk) |
| 3.6 | **Example network** (File > From Template) and the files in `examples/` | Entirely made-up names and documentation or private addresses; no real configuration | `examples.rs` | `examples::tests` |
| 3.7 | **Fuzz targets** `config_text`, `subnet_input`, `icon`, `vss_stream`, `emf_dib` (19 in all) and five bugs they found, fixed in the 0.1.1-to-0.3.0 period | Crafted files could end the program or allocate billions of pixels (item 29 of REMAINING-ISSUES) | `src/fuzzing.rs`, `fuzz/` | regression tests in `security_tests.rs` |
| 3.8 | **Limit tests** (`limit_tests.rs`) and `memguard.sh`: five bugs fixed (control characters in exports, dashes on huge shapes, absurd font sizes, extreme zoom, unbounded undo memory) and, in the last round, a trace list that could not scroll and path pages without a size limit | Hostile or huge input gives a message or a result, never a panic or runaway memory | `limit_tests.rs`, `memguard.sh` | the tests themselves |
| 3.9 | **Release build:** number overflows stop the program instead of wrapping (file readers are guarded; one dependency exempt); undocumented `unsafe` is a lint error; the installer script scans the finished program for the user name, home folder, build folder, Mac name and git e-mail and refuses to package it if any is found | Hardening and anonymity (items 21 and 25 of REMAINING-ISSUES) | `Cargo.toml`, `check.sh`, `installer/build_installer.sh` | `./check.sh`, the installer's own scan |

Not changed, and still open (details in REMAINING-ISSUES.md): Developer ID signing and notarization; a test of the sandboxed build at the
screen on a clean Mac; real Visio and draw.io files as fuzz seeds; the routing table and VLAN table are stored on devices but the path
logic does not read the routing table yet.

## 0.1.1 (sandbox and clean-up release)

The version number moves from 0.1.0 to 0.1.1 because the program changed after the first installer was made: it now runs in the
macOS App Sandbox (own container, no network entitlement), its files live in one place, links open through the system
(`NSWorkspace`) instead of a started program, and the recovery window text matches. Everything listed under 0.1.0 below is in
this release. The installer is `dist/DiagramCraft-0.1.1.dmg`; its manifest cites the commit and the tag `v0.1.1`.

## 0.1.0 (security remediation, after the review of the first 0.1.0 build)

Tracks each item of the "DiagramCraft Security Remediation Handoff" against what changed, where, and how it was tested.
All tests use synthetic data (made-up host names, documentation addresses and marker words). Nothing real was used.
Status: **Done** = changed and tested; **Partly** = changed, with a stated limit; **Not done** = needs a decision or a tool this
Mac didn't have. A copy of this log, the patch against the reviewed source, the test results and the open issues are in
`security-remediation/`.

### 1. Discard and local retention

| # | Requirement | Status | What changed | Where | Tested by |
|---|---|---|---|---|---|
| 1.1 | **Don't Save** removes that drawing's recovery copies and makes no discarded copy; Cancel keeps the recovery state; crash recovery stays; Recover removes the old copy and re-protects the document; copies removed after save or explicit discard | Done | The "keep a copy of a drawing closed with Don't Save" feature added earlier was removed. Don't Save now re-writes the recovery folder from what is still open, so the closed drawing's copy goes at once. Copies an earlier build made for Don't Save (`*-d<time>.recovery`) are deleted at start-up. Recovery copies older than 14 days are shown with a last-chance warning and deleted at start-up if not recovered. | `recovery.rs`, `tabs.rs`, `ops.rs` | `recovery::dont_save_removes_the_drawings_copy...`, `...legacy...`, `...expiry...`, `ui_tests::the_save_question_window...` |
| 1.2 | Visible controls: switch off crash recovery and automatic Version History; purge all copies or one drawing's; Version History **off by default**; bounded by count and age; pruned at start-up; no claim of deletion for hidden copies | Done | New **File > Saved Copies** window: crash-recovery switch, Version History switch (default off), "Delete all saved copies now", "Delete saved versions of this drawing". History is limited to 20 versions per drawing and 90 days, pruned when a version is saved and at start-up (also removing emptied folders). A version made by hand (File > Save a Version) still works while the automatic one is off. The window states that deleting removes the app's own files, not backups or system copies. | `privacy.rs`, `history.rs`, `ops.rs`, `ribbon.rs`, `app.rs` | `security_tests::version_history_is_off_by_default...`, `privacy::...` |
| 1.3 | Owner-only permissions; show storage locations and retention in the app; no secure-deletion claim | Done | Recovery and history folders are created 0700 and files 0600; print PDFs likewise. The Saved Copies window and the recovery window show the folders and the 14-day / 20-version / 90-day limits. | `privacy.rs`, `recovery.rs`, `history.rs` | `recovery::the_copies_are_readable_by_this_account_only`, `security_tests::version_history...` (modes) |

### 2. Retained topology fields

| # | Requirement | Status | What changed | Where | Tested by |
|---|---|---|---|---|---|
| 2.1 | Show which fields remain; every include control governs the **stored** data (shapes, links, exports); say what is essential | Done | The builder window lists, before drawing, what the drawing and its exports will contain (and what is left out). Include switches now cover IP addresses and subnets, port names, **interface descriptions** and **VLAN numbers and names**; turning one off removes the field from shape data and link data (not just the canvas), so it is also absent from saved versions and exports. Hostnames, device kind and which devices are linked, and trunk/access (shown by how a link is drawn) are stated as essential. | `topology.rs`, `runconfig.rs` | `security_tests::each_include_choice_removes_the_data_it_names...` (shape data, connector data, and a saved-and-reopened .vsdx) |
| 2.2 | Clear raw paste, parse cache and text-widget undo state on generation or close; no logging; state the limits | Partly | On close or draw, the pasted texts are overwritten then freed, the parse cache is dropped and the text boxes' remembered state (their undo history) is reset. Limits stated in the app and here: freed memory and the macOS clipboard can't be wiped by the app, and the clipboard is not touched. The app writes no log. | `topology.rs`, `privacy.rs` | `security_tests::closing_a_builder_window_wipes...`, `privacy::a_wiped_text...`, `security_tests::secrets_in_a_pasted_config...` (password, secret, community and key markers never reach the drawing, a saved file, a recovery copy, history or a draw.io export) |

### 3. External links

| # | Requirement | Status | What changed | Where | Tested by |
|---|---|---|---|---|---|
| 3.1 | One validation function for manual entry, quick picks, import, load, save/export and launch; valid host; no control characters, userinfo passwords, bad ports or leading-dash hosts; `mailto:` separate; hostnames, IPv4 and IPv6 still work | Done | `allowed_url` now parses the address: scheme, optional user name (never a password), host (letters, digits, dot, dash, underscore; never starting with a dash) or bracketed IPv6, numeric port up to 65535, and rejects control characters and spaces. It is used by Save link, quick picks (they go through the same Save), the Visio importer, document load, the .vsdx and draw.io writers, and the launch. | `pagelinks.rs`, `vsdx_read.rs`, `vsdx_write.rs`, `drawio_write.rs`, `ops.rs` | `pagelinks::a_link_needs_a_real_host...`, `security_tests::links_are_checked_when_loaded...` |
| 3.2 | Remove `telnet://`; imported links never auto-open, show the destination, confirm on first launch | Done | `telnet://` is no longer accepted. A link stored in a file asks "Open this link?" showing the destination before it opens, once per link per session; links typed or picked in this session open without asking. | `pagelinks.rs`, `app.rs` | `security_tests::links_are_checked_when_loaded...` |
| 3.3 | Reject old invalid links on load; never launch, re-export or echo a credential-bearing URL; direct argument passing (now through the system opener, see section 6) | Done | On open (any format) and on recovery, invalid links are removed and the number is reported (without the address). Status text never contains a rejected URL. The address goes to the system opener as one value (no shell, no program started: first by the absolute `/usr/bin/open`, now through `NSWorkspace`, see section 6). In test builds nothing is ever launched (a list records what would have been). | `pagelinks.rs`, `ops.rs`, `recovery.rs`, `printing.rs` | `security_tests::links_are_checked_when_loaded...` |

### 4. Bounded imports; SVG

| # | Requirement | Status | What changed | Where | Tested by |
|---|---|---|---|---|---|
| 4.1 | Shared limits: compressed size, entry count, total **decompressed** bytes counted while reading; clean refusal, no partial result | Done | One routine (`read_zip_parts`) unpacks ZIP-based files for Visio drawings and stencil ZIPs: file size on disk 512 MB, 20,000 parts, 256 MB per part, 1 GB in all, counted as bytes are produced (each part may only use what is left of the budget). A breach refuses the whole file or ZIP. The old-format Visio reader's stream is capped per part. Limits sit well above the largest real files here (the biggest stencil ZIP is 80 MB). | `limits.rs`, `vsdx_read.rs`, `stencils.rs`, `vss_read.rs` | `security_tests::archives_are_held_to_input_part_count_and_total_budgets...` (small budgets, synthetic archives) |
| 4.2 | Reject local-file / external image references in imported SVGs; inline images keep working; no embedding of a Mac file | Done | An SVG with an `href` that is not an embedded `data:` picture or a `#` reference is refused with a message; as a second layer, SVG rendering never loads files (image resolver set to refuse). | `stencils.rs`, `export.rs` | `security_tests::an_svg_that_points_at_a_file_is_refused...` (canary image, plain and inline SVGs) |

### 5. Print leftovers and release provenance

| # | Requirement | Status | What changed | Where | Tested by |
|---|---|---|---|---|---|
| 5.1 | Unique, owner-only temporary PDF for printing, cleaned later; user-requested exports untouched | Done | Print writes `print-<pid>-<time>.pdf` (nothing from the title) in an app-owned folder, mode 0600/0700; the folder is emptied at start-up, on quit, and by "Delete all saved copies". | `printing.rs`, `privacy.rs`, `app.rs` | `privacy::a_wiped_text_is_empty_and_the_printing_folder_is_emptied` |
| 5.2 | `cargo build --release --locked`; fail if `Cargo.lock` changes; real commit and tag; authorized `bundled-stencils/` inputs | Done (rights are yours to confirm) | The release script builds with `--locked` and fails if the lock file changes. A local git repository now has the commit and the annotated tag `v0.1.0` (not pushed anywhere). The vendor stencil files are pinned by SHA-256 in `installer/bundled-stencils.sha256`; the script refuses to build if any listed file is missing or changed, or an extra file is present, and the manifest lists every hash. The stencil files themselves are kept out of the repository (`.gitignore`), and whether they may be redistributed is your decision (see `security-remediation/REMAINING-ISSUES.md`). | `installer/build_installer.sh`, `installer/bundled-stencils.sha256`, `.gitignore` | run of the script |
| 5.3 | Release manifest; attempt a clean rebuild; no unproven reproducibility claim | Done | The script writes `dist/DiagramCraft-<version>-manifest.txt`: source commit (or "NONE"), source-tree hash, `Cargo.lock` hash, rustc and cargo versions, SDK and macOS versions, the build command, dependency-check result, signing mode, executable and DMG hashes, and a hash of every bundled stencil input. `REBUILD_CHECK=1` builds twice from scratch and records whether the executables match. | `installer/build_installer.sh` | run of the script (manifest and rebuild result in `security-remediation/`) |
| 5.4 | Dependency advisory, source and licence checks in the release workflow | Done | The script runs `cargo deny check advisories bans licenses sources` (settings in `deny.toml`) and stops on a finding. Run against the locked dependencies (cargo-deny 0.20.2): **advisories ok, bans ok, sources ok**. Licences: two real findings, triaged, not papered over: (a) DiagramCraft's own crate had no licence field, now `publish = false` and marked private; (b) egui's bundled fonts carry the **Ubuntu Font Licence 1.0** (plus OFL-1.1), which permits use and redistribution with the notice kept, so it is allowed deliberately and the notice is in the installer read-me. Duplicate crate versions are a warning only. No package was upgraded. | `installer/build_installer.sh`, `deny.toml`, `Cargo.toml`, `installer/README-install.txt` | `cargo deny --locked check advisories bans licenses sources` |
| 5.5 | Replace the `date` subprocess with in-process time | Done | The history time stamp is computed in the app (`localtime_r`); no program is run for it. The app starts no other program at all now (see section 6: links and the print PDF go through the system opener). | `history.rs`, `Cargo.toml` (`libc`, already in the lock file) | `cargo build`; history tests |

### 6. App Sandbox (added after the first remediation round; it was flagged in the review)

| # | Requirement | Status | What changed | Where | Tested by |
|---|---|---|---|---|---|
| 6.1 | Run the app in the macOS App Sandbox with minimal entitlements | Done | The release build is signed with `installer/DiagramCraft.entitlements`: `com.apple.security.app-sandbox` and `com.apple.security.files.user-selected.read-write` only (files you choose in an open or save panel, or drop on the window). **No network entitlement of any kind**, so the system itself refuses every connection. The app's own files (recovery, history, settings, imported stencils, print PDFs) now live in its container, `~/Library/Containers/app.diagramcraft.DiagramCraft/Data/`. | `installer/DiagramCraft.entitlements`, `installer/build_installer.sh` | The signed app tests itself on every build (below); `lsof` of the running app shows no network sockets |
| 6.2 | Nothing the sandbox forbids is still tried | Done | Links and the print PDF are handed to the system's own opener (`NSWorkspace`) instead of starting `/usr/bin/open`, so the app starts **no other program at all** now. | `src/macwin.rs`, `src/pagelinks.rs`, `src/printing.rs` | `security_tests::links_are_checked_...` (nothing launched in tests), self-test |
| 6.3 | Proof that the sandbox is on and holds | Done | `DiagramCraft --sandbox-selftest` reports from inside the running app what it may and may not do (own container writable; Documents, Desktop, `.ssh`, shell history and the old unsandboxed settings folder unreadable; writing to the Desktop refused; TCP and UDP refused). The release script runs it on the signed app and stops if anything is wrong, and also stops if the sandbox entitlement is missing or a network entitlement is present. The result is in the release manifest. | `src/sandboxcheck.rs`, `installer/build_installer.sh` | self-test; `appicon::the_installer_files_agree_with_the_app_version` (entitlements file) |
| 6.4 | Keep the person's earlier settings | Partly | A `container-migration.plist` in the app asks macOS to copy the earlier unsandboxed app's `Application Support/DiagramCraft` folder (imported stencils, folder settings, privacy choices, recovery copies) into the container on first start. **Not tested** (it only runs when macOS creates the container from a normal launch; the container here was made by the self-test). Nothing is moved or deleted, so the old folder stays where it was. | `installer/container-migration.plist` | not tested |

Behaviour changes to know about: the app can only read or write files you choose (open, save, drop, import); a drawing you saved earlier can be saved again in the same session, but after a restart you open it again with Open. The saved-copies folders moved into the container, so File > Saved Copies shows the new paths.

### Other changes made in this round

* Release builds are signed with the hardened-runtime flag and the sandbox entitlements, can be signed with a Developer ID and notarized by
  setting `SIGN_IDENTITY` / `NOTARY_PROFILE` (not tried here: no certificate), and are stripped of symbol names; paths on the
  builder's Mac are remapped out of the program.
* The read-me inside the installer describes the saved copies and their controls.

### Not part of this round (by the handoff's own rules)

Developer ID enrolment, signing, notarization, managed-Mac approval and endpoint-security (SentinelOne) behaviour, and a runtime
network capture on an approved test Mac. See `security-remediation/TEST-PLAN-APPROVED-MAC.md`.

### Code clean-up after the sandbox change

* One function (`privacy::app_support_dir`) now says where the app keeps its files; recovery, history, stencils, settings and the window state use it instead of five copies of the path.
* The link launcher has one version for tests and one for real use, without the `allow(unreachable_code)` workaround.
* Wording that still described the old file locations or `/usr/bin/open` was corrected in the recovery window and in this folder's notes.

