use moorline_api::ids::SessionId;
use moorline_api::ssh::{RemoteForwardListener, SessionManager};
use moorline_api::{KError, KResult};
use std::time::Duration;
use tokio::time::timeout;
use tracing::debug;

/// A server that does not answer a `tcpip-forward` within this long counts as refusing.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// `cancel-tcpip-forward` is best effort: the listener may be gone with its connection already.
pub(crate) const CANCEL_TIMEOUT: Duration = Duration::from_secs(5);

/// Asks the server to listen on `bind_addr:port` (0: a port the server picks).
pub(crate) async fn request_listener(
    sessions: &dyn SessionManager,
    session: SessionId,
    bind_addr: &str,
    port: u16,
) -> KResult<RemoteForwardListener> {
    let request = sessions.request_remote_forward(session, bind_addr.to_owned(), port);
    timeout(REQUEST_TIMEOUT, request)
        .await
        .map_err(|_| KError::Timeout {
            secs: REQUEST_TIMEOUT.as_secs(),
        })?
}

/// Asks the server to stop listening on `bind_addr:port`; a failure is only logged.
pub(crate) async fn cancel_listener(
    sessions: &dyn SessionManager,
    session: SessionId,
    bind_addr: &str,
    port: u16,
) {
    let cancel = sessions.cancel_remote_forward(session, bind_addr.to_owned(), port);
    match timeout(CANCEL_TIMEOUT, cancel).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => debug!(%error, port, "the server listener was not cancelled"),
        Err(_) => debug!(port, "cancelling the server listener timed out"),
    }
}
