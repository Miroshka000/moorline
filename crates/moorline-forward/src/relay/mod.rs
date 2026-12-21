//! Moving bytes between a TCP connection on this machine and an SSH channel, with counters.
//!
//! Forwarded connections get TCP keepalive but no idle timeout: a forward carries any protocol,
//! and a database or shell connection may stay quiet for hours on purpose. A peer that vanished
//! is found by keepalive here and by the SSH session's own keepalive on the server side.

mod metered;
mod socket;
mod traffic;
mod tunnel;

pub(crate) use socket::*;
pub(crate) use traffic::*;
pub(crate) use tunnel::*;

use tokio::task::JoinError;
use tracing::warn;

/// Connections one forward carries at once; more are closed as they arrive.
pub(crate) const MAX_CONNECTIONS_PER_FORWARD: usize = 512;

/// Reports a forward task that panicked; one that finished or was cut needs no word.
pub(crate) fn log_panic(finished: Result<(), JoinError>) {
    if let Err(error) = finished
        && error.is_panic()
    {
        warn!(%error, "a forward task panicked");
    }
}
