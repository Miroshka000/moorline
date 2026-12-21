#!/bin/sh
# Usage: sh packaging/package.sh --format <deb|appimage|dmg|msi> [--target <triple>] [--out <dir>]
#
# Packs the release binaries `moorline` and `moorline-mcp` into one installer with cargo-packager
# and prints its path: <out>/moorline-<version>-<os>-<arch>.<deb|AppImage|dmg|msi>.
# deb and appimage are made on Linux, dmg on macOS, msi on Windows (Git Bash).
#
# Before it:
#   cargo install cargo-packager --version 0.11.8 --locked
#   cargo install cargo-about --version 0.9.3 --locked --features cli
#   cargo build --release --locked [--target <triple>] -p moorline-app -p moorline-mcp
# Pass the same --target as the build: cargo keeps the binaries in <target dir>[/<triple>]/release.
# The target dir is CARGO_TARGET_DIR or ./target; <out> defaults to <target dir>/packages.
# On GitHub Actions the package homepage is the repository (GITHUB_SERVER_URL/GITHUB_REPOSITORY).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
# shellcheck source=packaging/lib/common.sh
. "$here/lib/common.sh"
# shellcheck source=packaging/lib/version.sh
. "$here/lib/version.sh"
# shellcheck source=packaging/lib/config.sh
. "$here/lib/config.sh"

parse_args() {
    format='' triple='' out=''
    while [ $# -gt 0 ]; do
        case "$1" in
            --format) format=${2:-} ;;
            --target) triple=${2:-} ;;
            --out) out=${2:-} ;;
            *) die "unknown argument '$1'; the usage is at the top of this script" ;;
        esac
        [ $# -ge 2 ] || die "$1 needs a value"
        shift 2
    done
}

# Sets formats (cargo-packager's), ext (of the file it makes) and make_on (the OS that makes it).
pick_format() {
    case "$format" in
        deb) formats='"deb"' ext=deb make_on=linux ;;
        appimage) formats='"appimage"' ext=AppImage make_on=linux ;;
        # The .app first: sign-adhoc.sh signs it right before the DMG is made from it.
        dmg) formats='"app", "dmg"' ext=dmg make_on=macos ;;
        msi) formats='"wix"' ext=msi make_on=windows ;;
        *) die "--format is one of deb, appimage, dmg, msi" ;;
    esac
    case "$(uname -s)" in
        Linux) host=linux ;;
        Darwin) host=macos ;;
        MINGW* | MSYS* | CYGWIN*) host=windows ;;
        *) host=$(uname -s) ;;
    esac
    [ "$host" = "$make_on" ] || die "$format packages are made on $make_on, this is $host"
}

# Sets triple, bin_dir, os, arch and exe, and checks that both binaries are built.
find_binaries() {
    if [ -n "$triple" ]; then
        bin_dir=$target_dir/$triple/release
        target_flag=" --target $triple"
    else
        triple=$(cd "$root" && rustc -vV | sed -n 's/^host: //p')
        bin_dir=$target_dir/release
        target_flag=
    fi
    case "$triple" in
        x86_64-*) arch=x86_64 ;;
        aarch64-*) arch=arm64 ;;
        *) die "no package for the architecture of $triple" ;;
    esac
    case "$triple" in
        *-apple-darwin) os=macos exe= ;;
        *-windows-msvc) os=windows exe=.exe ;;
        *-linux-gnu) os=linux exe= ;;
        *) die "no package for $triple" ;;
    esac
    [ "$os" = "$make_on" ] || die "$format packages hold $make_on binaries, not $triple"
    for bin in moorline moorline-mcp; do
        [ -f "$bin_dir/$bin$exe" ] || die "$bin_dir/$bin$exe is missing; build it first:
  cargo build --release --locked$target_flag -p moorline-app -p moorline-mcp"
    done
}

# Puts LICENSE.txt and THIRD-PARTY-LICENSES.txt into the stage; sets license_txt and notices (JSON).
write_licenses() {
    # WiX names an installed file after its source, so the copy next to the app is LICENSE.txt.
    cp "$root/LICENSE" "$stage/LICENSE.txt"
    license_txt=$(json "$(native "$stage/LICENSE.txt")")
    # Notices of the crates in the binaries: MIT, BSD, Apache and the like ask for them in every
    # copy. cargo-about reads the manifest of every crate in Cargo.lock, other platforms' too, so
    # fetch them first; offline it takes license texts from the crates, not from their repositories.
    cargo fetch --locked --manifest-path "$(native "$root/Cargo.toml")" >&2
    cargo about generate --frozen --workspace --target "$triple" \
        --manifest-path "$(native "$root/Cargo.toml")" --config "$(native "$here/about.toml")" \
        --output-file "$(native "$stage/THIRD-PARTY-LICENSES.txt")" "$(native "$here/about.hbs")" >&2
    notices=$(json "$(native "$stage/THIRD-PARTY-LICENSES.txt")")
}

run_packager() {
    if [ "$format" = appimage ]; then
        [ "$arch" = x86_64 ] || die "the AppImage tools are pinned for x86_64 only"
        LDAI_RUNTIME_FILE=$(sh "$here/linux/appimage-tools.sh")
        export LDAI_RUNTIME_FILE
    fi
    # linuxdeploy (AppImage): run the AppImage tools without FUSE and keep symbols for backtraces.
    APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1 cargo packager --config "$(native "$1")" >&2
}

# Moves the one package cargo-packager made to <out> under its final name and prints the path.
publish() {
    built=
    for file in "$stage"/*."$ext"; do
        [ -f "$file" ] || continue
        [ -z "$built" ] || die "more than one .$ext in $stage"
        built=$file
    done
    [ -n "$built" ] || die "cargo-packager made no .$ext in $stage"
    # One package of a kind in <out>: an older version of it would make two files match.
    rm -f "$out"/moorline-*-"$os-$arch.$ext"
    final=$out/moorline-$version-$os-$arch.$ext
    mv -f "$built" "$final"
    echo "$final"
}

parse_args "$@"
pick_format
target_dir=$(posix "${CARGO_TARGET_DIR:-$root/target}")
find_binaries
version=$(app_version "$root")
pkg_version=$(package_version "$version" "$format")

out=$(posix "${out:-$target_dir/packages}")
stage=$out/.stage/$format
case "$here$stage" in
    *\'* | *\"* | *\\*) die "paths with quotes or backslashes are not supported: $here, $stage" ;;
esac
rm -rf "$stage"
mkdir -p "$stage"

write_licenses
write_config "$stage/packager.json"
run_packager "$stage/packager.json"
publish
