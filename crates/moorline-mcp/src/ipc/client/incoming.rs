//! Server frames as the client reads them. Tool names stay strings and an error kind this client
//! does not know stays readable, so a bridge older than the app keeps working with it.

use moorline_api::ipc::Outcome;
use moorline_api::{KError, KResult};
use serde::Deserialize;
use serde_json::Value;

/// Mirror of `moorline_api::ipc::ServerFrame` with lenient payloads.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Incoming {
    HelloOk {
        app_version: String,
        headless: bool,
    },
    HelloErr {
        message: String,
    },
    Response {
        id: u64,
        outcome: Value,
    },
    Tools {
        id: u64,
        tools: Vec<CatalogEntry>,
    },
    HandoverAccepted {
        in_flight: u32,
    },
    #[serde(other)]
    Unknown,
}

/// One tool as the app lists it (`moorline_api::agent::ToolInfo` with the name as a string).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CatalogEntry {
    pub name: String,
    pub description: String,
    /// JSON Schema of the request.
    pub input_schema: Value,
}

/// Longest piece of an unreadable reply quoted in an error.
const QUOTED_REPLY_CHARS: usize = 300;

/// The result of a call from a `Response` outcome.
pub(super) fn outcome(raw: &Value) -> KResult<Value> {
    match Outcome::deserialize(raw) {
        Ok(Outcome::Ok(value)) => Ok(value),
        Ok(Outcome::Err(error)) => Err(error),
        Err(_) => {
            let quoted: String = raw.to_string().chars().take(QUOTED_REPLY_CHARS).collect();
            Err(KError::Internal(format!(
                "the app answered something this bridge cannot read: {quoted}"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::agent::tool_catalog;
    use moorline_api::ipc::{Response, ServerFrame};
    use serde_json::json;

    fn wire(frame: &ServerFrame) -> Value {
        serde_json::to_value(frame).unwrap()
    }

    fn parse(value: &Value) -> Incoming {
        Incoming::deserialize(value).unwrap()
    }

    #[test]
    fn every_server_frame_reads_back() {
        let hello = parse(&wire(&ServerFrame::HelloOk {
            app_version: "1.0".into(),
            headless: true,
        }));
        assert!(matches!(hello, Incoming::HelloOk { headless: true, .. }));
        let refused = parse(&wire(&ServerFrame::HelloErr {
            message: "no".into(),
        }));
        assert!(matches!(refused, Incoming::HelloErr { message } if message == "no"));
        let response = wire(&ServerFrame::Response(Response {
            id: 7,
            outcome: Outcome::Err(KError::UserDenied),
        }));
        let Incoming::Response { id, outcome: raw } = parse(&response) else {
            panic!("{response}");
        };
        assert_eq!(id, 7);
        assert!(matches!(outcome(&raw), Err(KError::UserDenied)));
        let accepted = parse(&wire(&ServerFrame::HandoverAccepted { in_flight: 3 }));
        assert!(matches!(
            accepted,
            Incoming::HandoverAccepted { in_flight: 3 }
        ));
    }

    #[test]
    fn the_catalog_reads_back_with_string_names() {
        let catalog = tool_catalog();
        let frame = wire(&ServerFrame::Tools {
            id: 1,
            tools: catalog.clone(),
        });
        let Incoming::Tools { tools, .. } = parse(&frame) else {
            panic!("{frame}");
        };
        let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        let expected: Vec<_> = catalog.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, expected);
        assert_eq!(tools[2].input_schema, catalog[2].input_schema);
    }

    #[test]
    fn newer_apps_stay_readable() {
        let tools = json!({"type": "tools", "id": 2, "tools": [
            {"name": "brand_new_tool", "description": "x", "input_schema": {"type": "object"}}
        ]});
        assert!(
            matches!(parse(&tools), Incoming::Tools { ref tools, .. } if tools[0].name == "brand_new_tool")
        );
        assert!(matches!(parse(&json!({"type": "news"})), Incoming::Unknown));
        let error = outcome(&json!({"err": {"kind": "quota_exceeded"}}));
        assert!(matches!(error, Err(KError::Internal(ref m)) if m.contains("quota_exceeded")));
        assert_eq!(outcome(&json!({"ok": [1]})).unwrap(), json!([1]));
    }
}
