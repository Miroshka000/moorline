//! Listeners on this machine: `-L` (every connection to one target) and `-D` (SOCKS5 names the
//! target of each connection). Both turn connections into `direct-tcpip` channels.

mod connection;
mod runner;

pub(crate) use runner::*;

use crate::error::ForwardError;
use std::net::SocketAddr;
use tokio::net::TcpListener;

/// Listens on `addr` (port 0 picks a free port).
pub(crate) async fn bind(addr: SocketAddr) -> Result<TcpListener, ForwardError> {
    TcpListener::bind(addr)
        .await
        .map_err(|source| ForwardError::Listen { addr, source })
}
