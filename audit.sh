#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# The standing security checks, cheap enough to run every time:  ./audit.sh [path to the signed app]
# Run by ./check.sh (without an app: the source checks) and by installer/build_installer.sh (with the signed app, which must pass before an installer is made).
# Nothing here uses the network or starts anything. The full audit (what is checked, how, and what is still open) is security-remediation/AUDIT-RUNBOOK.md.
#
#   1. network: the program uses no socket types (only the sandbox self-test may, to prove the network is refused), and `deny.toml` still bans the
#      network libraries (`cargo deny` enforces the ban in ./check.sh);
#   2. entry points: the app declares no URL schemes, document types, services, extensions or Apple Events scripting, and the bundle holds no plug-ins,
#      XPC services, Quick Look or Spotlight importers (nothing may parse a file without the person opening it in the app);
#   3. locked builds: every cargo build, test and lint in ./check.sh and the installer uses --locked (the exact versions in Cargo.lock);
#   4. build scripts and proc-macros: the crates that run code while building are exactly those listed in security-remediation/build-script-crates.txt
#      (a new one makes this fail until someone has looked at it and added it);
#   4c. test modules are all #[cfg(test)] (not built into the app), and the built app contains none of their names;
#   5. the signed app, when one is given: sandbox on, hardened runtime on, and none of network.client, network.server, get-task-allow, a temporary
#      exception or disabled library validation; and a list of the system frameworks it links (informational: a network framework showing up is a warning).
set -u
cd "$(dirname "$0")"
APP="${1:-dist/Crosspatch.app}"
fails=0
ok() { echo "  ok:   $1"; }
bad() { echo "  FAIL: $1" >&2; fails=$((fails + 1)); }
note() { echo "  note: $1"; }

echo "== security audit checks"

# 1. Network.
socks=$(grep -rnE "TcpStream|TcpListener|UdpSocket|UnixStream|UnixListener" src --include='*.rs' | grep -vE "^src/(sandboxcheck|audit_tests)\.rs" | grep -vE ":\s*//" || true)
if [ -z "$socks" ]; then ok "no socket types in the program (only the sandbox self-test names them)"; else bad "socket types found outside the sandbox self-test:"; echo "$socks" | sed 's/^/        /' >&2; fi
for crate in reqwest hyper tokio socket2 openssl rustls native-tls ureq h2 curl mio; do
    grep -q "crate = \"$crate\"" deny.toml || bad "deny.toml no longer bans the network library $crate"
done
grep -q "crate = \"reqwest\"" deny.toml && ok "deny.toml bans the network libraries (cargo deny enforces it)"

# 2. Entry points.
PLIST=${PLIST_OVERRIDE:-installer/Info.plist.template}
for key in CFBundleURLTypes CFBundleURLSchemes NSServices NSExtension UTExportedTypeDeclarations UTImportedTypeDeclarations NSAppleScriptEnabled OSAScriptingDefinition NSAppTransportSecurity QLSupportedContentTypes; do
    if grep -q "<key>$key</key>" "$PLIST"; then bad "Info.plist.template declares $key (a way for something to reach the app without the person opening a file in it)"; fi
done
grep -q "<key>CFBundleURLTypes</key>" "$PLIST" || ok "Info.plist declares no URL schemes, services, extensions or scripting"
# Document types are declared (at the person's request, so Finder lists the app under Open With), and only for the formats File > Open already reads.
ALLOWED_EXT=" vsdx vsdm vstx vstm vsd vdx vtx vssx vssm vss vsx diagram drawio "
declared=$(sed -n '/<key>CFBundleTypeExtensions<\/key>/,/<\/array>/p' "$PLIST" | grep -o '<string>[^<]*</string>' | sed 's/<[^>]*>//g')
doc_ok=1
for ext in $declared; do
    case "$ALLOWED_EXT" in *" $ext "*) ;; *) bad "Info.plist.template declares the file type .$ext, which is not one of the formats the app opens"; doc_ok=0 ;; esac
