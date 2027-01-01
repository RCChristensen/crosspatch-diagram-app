# Test results

Latest build: **0.10.11** (tag `v0.10.11`; 935 tests, the check and the language hunts pass on Rust 1.101.0; the full-depth fuzz sweep of all 35 targets is from 2026-12-27 (no finds; the readers that unpack compressed data were run again after the library update), the long hunts from 0.10.0; the release manifest names the commit and hashes). Each line below names the build it comes from; figures marked [0.1.1] are from the earlier release and kept for the record.

Run on the build Mac (Apple silicon; macOS 27.3 and rustc 1.101.0 for the newest lines), synthetic data only.

```
cargo test
    test result: ok. 236 passed; 0 failed; 1 ignored   (the ignored one is a developer tool that draws the app icon)   [0.1.1]
    test result: ok. 477 passed; 0 failed; 3 ignored   [0.3.0, `./check.sh`: build, tests under a memory guard (four at a time and 6 GB until 0.3.4; two at a time and 8 GB from 0.3.5, because the biggest tests together reached 8 GB with four at a time: the whole suite in one thread peaks at 3.5 GB), clippy with warnings as errors, cargo deny]
    test result: ok. 508 passed; 0 failed; 3 ignored   [0.3.1, the same command]
    test result: ok. 509 passed; 0 failed; 3 ignored   [0.3.2 and 0.3.3, the same command; 0.3.3 also has no advisory]
    test result: ok. 511 passed; 0 failed; 3 ignored   [0.3.4 and 0.3.5, the same command, no advisory; 0.3.5 has 49 updated libraries]
    test result: ok. 541 passed; 0 failed; 3 ignored   [0.4.0, the same command: build, tests, clippy with warnings as errors, cargo deny with no advisory]
    test result: ok. 589 passed; 0 failed; 3 ignored   [0.5.0, the same command, which now also runs audit.sh (standing security checks)]
    test result: ok. 671 passed; 0 failed; 10 ignored   [0.6.0, the same command; the ignored ones are the longer random-edit, window and ribbon hunts and developer tools, each run by hand and clean]
    test result: ok. 681 passed; 0 failed; 10 ignored   [0.6.1, the same command]
    test result: ok. 686 passed; 0 failed; 10 ignored   [0.6.2, the same command, on rustc 1.100.1; the four long hunts also clean]
    test result: ok. 698 passed; 0 failed; 13 ignored   [0.7.0, the same command, which now also runs the three language hunts; the four long hunts also clean]
    test result: ok. 698 passed; 0 failed; 13 ignored   [0.8.0, the same command and hunts]
    test result: ok. 698 passed; 0 failed; 13 ignored   [0.8.1, the same command and hunts, on egui 0.38.1]
    test result: ok. 706 passed; 0 failed; 13 ignored   [0.8.2, the same command and hunts]
    test result: ok. 707 passed; 0 failed; 13 ignored   [0.9.0, the same command and hunts]
    test result: ok. 713 passed; 0 failed; 13 ignored   [0.9.1, the same command and hunts]
    test result: ok. 717 passed; 0 failed; 13 ignored   [0.9.2, the same command and hunts]
    test result: ok. 723 passed; 0 failed; 13 ignored   [0.9.3, the same command and hunts]
    test result: ok. 724 passed; 0 failed; 13 ignored   [0.9.4, the same command and hunts]
    test result: ok. 726 passed; 0 failed; 13 ignored   [0.9.5, the same command and hunts]
    test result: ok. 731 passed; 0 failed; 13 ignored   [0.9.6, the same command and hunts]
    test result: ok. 739 passed; 0 failed; 13 ignored   [0.9.7, the same command and hunts]
    test result: ok. 756 passed; 0 failed; 13 ignored   [0.9.8, the same command and hunts]
    test result: ok. 761 passed; 0 failed; 13 ignored   [0.9.9, the same command and hunts]
    test result: ok. 856 passed; 0 failed; 18 ignored   [0.10.0, the same command and hunts; the four long hunts (random edits, ribbon click-through, every window, use the program) also pass; full-depth fuzzing: 33 targets, no finds]
    test result: ok. 890 passed; 0 failed; 18 ignored   [0.10.8, the same command and hunts]
    test result: ok. 894 passed; 0 failed; 18 ignored   [0.10.9, the same command and hunts, on rustc 1.101.0]
    test result: ok. 935 passed; 0 failed; 18 ignored   [0.10.11, the same command and hunts]
    fuzz: all 28 readers run against 0.6.0 (60 s to 5 min each, in chunks): nothing found   [REMAINING-ISSUES 69 and 70]
    fuzz: all 29 readers run against 0.6.2 (2 min each, then again 1 min each on the new compilers; `legacy_sheets` 15 min, 1,588,420 inputs): nothing found   [REMAINING-ISSUES 75 to 79]
    fuzz: all 35 readers at full depth before publishing (`fuzz_deep.sh`, 5 to 30 min each, 14,458,564 inputs): nothing found   [AUDIT-2026-12-26-before-publishing.md]

Fuzzing of 0.3.2: 24 targets (`./fuzz_deep.sh 5`, about 25 target-hours, over 75 million inputs). One find (EMF pen width, CHANGELOG 5.1), fixed; a recheck of that target and of both crash inputs was clean. Final coverage and run counts are in `fuzz/logs/deep.log` (not part of the release).

cargo deny --locked check advisories bans licenses sources
    advisories ok, bans ok, licenses ok, sources ok   (two license findings triaged; see CHANGELOG 5.4)

REBUILD_CHECK=1 installer/build_installer.sh
    release build (--locked) ok; Cargo.lock unchanged by the build; a second build from scratch gave a byte-identical
    executable; app signed (ad hoc, hardened-runtime flag) and verified; DMG made and verified
```

