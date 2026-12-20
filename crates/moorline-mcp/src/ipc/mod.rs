//! The bridge protocol of `moorline_api::ipc` over a local socket: [`IpcServer`] runs in the app
//! around its `AgentService`, [`IpcClient`] in the bridge (and in a GUI taking over from a
//! headless instance).

mod client;
mod endpoint;
mod frames;
pub(crate) mod refusals;
mod server;
pub(crate) mod transport;

pub use client::*;
pub use endpoint::IpcEndpoint;
pub use server::*;
