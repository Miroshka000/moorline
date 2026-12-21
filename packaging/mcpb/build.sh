#!/bin/sh
# Usage: sh packaging/mcpb/build.sh [--target TRIPLE]
# Builds the Claude Desktop extension <target>/mcpb/moorline-<version>-<os>-<arch>.mcpb with
# manifest.json and server/moorline-mcp[.exe]. Run it on the platform the bundle is for: macOS,
# or Windows under Git Bash (Claude Desktop runs on both). On Windows, aws-lc-sys needs NASM or
# AWS_LC_SYS_PREBUILT_NASM=1. Packs with the official `mcpb` CLI (npm @anthropic-ai/mcpb) when
# it is on PATH, which also validates the manifest; otherwise with the system zip tool.
# The target triple comes from --target or, failing that, $TARGET (set by release.yml): the
# binary the release job already built for it is reused instead of building another one.
set -eu

target=${TARGET:-}
while [ $# -gt 0 ]; do
    case "$1" in
        --target)
            [ $# -ge 2 ] || { echo "--target needs a target triple" >&2; exit 2; }
            target=$2
            shift 2
            ;;
        *)
            echo "unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
target_dir=${CARGO_TARGET_DIR:-$root/target}

# `only_this_platform` edits manifest.json's platform list, one entry per line:
# `"darwin",` then `"win32"` (tests/packaging.rs keeps it that way).
case "$(uname -s)" in
    Darwin)
        os=macos exe=moorline-mcp
        only_this_platform='s|^\( *\)"darwin",$|\1"darwin"|; /^ *"win32"$/d'
        ;;
    MINGW* | MSYS* | CYGWIN*)
        os=windows exe=moorline-mcp.exe
        only_this_platform='/^ *"darwin",$/d'
        ;;
    *)
        echo "Claude Desktop runs on macOS and Windows; build the bundle there." >&2
        exit 1
        ;;
esac
arch=$(uname -m)
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$root/Cargo.toml" | head -n 1)

if [ -n "$target" ]; then
    cargo build --release --locked -p moorline-mcp --manifest-path "$root/Cargo.toml" --target "$target"
    built="$target_dir/$target/release"
else
    cargo build --release --locked -p moorline-mcp --manifest-path "$root/Cargo.toml"
    built="$target_dir/release"
fi

stage="$target_dir/mcpb/stage"
rm -rf "$stage"
mkdir -p "$stage/server"
cp "$built/$exe" "$stage/server/$exe"
# One binary per bundle: the entry point names it and the bundle claims only this platform.
sed -e "s|\"entry_point\": \"server/moorline-mcp\"|\"entry_point\": \"server/$exe\"|" \
    -e "$only_this_platform" \
    "$here/manifest.json" >"$stage/manifest.json"

out="$target_dir/mcpb/moorline-$version-$os-$arch.mcpb"
rm -f "$out"
if command -v mcpb >/dev/null 2>&1; then
    mcpb pack "$stage" "$out"
elif [ "$os" = macos ]; then
    (cd "$stage" && zip -qrX "$out" manifest.json server)
else
    # Windows' own bsdtar writes zip archives with `/` separators.
    tar_exe="$(cygpath -u "$SYSTEMROOT")/System32/tar.exe"
    (cd "$stage" && "$tar_exe" --format zip -cf "$(cygpath -w "$out")" manifest.json server)
fi
echo "$out"