## Sandbox verification (run on the signed release build, `dist/Crosspatch.app`, 0.10.8)

The release script runs the app's own `--sandbox-selftest` on the signed app on every build and stops on any problem. Output of the
latest run:

```
mode: SANDBOXED (HOME is the app's container)
HOME = ~/Library/Containers/io.github.rcchristensen.crosspatch/Data
ok      the app is running inside the App Sandbox
ok      can write its own recovery, history and settings folder (~/Library/Containers/io.github.rcchristensen.crosspatch/Data/Library/Application Support/Crosspatch)
ok      can write its temporary folder (printing PDFs) (~/Library/Containers/io.github.rcchristensen.crosspatch/Data/tmp/)
ok      is denied: read your Documents folder (exists but not readable)
ok      is denied: read your Desktop (exists but not readable)
ok      is denied: read your SSH keys folder (exists but not readable)
ok      is denied: read your shell history (exists but not readable)
ok      is denied: read the unsandboxed settings folder (exists but not readable)
ok      is denied: writing to your Desktop
ok      is denied: any network connection (PermissionDenied: Operation not permitted (os error 1))
ok      is denied: sending network packets (Operation not permitted (os error 1))
```

Also run by hand: the sandboxed app started and stayed running; `lsof -i` for its process listed **0** network sockets and no open
file outside its container; its settings were written into the container.

## Tests added or changed for this remediation, and what each shows

| Test | Shows |
|---|---|
| `recovery::dont_save_removes_the_drawings_copy_and_keeps_no_other_and_cancel_keeps_it` | **1.1** Don't Save removes the drawing's recovery copy and writes none; Cancel leaves it; nothing to recover on relaunch; a stopped app still leaves its copy for the next start |
| `recovery::copies_an_earlier_version_kept_for_dont_save_are_deleted_not_offered` | **1.1** copies the earlier build kept for Don't Save are deleted at start-up |
| `recovery::an_earlier_runs_drawings_are_offered_and_can_be_recovered_or_discarded` | **1.1** Recover removes the old copy and re-protects the drawing; Discard deletes |
| `recovery::a_copy_is_kept_for_two_weeks...`, `recovery::a_drawing_past_its_two_weeks_cannot_be_put_off...` | **1.2** 14-day expiry, warning, last-chance behavior |
| `recovery::the_copies_are_readable_by_this_account_only` | **1.3** folder 0700, file 0600 |
| `privacy::switching_a_kind_off_stops_it_being_written_and_purge_deletes_only_the_apps_copies` | **1.2** off means not written; one drawing's versions can be deleted; delete-all removes only app-made copies and leaves the person's own saved drawing |
| `privacy::the_choices_are_kept_recovery_defaults_on_and_version_history_off` | **1.2** defaults; settings persist; old or partial settings files still load |
| `security_tests::version_history_is_off_by_default_bounded_when_on_pruned_at_startup_and_kept_private` | **1.2/1.3** no automatic copy by default; at most 20; owner-only files; a hand-made version still works; old versions and emptied folders removed at start-up |
| `security_tests::secrets_in_a_pasted_config_never_reach_the_drawing...` | **2** password, secret, community and key marker lines never appear in the drawing, a saved .vsdx read back, a draw.io export, a recovery copy or a history copy |
| `security_tests::each_include_choice_removes_the_data_it_names...` | **2.1** each switch removes its fields from **shape data and connector data**, and from a saved-and-reopened file |
| `security_tests::closing_a_builder_window_wipes_the_paste...` | **2.2** paste, cache and text-box memory cleared on close and after drawing; after Undo the raw paste does not return |
| `pagelinks::a_link_needs_a_real_host_and_never_carries_a_password_or_an_option` | **3.1** accepted: HTTPS, SSH (with a user name), SFTP, `mailto:`, host name, IPv4, IPv6, ports. Refused: empty host, control characters, `user:password@`, encoded userinfo, leading-dash hosts, bad ports, telnet, other schemes |
| `security_tests::links_are_checked_when_loaded_confirmed_before_a_launch_and_never_exported_when_invalid` | **3.2/3.3** invalid links removed on load (count shown, no address echoed); stored links ask first and nothing opens without a yes; rejected addresses never reach the opener; .vsdx and draw.io exports omit invalid links; an invalid link inside a Visio file is dropped on import |
| `security_tests::archives_are_held_to_input_part_count_and_total_budgets_and_refused_whole` | **4.1** small test budgets and synthetic archives: total, per-part, part-count and on-disk limits each refuse the whole file; the same limits guard Visio drawings and stencil ZIPs; unwanted parts are not counted |
| `security_tests::an_svg_that_points_at_a_file_is_refused...` | **4.2** a temporary canary image referenced by path, relative path or web address is refused and never loaded; plain and inline-picture SVGs still import |
| `privacy::a_wiped_text_is_empty_and_the_printing_folder_is_emptied` | **5.1** print file unique, no title in the name, 0600/0700; the folder is emptied |
| `security_tests::a_successful_save_removes_the_drawings_recovery_copy_at_once...` | **1.1** a save removes the recovery copy immediately; a restored saved version has its links checked |
| `security_tests::the_approved_stencil_inputs_are_pinned_by_hash...` | **5.2** the pinned list matches the stencil folder exactly |

