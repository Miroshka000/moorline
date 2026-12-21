//! TCP connections with keepalive.

use moorline_api::{KError, KResult};
use socket2::{SockRef, TcpKeepalive};
use std::time::Duration;
use tokio::net::TcpStream;

/// Connects to `address:port` (a name, an IPv4 or an IPv6 address, brackets allowed) with
/// `TCP_NODELAY` and TCP keepalive probes every `keepalive`.
pub(crate) async fn connect(address: &str, port: u16, keepalive: Duration) -> KResult<TcpStream> {
    let bare = address.trim_start_matches('[').trim_end_matches(']');
    let stream = TcpStream::connect((bare, port))
        .await
        .map_err(|e| KError::Connection(format!("{}: {e}", endpoint(address, port))))?;
    configure(&stream, keepalive);
    Ok(stream)
}

/// `address:port`, with brackets around an IPv6 address.
pub(crate) fn endpoint(address: &str, port: u16) -> String {
    if address.contains(':') && !address.starts_with('[') {
        format!("[{address}]:{port}")
    } else {
        format!("{address}:{port}")
    }
}

/// Socket options are best effort: a platform without them still gets a working connection,
/// and the SSH keepalive with its idle timeout still finds a dead peer.
fn configure(stream: &TcpStream, keepalive: Duration) {
    if let Err(error) = stream.set_nodelay(true) {
        tracing::debug!(%error, "TCP_NODELAY not set");
    }
    let params = TcpKeepalive::new().with_time(keepalive);
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "windows"
    ))]
    let params = params.with_interval(keepalive);
    if let Err(error) = SockRef::from(stream).set_tcp_keepalive(&params) {
        tracing::debug!(%error, "TCP keepalive not set");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_endpoints_get_brackets() {
        assert_eq!(endpoint("10.0.0.1", 22), "10.0.0.1:22");
        assert_eq!(endpoint("::1", 2222), "[::1]:2222");
        assert_eq!(endpoint("[::1]", 2222), "[::1]:2222");
        assert_eq!(endpoint("target-a", 22), "target-a:22");
    }

    #[tokio::test]
    async fn connects_with_keepalive_and_reports_refusals() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = connect("127.0.0.1", port, Duration::from_secs(15))
            .await
            .unwrap();
        assert!(stream.nodelay().unwrap());
        let socket = SockRef::from(&stream);
        assert!(socket.keepalive().unwrap(), "SO_KEEPALIVE is on");
        // Windows cannot read the probe timing back.
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        assert_eq!(
            socket.tcp_keepalive_time().unwrap(),
            Duration::from_secs(15)
        );
        drop(listener);
        let refused = connect("127.0.0.1", port, Duration::from_secs(15)).await;
        assert!(matches!(refused, Err(KError::Connection(_))));
    }
}
