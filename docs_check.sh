#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# Checks that the written descriptions say what is true now:  ./docs_check.sh <number of tests that passed>
# check.sh runs it after the tests. It fails, naming the file, when a document still holds an old test count, an old version or a wrong
# number of fuzz targets. (It can not judge whether a description of a *feature* is up to date; that is still read by hand each round:
# README, ROADMAP, CHANGELOG, REMAINING-ISSUES, TEST-RESULTS, TEST-PLAN-APPROVED-MAC, DATA-FLOW, CHANGED-FILES and the install read-me.)
set -euo pipefail
cd "$(dirname "$0")"
count="${1:?usage: docs_check.sh <tests passed>}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
targets=$(ls fuzz/fuzz_targets/*.rs | wc -l | tr -d ' ')
bad=0
need() { # file, text, what
    if ! grep -qF -- "$2" "$1"; then echo "  stale: $1 should say \"$2\" ($3)" >&2; bad=1; fi
}
echo "== descriptive docs (docs_check.sh): $count tests, version $version, $targets fuzz targets"
need README.md "checked by $count automated tests" "the number of tests"
need security-remediation/TEST-RESULTS.md "$count tests," "the number of tests, in the Latest build line"
need security-remediation/TEST-RESULTS.md "test result: ok. $count passed" "this run's line in the test list"
need security-remediation/TEST-RESULTS.md "$version" "the version"
need security-remediation/TEST-RESULTS.md "all $targets targets" "the number of fuzz targets"
need ROADMAP.md "version $version" "the version in the status line"
if ! grep -qE "^## (Unreleased|$version)" CHANGELOG.md; then echo "  stale: CHANGELOG.md has no section for $version or Unreleased" >&2; bad=1; fi
# Every source file carries the copyright and license line (a file added without it fails here).
missing=$(grep -L "Copyright (c) 2026 Richard Christensen" $(find src fuzz/fuzz_targets -name '*.rs') || true)
if [ -n "$missing" ]; then echo "  missing the copyright line at the top: $(echo $missing | tr '\n' ' ')" >&2; bad=1; fi
if [ "$bad" -ne 0 ]; then echo "Update the documents above (and read the others for anything this round changed), then run the check again." >&2; exit 1; fi
echo "Descriptive docs match."
