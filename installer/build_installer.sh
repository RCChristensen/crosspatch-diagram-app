#!/bin/bash
# Builds the DiagramCraft installer: a locked release build, wrapped as DiagramCraft.app, packed into
# dist/DiagramCraft-<version>.dmg (the version comes from Cargo.toml), plus a release manifest next to it.
#
#     installer/build_installer.sh
#
# Options (environment variables):
#     SIGN_IDENTITY="Developer ID Application: Name (TEAMID)"   sign with a real identity (default "-" = ad hoc)
#     NOTARY_PROFILE=name        notarize and staple with this `xcrun notarytool store-credentials` profile
#                                (only with a real SIGN_IDENTITY)
#     REBUILD_CHECK=1            build a second time from scratch in a clean folder and compare the executables
#     SKIP_AUDIT=1               skip the dependency checks (the manifest says so)
#
# Unsigned or ad-hoc builds ask a person to right-click > Open the first time; see installer/README-install.txt.
set -euo pipefail

cd "$(dirname "$0")/.."
NAME="DiagramCraft"
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
OUT="dist"
APP="$OUT/$NAME.app"
DMG="$OUT/$NAME-$VERSION.dmg"
MANIFEST="$OUT/$NAME-$VERSION-manifest.txt"
IDENTITY="${SIGN_IDENTITY:--}"
sha() { shasum -a 256 "$1" | cut -d' ' -f1; }

mkdir -p "$OUT"

# --- 0. The vendor stencil files compiled into the app must be exactly the approved ones (installer/bundled-stencils.sha256):
#        every listed file present and unchanged, and nothing extra. To approve a change, update that file deliberately.
echo "Checking the bundled stencil inputs..."
(cd bundled-stencils && shasum -a 256 -c ../installer/bundled-stencils.sha256 --quiet) || { echo "ERROR: a bundled stencil file is missing or changed." >&2; exit 1; }
if ! diff <(cd bundled-stencils && find . -type f ! -name '.DS_Store' | LC_ALL=C sort) <(sed 's/^[0-9a-f]\{64\}  //' installer/bundled-stencils.sha256 | LC_ALL=C sort) > /dev/null; then
    echo "ERROR: bundled-stencils/ holds files that are not in installer/bundled-stencils.sha256 (or lacks some that are)." >&2
    exit 1
fi

# --- 1. Dependency checks: advisories, sources and licences (deny.toml). A real finding stops the release.
AUDIT_NOTE="not run"
if [ "${SKIP_AUDIT:-0}" = "1" ]; then
    AUDIT_NOTE="skipped on request (SKIP_AUDIT=1)"
elif command -v cargo-deny > /dev/null 2>&1; then
    echo "Checking dependencies (cargo deny)..."
    cargo deny --locked check advisories bans licenses sources
    AUDIT_NOTE="cargo deny check advisories bans licenses sources: passed"
elif command -v cargo-audit > /dev/null 2>&1; then
    echo "Checking dependencies (cargo audit)..."
    cargo audit --deny warnings
    AUDIT_NOTE="cargo audit: passed (cargo deny is not installed, so sources and licences were NOT checked)"
else
    echo "WARNING: neither cargo-deny nor cargo-audit is installed; the dependency checks were NOT run." >&2
    echo "         Install one (cargo install cargo-deny --locked) and run this script again before a real release." >&2
fi

# --- 2. Locked release build: Cargo.lock must not change.
LOCK_BEFORE=$(sha Cargo.lock)
echo "Building $NAME $VERSION (release, locked)..."
# Paths on the builder's Mac are not written into the program.
# (Passed with the unit separator, because these folders may have spaces in their names.)
# (The Cargo and Rust folders are remapped too, in case they are not inside the home folder.)
RUSTC_SYSROOT=$(rustc --print sysroot)
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\x1f%s\x1f%s\x1f%s' "--remap-path-prefix=$HOME=~" "--remap-path-prefix=$PWD=." "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=~/.cargo" "--remap-path-prefix=$RUSTC_SYSROOT=/rust")"
cargo build --release --locked
if [ "$(sha Cargo.lock)" != "$LOCK_BEFORE" ]; then
    echo "ERROR: Cargo.lock changed during the build. A release must build from the committed lock file." >&2
    exit 1
fi
EXE_BUILT="target/release/diagramcraft"

