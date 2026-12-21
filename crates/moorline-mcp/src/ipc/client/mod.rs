//! The client side of the protocol: the bridge, and a starting GUI that takes the endpoint over.

mod incoming;
mod ipc_client;
mod routes;
mod wire;

pub use incoming::CatalogEntry;
pub use ipc_client::*;
