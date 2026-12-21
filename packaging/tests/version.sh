#!/bin/sh
# Usage: sh packaging/tests/version.sh
# Checks how lib/version.sh turns the app version into each package's version field.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=packaging/lib/common.sh
. "$here/../lib/common.sh"
# shellcheck source=packaging/lib/version.sh
. "$here/../lib/version.sh"

failed=0
expect() {
    got=$(package_version "$1" "$2")
    if [ "$got" = "$3" ]; then
        echo "ok   $2 $1 -> $got"
    else
        echo "FAIL $2 $1 -> $got, expected $3"
        failed=1
    fi
}

expect 0.1.0 deb 0.1.0
expect 0.1.0-beta.1 deb 0.1.0~beta.1
expect 0.1.0-rc-2 deb 0.1.0~rc.2
expect 0.1.0-beta.1+build.5 deb 0.1.0~beta.1
expect 0.1.0 msi 0.1.0
expect 0.1.0-beta.1 msi 0.1.0-1
expect 0.1.0-beta msi 0.1.0
expect 0.1.0-rc.12 msi 0.1.0-12
expect 0.1.0-beta.1 dmg 0.1.0-beta.1
expect 0.1.0-beta.1 appimage 0.1.0-beta.1
exit "$failed"
