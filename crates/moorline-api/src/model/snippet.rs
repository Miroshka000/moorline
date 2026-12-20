use crate::ids::SnippetId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Snippet {
    pub id: SnippetId,
    pub name: String,
    /// Body with `{{var}}` placeholders, filled in by the UI before sending.
    pub body: String,
    pub description: String,
    pub tags: Vec<String>,
}
