# Security assessment before publishing, 2026-12-26

Assessed: the repository as it would be published (every file in every commit and tag, the commit and tag messages and identities) and
the program at 0.10.8 with the uncommitted license work. Item 109 in `REMAINING-ISSUES.md` points here.

## Summary

One serious finding: **test data copied from a real network**, in the tests and in every commit since the first. It is replaced with
made-up data and the whole history is rewritten, so nothing of it would be published. Three smaller findings in the program (folder
import could fill the memory, two stencil names could share one saved file, two test switches were active in the installed app) and
two gaps in the fuzzing are fixed, with tests. Everything else checked clean.

## Findings and fixes

### 1. Test data from a real network (high: would have published another organisation's network details): fixed
Two test files held a CDP neighbor table pasted from a real two-member switch stack: about thirty device host names that identify the
organisation and its site, their models and port-by-port wiring, two device serial numbers, three internal addresses and an IPv6
address built from a device's hardware address. It had been in every commit since the first, under four file names over time
(`src/topology/tests.rs`, `src/topology_tests.rs`, `src/tests/ui.rs`, `src/ui_tests.rs`). The privacy sweep of item 103 missed it
because it looked for the owner's own details (addresses, user name, paths, employer name), not for other people's network data.

*Fix:* every name, serial and address is replaced with a made-up one of the same length, so the column layout the tests read is
unchanged, and the comments that called the data real are reworded. The tests check exactly what they checked before (the 33
topology and window tests that use it pass). The whole history is rewritten the same way: 69 commits and 36 tags, with authors,
dates, messages and parents unchanged. Each rewritten commit was compared with the original: only the planned lines differ, in 138
file versions of those four files. Afterwards none of the 2,437 objects in the repository (reachable or not) holds any of the names,
serials or addresses. Commit hashes changed: tag `v0.10.8` is now on `1aec12b`, not `a020d75`.

*Left on purpose:* copies that are never uploaded: three of the local patch files in `security-remediation/patches/` (ignored by git)
and the build folder `target/`. *From now on:* tests use made-up network data only (a by-hand check in `AUDIT-RUNBOOK.md`).

### 2. Importing a folder read every file in it (medium: a wrong folder could fill the memory): fixed
Since the first version, stencil import read every file under a chosen folder (six levels deep) into memory before looking at what it
was, with a limit of 512 MB per file and none in total. Choosing Downloads or a whole disk by mistake could use many gigabytes and
freeze the Mac. The right-click "Import files into this folder" made folder imports more common.
*Fix:* only stencils, pictures and ZIP files are opened (anything else is never read), each read is capped, and one import reads at
most 2 GB in all (`stencils::MAX_IMPORT_TOTAL_BYTES`); a file that would go over is refused by name, with the reason.
*Test:* `an_import_opens_only_the_files_it_can_use_and_stops_at_its_total_limit`.

### 3. Two stencil names could share one saved file (low: one of your own stencils could be overwritten): fixed
A saved stencil's file name keeps letters, digits, spaces, `-` and `_` and turns the rest into `_`, and the Mac's disk treats capital
and small letters in file names as the same. Renaming refused a name with exactly the same file name, but not one differing only in
capitals ("a.b" when "A:B" exists); importing had no check at all ("Cisco/Switches" beside "Cisco_Switches"). Saving one then
overwrote the other's file.
*Fix:* renaming compares file names the way the disk does (`stencils::same_saved_file`), and an imported stencil whose file would be
another's gets a number after its name ("Cisco/Switches (2)"). *Tests:* `two_names_the_disk_would_save_in_one_file_are_kept_apart`,
`an_imported_stencil_whose_saved_file_would_be_another_ones_gets_a_number_and_both_are_kept`, and one more refused name in
`names_that_cannot_be_used_are_refused_and_change_nothing`.

### 4. Two test switches were active in the installed app (informational): fixed
`CROSSPATCH_TEST_MINIMIZED` (start minimized) and `CROSSPATCH_SEARCH` (open the Shapes panel on a search) were read from the environment
by the installed app too. Harmless, but test-only. They are now built only into development builds, and `audit.sh` checks that a
built app holds neither name.

