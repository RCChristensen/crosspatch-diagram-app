# Plan for an approved test Mac

Use made-up data only (documentation addresses such as 192.0.2.x, host names like core-sw1, marker words). Do not paste a real config.

0. **Done by hand by the owner, 2026-12-27:** printing (the PDF opens in the default PDF app), a link from one page to another page of the same drawing, and a web link on a shape (`google.com`, opens in the browser). a plain `ssh://` link (it opens the default SSH app and starts a connection), including the process check from step 3 (Crosspatch starts no program; the SSH app receives the address as one argument). Still to do from step 3: try the refused odd links by hand.
0. **New since 0.10.9, to try at the screen (made-up data):** drag a bar on a Gantt chart made from a three-row table (dates change, a waiting task is pushed back, one undo restores both); print with Booklet ticked and look at the page order in the PDF (an 8-page drawing: 8 and 1 on the first side, 2 and 7 on the back); tile a big page with Overlap 0.5 in. and check the sheets share a strip; Review > Protect > Mark as Final, try to move a shape (it snaps back and the status bar says why), then turn it off.
0. **Sandbox.** Run `/Applications/Crosspatch.app/Contents/MacOS/Crosspatch --sandbox-selftest`: every line must say `ok`. `codesign -d --entitlements - /Applications/Crosspatch.app` should show only the sandbox and user-selected-files entitlements. Then, at the screen, use Open, Save As, drag a drawing onto the window, Import stencils, Print and a link, and confirm each works. (Drag and drop done by the owner on 2026-12-27: a shape dragged from the Shapes panel onto the drawing, under its original name and after renaming it; a drawing file dragged onto the window from the Desktop and from Finder opens fine. An untouched drawing is replaced by the dropped file, one with any shape opens it in a new tab: expected.)
1. **Install** the DMG on a test Mac running the endpoint agent the team uses. Record what the agent says at first launch and
   what Gatekeeper asks (this build is ad hoc signed, not notarized).
2. **App network traffic.** Start a capture (Little Snitch or LuLu, or `pf` plus a packet capture, or the endpoint agent's network
   telemetry) before launch. Then: launch; open a `.vsdx`; paste a synthetic config and draw it; save; print; export `.vsdx`,
   `.drawio`, PDF and PNG; open File > Saved Copies; quit. Expected: **no connections from Crosspatch**. Record any traffic and
   attribute it by process (the app itself, a browser, an SSH handler, macOS services).
3. **Links and the SSH handler.** In a synthetic drawing set the links `ssh://core-sw1`, `ssh://admin@192.0.2.10` and
   `https://192.0.2.10`. Click each: the app asks first for a link loaded from a file, then hands the address to the system opener (the app starts no program of its own) as one
   argument. Watch the spawned process arguments (`eslogger exec`, or the agent). Confirm the app refuses
   `ssh://-oProxyCommand=id`, `ssh://user:pw@host` and telnet links before anything is launched. Try Terminal.app and SecureCRT
   if used.
4. **Remanence.** Paste a synthetic config with a unique marker, draw, close the window. Search
   `~/Library/Containers/io.github.rcchristensen.crosspatch` (everything under it), including `Library/Application Support/Crosspatch` and `tmp/Crosspatch-print`, for the marker. Choose
   Don't Save on an edited drawing, relaunch and search again. Optionally take a memory dump of the running app and search it.
5. **Retention.** With crash recovery on, edit a drawing, force-quit and relaunch: the recovery window should offer it. Turn crash
   recovery and Version History off and confirm no new files appear. Use Delete all saved copies and confirm the folders are empty.
6. **Endpoint agent.** Note any detections, quarantines or policy blocks, with the agent's rule names. Source inspection can't predict these.
7. **Release manifest.** Compare the DMG and executable SHA-256 with `release-manifest.txt`.
