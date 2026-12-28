#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# Run the fuzz targets:  ./fuzz.sh <target|all> [seconds each, or quick|standard|long; default 60]   (see fuzz/README.md)
set -euo pipefail
cd "$(dirname "$0")"
TARGETS="vsdx vsdx_parts vdx vsd vss_stream drawio emf emf_dib icon sqlite csv workbook stencil text_diagram macro_text formula address config_text subnet_input route_table vlan_table if_status directory reachability svg_shapes msproject diagram_json server_inventory legacy_sheets file_graph png_doc process_table text_layout date_text saved_stencil"
WHICH="${1:-all}"
SECS="${2:-60}"
# Ready-made lengths: quick (1 minute a target), standard (10 minutes), long (1 hour: only for an overnight run).
case "$SECS" in quick) SECS=60;; standard) SECS=600;; long) SECS=3600;; esac
./memguard.sh 4000 cargo test --lib make_fuzz_seeds -- --ignored --quiet
[ "$WHICH" = "all" ] && LIST="$TARGETS" || LIST="$WHICH"
FOUND=""
N=$(echo $LIST | wc -w | tr -d ' ')
echo "Fuzzing $N target(s), ${SECS}s each (about $(( N * SECS / 60 + 1 )) minutes). The first run also builds the fuzz programs, which takes several minutes before anything shows."
mkdir -p fuzz/logs
K=0
for t in $LIST; do
    K=$((K + 1))
    echo "== [$K of $N] fuzzing $t for ${SECS}s (details in fuzz/logs/$t.log)"
    mkdir -p "fuzz/corpus/$t"
    # A find stops that target only; the others still run.
    # The XML readers also get a dictionary of the words their files are made of.
    DICT=""
    case "$t" in vsdx_parts|vdx|drawio) DICT="-dict=fuzz/dictionaries/xml.dict";; esac
    if cargo +nightly fuzz run "$t" -- -max_total_time="$SECS" -timeout=20 -rss_limit_mb=2048 -max_len=200000 $DICT > "fuzz/logs/$t.log" 2>&1; then
        # (every grep below may find nothing, which must not stop the script: a run that finds no new paths used to end the whole sweep silently)
        DONE=$(grep -E '^Done [0-9]+ runs' "fuzz/logs/$t.log" | tail -1 || true)
        TOTAL=$(echo "$DONE" | awk '{print $2}')
        LASTNEW=$(grep -E '^#[0-9]+[[:space:]]+(NEW|REDUCE)' "fuzz/logs/$t.log" | grep NEW | tail -1 | sed -E 's/^#([0-9]+).*/\1/' || true)
        echo "   no problem found: $DONE"
        if [ -n "$TOTAL" ] && [ "$TOTAL" -gt 0 ] && [ -n "$LASTNEW" ]; then
            PCT=$(( LASTNEW * 100 / TOTAL ))
            if [ "$PCT" -ge 85 ]; then
                echo "   still finding new code paths at the end (last at $PCT% of the run): worth a longer run of this one"
            else
                echo "   new code paths stopped at $PCT% of the run: this reader has been explored about as far as this starting set allows"
            fi
        fi
    else
        FOUND="$FOUND $t"
        echo "   FOUND A PROBLEM in $t: $(grep -E 'panicked|SUMMARY|ERROR' "fuzz/logs/$t.log" | head -2 | tr '\n' ' ')"
    fi
done
if [ -n "$FOUND" ]; then
    echo "FINDS in:$FOUND  (inputs saved in fuzz/artifacts/)"
    exit 1
fi
echo "Fuzzing finished: nothing found."
