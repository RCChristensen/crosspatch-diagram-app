#!/bin/bash
# Clears the build files that are no longer needed, to run after an installer is made:  installer/clean_old_builds.sh
#   - installers and manifests in dist/ other than the newest version's;
#   - the old test programs and libraries of this program (cargo clean -p), and the release build the installer script leaves behind;
#   - the fuzzing build folder (fuzz/target), unless a fuzz run is going; the fuzz corpus (the starting files and what the fuzzer learned) is kept;
#   - pictures left in shots/ by look checks.
# Nothing here is source code, and the next build or fuzz run makes what it needs again (a fuzz run builds for about 10 to 15 minutes first).
set -u
cd "$(dirname "$0")/.."
before=$(du -sk . 2>/dev/null | awk '{print $1}')

# Old installers: keep the newest version's disk image and manifest only. The program was called DiagramCraft until 2026-12-07: once an installer under the
# new name exists, everything under the old name goes too. (Names are matched without regular expressions, because "Diagram++" has plus signs in it.)
if ls dist/Diagram++-*.dmg > /dev/null 2>&1; then
    for f in dist/DiagramCraft-*.dmg dist/DiagramCraft-*-manifest.txt; do
        [ -e "$f" ] || continue
        rm -f "$f"; echo "removed $f"
    done
    if [ -d dist/DiagramCraft.app ]; then rm -rf dist/DiagramCraft.app; echo "removed dist/DiagramCraft.app"; fi
fi
for base in Diagram++ DiagramCraft; do
    newest=$(ls dist/"$base"-*.dmg 2>/dev/null | sed -e "s|^dist/$base-||" -e 's|\.dmg$||' | sort -V | tail -1)
    if [ -n "$newest" ]; then
        for f in dist/"$base"-*.dmg dist/"$base"-*-manifest.txt; do
            [ -e "$f" ] || continue
            case "$f" in *"-$newest.dmg"|*"-$newest-manifest.txt") ;; *) rm -f "$f"; echo "removed $f";; esac
        done
        [ -e "dist/$base-$newest-manifest.txt" ] && cp "dist/$base-$newest-manifest.txt" security-remediation/release-manifest.txt
    fi
done

cargo clean -p diagramcraft > /dev/null 2>&1
rm -rf target/release

if pgrep -f "fuzz/target" > /dev/null 2>&1; then
    echo "a fuzz run is going: fuzz/target kept"
else
    rm -rf fuzz/target
fi

rm -f shots/look_*.png

after=$(du -sk . 2>/dev/null | awk '{print $1}')
echo "freed about $(( (before - after) / 1024 )) MB"
