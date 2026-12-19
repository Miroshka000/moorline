//! Wire protocol between `moorline-mcp` (stdio MCP server launched by Claude Desktop /
//! Claude Code) and the running moorline app, which owns sessions, vault and approvals.
//!
//! Transport: newline-delimited JSON over a local socket:
//! - Unix: `$XDG_RUNTIME_DIR/moorline/agent.sock` (macOS: `~/Library/Application Support/moorline/agent.sock`), mode 0600
//! - Windows: named pipe `\\.\pipe\moorline-agent-<username>`
//!
//! Auth: first frame is [`Hello`] carrying the token from `<config_dir>/moorline/agent.token`
//! (0600, created by the app, rotated on demand in Settings → Agents).
//! After `HelloOk`, frames are [`Request`]/[`Response`]; `method` = [`crate::agent::ToolName`]
//! in snake_case and `params` = that tool's request JSON. Responses may arrive out of order.
//!
//! If no app is running the bridge starts `moorline --headless-agent` (same binary, no window),
//! which serves the same socket with an Approver that denies everything needing approval.

use serde::{Deserialize, Serialize};

pub const IPC_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub token: String,
    /// MCP `clientInfo.name` relayed by the bridge, e.g. "claude-ai" / "claude-code".
    pub client: String,
    pub bridge_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HelloReply {
    HelloOk { app_version: String, headless: bool },
    HelloErr { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub method: String,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub id: u64,
    #[serde(flatten)]
    pub body: ResponseBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ResponseBody {
    Ok { result: serde_json::Value },
    Err { error: crate::KError },
}
