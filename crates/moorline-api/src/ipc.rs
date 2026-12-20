//! Wire protocol between `moorline-mcp` (stdio MCP server launched by Claude Desktop /
//! Claude Code) and the running moorline app, which owns sessions, vault and approvals.
//!
//! Transport: newline-delimited JSON, at most [`MAX_FRAME_BYTES`] per line, over a local socket:
//! - Unix: `$XDG_RUNTIME_DIR/moorline/agent.sock` (macOS: `~/Library/Application Support/moorline/agent.sock`), mode 0600.
//! - Windows: named pipe `\\.\pipe\moorline-agent-<user SID>`. The app creates it with
//!   `FILE_FLAG_FIRST_PIPE_INSTANCE` and a DACL for the current user only, and refuses to serve if
//!   the name is already taken. Before sending the token the bridge checks that the server process
//!   (`GetNamedPipeServerProcessId`) runs under the same user SID.
//!
//! Auth: the first frame is [`ClientFrame::Hello`] carrying the token from
//! `<config_dir>/moorline/agent.token` (0600 / user-only ACL, created by the app, rotated on demand
//! in Settings → Agents); the app compares it in constant time. After `HelloOk` the bridge sends
//! [`ClientFrame::Request`]s; responses may arrive out of order. [`ClientFrame::Cancel`] withdraws
//! the call's pending approval and stops its work (MCP `notifications/cancelled`).
//!
//! If no app is running the bridge starts `moorline --headless-agent` (same binary, no window),
//! which serves the same socket with an Approver that denies everything needing approval.

use serde::{Deserialize, Serialize};

pub const IPC_PROTOCOL_VERSION: u32 = 2;
/// Longest accepted NDJSON line; longer frames close the connection.
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
/// Unix socket file name inside the per-user runtime directory.
pub const SOCKET_FILE_NAME: &str = "agent.sock";
/// Windows pipe name prefix; the current user's SID completes it.
pub const PIPE_NAME_PREFIX: &str = r"\\.\pipe\moorline-agent-";
/// Token file name inside `<config_dir>/moorline/`.
pub const TOKEN_FILE_NAME: &str = "agent.token";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub token: String,
    /// MCP `clientInfo.name` relayed by the bridge, e.g. "claude-ai" / "claude-code".
    pub client: String,
    pub bridge_version: String,
}

/// Frames from the bridge to the app.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientFrame {
    Hello(Hello),
    Request(Request),
    /// The MCP client gave up on request `id`: withdraw its approval and stop its work.
    Cancel {
        id: u64,
    },
}

/// Frames from the app to the bridge.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerFrame {
    HelloOk { app_version: String, headless: bool },
    HelloErr { message: String },
    Response(Response),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    /// [`crate::agent::ToolName`] in snake_case. Kept a string so an unknown name still gets an
    /// error response with its `id`.
    pub method: String,
    /// That tool's request JSON.
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub id: u64,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ok(serde_json::Value),
    Err(crate::KError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KError;
    use serde_json::json;

    fn round_trip<T: Serialize + for<'de> Deserialize<'de>>(frame: &T) -> serde_json::Value {
        let wire = serde_json::to_string(frame).unwrap();
        assert!(!wire.contains('\n'), "a frame must fit on one NDJSON line");
        let back: T = serde_json::from_str(&wire).unwrap();
        assert_eq!(
            serde_json::to_value(&back).unwrap(),
            serde_json::to_value(frame).unwrap()
        );
        serde_json::to_value(frame).unwrap()
    }

    #[test]
    fn client_frames_have_a_type_tag() {
        let hello = ClientFrame::Hello(Hello {
            protocol: IPC_PROTOCOL_VERSION,
            token: "t".into(),
            client: "claude-code".into(),
            bridge_version: "0.1.0".into(),
        });
        assert_eq!(round_trip(&hello)["type"], "hello");
        let request = ClientFrame::Request(Request {
            id: 7,
            method: "exec".into(),
            params: json!({"host": "web", "command": "uptime"}),
        });
        assert_eq!(round_trip(&request)["method"], "exec");
        assert_eq!(
            round_trip(&ClientFrame::Cancel { id: 7 }),
            json!({"type": "cancel", "id": 7})
        );
    }

    #[test]
    fn server_frames_carry_ok_or_typed_error() {
        let ok = ServerFrame::Response(Response {
            id: 1,
            outcome: Outcome::Ok(json!({"exit_code": 0})),
        });
        assert_eq!(round_trip(&ok)["outcome"]["ok"]["exit_code"], 0);
        let err = ServerFrame::Response(Response {
            id: 2,
            outcome: Outcome::Err(KError::ApprovalTimeout { secs: 45 }),
        });
        assert_eq!(
            round_trip(&err)["outcome"]["err"]["kind"],
            "approval_timeout"
        );
        let hello_ok = ServerFrame::HelloOk {
            app_version: "0.1.0".into(),
            headless: true,
        };
        assert_eq!(round_trip(&hello_ok)["type"], "hello_ok");
    }
}
