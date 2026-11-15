# Fonts and their licences

Written 2026-11-15. This is a plain description of what the app does with fonts, for you and your legal or security
team to check. It is not legal advice.

## What the app does

* **It adds no font file of its own** to the program, the installer (DMG), saved drawings or exports.
* Two fonts come **inside the egui toolkit** the app is built on and are shipped with it, as they always were:

| Font (menu name) | Where | Licence | Notice |
|---|---|---|---|
| Ubuntu Light ("Default") | egui (`epaint_default_fonts`) | Ubuntu Font Licence 1.0 | `installer/README-install.txt`, Third-party notices |
| Hack ("Monospace") | egui | MIT and Bitstream Vera licences | same |
| Noto Emoji, egui icon fonts (not in the menu; used for symbols) | egui | SIL Open Font Licence 1.1, MIT | same |

* Nine more fonts are offered **only if your Mac already has them**: Arial, Times New Roman, Courier New, Georgia,
  Verdana, Trebuchet MS, Tahoma, Helvetica and Menlo. The app **reads them from the Mac's own font folders**
  (`/System/Library/Fonts`) **while it runs, to draw text on your screen**. It does not bundle, copy, install, convert or
  embed them. They are licensed to you with macOS (Arial, Times New Roman, Courier New, Georgia, Verdana, Trebuchet MS and
  Tahoma by Monotype/Microsoft; Helvetica by Linotype/Apple; Menlo by Apple). A Mac without one simply doesn't list it.
* **Exports carry names, never font data:**
  * SVG and draw.io files name the font (`Georgia`), with a generic fallback; the viewer uses its own copy.
  * PDF uses the PDF standard fonts (Helvetica family), which every PDF viewer already has; nothing is embedded.
  * PNG, JPEG, GIF and TIFF are pictures of the text.
  * `.diagram` files keep a number for the font, `.vsdx` files keep the name in a hidden cell (Visio itself shows its default
    font); neither holds any font data.
* A drawing opened on a Mac that lacks the font shows its text in the default font and keeps the choice.
* The app never downloads fonts (it has no network access) and the list can't be extended by a document.

## How it is kept that way

`src/fonts.rs` has the list with each font's source and licence; its tests check that system fonts are only read from
`/System/Library/Fonts` or `/Library/Fonts`, that every system entry says "not copied", that exports contain no font data
(no `@font-face`, no PDF `/FontFile`), and that a missing font falls back instead of failing.

## Decisions for you

1. **Calibri** is the font Visio files declare; it is a Microsoft font and is **not** offered or bundled here. `.vsdx` files
   name it only because Visio expects a font name.
2. If you ever want fonts that look the same on every Mac (and in PDF), the clean way is to bundle open-licence fonts
   (for example Noto Sans, Liberation or Source Sans, all SIL OFL 1.1) with their licence files and add them to the
   notice; that needs adding the font files to the installer, so it is a separate decision.
3. If the app is ever sold through the Mac App Store or distributed outside your own Macs, have the Apple/Microsoft font
   wording above checked once by whoever handles licences; reading the user's own system fonts to draw on their screen is
   the ordinary, permitted use, but that is for your legal team to confirm.
