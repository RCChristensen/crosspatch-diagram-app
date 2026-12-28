# Button review (2026-12-07): what could go, move or merge

*Status 2026-12-27 (0.10.10): still on hold; every button named below is still where the list says (the counts are from 2026-12-07).*

Nothing in this list has been changed, and it is on hold until the current build (with the Servers tab) has been tried. Say which numbers to do ("do 1, 2, 5 and 9") and I will do exactly those, run the whole check, and keep every action reachable from Cmd-K command search unless you say a feature itself should go.

The ribbon has about 125 buttons across nine tabs (File 21, Home 22, Insert 21, Design 8, View 8 plus switches, Review 11, Network 21, Servers 6, Data 8), with another 60 or so items inside their menus. I have no way to see which ones you press, so this list is based on repeats, overlaps and how specialized each thing is. You know your own use, so overrule me freely.

## A. The same action in two places (safest: remove one copy)

| # | What | Where it is twice | Suggestion |
|---|---|---|---|
| 1 | **Shape Data Report** | Review > Reports and Data > Reports | Keep it in Data only. |
| 2 | **Connector** | Home > Tools and Insert > Diagram Parts | Keep it on Home (and Cmd-3); drop it from Insert. |
| 3 | **Rectangle, Ellipse, Text Box, Note** | Insert > Diagram Parts / Text, and the shapes panel on the left (Rectangle and Ellipse), and Home > Tools > Text | Drop Rectangle and Ellipse from Insert (the shapes panel has them); keep Text Box and Note. |
| 4 | **Zoom In, Zoom Out, 100%, Fit to Window** | View > Zoom, and Cmd-plus, Cmd-minus, Cmd-0, and scroll-wheel zoom | Keep Fit to Window and Zoom to Selection as buttons; move Zoom In, Zoom Out and 100% into one "Zoom" menu. |
| 5 | **Dimension Line** and **Dimension Walls** | Design > Drawing Scale and Insert > Floor Plan | They do related things; keep both but put Dimension Line next to Drawing Scale only (it already is) and fold Dimension Walls into the Floor Plan group menu. |

## B. Several buttons for one job (merge into one menu)

| # | What | Suggestion |
|---|---|---|
| 6 | **Version History, Save a Version, Saved Copies** (File) | One button, "History", with a menu of the three. |
| 7 | **Undo, Redo, Undo List, Back to Saved** (File) | Undo and Redo stay (they have Cmd-Z); Undo List and Back to Saved go in one menu. |
| 8 | **Cable List, Inventory, Rack Report** (Network) and **Excel Workbook, Shape Data Report** (Data) | Five report buttons that overlap. One "Reports" menu in the Data tab listing all five; the Network tab loses three buttons. |
| 9 | **Import Stencil, Import Folder** (File) | One "Import Stencils" button that asks for a file or a folder. |
| 10 | **Full Screen, Present** (View) | One "Present" menu (full screen, presentation). |

## C. Specialized things that most diagrams never use (move out of the ribbon, keep in Cmd-K)

| # | What | Suggestion |
|---|---|---|
| 11 | **Calendar group** (Export Calendar, Add to Calendar) | Remove the group from File; keep both in Cmd-K. |
| 12 | **Macros**, **Data Visuals** (Data) | Move into a "More" menu on the Data tab. |
| 13 | **Watermark**, **Title Block**, **Drawing Scale** | Move into a "Page extras" menu (Design). |
| 14 | **Welcome Tour** (File) | Move into Help & Privacy. |
| 15 | **Rack Size** and **Link Speeds** (Network) | Move into "More Checks" / the Network Views menu. |

## D. A whole tab to decide (your call)

| # | What | Suggestion |
|---|---|---|
| 16 | **Servers tab** (6 buttons: Add Server, Read a Host, Server Drift, Dependencies, Depends On Line, Host Capacity) | You said you were unsure about it. Options: (a) keep as is; (b) turn it into one "Servers" menu on the Network tab with the four real tools and drop the tab; (c) remove the tab and leave everything in Cmd-K only. I suggest (b). |

## What would be left

Doing every item above takes the ribbon from about 125 buttons to about 95, with the same features all still available through a menu or Cmd-K. Nothing is deleted from the program itself; only where it is reached from changes. If you want a feature deleted outright (for example the calendar pages, or the server tools), say so and I will take out its code and tests as well, which is a bigger change.

## Small things added at the same time (done)

Zoom to Area (Cmd-K, then drag a box), Option-Tab and Shift-Option-Tab to step through shapes, Cmd-] / Cmd-[ for one step forward / back, Cmd-Shift-] / Cmd-Shift-[ for front / back, Cmd-Shift-V for Paste in Place. (Plain Tab is left alone on purpose: keyboard and VoiceOver users use it to move between buttons.)
