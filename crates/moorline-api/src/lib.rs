//! # moorline-api — frozen contracts
//!
//! Every crate in the workspace talks to every other crate **only** through the
//! types and traits in this crate. Package agents implement these traits; they do
//! not change them. A change here is an *interface change request* (see CLAUDE.md):
//! it goes through the integrator, never through a package agent.
//!
//! Layout:
//! - [`core`]     — the `Core`: every service as a trait object, plus `CoreConfig`
//! - [`ids`]      — typed UUID ids
//! - [`model`]    — persisted domain objects (hosts, identities, snippets, …)
//! - [`paths`]    — names of Moorline's files and folders on disk
//! - [`secret`]   — zeroizing secret wrappers
//! - [`shell`]    — validators and quoting for everything that goes into a remote command
//! - [`error`]    — the one error type crossing crate boundaries
//! - [`event`]    — the core event bus payloads
//! - [`ssh`]      — sessions, shells, exec, raw channels
//! - [`sftp`]     — remote file system + transfer engine
//! - [`forward`]  — port forwarding
//! - [`store`]    — vault / persistence traits
//! - [`settings`] — app preferences (`settings.toml`)
//! - [`interact`] — callbacks that need a human (host keys, prompts)
//! - [`term`]     — terminal emulator model used by the UI terminal view
//! - [`agent`]    — the AI-agent tool surface (what MCP exposes)
//! - [`ipc`]      — wire protocol between `moorline-mcp` bridge and the app
//! - `test_corpus` — shell-injection inputs for tests (feature `test-support`)

pub mod agent;
pub mod core;
pub mod error;
pub mod event;
pub mod forward;
pub mod ids;
pub mod interact;
pub mod ipc;
pub mod model;
pub mod paths;
pub mod secret;
pub mod settings;
pub mod sftp;
pub mod shell;
pub mod ssh;
pub mod store;
pub mod term;
#[cfg(any(test, feature = "test-support"))]
pub mod test_corpus;

pub use error::{Candidate, KError, KResult};

/// Bumped by the integrator whenever anything in this crate changes shape.
/// 2: permission modes and rules, Core here, shell guards, typed IPC frames, HMAC audit.
pub const API_VERSION: u32 = 2;
