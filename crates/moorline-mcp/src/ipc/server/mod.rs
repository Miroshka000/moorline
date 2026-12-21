//! The app's side of the protocol.

mod calls;
mod client_name;
mod config;
mod connection;
mod control;
mod handshake;
mod in_flight;
mod ipc_server;
mod outbox;
mod shared;
mod takeover;
#[cfg(test)]
mod tests;

pub use config::IpcServerConfig;
pub use control::ServerControl;
pub use ipc_server::*;

#[cfg(test)]
use config::ServerLimits;
