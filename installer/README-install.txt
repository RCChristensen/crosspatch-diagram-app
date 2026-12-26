Crosspatch __VERSION__
Network and infrastructure diagrams for Mac
========================

Install
  1. Drag Crosspatch onto the Applications folder in this window.
  2. Open it from Applications (or Launchpad).

The first time you open it, macOS may say it can't check the app for malware, because this copy is not signed
with an Apple Developer ID. That is expected for now. To open it anyway:
  - Right-click (or Control-click) Crosspatch in Applications and choose Open, then press Open again; or
  - if macOS only offers "Move to Bin": open System Settings > Privacy & Security, scroll down and press
    "Open Anyway" next to Crosspatch.
You only have to do this once for each new version.

Needs a Mac with Apple silicon (M1 or newer) running macOS 11 or later.

Privacy
  Crosspatch makes no network connections and gathers nothing. Links stored in a drawing open in your browser,
  Terminal or mail program only when you click them (and a link that came from a file asks first).
  While you work it can keep copies of unsaved drawings for crash recovery (on by default; removed when you save, choose
  Don't Save or quit normally, and after 14 days) and, if you turn it on, saved versions (Version History; off by default).
  They are files in the app's own private folder, readable by your account only. File > Saved Copies shows where they
  are, turns each kind off, and deletes them all. The app runs in the macOS App Sandbox: it can use only that folder and the
  files you choose (Open, Save, drag and drop, Import), and it has no network access at all.

Third-party notices
  The program includes the egui toolkit and other open-source libraries (MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0 and similar
  licenses), and fonts under the SIL Open Font License 1.1 and the Ubuntu Font Licence 1.0. The full list with exact versions is
  Cargo.lock in the source.
  Fonts: the app ships only the two fonts inside egui (Ubuntu Light, Hack). Arial, Times New Roman, Courier New, Georgia, Verdana,
  Trebuchet MS, Tahoma, Helvetica and Menlo are offered only if your Mac has them; they are read from macOS to draw text on your
  screen and are never copied into the app, drawings or exports (exports name the font; the PDF uses the standard PDF fonts).
  Details: FONT-LICENSING.md in the source.

License
  Crosspatch is Copyright (c) 2026 Richard Christensen. All rights reserved; see "License.txt" in this disk image. The open-source
  and font parts it contains keep their own licenses ("Third-party notices.txt", "Software bill of materials.txt").

Uninstall
  Drag Crosspatch from Applications to the Bin. To remove its saved settings and copies too, delete the folder
  ~/Library/Containers/io.github.rcchristensen.crosspatch (an earlier version, called Diagram++, kept its files in ~/Library/Containers/app.diagramcraft.DiagramCraft).
