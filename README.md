<p align="center">
  <img src="docs/assets/banner.png" alt="Moorline: SSH and SFTP for you and your AI agents" width="100%">
</p>

<p align="center">
  <a href="https://github.com/Miroshka000/moorline/actions/workflows/ci.yml"><img src="https://github.com/Miroshka000/moorline/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0B63EC" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-0B63EC" alt="License: GPL-3.0"></a>
</p>

<p align="center">English · <a href="README.ru.md">Русский</a></p>

⛵ **Moorline** is a native SSH and SFTP client written in Rust. For you, it is a terminal, a file
manager and a safe for your keys. For your AI agent, it is a set of MCP tools: the agent reads logs,
edits configs and restarts services on the hosts you saved, within the limits you set for each one.
It never sees your passwords or keys.

> [!NOTE]
> This is the first beta, 0.1.0-beta.1. Only the Windows installer is built for now, and it is not
> signed yet. Known limitations are in the [changelog](CHANGELOG.md).

## What it does

- 🖥️ **Terminal.** Tabs and splits, local shells, regex search through the scrollback, images
  (Sixel and kitty), ligatures, and a row of buttons for vim, nano, htop, less, mc and tmux.
- 📁 **Files.** Two panes, each showing this computer or any host. Drag between any two, server to
  server included. Transfers run in parallel, can be paused and pick up where they stopped.
- 🔀 **Port forwarding.** Local, remote and SOCKS5. Saved forwards can start on their own when the
  host connects.
- 🧭 **Any route in.** Chains of jump hosts, SOCKS5 and HTTP proxies, ProxyCommand, ssh-agent and
  Pageant. Your hosts come over from `~/.ssh/config`.
- 🐳 **Server panels.** Docker containers, images and logs, systemd journals, and snippets with
  variables, right next to the terminal.
- 🔐 **Vault.** Hosts, keys and passwords are encrypted on your disk (XChaCha20-Poly1305 and
  Argon2id). No account, no cloud.
- 🤖 **AI agents.** 25 tools for any agent that speaks MCP: Claude, Cursor, Codex, VS Code and
  others. With permissions, approvals and an audit log.

## You decide what the agent may do

Each host has its own mode, and you can change it at any time:

| Mode | What the agent may do on this host |
|---|---|
| **Hidden** | Nothing: for the agent, the host does not exist |
| **Read only** (default) | Look at files, logs, services and containers |
| **Ask** | Look freely; everything else waits for your click |
| **Auto edits** | Edit files, restart services and containers; commands and dangerous actions wait for you |
| **No questions** | Everything, except dangerous actions and whatever your ask and deny rules cover |

When the agent needs your permission, a card with the exact command appears in the window. Allow it
once, for 10 minutes or always, or deny it.

Some things hold in every mode:

- The agent gets no passwords and no private keys. It names a host, and Moorline signs in.
- Moorline's own files are closed to it. Sensitive files on your computer, such as `~/.ssh` and
  `.env`, always ask.
- Text that looks like a key, a token or a password is cut from what the agent reads.
- Every call is written to an audit log, and Moorline can tell if the log was tampered with.

```mermaid
flowchart LR
    agent["Your AI agent<br>(any MCP client)"] -->|MCP| bridge["moorline-mcp"]
    bridge --> app["Moorline<br>vault, permissions, audit log"]
    you(["You"]) -->|allow or deny| app
    app -->|SSH, SFTP| servers[("Your servers")]
```

## Install

1. Download `moorline-<version>-windows-x86_64.msi` from [Releases](../../releases). Betas are
   marked as pre-releases.
2. Run it. The installer is not signed, so Windows warns about an unknown publisher: choose
   "More info", then "Run anyway".
3. Open Moorline and create a vault. The master password encrypts everything in it and cannot be
   recovered.
4. Add a host, or import your `~/.ssh/config`.