done
if [ "$doc_ok" = 1 ]; then ok "Info.plist declares document types only for the formats the app opens (Visio, draw.io, Crosspatch)"; fi
if grep -q "<string>Owner</string>" "$PLIST" && [ "$(grep -c '<string>Owner</string>' "$PLIST")" != 1 ]; then bad "Info.plist.template claims more than one file type as the app's own"; fi
if [ -d "$APP" ]; then
    stray=$(find "$APP/Contents" -maxdepth 3 \( -name PlugIns -o -name XPCServices -o -name QuickLook -o -name Spotlight -o -name Services -o -name '*.appex' -o -name '*.xpc' \) 2>/dev/null)
    if [ -z "$stray" ]; then ok "the bundle holds no plug-ins, XPC services, Quick Look or Spotlight importers"; else bad "the bundle holds: $stray"; fi
fi

# 3. Locked builds.
unlocked=$(grep -nE "cargo (build|test|clippy|tree|metadata|deny check)" check.sh installer/build_installer.sh | grep -vE -- "--locked|cargo metadata|cargo tree --version|--offline" | grep -vE "^\S+:\s*[0-9]+:\s*#" | grep -vE "echo|clippy --version|AUDIT_NOTE" || true)
if [ -z "$unlocked" ]; then ok "every cargo build, test, lint and deny check in check.sh and the installer uses --locked"; else bad "cargo run without --locked:"; echo "$unlocked" | sed 's/^/        /' >&2; fi
[ -f Cargo.lock ] && git ls-files --error-unmatch Cargo.lock > /dev/null 2>&1 && ok "Cargo.lock is kept in git" || bad "Cargo.lock is missing or not in git"

