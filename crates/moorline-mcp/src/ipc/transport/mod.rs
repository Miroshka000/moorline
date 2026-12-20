//! The local socket under the protocol: a Unix socket (0600 in a private directory, peer uid
//! checked both ways) or a Windows named pipe (first instance only, user-only DACL, remote
//! clients rejected, the server's user SID checked by the client).
//!
//! Each platform module provides `Listener` (`bind`, `accept`), `connect`, the stream types and
//! `default_endpoint_name`.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::*;
#[cfg(windows)]
pub(crate) use windows::*;

use moorline_api::KError;
use std::io;

#[derive(Debug, thiserror::Error)]
pub(crate) enum TransportError {
    /// Another process already serves this endpoint.
    #[error("{0} is already served by another process")]
    InUse(String),
    /// Nobody listens there: no socket or pipe, or a socket left over from a crash.
    #[error("nothing listens at {0}")]
    NotListening(String),
    /// Every pipe instance is taken: the server is busy or handing over.
    #[error("{0} is busy")]
    Busy(String),
    /// The other end runs as another user: it must never see the token.
    #[error("{0} belongs to another user")]
    ForeignOwner(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl TransportError {
    /// Nobody serves the endpoint right now, but an app may (again) soon.
    pub(crate) fn is_absent(&self) -> bool {
        matches!(self, Self::NotListening(_) | Self::Busy(_))
    }
}

impl From<TransportError> for KError {
    fn from(error: TransportError) -> Self {
        match error {
            TransportError::InUse(_) => KError::Conflict(error.to_string()),
            TransportError::Io(e) => KError::Io(e.to_string()),
            TransportError::NotListening(_)
            | TransportError::Busy(_)
            | TransportError::ForeignOwner(_) => KError::Connection(error.to_string()),
        }
    }
}
