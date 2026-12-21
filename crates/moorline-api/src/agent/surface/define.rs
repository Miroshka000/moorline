/// Generates the whole agent tool surface from one table, so names, descriptions, schemas,
/// the service trait and the IPC routing can never drift apart:
/// - `ToolName` with `ALL`, `as_str`, `description` and `input_schema`;
/// - the `AgentService` trait (one async method per tool);
/// - `dispatch`, which decodes a request, calls the method and encodes the result;
/// - in tests, `RefusingService`, which answers every method with `KError::Unsupported`.
///
/// Row syntax: `Variant => "mcp_name", method(Request) -> Response, "description";`
macro_rules! agent_tools {
    ($( $variant:ident => $name:literal, $method:ident($req:ty) -> $resp:ty, $desc:literal; )*) => {
        /// Stable tool names. The MCP tool list is emitted in exactly this order
        /// (prompt-cache friendly).
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash,
            ::serde::Serialize, ::serde::Deserialize, ::schemars::JsonSchema,
        )]
        pub enum ToolName {
            $( #[serde(rename = $name)] $variant, )*
        }

        impl ToolName {
            /// Every tool, in MCP order.
            pub const ALL: &'static [ToolName] = &[$( ToolName::$variant, )*];

            /// The MCP tool name (same as the serde form).
            pub const fn as_str(self) -> &'static str {
                match self { $( ToolName::$variant => $name, )* }
            }

            /// One or two short lines shown to the model on every turn.
            pub const fn description(self) -> &'static str {
                match self { $( ToolName::$variant => $desc, )* }
            }

            /// JSON Schema of the tool's request type: always an object.
            pub fn input_schema(self) -> ::serde_json::Value {
                match self { $( ToolName::$variant => ::schemars::schema_for!($req).to_value(), )* }
            }
        }

        /// One method per [`ToolName`]. Implemented by `moorline-agent`.
        ///
        /// A call is cancelled by dropping its future at any `.await` (IPC `Cancel`, a bridge
        /// that went away). The implementation then withdraws the approval the call waits for
        /// (`Approver::withdraw(id, ApprovalOutcome::Cancelled)`, from `Drop`) and audits the
        /// cancel itself.
        #[::async_trait::async_trait]
        pub trait AgentService: Send + Sync + 'static {
            $(
                #[doc = $desc]
                async fn $method(&self, cx: &CallContext, req: $req) -> $crate::KResult<$resp>;
            )*
        }

        /// Decode `params` for `tool`, call the matching method, encode its result: the IPC
        /// server's whole routing table.
        pub async fn dispatch(
            service: &dyn AgentService,
            cx: &CallContext,
            tool: ToolName,
            params: ::serde_json::Value,
        ) -> $crate::KResult<::serde_json::Value> {
            match tool {
                $( ToolName::$variant => {
                    let req: $req = decode_request(tool, params)?;
                    encode_result(service.$method(cx, req).await?)
                } )*
            }
        }

        /// Answers every method with `KError::Unsupported(<method>)`: proves routing in tests.
        #[cfg(test)]
        pub(crate) struct RefusingService;

        #[cfg(test)]
        #[::async_trait::async_trait]
        impl AgentService for RefusingService {
            $(
                async fn $method(&self, _: &CallContext, _: $req) -> $crate::KResult<$resp> {
                    Err($crate::KError::Unsupported(stringify!($method).into()))
                }
            )*
        }
    };
}
