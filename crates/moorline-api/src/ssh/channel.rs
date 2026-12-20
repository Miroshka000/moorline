use std::pin::Pin;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// A raw bidirectional SSH channel (direct-tcpip, subsystem).
pub type ChannelIo = Pin<Box<dyn ChannelStream>>;
pub trait ChannelStream: AsyncRead + AsyncWrite + Send {}
impl<T: AsyncRead + AsyncWrite + Send> ChannelStream for T {}

/// Incoming connections for a `tcpip-forward` request.
pub struct RemoteForwardListener {
    /// Port actually bound on the server (differs from request when 0 was asked).
    pub bound_port: u16,
    pub incoming: mpsc::Receiver<IncomingForward>,
}

pub struct IncomingForward {
    pub originator: String,
    pub originator_port: u16,
    pub io: ChannelIo,
}
