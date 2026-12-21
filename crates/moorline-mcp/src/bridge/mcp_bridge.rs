//! [`McpBridge`]: the MCP server Claude Desktop and Claude Code talk to over stdio. It holds no
//! state of its own: tools come from the app (`ListTools`), calls go to the app, and an MCP
//! `notifications/cancelled` turns into an IPC `Cancel`.

use super::app_link::{Answer, AppLink};
use super::config::BridgeConfig;
use super::present;
use moorline_api::KError;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::Value;
use std::sync::Arc;

/// Read on every turn by the model, so it stays short; `packaging/skill/SKILL.md` has the rest.
const INSTRUCTIONS: &str = "Moorline runs commands and manages files, Docker, services and port \
forwards on the user's saved SSH servers. Start with hosts_list and host_status, read logs before \
changing anything, continue long output with the returned cursors and poll job_status or \
transfer_status for long work. Calls may wait for the user's approval in the Moorline window; a \
denied call is final unless the user asks again.";

/// The name used when the MCP client did not introduce itself.
const UNNAMED_CLIENT: &str = "unknown";
const MAX_RELAYED_NAME_CHARS: usize = 256;

/// The stdio MCP server of the `moorline-mcp` binary.
#[derive(Clone)]
pub struct McpBridge {
    link: Arc<AppLink>,
}

impl McpBridge {
    /// A bridge that finds (or starts) the app as `config` says.
    pub fn new(config: BridgeConfig) -> Self {
        Self {
            link: Arc::new(AppLink::new(config)),
        }
    }
}

impl ServerHandler for McpBridge {
    fn get_info(&self) -> ServerConfig {
        let server =
            Implementation::new("moorline", env!("CARGO_PKG_VERSION")).with_title("Moorline");
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(server)
            .with_instructions(INSTRUCTIONS)
    }

    /// The running app's catalog; with no app running, the catalog this bridge was built with
    /// (listing tools never starts the app).
    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let entries = match self.link.catalog(&client_name(&context)).await {
            Ok(entries) => entries,
            Err(e) => {
                tracing::info!(reason = %e, "listing the tools this bridge was built with");
                present::builtin_catalog()
            }
        };
        let tools = entries.into_iter().map(present::tool).collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let client = client_name(&context);
        let params = Value::Object(request.arguments.unwrap_or_default());
        // Dropping the call on cancellation sends IPC `Cancel`: the app withdraws its approval.
        let answer = tokio::select! {
            answer = self.link.call(&client, &request.name, params) => answer,
            () = context.ct.cancelled() => Answer::unanswered(KError::Cancelled),
        };
        Ok(present::call_result(answer).into())
    }
}

/// The MCP client's own name (`clientInfo.name`), relayed to the app, which cleans it up and
/// cuts it shorter still; this cut only keeps `Hello` small.
fn client_name(context: &RequestContext<RoleServer>) -> String {
    context.client_info().map_or_else(
        || UNNAMED_CLIENT.to_owned(),
        |info| info.name.chars().take(MAX_RELAYED_NAME_CHARS).collect(),
    )
}
