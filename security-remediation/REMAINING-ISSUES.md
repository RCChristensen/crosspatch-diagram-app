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
   The app **is now sandboxed** (own container, files you choose, no network entitlement); see CHANGELOG section 6. Open points: the
   migration of the earlier unsandboxed settings is untested; open and save panels, drag and drop, stencil import, printing to
   Preview and clicking a link were not exercised inside the sandbox by an automated test (they need a person at the screen),
   so try each once on the sandboxed build; and a sandboxed app signed ad hoc can't be tested through Gatekeeper or the Mac App Store.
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
