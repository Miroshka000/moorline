#!/bin/sh
# Usage: sh packaging/linux/appimage-tools.sh      (package.sh runs it before an AppImage)
#
# cargo-packager 0.11.8 downloads the AppImage tools without checking them, takes the appimage
# plugin and the AppImage runtime from moving "continuous" releases (a new appimagetool once broke
# the build overnight), and leaves AppRun without execute bits for others, which appimagetool now
# refuses. This puts fixed versions, checked by SHA-256, where cargo-packager looks before it
# downloads (<cache dir>/.cargo-packager/AppImage) and prints the runtime for LDAI_RUNTIME_FILE.
# x86_64 only.
set -eu

tools=${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage
github=https://github.com
mkdir -p "$tools"

# fetch <file> <url> <sha256>: keeps the file if it has the hash, else downloads and checks it.
fetch() {
    if [ -f "$1" ] && echo "$3  $1" | sha256sum -c --status; then
        chmod 755 "$1"
        return
    fi
    curl -fsSL --retry 3 -o "$1.part" "$2"
    if ! echo "$3  $1.part" | sha256sum -c --status; then
        rm -f "$1.part"
        echo "appimage-tools.sh: $2 is not the pinned file (SHA-256 $3)" >&2
        exit 1
    fi
    chmod 755 "$1.part"
    mv -f "$1.part" "$1"
}

fetch "$tools/AppRun-x86_64" \
    "$github/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64" \
    f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f
# cargo-packager blanks three bytes of this one before running it: a used copy is fetched again.
fetch "$tools/linuxdeploy-x86_64.AppImage" \
    "$github/tauri-apps/binary-releases/releases/download/linuxdeploy/linuxdeploy-x86_64.AppImage" \
    e762bea85c8eb0d4b3508d46e5c1f037f717d0f9303ae3b4aafc8b04991fa1ef
fetch "$tools/linuxdeploy-plugin-appimage.AppImage" \
    "$github/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-appimage-x86_64.AppImage" \
    992d502a248e14ab185448ddf6f6e7d25558cb84d4623c354c3af350c25fccb3
fetch "$tools/runtime-x86_64" \
    "$github/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64" \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
echo "$tools/runtime-x86_64"
