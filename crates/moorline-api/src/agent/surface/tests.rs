use super::*;
use crate::KError;
use serde_json::json;

fn cx() -> CallContext {
    CallContext {
        client: "claude-code".into(),
    }
}

#[tokio::test]
async fn dispatch_decodes_and_routes_to_the_matching_method() {
    let params = json!({"host": "web", "command": "uptime"});
    let result = dispatch(&RefusingService, &cx(), ToolName::Exec, params).await;
    assert!(
        matches!(result, Err(KError::Unsupported(ref m)) if m == "exec"),
        "{result:?}"
    );
    let listing = dispatch(&RefusingService, &cx(), ToolName::ForwardList, json!({})).await;
    assert!(matches!(listing, Err(KError::Unsupported(ref m)) if m == "forward_list"));
}

#[tokio::test]
async fn dispatch_rejects_params_of_the_wrong_shape() {
    let result = dispatch(&RefusingService, &cx(), ToolName::Exec, json!({"host": 1})).await;
    assert!(
        matches!(result, Err(KError::Invalid(ref m)) if m.starts_with("exec:")),
        "{result:?}"
    );
}

#[test]
fn every_tool_has_a_short_description_and_an_object_schema() {
    for &tool in ToolName::ALL {
        let len = tool.description().chars().count();
        assert!(len > 0 && len <= 120, "{tool}: {len}");
        assert_eq!(tool.input_schema()["type"], "object", "{tool}");
    }
}