### 5. Fuzzing gaps (informational): fixed
The reader of the stencils saved in the app's own folder had never been fuzzed: new target `saved_stencil` (the file read as it is
and packed the way the app packs it, then every shape dropped on a page, drawn and routed), with seeds made from the built-in sets and
an imported picture. The old-spreadsheet target `legacy_sheets` was missing from the plan of `fuzz_deep.sh`, so the unattended deep run
never covered it: added. A new test (`every_fuzz_target_is_in_every_list`) keeps `fuzz.sh`, `fuzz/Cargo.toml`, `fuzz_deep.sh` and
`fuzz/fuzz_targets/` the same.

### 6. The example drawings named the old app (informational): fixed
`examples/example-network.vsdx` and `example-servers.vsdx` still said "Diagram++" as their maker. Both were made again with their
generators (the servers example also picks up the layout changes made to its generator since 7 December, so the files now match what
File > From Template shows).

## What was run and what it showed

| Check | Result |
|---|---|
| Every file version in the history (1,901), for keys, tokens, passwords, private keys | only labelled fakes (`ENABLESECRET7777`, `FAKEHASH`) and Amazon's documentation key `AKIAIOSFODNN7EXAMPLE` in a test that checks secrets are scrubbed |
| The same, for personal details (e-mail addresses, home paths, names) | only `example.com`-style addresses; no home path; every commit and tag by the GitHub no-reply address |
| The same, for public IP addresses, domains and hardware addresses | only textbook placeholders (`1.1.1.1`, `1.2.3.4`, `8.8.8.8`; `00:11:22:33:44:55`) and code names |
| The same, for real network data (device names, serial numbers, addresses) | **found** (item 1); removed from the files and the history |
| Binary files, every version (icons, SVG, test database, example drawings) | icons hold only colour space and size; the SVG is hand-written; the test database holds made-up rows and no deleted ones; the drawings named the old app (item 6) |
| Refs | the branch `master` and 36 tags; no stash, notes or other refs; no GitHub workflow files |
| Advisory database refreshed 2026-12-26; `cargo deny` on the program and the fuzz project | **clean**; nothing yanked or unmaintained; only notes about two versions of the same package |
| Network-capable packages among the program's 245 | only `url` and `idna` (reading addresses) and `webbrowser` (opens a link after asking), as before |
| `./check.sh` (build, tests, language hunts, clippy on program and fuzz project, `cargo deny`, `audit.sh`) | **passed** before the fixes (891 tests) and after them (894 tests), and again after the cleanup, the Rust 1.101.0 update and the last library check (894 tests) |
| The 0.10.8 app and its manifest: build folders, user name, e-mail address | **none** (the installer maps build paths to `~` and `.`); the manifest names only the bundle identifier, which uses the public GitHub name |
| Fuzzing: all 35 targets with `./fuzz_deep.sh`, 5 at a time (5 minutes each; 15 for the Visio part reader and the stencil importer; 30 for the new saved-stencil target), then the stencil and icon targets again for 2 minutes after the folder-import fix | **no problem found** in 14,458,564 runs (2,324,489 of them on saved stencils); after the fix, 156,609 and 49,070 more runs, nothing found |
| By hand: everything changed since 0.10.1 (renaming, nested folders, folder import, packed saved stencils, the save queue, paragraph spacing, the reader's hidden notes, the audit fixes, privacy, recovery and sandbox code) | findings 2 to 4; the rest is sound (below) |

**By hand, found sound:** names for stencils and shapes are checked for length (80), control characters and clashes, and a failed save
puts the old name back; the background save queue runs one job at a time and its jobs cannot panic; folders read from a damaged
settings file are made safe (a folder inside itself, a loop, a missing parent or more than four levels go to the top) and every walk up
the tree is bounded; paragraph spacing from any file is held to 0 to 100 points wherever it is used or written; saved stencils are read
with a 512 MB file and 1 GB unpacked limit; the old-Visio debug output runs only from a developer-only option; the renamed privacy,
recovery and sandbox code reads its files through the capped readers.

## For the owner, when publishing

- **Publish the 0.10.9 release**, built from the final commit, not the 0.10.8 disk image: the 0.10.8 manifest names commit `a020d75`,
  which no longer exists after the history rewrite.
- **On GitHub, after the first push:** turn on private vulnerability reporting (`SECURITY.md` points people to it) and Dependabot
  alerts; secret scanning is on by default for public repositories. Mark the release as a pre-release and attach its manifest.
- **Still open, as before:** Developer ID signing and notarization (needs an Apple Developer account), and checking saved files in desktop
  Visio for Windows.
