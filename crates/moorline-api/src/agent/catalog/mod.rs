//! The MCP tool catalog: name, description and input schema of every tool, in
//! [`ToolName::ALL`] order. The app serves it to the bridge (IPC `ListTools`), so the bridge
//! and the app can never disagree on a schema.

#[cfg(test)]
mod tests;

use crate::agent::ToolName;
use serde::{Deserialize, Serialize};

/// One MCP tool as listed to the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: ToolName,
    pub description: String,
    /// JSON Schema of the request: always an object.
    pub input_schema: serde_json::Value,
}

/// Every tool, in MCP order.
pub fn tool_catalog() -> Vec<ToolInfo> {
    ToolName::ALL
        .iter()
        .map(|&name| ToolInfo {
            name,
            description: name.description().to_owned(),
            input_schema: name.input_schema(),
        })
        .collect()
}
