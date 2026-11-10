# Data flow: every place the app can hold a document, copy or file

Everything is on this Mac, in the signed-in account. The app makes no network connection and has no telemetry. It runs in the macOS
App Sandbox: the places marked *container* below are inside `~/Library/Containers/app.diagramcraft.DiagramCraft/Data/`, which is
the app's "home" (`~` in the paths). Outside the container the app can only touch files you choose. Files the app creates are mode
0600 inside 0700 folders.

| Place | What is in it | When it is written | Kept for | How it is removed |
|---|---|---|---|---|
| Wherever you save (`.vsdx`, `.diagram`) and exports (`.vsdx`, `.drawio`, PDF, PNG, SVG, Excel, CSV reports) | The drawing, with the data fields the Include switches left in | Only when you save or export | Yours | You delete the file. Invalid links are not written. |
| `~/Library/Application Support/DiagramCraft/Recovery/` | A copy of each **unsaved** drawing (JSON) and the file path it came from | Every 30 s while work is unsaved, **if crash recovery is on** (default on) | Until you save it, choose Don't Save, quit normally, or 14 days (older copies get a last-chance warning at start-up) | Automatically as listed; File > Saved Copies > Delete all saved copies now; the recovery window's Discard |
| `~/Library/Application Support/DiagramCraft/History/<drawing>-<hash>/` | Compressed copies of a saved drawing | On each save **only if Version History is on** (default **off**), or when you choose File > Save a Version | Up to 20 per drawing and 90 days; pruned when one is saved and at start-up | "Delete saved versions of this drawing", "Delete all saved copies now", or the Version History window's per-version delete. They are not removed automatically when you delete the original drawing. |
| `$TMPDIR/DiagramCraft-print/print-<pid>-<time>.pdf` | A PDF of the drawing, for Preview | When you choose Print | Until the app next starts or quits | Automatically; also by Delete all saved copies |
| `~/Library/Application Support/DiagramCraft/privacy.json` | The two switches (crash recovery, Version History) | When you change them | Until you delete it | Delete the file |
| `~/Library/Application Support/DiagramCraft/Stencils/*.json`, `stencil-folders.json`, `state-2.ron`, `app.ron` | Stencils you imported, folder settings, window state | When you import or change settings | Until removed | Remove a stencil in the panel; delete the folder |
| Memory | The pasted config text and what was read from it, while a builder window is open | While open | Until the window closes | Overwritten and freed at close; the text boxes' undo state is reset. Allocator copies and the macOS clipboard are **not** cleared by the app. |
| macOS clipboard | Whatever you copy, including a pasted config | By you | Until replaced | The app never changes it |

Backups (Time Machine, cloud folders you save into) may hold copies of any of the above; the app can't remove them.
