//! The russh client side of one hop: handler, host key check, remote forward routes.

mod forwards;
mod handler;
mod hostkey;
mod outcome;

pub(crate) use forwards::RemoteForwards;
pub(crate) use handler::ClientHandler;
pub(crate) use hostkey::{Hop, HostKeyCheck};
pub(crate) use outcome::{HandshakeOutcome, ServerChannels};

/// The russh handle of a connected hop.
pub(crate) type SshHandle = russh::client::Handle<ClientHandler>;
