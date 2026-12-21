# Moorline

English · [Русский](README.ru.md)

A native SSH/SFTP client in Rust (gpui) with built-in MCP: AI agents (Claude Desktop, Claude Code)
work with servers through tools, not through a raw terminal. Terminals, file transfer between
any two machines, port forwarding, Docker and systemd, an encrypted vault for hosts and keys.
You decide what an agent may do: a mode for each host and confirmations in the app window.

Version 0.1.0-beta.1 is the first beta: builds are not signed, known limitations are in [CHANGELOG.md](CHANGELOG.md).

## Install

Builds are in [Releases](../../releases) (the beta is among the pre-releases). The build of every commit
to `main` is in the artifacts of the [Release](../../actions/workflows/release.yml) runs: open a run,
the file list is at the bottom of the page, each file downloads as is (kept for 30 days).

| System | File |
|---|---|
| Windows 10/11, x64 | `moorline-<version>-windows-x86_64.msi` |
| macOS 11+, Apple Silicon | `moorline-<version>-macos-arm64.dmg` |
| macOS 11+, Intel | `moorline-<version>-macos-x86_64.dmg` |
| Debian 12+, Ubuntu 22.04+ | `moorline-<version>-linux-x86_64.deb` |
| other Linux x86_64 with glibc 2.35+ | `moorline-<version>-linux-x86_64.AppImage` |

Each release has `SHA256SUMS`: `sha256sum -c SHA256SUMS --ignore-missing` (Linux),
`shasum -a 256 -c SHA256SUMS --ignore-missing` (macOS), `Get-FileHash <file>` (PowerShell).

### Windows

1. Run the `.msi`. The installer is not signed, so SmartScreen says "Windows protected your PC":
   "More info" → "Run anyway".
2. Moorline installs to `C:\Program Files\Moorline\`, with shortcuts in the Start menu and on the desktop.

A new version installs over the old one. To uninstall, use Settings → Apps.

### macOS

1. Open the `.dmg` and drag Moorline to Applications.
2. The app is signed ad hoc and not notarized, so macOS blocks the first launch: click
   "Done", then in System Settings → Privacy & Security click "Open Anyway"
   next to Moorline. You need to do this once. The same from a terminal:
   `xattr -dr com.apple.quarantine /Applications/Moorline.app`.
3. The first time you connect to a server on the local network, macOS asks for local network access. Allow it.

### Linux

- Debian, Ubuntu: `sudo apt install ./moorline-<version>-linux-x86_64.deb`. apt installs the
  dependencies itself. Moorline appears in the application menu; from a terminal, run `moorline`.
- AppImage: `chmod +x moorline-<version>-linux-x86_64.AppImage`, then run the file. If it
  complains about FUSE, install `libfuse2` (`libfuse2t64` on Ubuntu 24.04) or run it
  with `--appimage-extract-and-run`.

You need a Vulkan or OpenGL driver (Mesa is in almost every distribution), and X11 or Wayland.

## Connect to Claude

The `moorline-mcp` bridge is installed together with the app:

| Install | Bridge path |
|---|---|
| Windows | `C:\Program Files\Moorline\moorline-mcp.exe` |
| macOS | `/Applications/Moorline.app/Contents/MacOS/moorline-mcp` |
| Linux, deb | `/usr/bin/moorline-mcp` |
| Linux, AppImage | `./moorline-<version>-linux-x86_64.AppImage --appimage-extract` unpacks it to `squashfs-root/usr/bin/moorline-mcp` |

First, open Moorline once and create the vault: the app records its own path (`app_path`)
and the bridge token. If the window is closed, the bridge starts Moorline without a window. In that case
the vault opens only if "Remember on this device" was checked at unlock, and anything that needs
confirmation is rejected. Open the window, and the questions appear there.

### Claude Desktop (macOS, Windows)

Extension: download `moorline-<version>-<os>-<arch>.mcpb` from the release and double-click it,
or use Settings → Extensions → "Install Extension". There is no extension for Intel Macs.

Manually: Settings → Developer → "Edit Config" opens `claude_desktop_config.json`
(`%APPDATA%\Claude\` on Windows, `~/Library/Application Support/Claude/` on macOS). Add the bridge
and restart Claude Desktop:

```json
{
  "mcpServers": {
    "moorline": {
      "command": "C:\\Program Files\\Moorline\\moorline-mcp.exe"
    }
  }
}
```

On macOS: `"command": "/Applications/Moorline.app/Contents/MacOS/moorline-mcp"`.

### Claude Code

```bash
# Windows (PowerShell)
claude mcp add --scope user moorline -- "C:\Program Files\Moorline\moorline-mcp.exe"
# macOS
claude mcp add --scope user moorline -- /Applications/Moorline.app/Contents/MacOS/moorline-mcp
# Linux, deb
claude mcp add --scope user moorline -- /usr/bin/moorline-mcp

claude mcp list        # moorline: ✓ Connected
```

Skill for the model (how to work with the tools): copy `packaging/skill` to
`~/.claude/skills/moorline/`. Bridge options, logs and the skill for Claude Desktop are in
[packaging/mcpb/README.md](packaging/mcpb/README.md).

Check: ask Claude "show my hosts in moorline". An action that needs confirmation
appears as a card in the Moorline window feed. The agent mode for a host is changed on the host's tab or
with Ctrl/Cmd+Shift+A.

## Build from source

rustup installs the required Rust version from `rust-toolchain.toml`. You also need:

- Linux: `pkg-config libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig1-dev
  libfreetype6-dev libxcb1-dev libx11-xcb-dev libdbus-1-dev libasound2-dev` (Debian, Ubuntu).
- macOS: Xcode. In Xcode 26 the Metal shader compiler is installed separately:
  `xcodebuild -downloadComponent MetalToolchain`.
- Windows: Visual Studio Build Tools (C++) and NASM (`winget install NASM.NASM`). It is required by
  `aws-lc-sys`, the crypto backend of russh. Without NASM, set `AWS_LC_SYS_PREBUILT_NASM=1`: the crate uses
  the prebuilt objects from its package.

```bash
cargo build --release -p moorline-app -p moorline-mcp   # target/release/moorline and moorline-mcp
cargo run -p moorline-app --features fake               # demo on test data, saves nothing
```

The installers (msi, dmg, deb, AppImage) are built by `packaging/package.sh`; see [packaging/README.md](packaging/README.md).

## Development

- `ARCHITECTURE.md`: how it works; `PLAN.md`: packages and rounds; `CLAUDE.md`: rules for agents.
- `crates/moorline-api`: contracts between crates and shared logic: agent permissions (`agent::evaluate`),
  validated types and quoting for the shell (`shell`), the MCP tool table (`agent::tool_catalog`).
- Checks as in CI: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`; e2e against test servers in Docker: [testenv/README.md](testenv/README.md).
- CI: `.github/workflows/ci.yml` (Linux, macOS, Windows, licenses, e2e, linters, nightly fuzzing),
  `.github/workflows/release.yml` (installers and a draft release).

## License

GPL-3.0-only (the `LICENSE` file; in the installed app, `LICENSE.txt`). The licenses of the third-party
crates the binaries are built from are next to it in `THIRD-PARTY-LICENSES.txt`. The source code of any
build is the commit it was built from; for a release, that is its tag.
