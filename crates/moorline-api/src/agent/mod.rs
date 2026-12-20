//! The AI-agent tool surface. `moorline-agent` implements [`AgentService`] on top of the
//! core traits; `moorline-mcp` exposes each method 1:1 as an MCP tool (tool name =
//! [`ToolName`] in snake_case, input schema = the request type's JsonSchema) and routes calls
//! with [`dispatch`].
//!
//! Design rules (keep tool results small and predictable for the model):
//! - Hosts are referenced by `host` (id **or** exact label). Agents never see keys or passwords.
//! - Every list result is bounded and carries `next_cursor` when there is more.
//! - Long work returns a `JobId`/`TransferId`; poll with `job_status` / `transfer_status`.
//! - Every call is described as a [`PolicyCall`] and decided by [`evaluate`] against the
//!   host's [`AgentMode`] and the user's [`PermissionRule`]s: it runs, waits for a human in the
//!   app ([`Approver`]) or is refused. Every call, refusals included, is appended to the audit log.

mod approval;
mod catalog;
mod policy;
mod rules;
mod surface;
#[cfg(test)]
mod test_support;
mod tools;

pub use approval::*;
pub use catalog::*;
pub use policy::*;
pub use rules::*;
pub use surface::*;
pub use tools::*;
