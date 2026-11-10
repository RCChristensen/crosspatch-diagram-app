# DiagramCraft change log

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
| 3.3 | Reject old invalid links on load; never launch, re-export or echo a credential-bearing URL; direct argument passing; absolute `/usr/bin/open` | Done | On open (any format) and on recovery, invalid links are removed and the number is reported (without the address). Status text never contains a rejected URL. The opener gets one argument, no shell, by absolute path. In test builds nothing is ever launched (a list records what would have been). | `pagelinks.rs`, `ops.rs`, `recovery.rs`, `printing.rs` | `security_tests::links_are_checked_when_loaded...` |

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
| 5.5 | Replace the `date` subprocess with in-process time | Done | The history time stamp is computed in the app (`localtime_r`); no program is run for it. The only programs the app starts are `/usr/bin/open` (a clicked link; Preview for printing). | `history.rs`, `Cargo.toml` (`libc`, already in the lock file) | `cargo build`; history tests |

### Other changes made in this round

* Release builds are signed with the hardened-runtime flag (no entitlements), can be signed with a Developer ID and notarized by
  setting `SIGN_IDENTITY` / `NOTARY_PROFILE` (not tried here: no certificate), and are stripped of symbol names; paths on the
  builder's Mac are remapped out of the program.
* The read-me inside the installer describes the saved copies and their controls.

### Not part of this round (by the handoff's own rules)

Developer ID enrolment, signing, notarization, managed-Mac approval and endpoint-security (SentinelOne) behaviour, and a runtime
network capture on an approved test Mac. See `security-remediation/TEST-PLAN-APPROVED-MAC.md`.
