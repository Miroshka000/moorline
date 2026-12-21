#!/bin/sh
# Usage: sh packaging/macos/sign-adhoc.sh <path/to/Moorline.app>
# package.sh hands this to cargo-packager as beforeEachPackageCommand, so it runs before every
# format with the format in CARGO_PACKAGER_FORMAT. Before the DMG, the .app is complete: sign
# the whole bundle ad hoc. Without a bundle signature an Apple Silicon Mac calls a downloaded
# app "damaged"; with one, Gatekeeper only asks to confirm it in Privacy & Security.
# A bundle already signed with a Developer ID is left as it is.
set -eu

app=$1
[ "${CARGO_PACKAGER_FORMAT:-}" = dmg ] || exit 0

if codesign --display --verbose=2 "$app" 2>&1 | grep -q '^Authority='; then
    echo "$app has a Developer ID signature; not signing it ad hoc"
    exit 0
fi
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
