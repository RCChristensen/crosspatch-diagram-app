# Licensing: what Diagram++ has to comply with

Written 2026-11-15 as a working checklist. It describes what the project does about each point; it is **not legal advice**, and
the starred items (*) are for you or your legal team to decide.

## 1. Open-source packages the program is built from
* 256 packages (see `Cargo.lock`), under permissive licenses: MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, 0BSD, Unicode-3.0,
  Unlicense, plus the fonts' own licenses (OFL-1.1, Ubuntu Font Licence 1.0). None is GPL/LGPL/AGPL: where a package offers a
  choice that includes the GPL, the permissive choice is used. `cargo deny` (run by the installer script) enforces this list.
* **What these licenses require when you hand someone the program:** keep each package's copyright and license text with it.
  `installer/THIRD-PARTY-NOTICES.txt` lists every package with its license and holds the license texts; the installer puts it
  in the disk image as "Third-party notices.txt" and `Read me first.txt` points to it. Regenerate it when `Cargo.lock` changes
  with `python3 installer/make_third_party_notices.py`.
* Apache-2.0 packages: their NOTICE files, where they have one, are included in the same file.
* No package was added since the security review (`Cargo.lock` unchanged), so the earlier `cargo deny` result stands.

## 2. Fonts
See `FONT-LICENSING.md`: the app ships only the two fonts inside egui; Mac system fonts are read at run time and never copied
into the app, drawings or exports.

## 3. Vendor stencils (Cisco, Fortinet, Palo Alto)
* Not part of the source repository; pinned by hash in `installer/bundled-stencils.sha256` and built into the disk image.
* **Whether those vendors let you redistribute their stencil files is yours to confirm** (already in `REMAINING-ISSUES.md`).
  Use them inside your own organization until confirmed, or ship the app without them.
* Pictures drawn by Diagram++ (generic, cloud, cabling, power, UML, entity-relationship, BPMN, electrical, P&ID, HVAC,
  floor-plan parts...) are original line drawings made for this project. **No cloud provider's own artwork is used or
  imitated** (AWS, Azure and Google Cloud icons are their owners' trademarks and artwork); the Cloud Services set uses neutral names.

## 4. Names, trademarks and file formats
* "Visio" and "Microsoft" are Microsoft's trademarks. The app is called Diagram++ and says "Visio file" only to name the
  format it reads and writes (descriptive use); it uses no Microsoft logo or icon. Avoid putting "Visio" in the app's name,
  icon or marketing. *
* The .vsdx format is covered by Microsoft's Open Specifications Promise, which lets anyone read and write it. The .vsd,
  .vdx and .vss readers follow the published or public descriptions of those formats.
* UML, BPMN and entity-relationship are open notations (UML and BPMN are OMG standards); the shapes here are Diagram++'s own drawings
  of them. "UML" and "BPMN" are used as names of notations only.
* draw.io / diagrams.net and AutoCAD DXF export write open file formats; "AutoCAD" and "draw.io" are named to say what
  opens the file. DWG (closed) is not written.
* "Diagram from text" reads a small flowchart language written in the style of Mermaid. No Mermaid code, text or artwork is used; the
  program's own reader understands the few forms listed in its window. "Mermaid" is named only to say which style it follows.
* "Calendar", "Preview", "Mac" and "macOS" are Apple's names. Add to Calendar and Print hand a file to those programs through the
  system; the app uses no Apple artwork. The iCalendar (.ics) format is an open standard (RFC 5545).
* Bates numbers, SWOT, Venn and similar are general terms; the templates are the project's own drawings.

## 5. The app's own code and icon
* The code and the app icon are the project's own work, owned by Richard Christensen (written in free time, on the owner's account).
  The license chosen on 2026-11-15 is **private, all rights reserved**: the `LICENSE` file says so, `Cargo.toml` points at it (and
  marks the crate private), the app's Info.plist carries the copyright line, and the disk image has "License.txt" and a license
  paragraph in its read-me. Anyone given a copy may run it; nobody may copy, change or share it without written permission. To
  open it up later, replace `LICENSE` with MIT or Apache-2.0 (every package it contains allows that) and say so in the read-me.
  This is a practical checklist, not legal advice.
* **Making sure it really is yours** (free time is the usual test, but it is not the only one):
  1. Read your employment agreement for an *invention or IP assignment* clause and an *outside activities / moonlighting* policy. Some
     contracts claim work that relates to the employer's business, or that used its equipment, accounts or confidential information,
     even if done at home. This app is a diagramming tool and a network-diagram tool: if your employer works in networking or
     software, ask HR or read the clause closely, and get any permission in writing if in doubt. A lawyer's half-hour is cheap
     compared with finding out after you have shipped it.
  2. Keep it separate from work: only your own devices and accounts, no employer data, files, configs or screenshots in the drawings
     and test data (the tests here use made-up names and addresses), and no work time.
  3. **Use a personal email address for the project's history.** *Done 2026-12-26:* every commit and tag was rewritten to the personal
     address, new commits use it (set with `git config user.email` in this folder), and no work address is left in the history or the
     notes. (A work address in a public history would tie the project to your employer.) If you would rather show no address at all
     when the project is published, GitHub offers a "no-reply" address in your account's email settings; set that with
     `git config user.email` before publishing and the history can be rewritten to it the same way.
  4. Keep the evidence of when it was made: the git history (dates), and this folder.
  5. Check the name "Diagram++" (a web and trademark search) before you give the app to others; the copyright line does not protect a name.
  6. A copyright notice is enough to hold the copyright (done); registering it (in the US, with the Copyright Office) is only needed if
     you ever want to sue for infringement.
  7. If you sell or share it: add terms of use (the `LICENSE` file is a start), and decide about support and liability.

## 6. Distribution
* Sending the disk image to other people: item 3 first. The app is only ad-hoc signed; a Developer ID certificate and
  Apple's notarization are needed to avoid macOS warnings. Apple's Developer Program terms apply if you sign. *
* Mac App Store: separate review and terms; not planned.
* The app has no network code and collects nothing, so there is no privacy-policy requirement from the app itself.
  There is no encryption beyond what macOS provides, so no export-control filing is expected. *

## 7. Keeping this true
* When a dependency is added or updated: run `cargo deny check`, regenerate the third-party notices, and look at the license.
* When a stencil, icon or font is added: record where it came from and its license here or in `FONT-LICENSING.md`.
* Each release's disk image carries "License.txt" (this app's own terms), a software bill of materials (every package, version, license and source) next to the license
  texts; the release script writes it from the locked dependency tree.
