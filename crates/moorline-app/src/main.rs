//! moorline (bin): the desktop app, or `--headless-agent` for the agent bridge. Owner: P9.

fn main() -> anyhow::Result<()> {
    moorline_app::run()
}
