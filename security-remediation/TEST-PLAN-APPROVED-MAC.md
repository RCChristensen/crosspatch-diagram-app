# Plan for an approved test Mac

Use made-up data only (documentation addresses such as 192.0.2.x, host names like core-sw1, marker words). Do not paste a real config.

0. **Sandbox.** Run `/Applications/DiagramCraft.app/Contents/MacOS/DiagramCraft --sandbox-selftest`: every line must say `ok`. `codesign -d --entitlements - /Applications/DiagramCraft.app` should show only the sandbox and user-selected-files entitlements. Then, at the screen, use Open, Save As, drag a drawing onto the window, Import stencils, Print and a link, and confirm each works.
1. **Install** the DMG on a test Mac running the endpoint agent the team uses. Record what the agent says at first launch and
   what Gatekeeper asks (this build is ad hoc signed, not notarized).
2. **App network traffic.** Start a capture (Little Snitch or LuLu, or `pf` plus a packet capture, or the endpoint agent's network
   telemetry) before launch. Then: launch; open a `.vsdx`; paste a synthetic config and draw it; save; print; export `.vsdx`,
   `.drawio`, PDF and PNG; open File > Saved Copies; quit. Expected: **no connections from DiagramCraft**. Record any traffic and
   attribute it by process (the app itself, a browser, an SSH handler, macOS services).
3. **Links and the SSH handler.** In a synthetic drawing set the links `ssh://core-sw1`, `ssh://admin@192.0.2.10` and
   `https://192.0.2.10`. Click each: the app asks first for a link loaded from a file, then hands the address to the system opener (the app starts no program of its own) as one
   argument. Watch the spawned process arguments (`eslogger exec`, or the agent). Confirm the app refuses
   `ssh://-oProxyCommand=id`, `ssh://user:pw@host` and telnet links before anything is launched. Try Terminal.app and SecureCRT
   if used.
4. **Remanence.** Paste a synthetic config with a unique marker, draw, close the window. Search
   `~/Library/Containers/app.diagramcraft.DiagramCraft` (everything under it), including `Library/Application Support/DiagramCraft` and `tmp/DiagramCraft-print`, for the marker. Choose
   Don't Save on an edited drawing, relaunch and search again. Optionally take a memory dump of the running app and search it.
5. **Retention.** With crash recovery on, edit a drawing, force-quit and relaunch: the recovery window should offer it. Turn crash
   recovery and Version History off and confirm no new files appear. Use Delete all saved copies and confirm the folders are empty.
6. **Endpoint agent.** Note any detections, quarantines or policy blocks, with the agent's rule names. Source inspection can't predict these.
7. **Release manifest.** Compare the DMG and executable SHA-256 with `release-manifest.txt`.
