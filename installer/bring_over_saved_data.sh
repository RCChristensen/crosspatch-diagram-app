#!/bin/bash
# Brings the saved data of the earlier version (called Diagram++, up to 1.0.5) into Crosspatch's own folder:
#     installer/bring_over_saved_data.sh --app dist/Crosspatch.app          (what most people want)
#     installer/bring_over_saved_data.sh --from FOLDER --to FOLDER          (any two folders; used by the tests of this script)
# Options:  --replace   the new folder already holds data: move it aside (to a folder next to it, never deleted) and put the old data there instead.
#
# What is brought over: the imported and renamed stencils, the stencil folders, the settings, the window state and any recovery copies, all of which
# lived in the old app's own container (~/Library/Containers/app.diagramcraft.DiagramCraft/...). macOS keeps one app out of another's container, so
# Crosspatch cannot fetch them itself (and macOS's own "container migration" did not do it when tried), but this script is not sandboxed.
# The old data is only COPIED: nothing of the old version is changed or removed. Run it BEFORE the first start of Crosspatch (it makes the new
# container itself, with a start of the program that opens no window), because a first start copies the vendor stencils afresh.
set -eu

OLD_ID="app.diagramcraft.DiagramCraft"
NEW_ID="io.github.rcchristensen.crosspatch"
FROM="$HOME/Library/Containers/$OLD_ID/Data/Library/Application Support/DiagramCraft"
TO="$HOME/Library/Containers/$NEW_ID/Data/Library/Application Support/Crosspatch"
APP=""
REPLACE=0
EXPLICIT_TO=0
while [ $# -gt 0 ]; do
    case "$1" in
        --app) APP="$2"; shift 2;;
        --from) FROM="$2"; shift 2;;
        --to) TO="$2"; EXPLICIT_TO=1; shift 2;;
        --replace) REPLACE=1; shift;;
        *) echo "unknown option: $1" >&2; exit 2;;
    esac
done

if [ ! -d "$FROM" ] || [ -z "$(ls -A "$FROM" 2>/dev/null)" ]; then
    echo "Nothing to bring over: $FROM is not there or is empty."
    exit 0
fi

# Make the new container, when it is the real one and does not exist yet.
if [ "$EXPLICIT_TO" = 0 ] && [ ! -d "$HOME/Library/Containers/$NEW_ID" ]; then
    if [ -z "$APP" ]; then
        echo "The new app has not been started yet, so its folder is not there. Run this again with --app <path to Crosspatch.app>." >&2
        exit 1
    fi
    EXE=$(ls "$APP/Contents/MacOS/" | head -1)
    echo "Making the new app's container (a start of the program that opens no window)..."
    "$APP/Contents/MacOS/$EXE" --sandbox-selftest > /dev/null 2>&1 || true
    [ -d "$HOME/Library/Containers/$NEW_ID" ] || { echo "The container was not made; start Crosspatch once and quit it, then run this with --replace." >&2; exit 1; }
fi

mkdir -p "$TO"
if [ -n "$(ls -A "$TO" 2>/dev/null)" ]; then
    if [ "$REPLACE" = 0 ]; then
        echo "$TO already holds data (Crosspatch has been started). Nothing was copied. To use the old data instead, run again with --replace (the data there now is kept aside, not deleted)." >&2
        exit 1
    fi
    ASIDE="$TO.before-bring-over-$(date +%Y%m%d-%H%M%S)"
    mv "$TO" "$ASIDE"
    mkdir -p "$TO"
    echo "The data that was there is kept in: $ASIDE"
fi

cp -Rp "$FROM/." "$TO/"

# Check: every file that was there is there now, the same size.
missing=0
while IFS= read -r f; do
    rel="${f#"$FROM"/}"
    if [ ! -f "$TO/$rel" ] || [ "$(wc -c < "$f")" != "$(wc -c < "$TO/$rel")" ]; then echo "NOT COPIED CORRECTLY: $rel" >&2; missing=$((missing + 1)); fi
done < <(find "$FROM" -type f)
count=$(find "$TO" -type f | wc -l | tr -d ' ')
if [ "$missing" -gt 0 ]; then echo "$missing file(s) did not copy correctly." >&2; exit 1; fi
echo "Brought over $count file(s) ($(du -sh "$TO" | cut -f1)) from the older version. The older version's own data was left as it is."
