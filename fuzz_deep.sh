#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# Full-depth fuzzing, unattended, several targets at once:  ./fuzz_deep.sh [workers, default 5]
# (about three hours with 5 workers; leave the Mac plugged in; progress in fuzz/logs/deep.log, one detail log per target in fuzz/logs/)
#   - every target gets time in proportion to how much untrusted data it reads: an hour for the big file readers (.vsdx XML parts, draw.io,
#     .vdx, old .vsd, SQLite, EMF pictures, icons, stencil ZIPs), half an hour for the middle ones, twenty minutes for the small text parsers
#     (those saturate within minutes);
#   - the targets that were fixed after a find (emf, emf_dib, workbook) first get a recheck.
# (To run a different list: PLAN=$'icon 1800\nvsdx_parts 3600' ./fuzz_deep.sh 2)
# A find stops only its own target and is listed at the end (inputs in fuzz/artifacts/<target>/): fix it, then rerun that target.
set -u
cd "$(dirname "$0")"
WORKERS="${1:-5}"
mkdir -p fuzz/logs
LOG=fuzz/logs/deep.log
say() { echo "$(date '+%H:%M:%S') $*" | tee -a "$LOG"; }

./memguard.sh 4000 cargo test --lib make_fuzz_seeds -- --ignored --quiet > /dev/null 2>&1
say "building the fuzz programs (several minutes the first time)"
cargo +nightly fuzz build > fuzz/logs/build.log 2>&1 || { say "the fuzz programs did not build: see fuzz/logs/build.log"; exit 1; }

run_one() {
    t="$1"; secs="$2"
    mkdir -p "fuzz/corpus/$t" "fuzz/artifacts/$t"
    DICT=""
    case "$t" in vsdx_parts|vdx|drawio) DICT="-dict=fuzz/dictionaries/xml.dict";; esac
    if "fuzz/target/aarch64-apple-darwin/release/$t" -max_total_time="$secs" -timeout=20 -rss_limit_mb=2048 -max_len=200000 -artifact_prefix="fuzz/artifacts/$t/" $DICT "fuzz/corpus/$t" > "fuzz/logs/$t.log" 2>&1; then
        DONE=$(grep -E '^Done [0-9]+ runs' "fuzz/logs/$t.log" | tail -1)
        TOTAL=$(echo "$DONE" | awk '{print $2}')
        LASTNEW=$(grep -E '^#[0-9]+[[:space:]]+NEW' "fuzz/logs/$t.log" | tail -1 | sed -E 's/^#([0-9]+).*/\1/')
        PCT=""
        [ -n "$TOTAL" ] && [ "$TOTAL" -gt 0 ] && [ -n "$LASTNEW" ] && PCT=" (last new code path at $(( LASTNEW * 100 / TOTAL ))% of the run)"
        COV=$(grep -E '^#[0-9]+' "fuzz/logs/$t.log" | tail -1 | grep -oE 'cov: [0-9]+' | head -1)
        echo "$(date '+%H:%M:%S') $t (${secs}s): no problem found: $DONE$PCT $COV" >> "$LOG"
    else
        echo "$(date '+%H:%M:%S') $t (${secs}s): FOUND A PROBLEM: $(grep -E 'panicked|SUMMARY|ERROR|timeout' "fuzz/logs/$t.log" | head -2 | tr '\n' ' ' | cut -c1-300)" >> "$LOG"
    fi
}
export -f run_one
export LOG

PLAN="${PLAN:-emf 900
emf_dib 900
workbook 900
vsdx_parts 3600
drawio 3600
vdx 3600
vsd 3600
sqlite 3600
icon 3600
stencil 3600
legacy_sheets 3600
vsdx 1800
vss_stream 1800
text_diagram 1800
config_text 1800
formula 1200
macro_text 1200
address 1200
subnet_input 1200
route_table 1200
vlan_table 1200
if_status 1200
directory 1800
reachability 1800
svg_shapes 1800
msproject 1200
diagram_json 1800
server_inventory 1800
csv 1200
file_graph 2400
png_doc 1200
process_table 1200
text_layout 1200
date_text 600
saved_stencil 1800}"
say "fuzzing $(echo "$PLAN" | wc -l | tr -d ' ') targets, $WORKERS at a time"
echo "$PLAN" | xargs -P "$WORKERS" -L 1 bash -c 'run_one "$0" "$1"'
say "finished. $(grep -c 'FOUND A PROBLEM' "$LOG") find(s): $(grep 'FOUND A PROBLEM' "$LOG" | sed -E 's/^[0-9:]+ ([a-z_]+).*/\1/' | tr '\n' ' ')"