A new version installs over the old one. To check a download, compare `Get-FileHash <file>` with
`SHA256SUMS` from the release.

Every commit to `main` is built too: open a run of the
[Release](../../actions/workflows/release.yml) workflow and take the installer from the bottom of
the page (kept for 30 days, needs a GitHub account).

macOS and Linux packages are on hold. You can still [build Moorline](#build-from-source) there.

## Connect your agent

Open Moorline at least once first: it leaves its path and an access token for the `moorline-mcp`
bridge, which is installed next to it. The bridge is an ordinary MCP server on stdio, so any MCP
client can use it.

**Claude Code**

```powershell
claude mcp add --scope user moorline -- "C:\Program Files\Moorline\moorline-mcp.exe"
```

**Claude Desktop**

Double-click `moorline-<version>-windows-x86_64.mcpb` from the release.

**Cursor, Codex, VS Code and other MCP clients**

Add a local (stdio) server that runs `C:\Program Files\Moorline\moorline-mcp.exe`, without
arguments. Many clients take it as JSON:

```json
{
  "mcpServers": {
    "moorline": {
      "command": "C:\\Program Files\\Moorline\\moorline-mcp.exe"
    }
  }
}
```

Then try:

- "Show my hosts in Moorline."
- "nginx on web-1 returns 502. Find out why."
- "Restart the api container on staging and check its log."

<details>
<summary>When the Moorline window is closed</summary>

The bridge starts Moorline in the background. The vault then opens only if you ticked "Remember on
this device" when you unlocked it, and everything that needs your permission is refused. Open the
window, and the questions appear there.

</details>

<details>
<summary>Instructions that teach the model to use Moorline well</summary>

They are in [packaging/skill/SKILL.md](packaging/skill/SKILL.md). For Claude Code, copy the
`packaging/skill` folder to `~/.claude/skills/moorline/`; for other agents, add the text to their
instructions. The bridge options and its logs are in
[packaging/mcpb/README.md](packaging/mcpb/README.md) (in Russian).

</details>

## Build from source

rustup installs the right Rust version by itself (`rust-toolchain.toml`). On Windows you also need
Visual Studio Build Tools (C++) and NASM (`winget install NASM.NASM`). Without NASM, set
`AWS_LC_SYS_PREBUILT_NASM=1`.

```bash
cargo run -p moorline-app --features fake               # a demo on made-up servers, saves nothing
cargo build --release -p moorline-app -p moorline-mcp   # target/release/moorline and moorline-mcp
```

<details>
<summary>Linux and macOS</summary>

- Debian, Ubuntu: `sudo apt install pkg-config libxkbcommon-x11-dev libwayland-dev libvulkan-dev
  libfontconfig1-dev libfreetype6-dev libxcb1-dev libx11-xcb-dev libdbus-1-dev libasound2-dev`
- macOS: Xcode. In Xcode 26 the Metal compiler is a separate download:
  `xcodebuild -downloadComponent MetalToolchain`

</details>

Before a pull request, run what CI runs:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Docs

| Document | What is in it |
|---|---|
| [CHANGELOG.md](CHANGELOG.md) | What changed, and known limitations (in Russian) |
| [ARCHITECTURE.md](ARCHITECTURE.md) | How Moorline is built: crates, permissions, security, storage (in Russian) |
| [docs/security/findings.md](docs/security/findings.md) | Security findings and how each was closed (in Russian) |
| [packaging/README.md](packaging/README.md) | How the installers are made (in Russian) |
| [testenv/README.md](testenv/README.md) | Test servers in Docker for the end-to-end tests |

Next up, in 0.2: sync between your devices over the local network, an Android client, and agent
tools for adding hosts and keys.

Found a bug? [Open an issue](../../issues).

## License

[GPL-3.0-only](LICENSE). The licenses of the crates inside the binaries are in
`THIRD-PARTY-LICENSES.txt`, next to the installed app. The source of any build is the commit it was
made from; for a release, that is its tag.
