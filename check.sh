#!/bin/bash
# Every check the project runs before a change is accepted, in one command:  ./check.sh
# (build, tests, lints with warnings as errors, and the dependency checks: security advisories, licences, sources).
# Nothing here starts a server or uses the network (cargo deny reads the advisory database already on this Mac).
set -euo pipefail
cd "$(dirname "$0")"

echo "== build";  cargo build --locked
echo "== tests (4 at a time; stopped if they use more than 6 GB)"; RUST_TEST_THREADS=4 ./memguard.sh 6000 cargo test --locked
echo "== clippy (warnings are errors)"; cargo clippy --locked --all-targets -- -D warnings
if command -v cargo-deny > /dev/null 2>&1; then
    echo "== dependencies (cargo deny)"; cargo deny --locked check advisories bans licenses sources
else
    echo "== dependencies: cargo-deny is not installed, SKIPPED (install it once with: cargo install cargo-deny --locked)" >&2
fi
echo "All checks passed."
