//! The bridge protocol of `moorline_api::ipc` over a local socket: [`IpcServer`] runs in the app
//! around its `AgentService`, [`IpcClient`] in the bridge (and in a GUI taking over from a
//! headless instance).

mod client;
mod endpoint;
mod frames;
pub(crate) mod refusals;
mod server;
pub(crate) mod transport;

use std::time::Duration;

/// How long a handing-over instance lets its calls in flight finish before cancelling them.
/// Whoever waits for the endpoint during a handover (a GUI taking over, a bridge reconnecting)
/// waits longer than this.
pub(crate) const HANDOVER_DRAIN: Duration = Duration::from_secs(120);

/// [`HANDOVER_DRAIN`] plus time to release the endpoint and bind it again.
pub(crate) const HANDOVER_PATIENCE: Duration = Duration::from_secs(HANDOVER_DRAIN.as_secs() + 30);

pub use client::*;
pub use endpoint::IpcEndpoint;
pub use server::*;
