use crate::agent::ToolInfo;
use serde::{Deserialize, Serialize};

/// `Debug` hides `token`, so a `?frame` in a log line never leaks it (security finding I5-06).
#[derive(Clone, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub token: String,
    /// MCP `clientInfo.name` relayed by the bridge, e.g. "claude-ai" / "claude-code".
    pub client: String,
    pub bridge_version: String,
}

impl std::fmt::Debug for Hello {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hello")
            .field("protocol", &self.protocol)
            .field("token", &"***")
            .field("client", &self.client)
            .field("bridge_version", &self.bridge_version)
            .finish()
    }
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
    /// Ask for the tool catalog; answered by [`ServerFrame::Tools`] with the same `id`.
    ListTools {
        id: u64,
    },
    /// Sent by a starting GUI to a headless instance: finish the calls in flight, release the
    /// socket, exit. Answered by [`ServerFrame::HandoverAccepted`].
    Handover,
}

/// Frames from the app to the bridge.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerFrame {
    HelloOk {
        app_version: String,
        headless: bool,
    },
    HelloErr {
        message: String,
    },
    Response(Response),
    Tools {
        id: u64,
        tools: Vec<ToolInfo>,
    },
    /// The socket is released after `in_flight` calls finish.
    HandoverAccepted {
        in_flight: u32,
    },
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
    use crate::ipc::IPC_PROTOCOL_VERSION;
    use serde_json::json;

    fn round_trip<T: Serialize + for<'de> Deserialize<'de>>(frame: &T) -> serde_json::Value {
        let wire = serde_json::to_string(frame).unwrap();
        assert!(!wire.contains('\n'), "a frame must fit on one NDJSON line");
        let back: T = serde_json::from_str(&wire).unwrap();
        let value = serde_json::to_value(frame).unwrap();
        assert_eq!(serde_json::to_value(&back).unwrap(), value);
        value
    }

    #[test]
    fn debug_of_a_hello_hides_the_token() {
        let hello = Hello {
            protocol: 1,
            token: "secret-bridge-token".into(),
            client: "claude-code".into(),
            bridge_version: "0".into(),
        };
        let printed = format!("{hello:?} {:?}", ClientFrame::Hello(hello.clone()));
        assert!(!printed.contains("secret-bridge-token"), "{printed}");
        assert!(printed.contains("claude-code"), "{printed}");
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

    #[test]
    fn tool_catalog_and_handover_frames_round_trip() {
        assert_eq!(
            round_trip(&ClientFrame::ListTools { id: 3 }),
            json!({"type": "list_tools", "id": 3})
        );
        let tools = ServerFrame::Tools {
            id: 3,
            tools: crate::agent::tool_catalog(),
        };
        let wire = round_trip(&tools);
        assert_eq!(wire["tools"][0]["name"], "hosts_list");
        assert_eq!(
            wire["tools"].as_array().map(Vec::len),
            Some(crate::agent::ToolName::ALL.len())
        );

        assert_eq!(
            round_trip(&ClientFrame::Handover),
            json!({"type": "handover"})
        );
        let accepted = ServerFrame::HandoverAccepted { in_flight: 2 };
        assert_eq!(round_trip(&accepted)["in_flight"], 2);
    }
}
