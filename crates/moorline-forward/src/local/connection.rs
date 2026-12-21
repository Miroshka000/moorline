use crate::relay::{Tunnel, tune};
use crate::socks::{self, Reply, SOCKS_HANDSHAKE_TIMEOUT};
use crate::spec::Target;
use tokio::net::TcpStream;
use tokio::time::timeout;
use tracing::debug;

/// `-L`: the connection goes to the forward's one target.
pub(super) async fn direct(stream: TcpStream, target: Target, tunnel: Tunnel) {
    tune(&stream);
    match tunnel.open_channel(&target.host, target.port).await {
        Ok(channel) => tunnel.relay(stream, channel).await,
        Err(error) => debug!(
            %error,
            host = %target.host,
            port = target.port,
            "direct-tcpip channel not opened"
        ),
    }
}

/// `-D`: the SOCKS5 request names the target; the reply tells the client whether the channel
/// opened.
pub(super) async fn socks(mut stream: TcpStream, tunnel: Tunnel) {
    tune(&stream);
    let request = match timeout(SOCKS_HANDSHAKE_TIMEOUT, socks::accept(&mut stream)).await {
        Ok(Ok(request)) => request,
        Ok(Err(error)) => {
            debug!(%error, "SOCKS handshake failed");
            return;
        }
        Err(_) => {
            debug!("SOCKS client sent no request in time");
            return;
        }
    };
    let reply = match tunnel.open_channel(&request.host, request.port).await {
        Ok(channel) => {
            if let Err(error) = socks::send_reply(&mut stream, Reply::Succeeded).await {
                debug!(%error, "SOCKS client left before the reply");
                return;
            }
            return tunnel.relay(stream, channel).await;
        }
        Err(error) => {
            debug!(%error, host = %request.host, port = request.port, "SOCKS target not reached");
            Reply::for_error(&error)
        }
    };
    if let Err(error) = socks::send_reply(&mut stream, reply).await {
        debug!(%error, "SOCKS error reply not sent");
    }
}
