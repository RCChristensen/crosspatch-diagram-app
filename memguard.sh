#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# Run a command, and stop it if the program it starts grows past a memory limit.
#   ./memguard.sh <limit in MB> <command...>        e.g.  ./memguard.sh 4000 cargo test
# It watches only the test programs (never the Crosspatch app you may have open) and kills them if together they hold more
# than the limit, so a test that goes wrong cannot eat the Mac's memory. The exit code is 99 if it had to stop something.
set -u
LIMIT_MB="${1:?usage: memguard.sh <limit in MB> <command...>}"
shift
# (MEMGUARD_PATTERN is a regular expression for the program names to watch; the default is the test programs only.)
PATTERN="${MEMGUARD_PATTERN:-/deps/crosspatch-[0-9a-f]+$}"
KILL_PATTERN="${MEMGUARD_PATTERN:-/deps/crosspatch-[0-9a-f]+$}"
FLAG="$(mktemp)"
rm -f "$FLAG"
(
    while true; do
        sleep 0.25
        KB=$(ps -axo rss=,comm= | awk -v pat="$PATTERN" '$0 ~ pat {s += $1} END {print s + 0}')
        if [ "$KB" -gt $((LIMIT_MB * 1024)) ]; then
            echo "memguard: memory use reached $((KB / 1024)) MB (limit $LIMIT_MB MB): stopping the test programs" >&2
            touch "$FLAG"
            pkill -9 -f "$KILL_PATTERN" 2>/dev/null
            exit 0
        fi
    done
) &
WATCHER=$!
"$@"
STATUS=$?
kill "$WATCHER" 2>/dev/null
wait "$WATCHER" 2>/dev/null
if [ -e "$FLAG" ]; then
    rm -f "$FLAG"
    exit 99
fi
exit $STATUS
