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

die() {
    echo "package.sh: $*" >&2
    exit 1
}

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

# Git Bash: a Windows path (C:\...) becomes /c/..., the form the shell tools here understand.
posix() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -u "$1"
    else
        printf '%s\n' "$1"
    fi
}
target_dir=$(posix "${CARGO_TARGET_DIR:-$root/target}")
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

version=$(cargo pkgid --manifest-path "$root/Cargo.toml" -p moorline-app | sed 's/.*[#@]//')
case "$version" in
    [0-9]*.[0-9]*.[0-9]*) ;;
    *) die "cannot read the version of moorline-app (got '$version')" ;;
esac
core=${version%%[-+]*}
pre=${version#"$core"}
pre=${pre%%+*}
pre=${pre#-}
case "$format" in
    # dpkg sorts ~ before anything, so 0.1.0~beta.1 comes before 0.1.0; a - would start a revision.
    deb) pkg_version=$core${pre:+~$(printf '%s' "$pre" | tr '-' '.')} ;;
    # Windows Installer takes numbers only. cargo-packager makes a numeric pre-release the fourth
    # field (0.1.0-1 -> 0.1.0.1), which Windows ignores when it compares versions: any 0.1.0
    # build replaces any other, and the file name keeps the full version.
    msi)
        revision=${pre##*[!0-9]}
        pkg_version=$core${revision:+-$revision}
        ;;
    *) pkg_version=$version ;;
esac

out=$(posix "${out:-$target_dir/packages}")
stage=$out/.stage/$format
case "$here$stage" in
    *\'* | *\"* | *\\*) die "paths with quotes or backslashes are not supported: $here, $stage" ;;
esac
rm -rf "$stage"
mkdir -p "$stage"

# cargo-packager is a native program: on Windows it takes C:/..., not Git Bash's /c/...
native() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -m "$1"
    else
        printf '%s\n' "$1"
    fi
}
json() {
    printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g')"
}
icons=$(native "$here/icons")
license=$(json "$(native "$root/LICENSE")")
# WiX names an installed file after its source, so the copy next to the app is LICENSE.txt.
cp "$root/LICENSE" "$stage/LICENSE.txt"
license_txt=$(json "$(native "$stage/LICENSE.txt")")
# Notices of the crates in the binaries: MIT, BSD, Apache and the like ask for them in every copy.
# cargo-about reads the manifest of every crate in Cargo.lock, other platforms' too, so fetch them
# first; offline it takes license texts from the crates themselves, not from their repositories.
cargo fetch --locked --manifest-path "$(native "$root/Cargo.toml")" >&2
cargo about generate --frozen --workspace --target "$triple" \
    --manifest-path "$(native "$root/Cargo.toml")" --config "$(native "$here/about.toml")" \
    --output-file "$(native "$stage/THIRD-PARTY-LICENSES.txt")" "$(native "$here/about.hbs")" >&2
notices=$(json "$(native "$stage/THIRD-PARTY-LICENSES.txt")")
if [ "$format" = deb ]; then
    # deb keeps both in /usr/share/doc/moorline (deb.files below).
    resources='[]'
else
    resources="[
    { \"src\": $license_txt, \"target\": \"LICENSE.txt\" },
    { \"src\": $notices, \"target\": \"THIRD-PARTY-LICENSES.txt\" }
  ]"
fi

optional=
if [ -n "${GITHUB_SERVER_URL:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
    optional="\"homepage\": $(json "$GITHUB_SERVER_URL/$GITHUB_REPOSITORY"),"
fi
if [ "$format" = dmg ]; then
    optional="$optional
  \"beforeEachPackageCommand\": $(json "sh '$here/macos/sign-adhoc.sh' '$stage/Moorline.app'"),"
fi

# deb Depends: the NEEDED entries of `readelf -d moorline` (libc, libgcc, libxcb, xkbcommon) and
# what gpui loads at run time: Wayland, and Vulkan or EGL for wgpu. libc6 is at least the newest
# glibc symbol version the binaries use, so apt refuses a system too old to run them.
libc=libc6
if [ "$format" = deb ]; then
    command -v objdump >/dev/null 2>&1 || die "a deb needs objdump (binutils) to read the glibc version"
    glibc=$(objdump -T "$bin_dir/moorline" "$bin_dir/moorline-mcp" |
        sed -n 's/.*GLIBC_\([0-9][0-9.]*\).*/\1/p' | sort -u -V | tail -n 1)
    libc="libc6 (>= ${glibc:?no glibc symbols in the binaries})"
fi
config=$stage/packager.json
cat >"$config" <<EOF
{
  "name": "moorline",
  "productName": "Moorline",
  "version": $(json "$pkg_version"),
  "identifier": "org.moorline.app",
  "publisher": "Moorline",
  "authors": ["Moorline contributors"],
  "copyright": "Moorline contributors, GPL-3.0-only",
  "category": "DeveloperTool",
  "description": "SSH and SFTP client with tools for AI agents",
  "longDescription": "Moorline is a native SSH and SFTP client: terminals, file transfers between any two machines, port forwards, Docker and systemd panels, and an encrypted vault for hosts and keys. Its MCP bridge, moorline-mcp, lets Claude Desktop and Claude Code work on your servers through tools, with an agent mode per host and approvals in the app.",
  $optional
  "targetTriple": $(json "$triple"),
  "binariesDir": $(json "$(native "$bin_dir")"),
  "outDir": $(json "$(native "$stage")"),
  "formats": [$formats],
  "binaries": [
    { "path": "moorline", "main": true },
    { "path": "moorline-mcp", "main": false }
  ],
  "icons": [
    "$icons/32x32.png",
    "$icons/64x64.png",
    "$icons/128x128.png",
    "$icons/256x256.png",
    "$icons/512x512.png",
    "$icons/moorline.ico",
    "$icons/moorline.icns"
  ],
  "resources": $resources,
  "deb": {
    "section": "net",
    "depends": [
      $(json "$libc"), "libgcc-s1", "libxcb1", "libxkbcommon0", "libxkbcommon-x11-0",
      "libwayland-client0", "libvulkan1 | libegl1"
    ],
    "desktopTemplate": $(json "$(native "$here/linux/moorline.desktop.hbs")"),
    "files": {
      $license: "/usr/share/doc/moorline/copyright",
      $notices: "/usr/share/doc/moorline/THIRD-PARTY-LICENSES.txt"
    }
  },
  "macos": {
    "minimumSystemVersion": "11.0",
    "infoPlistPath": $(json "$(native "$here/macos/Info.plist")")
  },
  "wix": { "languages": ["en-US"] }
}
EOF

if [ "$format" = appimage ]; then
    [ "$arch" = x86_64 ] || die "the AppImage tools are pinned for x86_64 only"
    LDAI_RUNTIME_FILE=$(sh "$here/linux/appimage-tools.sh")
    export LDAI_RUNTIME_FILE
fi
# linuxdeploy (AppImage): run the AppImage tools without FUSE and keep symbols for backtraces.
APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1 cargo packager --config "$(native "$config")" >&2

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
