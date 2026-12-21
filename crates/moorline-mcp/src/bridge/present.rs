//! What the model sees: tools as the app lists them, results as compact JSON text, errors as
//! JSON with the error's kind, detail and message (`isError: true`).

use crate::ipc::CatalogEntry;
use moorline_api::agent::tool_catalog;
use moorline_api::{KError, KResult};
use rmcp::model::{CallToolResult, ContentBlock, JsonObject, Tool};
use serde_json::{Value, json};
use std::sync::Arc;

/// An MCP tool from a catalog entry; a schema that is not an object becomes an empty object.
pub(super) fn tool(entry: CatalogEntry) -> Tool {
    let schema = match entry.input_schema {
        Value::Object(schema) => schema,
        _ => JsonObject::from_iter([("type".to_owned(), json!("object"))]),
    };
    Tool::new(entry.name, entry.description, Arc::new(schema))
}

/// The catalog this bridge was built with: listed when no app is running.
pub(super) fn builtin_catalog() -> Vec<CatalogEntry> {
    tool_catalog()
        .into_iter()
        .map(|info| CatalogEntry {
            name: info.name.as_str().to_owned(),
            description: info.description,
            input_schema: info.input_schema,
        })
        .collect()
}

pub(super) fn call_result(outcome: KResult<Value>) -> CallToolResult {
    match outcome {
        Ok(Value::Null) => CallToolResult::success(vec![ContentBlock::text(r#"{"ok":true}"#)]),
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
        Err(error) => CallToolResult::error(vec![ContentBlock::text(error_json(&error))]),
    }
}

/// `{"kind": …, "detail": …, "message": …}`: the typed error (an ambiguous host lists its
/// candidates) plus one readable line.
fn error_json(error: &KError) -> String {
    let mut value = serde_json::to_value(error).unwrap_or_else(|_| json!({"kind": "internal"}));
    if let Value::Object(fields) = &mut value {
        fields.insert("message".to_owned(), Value::String(error.to_string()));
    }
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::Candidate;

    fn text(result: &CallToolResult) -> &str {
        result.content[0]
            .as_text()
            .map(|t| t.text.as_str())
            .unwrap()
    }

    #[test]
    fn results_are_compact_json_and_unit_results_say_ok() {
        let listed = call_result(Ok(json!([{"label": "web-1"}])));
        assert_eq!(listed.is_error, Some(false));
        assert_eq!(text(&listed), r#"[{"label":"web-1"}]"#);
        assert_eq!(text(&call_result(Ok(Value::Null))), r#"{"ok":true}"#);
    }

    #[test]
    fn errors_keep_their_kind_and_detail() {
        let ambiguous = call_result(Err(KError::Ambiguous {
            what: "host `web`".into(),
            candidates: vec![Candidate {
                id: "1".into(),
                label: "web".into(),
            }],
        }));
        assert_eq!(ambiguous.is_error, Some(true));
        let body: Value = serde_json::from_str(text(&ambiguous)).unwrap();
        assert_eq!(body["kind"], "ambiguous");
        assert_eq!(body["detail"]["candidates"][0]["id"], "1");
        assert_eq!(body["message"], "ambiguous host `web`: 1 candidates");
        let denied: Value =
            serde_json::from_str(text(&call_result(Err(KError::UserDenied)))).unwrap();
        assert_eq!(
            denied,
            json!({"kind": "user_denied", "message": "denied by user"})
        );
    }

    #[test]
    fn tools_keep_name_description_and_schema() {
        let catalog = builtin_catalog();
        assert_eq!(catalog.len(), moorline_api::agent::ToolName::ALL.len());
        let exec = tool(catalog[2].clone());
        assert_eq!(exec.name, "exec");
        assert_eq!(exec.schema_as_json_value(), catalog[2].input_schema);
        let odd = tool(CatalogEntry {
            name: "x".into(),
            description: "y".into(),
            input_schema: json!(true),
        });
        assert_eq!(odd.schema_as_json_value(), json!({"type": "object"}));
    }
}
