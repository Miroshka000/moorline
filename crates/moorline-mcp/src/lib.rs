//! moorline-mcp: how AI agents reach Moorline. Owner: P7 (see PLAN.md, ARCHITECTURE.md §4–§6).
//!
//! - [`ipc`]: the protocol of `moorline_api::ipc` over a local socket. The app runs an
//!   [`ipc::IpcServer`] around its `AgentService`; the bridge (and a starting GUI that takes over
//!   from a headless instance) use an [`ipc::IpcClient`].
//! - [`bridge`]: the stdio MCP server of the `moorline-mcp` binary.
//! - [`AgentToken`], [`write_app_path`] and friends: the files in `<config>/moorline/` that the app
//!   writes for the bridge.
//!
//! In the app:
//! ```no_run
//! # async fn run(agent: std::sync::Arc<dyn moorline_api::agent::AgentService>) -> moorline_api::KResult<()> {
//! use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig, ServeEnd};
//! let config_dir = moorline_mcp::default_config_dir()?;
//! moorline_mcp::write_app_path(&config_dir, &std::env::current_exe()?).await?;
//! let server = IpcServer::bind(IpcServerConfig {
//!     endpoint: IpcEndpoint::for_current_user()?,
//!     token: moorline_mcp::AgentToken::load_or_create(&config_dir).await?,
//!     app_version: env!("CARGO_PKG_VERSION").to_owned(),
//!     headless: false,
//! })
//! .await?;
//! let control = server.control(); // set_token after a rotation, shutdown on exit
//! if server.serve(agent).await == ServeEnd::HandedOver {
//!     // only a headless instance hands over: it exits now
//! }
//! # drop(control);
//! # Ok(())
//! # }
//! ```

mod agent_token;
mod app_path;
pub mod bridge;
pub mod ipc;
mod platform;
mod private_file;
mod sync;

pub use agent_token::AgentToken;
pub use app_path::{HEADLESS_AGENT_FLAG, default_config_dir, read_app_path, write_app_path};
