//! The stdio MCP server of the `moorline-mcp` binary: Claude Desktop / Claude Code on one side,
//! the app (GUI, or a headless instance it starts) on the other.

mod app_link;
mod config;
mod launcher;
mod mcp_bridge;
mod present;

pub use config::*;
pub use mcp_bridge::*;