## Not tested here

* **Runtime network behavior.** Source and symbol inspection only; no capture was made. See TEST-PLAN-APPROVED-MAC.md.
* **The real SSH handler** (Terminal, SecureCRT): by tests, only that nothing invalid reaches the system opener. By hand on 2026-12-27 a plain `ssh://` link opened the default SSH app and started a connection, and a process trace showed Crosspatch starting no program; the odd links were not tried by hand.
* **Sandbox, by hand at the screen:** open and save panels, drag and drop, stencil import, printing, clicking a link, and the
  migration of earlier settings (printing, web links and page links were tried by hand on 2026-12-27 and work). The sandbox self-test and the running app's file and socket list passed; the screen interactions need a person.
* **Allocator and clipboard remanence:** the app overwrites pasted text before freeing it, but whether a copy survives in memory or
  on the clipboard was not measured; no memory dump was taken.
* **`cargo audit`** (cargo-deny's advisory check passed, and covers the same database).
* **Fuzzing** of the importers.
* **Developer ID signing, notarization, Gatekeeper and SentinelOne behavior** (separate decisions).
* **Backups:** files the app deletes may still exist in Time Machine or cloud-folder backups.

## Added for 0.3.0

| Test | Shows |
|---|---|
| `limit_tests::pasted_routing_and_vlan_tables_of_any_size_or_shape_are_read_quickly_and_capped` | 60,000 routes, 20,000 VLAN lines, binary junk, 2 MB lines: read within seconds, at most 5,000 routes / 4,094 VLANs kept |
| `limit_tests::spanning_tree_paths_and_alternates_on_big_chains_rings_and_dense_meshes_finish` | 2,000-device chain and ring, 200-switch full mesh (19,900 lines): a path or none, within the time limit |
| `limit_tests::the_path_page_and_the_trace_window_cope_with_...` | A 1,000-hop path page is refused with a message; a 300-device path page draws, analyses and exports |
| `limit_tests::an_ip_view_with_hundreds_of_routers_and_subnets...` | 120 routers x 300 subnets: bounded time and page size, finite line positions |
| `limit_tests::set_as_spanning_tree_root_and_the_click_to_pick_banner...`, `...the_paste_window_and_the_from_config_match_count...` | 10,000-device drawings and 60,000-line pastes stay usable |
| `vlanview::tests::router_lines_in_a_big_ip_view_never_run_on_top_of_each_other_or_through_devices` | No two router lines share a stretch and none crosses a device |
| `ui_tests::from_config_can_put_configs_on_drawn_devices_without_drawing_a_new_page` | Configs go onto matching drawn devices only; no page, nothing drawn; unmatched names reported |
| `routetable::tests`, `vlantable::tests` | Both pastes are read into short lines, kept on the device, replaced rather than duplicated, and forgotten when the window closes |
| `genview::tests`, `pathview::tests`, `netcheck::tests` | Generated pages can be left or removed and undone; path pages hold only the path and leave the drawing's own pages untouched; spanning tree blocks one link of a ring |

The 0.3.0 installer build ran the same sandbox self-test as above on the signed app: sandboxed, own folders writable, Documents, Desktop,
SSH keys and shell history unreadable, Desktop not writable, no network connection or packets (all `ok`). Disk image checksum verified.
