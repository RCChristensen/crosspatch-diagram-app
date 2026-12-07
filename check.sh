#!/bin/bash
# Every check the project runs before a change is accepted, in one command:  ./check.sh
# (build, tests, lints with warnings as errors, the dependency checks: security advisories, licences, sources and banned network libraries,
# and the standing security checks in audit.sh).
# Nothing here starts a server or uses the network (cargo deny reads the advisory database already on this Mac).
set -euo pipefail
cd "$(dirname "$0")"

echo "== build";  cargo build --locked
echo "== tests (2 at a time; stopped if they use more than 8 GB)"; RUST_TEST_THREADS=2 ./memguard.sh 8000 cargo test --locked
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
echo "All checks passed."
