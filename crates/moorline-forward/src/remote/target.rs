use crate::relay::{Tunnel, tune};
use crate::spec::Target;
use moorline_api::ssh::IncomingForward;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;
use tracing::debug;

/// Connecting to the target of a `-R` from this machine gives up after this long.
const TARGET_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Connects a connection the server sent back to the target, from this machine. When the
/// target cannot be reached, dropping `incoming` closes the channel and the server's client.
pub(super) async fn connect_target(incoming: IncomingForward, target: Target, tunnel: Tunnel) {
    let connect = TcpStream::connect((target.host.as_str(), target.port));
    let stream = match timeout(TARGET_CONNECT_TIMEOUT, connect).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) => {
            debug!(%error, host = %target.host, port = target.port, "forward target not reached");
            return;
        }
        Err(_) => {
            debug!(host = %target.host, port = target.port, "connecting to the forward target timed out");
            return;
        }
    };
    tune(&stream);
    tunnel.relay(stream, incoming.io).await;
}