# --- 2b. Nothing personal in the program: the user name, home folder, Mac name, build folder and git e-mail must not appear in it.
echo "Checking the program for personal details..."
PERSONAL_NOTE="checked: none of the user name, home folder, build folder, Mac name or e-mail address is in the program"
LEAKS=0
for needle in "$HOME" "$PWD" "$(id -un)" "$(hostname -s 2>/dev/null)" "$(hostname 2>/dev/null)" "$(git config user.email 2>/dev/null)" "$(git log -1 --format=%ae 2>/dev/null)" "/Users/"; do
    [ ${#needle} -lt 4 ] && continue
    if strings -a "$EXE_BUILT" | grep -q -F -- "$needle"; then
        echo "ERROR: the program contains \"$needle\"." >&2
        LEAKS=1
    fi
done
[ "$LEAKS" = "0" ] || { echo "ERROR: personal details are in the built program; not packaging it." >&2; exit 1; }

# --- 2c. Software bill of materials: every package that went into the program, its version, licence and source, from the locked
#         dependency tree (read offline from Cargo.lock and the local registry copy).
SBOM_FILE=$(mktemp)
{
    echo "SOFTWARE BILL OF MATERIALS for $NAME $VERSION"
    echo "Every Rust package built into the program, from the locked dependency tree (Cargo.lock sha256 $(sha Cargo.lock))."
    echo "Format: package version | licence | source"
    echo "Built with: $(rustc -V)"
    echo
    cargo tree --locked --edges normal --prefix none --format '{p} | {l} | {r}' | sed 's/ (\*)$//' | LC_ALL=C sort -u
} > "$SBOM_FILE"
SBOM_COUNT=$(grep -c ' | ' "$SBOM_FILE" || true)
echo "Bill of materials: $SBOM_COUNT packages."

REBUILD_NOTE="not attempted (set REBUILD_CHECK=1)"
if [ "${REBUILD_CHECK:-0}" = "1" ]; then
    echo "Building again from scratch to compare..."
    CLEAN=$(mktemp -d)
    cargo build --release --locked --target-dir "$CLEAN"
    if [ "$(sha "$CLEAN/release/diagramcraft")" = "$(sha "$EXE_BUILT")" ]; then
        REBUILD_NOTE="a second clean build produced a byte-identical executable"
    else
        REBUILD_NOTE="a second clean build produced a DIFFERENT executable (sha256 $(sha "$CLEAN/release/diagramcraft")); builds are not reproducible byte for byte here"
    fi
    rm -rf "$CLEAN"
fi

# --- 3. The app bundle.
echo "Making $APP..."
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$EXE_BUILT" "$APP/Contents/MacOS/$NAME"
sed "s/__VERSION__/$VERSION/g" installer/Info.plist.template > "$APP/Contents/Info.plist"
cp installer/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
# On the first start of the sandboxed app, macOS copies the earlier unsandboxed app's saved settings into its container.
cp installer/container-migration.plist "$APP/Contents/Resources/container-migration.plist"
plutil -lint "$APP/Contents/Info.plist" "$APP/Contents/Resources/container-migration.plist" installer/DiagramCraft.entitlements > /dev/null

# --- 4. Signing: hardened runtime and the App Sandbox (installer/DiagramCraft.entitlements: the app's own container and the
#        files you choose, no network of any kind).
ENT="installer/DiagramCraft.entitlements"
if [ "$IDENTITY" = "-" ]; then
    echo "Signing (ad hoc: no Developer ID, so Gatekeeper will ask on first open)..."
    codesign --force --deep --options runtime --entitlements "$ENT" --sign - "$APP"
    SIGN_NOTE="ad hoc (no Developer ID), hardened runtime flag set, App Sandbox on, not notarized"
else
    echo "Signing with $IDENTITY..."
    codesign --force --deep --options runtime --timestamp --entitlements "$ENT" --sign "$IDENTITY" "$APP"
    SIGN_NOTE="Developer ID: $IDENTITY, hardened runtime, App Sandbox on, timestamped"
fi
codesign --verify --deep --strict "$APP"
# The sandbox must really be on, and nothing beyond it granted.
ENTS=$(codesign -d --entitlements - "$APP" 2>/dev/null | tr -d '\0')
echo "$ENTS" | grep -q "com.apple.security.app-sandbox" || { echo "ERROR: the signed app does not carry the App Sandbox entitlement." >&2; exit 1; }
if echo "$ENTS" | grep -q "com.apple.security.network"; then echo "ERROR: a network entitlement is present." >&2; exit 1; fi
echo "Running the standing security checks on the signed app (audit.sh)..."
./audit.sh "$APP" || { echo "ERROR: the security checks failed; no installer is made." >&2; exit 1; }
echo "Checking what the sandbox allows (the app tests itself)..."
SANDBOX_REPORT=$("$APP/Contents/MacOS/$NAME" --sandbox-selftest) || { echo "$SANDBOX_REPORT"; echo "ERROR: the sandbox self-test found a problem." >&2; exit 1; }
echo "$SANDBOX_REPORT"

# --- 5. The disk image.
echo "Making $DMG..."
STAGE=$(mktemp -d)
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
sed "s/__VERSION__/$VERSION/g" installer/README-install.txt > "$STAGE/Read me first.txt"
cp LICENSE "$STAGE/Licence.txt"
cp installer/THIRD-PARTY-NOTICES.txt "$STAGE/Third-party notices.txt"
cp "$SBOM_FILE" "$STAGE/Software bill of materials.txt"
cp FONT-LICENSING.md "$STAGE/Font licensing.txt"
cp LICENSING.md "$STAGE/Licensing.txt"
rm -f "$DMG"
# (hdiutil now and then fails with a spurious "No space left on device" while the disk has plenty of room; a retry works. With the macOS 26 default
# file system for the image it failed every time, so the image is made as HFS+, which every Mac reads.)
for attempt in 1 2 3; do
    if hdiutil create -volname "$NAME $VERSION" -srcfolder "$STAGE" -fs HFS+ -ov -format UDZO "$DMG" > /dev/null 2>&1; then break; fi
    echo "hdiutil failed (attempt $attempt of 3), trying again..." >&2
    sleep 5
    [ "$attempt" = "3" ] && { echo "ERROR: could not make the disk image." >&2; exit 1; }
done
rm -rf "$STAGE"
if [ "$IDENTITY" != "-" ]; then
    codesign --force --sign "$IDENTITY" --timestamp "$DMG"
    if [ -n "${NOTARY_PROFILE:-}" ]; then
        echo "Notarizing (this waits for Apple)..."
        xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
        xcrun stapler staple "$DMG"
        SIGN_NOTE="$SIGN_NOTE; notarized and stapled"
    fi
fi
hdiutil verify "$DMG" > /dev/null

# --- 6. The release manifest: everything a reviewer needs to see what this release was made from.
echo "Writing $MANIFEST..."
if git -C . rev-parse --verify HEAD > /dev/null 2>&1; then
    COMMIT=$(git rev-parse HEAD)
    DIRTY=$(git status --porcelain | wc -l | tr -d ' ')
    COMMIT_NOTE="$COMMIT (tag: $(git describe --tags --exact-match 2>/dev/null || echo none); uncommitted changes: $DIRTY)"
else
    COMMIT_NOTE="NONE - this folder is not a git repository with a commit yet, so no commit hash can be cited"
fi
SOURCE_HASH=$( (find src installer build.rs Cargo.toml Cargo.lock deny.toml -type f ! -name '.DS_Store' ! -name 'build_installer.sh' 2>/dev/null | LC_ALL=C sort | xargs shasum -a 256) | shasum -a 256 | cut -d' ' -f1)
{
    echo "DiagramCraft $VERSION release manifest"
    echo "made (UTC):            $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "source commit:         $COMMIT_NOTE"
    echo "source tree sha256:    $SOURCE_HASH   (src, installer, build.rs, Cargo.toml, Cargo.lock, deny.toml)"
    echo "Cargo.lock sha256:     $(sha Cargo.lock)   (unchanged by the build: checked)"
    echo "rustc:                 $(rustc -V)  [$(rustc -vV | grep commit-hash | cut -d' ' -f2)]"
    echo "cargo:                 $(cargo -V)"
    echo "macOS SDK:             $(xcrun --show-sdk-version 2>/dev/null || echo unknown)"
    echo "built on macOS:        $(sw_vers -productVersion) ($(uname -m))"
    echo "build command:         cargo build --release --locked   --remap-path-prefix=\$HOME=~ --remap-path-prefix=\$PWD=. (and the Cargo and Rust folders; via CARGO_ENCODED_RUSTFLAGS)"
    echo "personal details:      $PERSONAL_NOTE"
    echo "bill of materials:     $SBOM_COUNT packages, sha256 $(sha "$SBOM_FILE")   (in the disk image as Software bill of materials.txt)"
    echo "dependency checks:     $AUDIT_NOTE"
    echo "clean rebuild:         $REBUILD_NOTE"
    echo "signing:               $SIGN_NOTE"
    echo "entitlements:          $(echo "$ENTS" | grep -o 'com\.apple\.security\.[a-z.-]*' | sort -u | tr '\n' ' ')"
    echo "sandbox self-test:     passed (see below)"
    echo "$SANDBOX_REPORT" | sed 's/^/                         /' 
    echo "executable sha256:     $(sha "$APP/Contents/MacOS/$NAME")   ($NAME.app/Contents/MacOS/$NAME, arm64)"
    echo "dmg sha256:            $(sha "$DMG")"
    echo
    echo "bundled stencil inputs (bundled-stencils/, compiled into the program by build.rs; redistribution rights are the owner's to confirm):"
    (cd bundled-stencils && find . -type f ! -name '.DS_Store' | LC_ALL=C sort | while read -r f; do echo "  $(sha "$f")  $f"; done)
} > "$MANIFEST"

echo
echo "Done: $DMG ($(du -h "$DMG" | cut -f1))"
echo "Manifest: $MANIFEST"
