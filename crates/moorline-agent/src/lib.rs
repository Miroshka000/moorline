//! moorline-agent: the AI-agent tools (`moorline_api::agent::AgentService`) on top of the core
//! services. Built with [`AgentServiceImpl::new`] from [`AgentDeps`].
//!
//! Every call goes the same way (ARCHITECTURE §4, "Агент"): the host reference is resolved
//! (hidden hosts do not exist), the call is described as a `PolicyCall` (exec classed by the
//! read-only allowlist and danger patterns in [`policy`], local paths canonicalized, remote paths
//! after SFTP `realpath`, copied folders walked), `agent::evaluate` decides, the `Approver` is
//! asked when it says so, the work runs through the core with every word quoted by
//! `moorline_api::shell`, the result is redacted and cut to its budget, and the audit log gets
//! one record, refusals, timeouts and cancels included.

mod call;
mod docker;
mod error;
mod exec;
mod files;
mod forwards;
mod hosts;
mod jobs;
mod local;
mod output;
mod policy;
mod remote;
mod service;
mod sync;
mod system;
mod transfer;

pub use service::{AgentDeps, AgentServiceImpl};
