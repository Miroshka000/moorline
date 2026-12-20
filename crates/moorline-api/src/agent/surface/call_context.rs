/// Context of one tool call (who is calling). Filled by the IPC server from the bridge handshake.
#[derive(Debug, Clone)]
pub struct CallContext {
    /// MCP `clientInfo.name` relayed by the bridge. Self-reported: informational, not an identity.
    pub client: String,
}
