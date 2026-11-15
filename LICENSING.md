# Licensing: what DiagramCraft has to comply with

Written 2026-11-15 as a working checklist. It describes what the project does about each point; it is **not legal advice**, and
the starred items (*) are for you or your legal team to decide.

## 1. Open-source packages the program is built from
* 256 packages (see `Cargo.lock`), under permissive licences: MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, 0BSD, Unicode-3.0,
  Unlicense, plus the fonts' own licences (OFL-1.1, Ubuntu Font Licence 1.0). None is GPL/LGPL/AGPL: where a package offers a
  choice that includes the GPL, the permissive choice is used. `cargo deny` (run by the installer script) enforces this list.
* **What these licences require when you hand someone the program:** keep each package's copyright and licence text with it.
  `installer/THIRD-PARTY-NOTICES.txt` lists every package with its licence and holds the licence texts; the installer puts it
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
  Use them inside your own organisation until confirmed, or ship the app without them.
* Pictures drawn by DiagramCraft (generic, cloud, cabling, power, UML, entity-relationship, BPMN, electrical, P&ID, HVAC,
  floor-plan parts...) are original line drawings made for this project. **No cloud provider's own artwork is used or
  imitated** (AWS, Azure and Google Cloud icons are their owners' trademarks and artwork); the Cloud Services set uses neutral names.

## 4. Names, trademarks and file formats
* "Visio" and "Microsoft" are Microsoft's trademarks. The app is called DiagramCraft and says "Visio file" only to name the
  format it reads and writes (descriptive use); it uses no Microsoft logo or icon. Avoid putting "Visio" in the app's name,
  icon or marketing. *
* The .vsdx format is covered by Microsoft's Open Specifications Promise, which lets anyone read and write it. The .vsd,
  .vdx and .vss readers follow the published or public descriptions of those formats.
* UML, BPMN and entity-relationship are open notations (UML and BPMN are OMG standards); the shapes here are DiagramCraft's own drawings
  of them. "UML" and "BPMN" are used as names of notations only.
* draw.io / diagrams.net and AutoCAD DXF export write open file formats; "AutoCAD" and "draw.io" are named to say what
  opens the file. DWG (closed) is not written.

## 5. The app's own code and icon
* The code and the app icon are the project's own work. Pick a licence for the source before it is shared (the
  `Cargo.toml` marks the crate private, which is right for now). *

## 6. Distribution
* Sending the disk image to other people: item 3 first. The app is only ad-hoc signed; a Developer ID certificate and
  Apple's notarization are needed to avoid macOS warnings. Apple's Developer Program terms apply if you sign. *
* Mac App Store: separate review and terms; not planned.
* The app has no network code and collects nothing, so there is no privacy-policy requirement from the app itself.
  There is no encryption beyond what macOS provides, so no export-control filing is expected. *

## 7. Keeping this true
* When a dependency is added or updated: run `cargo deny check`, regenerate the third-party notices, and look at the licence.
* When a stencil, icon or font is added: record where it came from and its licence here or in `FONT-LICENSING.md`.
