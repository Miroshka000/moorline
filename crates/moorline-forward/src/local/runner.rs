use super::connection;
use crate::relay::{MAX_CONNECTIONS_PER_FORWARD, Tunnel, log_panic};
use crate::session::{RunEnd, session_ended};
use crate::spec::Target;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinSet;
use tracing::warn;

/// Pause after a failed `accept` (a full descriptor table and the like), so that an error that
/// lasts does not spin the loop.
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(100);

/// What a local listener does with a connection.
#[derive(Debug, Clone)]
pub(crate) enum LocalMode {
    /// `-L`: always to this target.
    Direct(Target),
    /// `-D`: SOCKS5 names the target.
    Socks,
}

/// Accepts connections until `stop` fires or the session ends. Returning drops the listener and
/// the set of connection tasks, which cuts every connection still open.
pub(crate) async fn run_local(
    listener: TcpListener,
    mode: LocalMode,
    mut tunnel: Tunnel,
    mut stop: oneshot::Receiver<()>,
) -> RunEnd {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stop => return RunEnd::Stopped,
            end = session_ended(tunnel.phase_mut()) => return end,
            accepted = listener.accept() => match accepted {
                Ok((stream, _peer)) => admit(&mut connections, stream, &mode, &tunnel),
                Err(error) => {
                    warn!(%error, "accepting a forwarded connection failed");
                    tokio::time::sleep(ACCEPT_RETRY_DELAY).await;
                }
            },
            Some(finished) = connections.join_next() => log_panic(finished),
        }
    }
}

fn admit(connections: &mut JoinSet<()>, stream: TcpStream, mode: &LocalMode, tunnel: &Tunnel) {
    if connections.len() >= MAX_CONNECTIONS_PER_FORWARD {
        // Dropping the stream closes it.
        warn!(
            "a forward already carries {MAX_CONNECTIONS_PER_FORWARD} connections; closing a new one"
        );
        return;
    }
    let tunnel = tunnel.clone();
    match mode {
        LocalMode::Direct(target) => {
            connections.spawn(connection::direct(stream, target.clone(), tunnel));
        }
        LocalMode::Socks => {
            connections.spawn(connection::socks(stream, tunnel));
        }
    }
}
