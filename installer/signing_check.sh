#!/bin/bash
# Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
# Checks, without changing anything or using the network, whether this Mac is ready to make a signed and notarized installer:  installer/signing_check.sh
# It says what is ready, what is missing and what to do about it. The installer script (build_installer.sh) does the signing and notarizing itself once
# SIGN_IDENTITY and NOTARY_PROFILE are given; see the comments at the top of that script.
#
# What it looks at:
#   1. a "Developer ID Application" certificate in your keychain (made in your Apple Developer account, $99/year, and installed by double-clicking it);
#   2. Apple's notary tool (comes with Xcode or the Command Line Tools);
#   3. a stored notary login ("profile"): `xcrun notarytool store-credentials NAME` asks once for your Apple ID, team and an app-specific password and
#      keeps them in the keychain (this check only lists that one exists; nothing is sent to Apple);
#   4. the App Sandbox entitlements file is valid, carries the sandbox and no network entitlement;
#   5. the latest built app, if there is one, is signed, sealed (nothing changed after signing) and what Gatekeeper would say about it.
set -u
cd "$(dirname "$0")/.."
ok=0; todo=0
pass() { echo "  ready:   $1"; ok=$((ok+1)); }
miss() { echo "  missing: $1"; echo "           -> $2"; todo=$((todo+1)); }

echo "Signing and notarizing: what this Mac has"

ids=$(security find-identity -v -p codesigning 2>/dev/null | grep "Developer ID Application" || true)
if [ -n "$ids" ]; then
    pass "a Developer ID Application certificate:"
    echo "$ids" | sed 's/^/             /'
    echo "           use the quoted name as SIGN_IDENTITY"
else
    miss "no Developer ID Application certificate in the keychain" "join the Apple Developer Program, make a Developer ID Application certificate at developer.apple.com, and open the downloaded file"
fi

if xcrun --find notarytool >/dev/null 2>&1; then
    pass "notarytool ($(xcrun notarytool --version 2>&1 | head -1))"
else
    miss "Apple's notary tool is not installed" "run: xcode-select --install"
fi

# A stored profile is a keychain item; its name is whatever was given to store-credentials. Listing generic passwords of the notary service shows it.
if security dump-keychain 2>/dev/null | grep -qi "com.apple.gke.notary.tool"; then
    pass "a stored notary login exists in the keychain (use its name as NOTARY_PROFILE)"
else
    miss "no stored notary login" "run: xcrun notarytool store-credentials Crosspatch  (it asks for your Apple ID, team ID and an app-specific password made at appleid.apple.com)"
fi

ENT=installer/Crosspatch.entitlements
if plutil -lint "$ENT" >/dev/null 2>&1; then
    if grep -q "com.apple.security.app-sandbox" "$ENT" && ! grep -qE "com.apple.security.network" "$ENT"; then
        pass "entitlements file is valid: App Sandbox on, no network entitlement"
    else
        miss "entitlements file is missing the sandbox or has a network entitlement" "open $ENT and put it back as it was released"
    fi
else
    miss "entitlements file is not valid" "restore installer/Crosspatch.entitlements from the last release"
fi

APP=dist/Crosspatch.app
if [ -d "$APP" ]; then
    if codesign --verify --deep --strict "$APP" >/dev/null 2>&1; then
        pass "dist/Crosspatch.app is signed and sealed"
        codesign -dv "$APP" 2>&1 | grep -E "Authority|flags|TeamIdentifier|Signature" | sed 's/^/             /'
        verdict=$(spctl --assess --type execute "$APP" 2>&1 | head -1)
        echo "           Gatekeeper says: ${verdict:-nothing (no verdict)}"
    else
        miss "dist/Crosspatch.app is not validly signed" "run installer/build_installer.sh again"
    fi
else
    echo "  (no built app in dist/ to check: run installer/build_installer.sh first)"
fi

echo
if [ "$todo" -eq 0 ]; then
    echo "Everything is in place. Make the installer with:"
    echo "  SIGN_IDENTITY=\"Developer ID Application: Your Name (TEAMID)\" NOTARY_PROFILE=Crosspatch installer/build_installer.sh"
else
    echo "$ok ready, $todo to do. Until the missing items are done the installer is made ad hoc (it works, but macOS asks to right-click > Open the first time)."
fi
exit 0
