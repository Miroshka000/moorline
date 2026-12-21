use crate::error::ForwardError;
use crate::spec::Listen;
use socket2::{Domain, Protocol, Socket, Type};
use std::future::poll_fn;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::task::Poll;
use tokio::net::{TcpListener, TcpStream};
use tracing::debug;

/// Pending connections per socket, as tokio's own `bind` sets it.
const BACKLOG: i32 = 1024;

/// The sockets of one `-L` / `-D` forward: one, or two for `localhost` (IPv4 and IPv6), all on
/// the same port.
pub(crate) struct LocalListener {
    sockets: Vec<TcpListener>,
    port: u16,
}

impl LocalListener {
    /// Listens where `listen` says (port 0 picks a free port). Like `ssh -L`, the IPv6 side of
    /// `localhost` and of every interface is left out, with a log line, when this machine
    /// cannot listen there.
    pub(crate) async fn bind(listen: Listen) -> Result<Self, ForwardError> {
        let failed = |source| ForwardError::Listen {
            addr: listen.primary(),
            source,
        };
        let sockets = match listen {
            Listen::Exact(addr) => vec![TcpListener::bind(addr).await.map_err(failed)?],
            Listen::Any(port) => vec![every_interface(port).await.map_err(failed)?],
            Listen::Loopback(port) => loopback(port).await.map_err(failed)?,
        };
        let port = sockets
            .first()
            .map(TcpListener::local_addr)
            .transpose()
            .map_err(failed)?
            .map_or(0, |addr| addr.port());
        Ok(Self { sockets, port })
    }

    /// The port every socket listens on.
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// The next connection on any of the sockets.
    pub(crate) async fn accept(&self) -> io::Result<TcpStream> {
        poll_fn(|cx| {
            for socket in &self.sockets {
                if let Poll::Ready(accepted) = socket.poll_accept(cx) {
                    return Poll::Ready(accepted.map(|(stream, _peer)| stream));
                }
            }
            Poll::Pending
        })
        .await
    }
}

/// `127.0.0.1`, then `::1` on the port the first one got.
async fn loopback(port: u16) -> io::Result<Vec<TcpListener>> {
    let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let port = v4.local_addr()?.port();
    let mut sockets = vec![v4];
    match TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await {
        Ok(v6) => sockets.push(v6),
        Err(error) => debug!(%error, port, "localhost forward listens on IPv4 only"),
    }
    Ok(sockets)
}

/// One dual-stack socket on `[::]`; `0.0.0.0` where this machine has no IPv6.
async fn every_interface(port: u16) -> io::Result<TcpListener> {
    match dual_stack(port) {
        Ok(socket) => Ok(socket),
        Err(error) => {
            debug!(%error, port, "forward listens on IPv4 interfaces only");
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await
        }
    }
}

fn dual_stack(port: u16) -> io::Result<TcpListener> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_only_v6(false)?;
    // What tokio's `bind` does on Unix: a restarted forward gets its port back at once.
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), port).into())?;
    socket.listen(BACKLOG)?;
    socket.set_nonblocking(true)?;
    TcpListener::from_std(socket.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Whether this machine can listen on IPv6 loopback at all.
    fn has_ipv6() -> bool {
        std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok()
    }

    async fn reaches(listener: &LocalListener, ip: IpAddr) {
        let at = SocketAddr::new(ip, listener.port());
        let (client, accepted) = tokio::join!(TcpStream::connect(at), async {
            tokio::time::timeout(Duration::from_secs(5), listener.accept()).await
        });
        client.unwrap_or_else(|e| panic!("{at}: {e}"));
        accepted.expect("accepted in time").expect("accepted");
    }

    #[tokio::test]
    async fn localhost_and_every_interface_take_ipv4_and_ipv6() {
        let mut families = vec![IpAddr::V4(Ipv4Addr::LOCALHOST)];
        if has_ipv6() {
            families.push(IpAddr::V6(Ipv6Addr::LOCALHOST));
        }
        for listen in [Listen::Loopback(0), Listen::Any(0)] {
            let listener = LocalListener::bind(listen).await.unwrap();
            assert_ne!(listener.port(), 0);
            for ip in &families {
                reaches(&listener, *ip).await;
            }
        }
    }

    #[tokio::test]
    async fn a_taken_port_names_the_address() {
        let taken = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let Err(ForwardError::Listen { addr, .. }) =
            LocalListener::bind(Listen::Loopback(port)).await
        else {
            panic!("the port is taken");
        };
        assert_eq!(addr, SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port));
    }
}
