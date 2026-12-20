//! [`FakeAgentService`]: every agent tool on top of the core traits, so the MCP bridge, the
//! approval bar and agent tests work without servers. Decisions come only from
//! `moorline_api::agent::evaluate`; the fake's classification of `exec` is a tiny stand-in
//! for P6's (`uptime`, `df -h`… are Read, `sudo` is Dangerous, the rest Exec), local paths are
//! not canonicalized and copied folders do not list their entries.
//!
//! Approvals go to the `Approver` with `approval_timeout_secs`; on timeout the request is
//! withdrawn (`TimedOut`) and the call fails with `ApprovalTimeout`; when the caller drops the
//! call future (IPC `Cancel`), the request is withdrawn with `Cancelled`. "For N minutes" grants
//! live in memory, "always" grants are saved to the agent settings. Every call is audited.

mod approval;
mod docker;
mod docker_images;
mod exec;
mod files;
mod forwards;
mod gate;
mod host_call;
mod hosts;
mod jobs;
mod plan;
mod read_lines;
mod remote_state;
mod service;
mod system;
mod transfers;

use plan::CallPlan;
pub use service::*;
