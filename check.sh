#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# Every check the project runs before a change is accepted, in one command:  ./check.sh
# (build, tests, lints with warnings as errors, the dependency checks: security advisories, licenses, sources and banned network libraries,
# the standing security checks in audit.sh, and docs_check.sh, which makes sure the written descriptions (test count, version, fuzz targets) are current).
# Nothing here starts a server or uses the network (cargo deny reads the advisory database already on this Mac).
set -euo pipefail
cd "$(dirname "$0")"

echo "== build";  cargo build --locked
echo "== tests (2 at a time; stopped if they use more than 8 GB)"
test_log=$(mktemp); trap 'rm -f "$test_log"' EXIT
RUST_TEST_THREADS=2 ./memguard.sh 8000 cargo test --locked 2>&1 | tee "$test_log"
tests_passed=$(sed -n 's/^test result: ok\. \([0-9]*\) passed.*/\1/p' "$test_log" | paste -sd+ - | bc)
# The language hunts switch the whole program through every language, so they run one at a time, after the other tests (about a minute).
echo "== language hunts (every language: nothing mixed, nothing left in English, everything fits, no broken words)"; ./memguard.sh 8000 cargo test --locked --lib -- --ignored --test-threads=1 languages_do_not_mix_when_switching an_open_window_stays_put_when_the_language_changes every_language_fits_the_ribbon_and_the_windows
echo "== clippy (warnings are errors)"; cargo clippy --locked --all-targets -- -D warnings
# The fuzzing project (fuzz/, its own workspace) is held to the same rule when the nightly toolchain has clippy (rustup component add clippy --toolchain nightly).
if cargo +nightly clippy --version > /dev/null 2>&1; then
    echo "== clippy on the fuzz targets (warnings are errors)"; (cd fuzz && cargo +nightly clippy --offline --all-targets -- -D warnings)
else
    echo "== clippy on the fuzz targets: nightly clippy is not installed, SKIPPED" >&2
fi
if command -v cargo-deny > /dev/null 2>&1; then
    echo "== dependencies (cargo deny)"; cargo deny --locked check advisories bans licenses sources
else
    echo "== dependencies: cargo-deny is not installed, SKIPPED (install it once with: cargo install cargo-deny --locked)" >&2
fi
echo "== security audit checks (audit.sh)"; ./audit.sh
echo "== descriptive docs"; ./docs_check.sh "$tests_passed"
echo "All checks passed."
