//! moorline (bin): the desktop app, or `--headless-agent` for the agent bridge. Owner: P9.

// A GUI binary on Windows: no empty console window opens next to the app. The bridge talks to
// `--headless-agent` over the IPC pipe, not stdio, so nothing reads the console anyway.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    moorline_app::run()
}
