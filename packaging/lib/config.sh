# shellcheck shell=sh disable=SC2154  # write_config reads the variables package.sh sets
# Sourced by package.sh: the cargo-packager config of one package.

# deb_libc <bin dir>: the libc6 dependency of a deb. It is at least the newest glibc symbol version
# the binaries use, so apt refuses a system too old to run them.
deb_libc() {
    command -v objdump >/dev/null 2>&1 || die "a deb needs objdump (binutils) to read the glibc version"
    glibc=$(objdump -T "$1/moorline" "$1/moorline-mcp" |
        sed -n 's/.*GLIBC_\([0-9][0-9.]*\).*/\1/p' | sort -u -V | tail -n 1)
    printf 'libc6 (>= %s)\n' "${glibc:?no glibc symbols in the binaries}"
}

# license_resources <format> <license> <notices>: the license files next to the app (JSON).
# deb keeps them in /usr/share/doc/moorline instead (deb.files in write_config).
license_resources() {
    if [ "$1" = deb ]; then
        echo '[]'
        return
    fi
    printf '[
    { "src": %s, "target": "LICENSE.txt" },
    { "src": %s, "target": "THIRD-PARTY-LICENSES.txt" }
  ]\n' "$2" "$3"
}

# write_config <file>: packager.json for one format. Reads what package.sh set: format, formats,
# here, root, stage, triple, bin_dir, pkg_version, license_txt, notices.
write_config() {
    optional=
    if [ -n "${GITHUB_SERVER_URL:-}" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
        optional="\"homepage\": $(json "$GITHUB_SERVER_URL/$GITHUB_REPOSITORY"),"
    fi
    if [ "$format" = dmg ]; then
        optional="$optional
  \"beforeEachPackageCommand\": $(json "sh '$here/macos/sign-adhoc.sh' '$stage/Moorline.app'"),"
    fi
    # deb Depends: the NEEDED entries of `readelf -d moorline` (libc, libgcc, libxcb, xkbcommon) and
    # what gpui loads at run time: Wayland, and Vulkan or EGL for wgpu.
    libc=libc6
    if [ "$format" = deb ]; then
        libc=$(deb_libc "$bin_dir")
    fi
    icons=$(native "$here/icons")
    license=$(json "$(native "$root/LICENSE")")
    cat >"$1" <<JSON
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
  "resources": $(license_resources "$format" "$license_txt" "$notices"),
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
JSON
}
