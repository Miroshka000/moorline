//! Wire protocol between `moorline-mcp` (stdio MCP server launched by Claude Desktop /
//! Claude Code) and the running moorline app, which owns sessions, vault and approvals.
//!
//! Transport: newline-delimited JSON, at most [`MAX_FRAME_BYTES`] per line, over a local socket:
//! - Unix: `$XDG_RUNTIME_DIR/moorline/agent.sock` (macOS: `~/Library/Application Support/moorline/agent.sock`), mode 0600.
//!   Without `XDG_RUNTIME_DIR`: `<temp_dir>/moorline-<uid>/agent.sock`, the folder 0700 and owned
//!   by the user. The socket's folder is Moorline's: agents never reach it (`LocalPathKind::Moorline`).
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
//! [`ClientFrame::ListTools`] returns the app's tool catalog, which the bridge serves to the MCP
//! client as is, so a bridge and an app of different versions never disagree on a schema.
//!
//! One instance owns the socket. If no app is running the bridge starts
//! `moorline --headless-agent` (same binary, no window; its path is in
//! `<config_dir>/moorline/app_path`, written by the app at every start); it serves the same
//! socket with an Approver that denies everything needing approval. A GUI that finds the socket
//! taken by a headless instance sends [`ClientFrame::Handover`]: the headless instance finishes
//! its calls in flight, releases the socket and exits, then the GUI binds it.

mod frames;

pub use frames::*;

pub const IPC_PROTOCOL_VERSION: u32 = 2;
/// Longest accepted NDJSON line; longer frames close the connection.
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
/// Unix socket file name inside the per-user runtime directory.
pub const SOCKET_FILE_NAME: &str = "agent.sock";
/// Windows pipe name prefix; the current user's SID completes it.
pub const PIPE_NAME_PREFIX: &str = r"\\.\pipe\moorline-agent-";
// Token and app path file names: see `crate::paths`.