# 4. Build scripts and proc-macros.
LIST=security-remediation/build-script-crates.txt
now=$(cargo metadata --format-version 1 --locked --offline --filter-platform aarch64-apple-darwin 2>/dev/null | python3 -c "
import json, sys
m = json.load(sys.stdin)
reach = set(n['id'] for n in m['resolve']['nodes'])
out = set()
for p in m['packages']:
    if p['id'] not in reach:
        continue
    kinds = set(k for t in p['targets'] for k in t['kind'])
    if 'custom-build' in kinds:
        out.add(p['name'] + ' build-script')
    if 'proc-macro' in kinds:
        out.add(p['name'] + ' proc-macro')
print('\n'.join(sorted(out)))
" 2>/dev/null || true)
if [ -z "$now" ]; then
    bad "could not list the crates that run code while building (cargo metadata failed)"
else
    known=$(grep -v '^#' "$LIST" | grep -v '^$' | LC_ALL=C sort)
    added=$(comm -13 <(echo "$known") <(echo "$now" | LC_ALL=C sort) || true)
    if [ -z "$added" ]; then ok "the crates that run code while building are the $(echo "$known" | wc -l | tr -d ' ') listed in $LIST"; else bad "new crate(s) that run code while building (look at them, then add them to $LIST):"; echo "$added" | sed 's/^/        /' >&2; fi
fi

# 4b. Arithmetic: a number that overflows stops the program (caught around file readers) instead of wrapping into a wrong size.
awk '/^\[profile\.release\]/{f=1; next} /^\[/{f=0} f' Cargo.toml | grep -q "^overflow-checks = true" && ok "overflow checks are on in the release build" || bad "overflow-checks = true is missing from [profile.release] in Cargo.toml"

# 4c. Test code stays out of the program: every test module is switched on only for `cargo test` (so none of it, nor the test data and the random-edit
# tests, is part of the built app), and the built app, when one is given, holds none of the test modules' names.
untagged=$(awk '/^mod [a-z_]*(tests|appicon)[ ]*;/ { if (prev != "#[cfg(test)]") print FILENAME ": " $0 } { prev = $0 }' src/lib.rs)
if [ -z "$untagged" ]; then ok "every test module in src/lib.rs is marked #[cfg(test)] (built only for cargo test, never into the app)"; else bad "test module(s) not marked #[cfg(test)], so they would be built into the app:"; echo "$untagged" | sed 's/^/        /' >&2; fi
if [ -d "$APP" ] && command -v strings > /dev/null 2>&1; then
    leaked=$(strings "$APP/Contents/MacOS/"* 2>/dev/null | grep -E "tests::(ui|random_edits|security|limits|pictures|compat|vendor_readers)|monkey_tests|ui_tests::|crosspatch-test-support" | head -3 || true)
    if [ -z "$leaked" ]; then ok "the built app contains none of the test modules"; else bad "the built app contains test code:"; echo "$leaked" | sed 's/^/        /' >&2; fi
fi

# 4d. Developer-only command-line options (picture, stencil and old-Visio-format dumps) read files without the size checks and panic guards, so they
#     exist only in development builds: in src/lib.rs every one of them sits inside the #[cfg(debug_assertions)] block, and an app given on the
#     command line (the installer does) must not contain their messages. (The option names themselves are not searched for: the compiler turns the
#     comparison into inline byte checks, so the names never appear in the binary as text; "not an EMF" and "pictures not shown" are printed only by them.)
#     The two switches for checking development builds by hand (environment variables, read by name, so their names would be in the binary) are held
#     to the same rule.
DEVOPTS='not an EMF|pictures not shown|CROSSPATCH_TEST_MINIMIZED|CROSSPATCH_SEARCH|io.github.rcchristensen.crosspatch/Data'
outside=$(awk '/#\[cfg\(debug_assertions\)\]/ { gated = 1 } /Prints what the App Sandbox allows/ { gated = 0 } !gated && /"--(emf-to-png|vss-dump|vss-sheet|to-pdf|bundled-report|stencil-report)"/ { print FILENAME ":" FNR ": " $0 }' src/lib.rs)
if [ -z "$outside" ]; then ok "the developer-only command-line options are built into development builds only"; else bad "a developer-only command-line option is outside the #[cfg(debug_assertions)] block in src/lib.rs:"; echo "$outside" | sed 's/^/        /' >&2; fi
if [ -n "${1:-}" ] && [ -d "$APP" ] && command -v strings > /dev/null 2>&1; then
    devleak=$(strings "$APP/Contents/MacOS/"* 2>/dev/null | grep -E "$DEVOPTS" | head -3 || true)
    if [ -z "$devleak" ]; then ok "the built app contains none of the developer-only command-line options or switches"; else bad "the built app contains developer-only options:"; echo "$devleak" | sed 's/^/        /' >&2; fi
fi

# 5. The signed app.
if [ -d "$APP" ]; then
    ents=$(codesign -d --entitlements - "$APP" 2>/dev/null | tr -d '\0')
    echo "$ents" | grep -q "com.apple.security.app-sandbox" && ok "the signed app carries the App Sandbox entitlement" || bad "the signed app does not carry the App Sandbox entitlement"
    for key in com.apple.security.network.client com.apple.security.network.server com.apple.security.get-task-allow com.apple.security.cs.disable-library-validation com.apple.security.cs.allow-unsigned-executable-memory com.apple.security.cs.allow-jit com.apple.security.cs.allow-dyld-environment-variables com.apple.security.cs.disable-executable-page-protection com.apple.security.cs.debugger; do
        echo "$ents" | grep -q "$key" && bad "the signed app carries $key"
    done
    echo "$ents" | grep -q "temporary-exception" && bad "the signed app carries a temporary-exception entitlement"
    echo "$ents" | grep -qE "network|get-task-allow|temporary-exception|disable-library-validation" || ok "the signed app carries no network, get-task-allow, temporary-exception or library-validation entitlement"
    flags=$(codesign -dv "$APP" 2>&1 | grep -E "flags=" || true)
    echo "$flags" | grep -q "runtime" && ok "the hardened runtime is on ($flags)" || bad "the hardened runtime is not on ($flags)"
    if command -v otool > /dev/null 2>&1; then
        libs=$(otool -L "$APP/Contents/MacOS/"* 2>/dev/null | awk 'NR>1 {print $1}' | sed 's|.*/||' | sort -u | tr '\n' ' ')
        note "links these system libraries: $libs"
        echo "$libs" | grep -qiE "CFNetwork|Network\.framework|libnetwork" && note "WARNING: a networking library is linked; the sandbox (no network entitlement) is what stops it being used, and the installer's self-test proves connections are refused"
    fi
else
    note "no signed app at $APP: the signed-app checks were skipped (the installer runs them)"
fi

echo
if [ "$fails" -eq 0 ]; then echo "Security audit checks passed."; else echo "$fails security audit check(s) FAILED." >&2; fi
exit "$fails"
