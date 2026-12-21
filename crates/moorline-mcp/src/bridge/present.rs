//! What the model sees: tools as the app lists them, results as compact JSON text, errors as
//! JSON with the error's kind, detail and message (`isError: true`).

use super::app_link::Answer;
use crate::ipc::CatalogEntry;
use moorline_api::KError;
use moorline_api::agent::tool_catalog;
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

/// What a headless app's refusal means: it denies every question because nobody is there.
const NOBODY_TO_APPROVE: &str = "nobody could approve this call: Moorline runs in the \
background without its window. Ask the user to open the Moorline app, then call again";

/// What `vault_locked` means to the model: the app cannot tell it whether the vault is locked or
/// was never created (first start), and both need the user at the app.
const VAULT_NOT_OPEN: &str = "the Moorline vault is locked or not created yet. Ask the user to \
open the Moorline app and unlock the vault (or create it, on the first start), then call again";

pub(super) fn call_result(answer: Answer) -> CallToolResult {
    match answer.outcome {
        Ok(Value::Null) => CallToolResult::success(vec![ContentBlock::text(r#"{"ok":true}"#)]),
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
        Err(error) => {
            let message = match error {
                KError::UserDenied if answer.headless => NOBODY_TO_APPROVE.to_owned(),
                KError::VaultLocked => VAULT_NOT_OPEN.to_owned(),
                _ => error.to_string(),
            };
            CallToolResult::error(vec![ContentBlock::text(error_json(&error, message))])
        }
    }
}

/// `{"kind": …, "detail": …, "message": …}`: the typed error (an ambiguous host lists its
/// candidates) plus one readable line.
fn error_json(error: &KError, message: String) -> String {
    let mut value = serde_json::to_value(error).unwrap_or_else(|_| json!({"kind": "internal"}));
    if let Value::Object(fields) = &mut value {
        fields.insert("message".to_owned(), Value::String(message));
    }
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::{Candidate, KResult};

    fn text(result: &CallToolResult) -> &str {
        result.content[0]
            .as_text()
            .map(|t| t.text.as_str())
            .unwrap()
    }

    /// The answer of an app with a window.
    fn window(outcome: KResult<Value>) -> Answer {
        Answer {
            outcome,
            headless: false,
        }
    }

    #[test]
    fn results_are_compact_json_and_unit_results_say_ok() {
        let listed = call_result(window(Ok(json!([{"label": "web-1"}]))));
        assert_eq!(listed.is_error, Some(false));
        assert_eq!(text(&listed), r#"[{"label":"web-1"}]"#);
        assert_eq!(
            text(&call_result(window(Ok(Value::Null)))),
            r#"{"ok":true}"#
        );
    }

    #[test]
    fn errors_keep_their_kind_and_detail() {
        let ambiguous = call_result(window(Err(KError::Ambiguous {
            what: "host `web`".into(),
            candidates: vec![Candidate {
                id: "1".into(),
                label: "web".into(),
            }],
        })));
        assert_eq!(ambiguous.is_error, Some(true));
        let body: Value = serde_json::from_str(text(&ambiguous)).unwrap();
        assert_eq!(body["kind"], "ambiguous");
        assert_eq!(body["detail"]["candidates"][0]["id"], "1");
        assert_eq!(body["message"], "ambiguous host `web`: 1 candidates");
        let denied = call_result(window(Err(KError::UserDenied)));
        let denied: Value = serde_json::from_str(text(&denied)).unwrap();
        assert_eq!(
            denied,
            json!({"kind": "user_denied", "message": "denied by user"})
        );
    }

    #[test]
    fn a_headless_refusal_says_nobody_saw_the_question() {
        let refused = call_result(Answer {
            outcome: Err(KError::UserDenied),
            headless: true,
        });
        let body: Value = serde_json::from_str(text(&refused)).unwrap();
        assert_eq!(body["kind"], "user_denied");
        assert_eq!(body["message"], NOBODY_TO_APPROVE);
        let other = call_result(Answer {
            outcome: Err(KError::Timeout { secs: 5 }),
            headless: true,
        });
        let body: Value = serde_json::from_str(text(&other)).unwrap();
        assert_eq!(
            body["message"], "timed out after 5s",
            "other errors stay as they are"
        );
    }

    #[test]
    fn a_locked_vault_may_also_be_one_not_created_yet() {
        for headless in [false, true] {
            let locked = call_result(Answer {
                outcome: Err(KError::VaultLocked),
                headless,
            });
            let body: Value = serde_json::from_str(text(&locked)).unwrap();
            assert_eq!(body["kind"], "vault_locked");
            let message = body["message"].as_str().unwrap();
            assert!(message.contains("not created yet"), "{message}");
            assert!(message.contains("open the Moorline app"), "{message}");
        }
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
