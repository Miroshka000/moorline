//! Raw channels: direct-tcpip, subsystems, and remote forwards (`tcpip-forward`).

mod held;
mod reply;

pub(crate) use held::Held;
pub(crate) use reply::{Incoming, await_reply};

use crate::connect::Connection;
use crate::error::session_error;
use crate::manager::Hold;
use bytes::{Bytes, BytesMut};
use moorline_api::ssh::IncomingForward;
use moorline_api::ssh::{ChannelIo, RemoteForwardListener};
use moorline_api::{KError, KResult};
use russh::ChannelMsg;
use std::sync::{Arc, Weak};
use tokio::sync::{mpsc, oneshot};

/// Connections a remote forward may queue before the server's next one is refused.
const FORWARD_BACKLOG: usize = 16;

/// A `direct-tcpip` channel to `host:port` as the server sees it.
pub(crate) async fn direct_tcpip(
    conn: &Connection,
    host: String,
    port: u16,
    hold: Hold,
) -> KResult<ChannelIo> {
    let channel = conn
        .handle
        .channel_open_direct_tcpip(host, u32::from(port), "127.0.0.1", 0)
        .await
        .map_err(session_error)?;
    Ok(Box::pin(Held::new(
        channel.into_stream(),
        Bytes::new(),
        hold,
    )))
}

/// A subsystem channel such as `sftp`; an unknown subsystem is `Unsupported`.
pub(crate) async fn subsystem(conn: &Connection, name: &str, hold: Hold) -> KResult<ChannelIo> {
    let mut channel = conn
        .handle
        .channel_open_session()
        .await
        .map_err(session_error)?;
    channel
        .request_subsystem(true, name)
        .await
        .map_err(session_error)?;
    let mut early = Vec::new();
    if !await_reply(&mut channel, &mut early).await? {
        let _already_gone_is_fine = channel.close().await;
        return Err(KError::Unsupported(format!(
            "the server has no `{name}` subsystem"
        )));
    }
    let mut first = BytesMut::new();
    for message in early {
        if let ChannelMsg::Data { data } = message {
            first.extend_from_slice(&data);
        }
    }
    Ok(Box::pin(Held::new(
        channel.into_stream(),
        first.freeze(),
        hold,
    )))
}

/// Asks the server to listen on `bind_addr:bind_port` (0 = any free port).
pub(crate) async fn remote_forward(
    conn: &Arc<Connection>,
    bind_addr: String,
    bind_port: u16,
    hold: Hold,
) -> KResult<RemoteForwardListener> {
    let granted = conn
        .handle
        .tcpip_forward(bind_addr.clone(), u32::from(bind_port))
        .await
        .map_err(session_error)?;
    let bound = if bind_port == 0 {
        granted
    } else {
        u32::from(bind_port)
    };
    let (sender, incoming) = mpsc::channel(FORWARD_BACKLOG);
    let routed = match u16::try_from(bound) {
        Ok(port) => conn
            .forwards
            .add(bind_addr.clone(), bound, sender.clone(), hold)
            .map(|removed| {
                let watched = Abandoned {
                    conn: Arc::downgrade(conn),
                    bind_addr: bind_addr.clone(),
                    port: bound,
                };
                tokio::spawn(watched.release(sender, removed));
                port
            }),
        Err(_) => Err(KError::Remote(format!(
            "the server bound an impossible port {bound}"
        ))),
    };
    match routed {
        Ok(bound_port) => Ok(RemoteForwardListener {
            bound_port,
            incoming,
        }),
        Err(error) => {
            // Nothing would take the server's connections: take the forward back.
            let _best_effort = conn.handle.cancel_tcpip_forward(bind_addr, bound).await;
            Err(error)
        }
    }
}

/// A remote forward whose listener may be dropped without `cancel_remote_forward`.
struct Abandoned {
    conn: Weak<Connection>,
    bind_addr: String,
    port: u32,
}

impl Abandoned {
    /// Once nobody receives the forward's connections any more, takes its route (and the
    /// session hold in it) away and asks the server to stop listening. Ends early when the
    /// route goes first: cancelled, or the connection is gone.
    async fn release(self, sender: mpsc::Sender<IncomingForward>, removed: oneshot::Receiver<()>) {
        tokio::select! {
            biased;
            _ = removed => return,
            () = sender.closed() => {}
        }
        drop(sender);
        let Some(conn) = self.conn.upgrade() else {
            return;
        };
        if !conn.forwards.remove_abandoned(&self.bind_addr, self.port) {
            return;
        }
        if let Err(error) = conn
            .handle
            .cancel_tcpip_forward(self.bind_addr, self.port)
            .await
        {
            tracing::debug!(%error, port = self.port, "an abandoned remote forward was not cancelled");
        }
    }
}

pub(crate) async fn cancel_remote_forward(
    conn: &Connection,
    bind_addr: String,
    bind_port: u16,
) -> KResult<()> {
    if !conn.forwards.remove(&bind_addr, u32::from(bind_port)) {
        return Err(KError::NotFound(format!(
            "remote forward on port {bind_port}"
        )));
    }
    conn.handle
        .cancel_tcpip_forward(bind_addr, u32::from(bind_port))
        .await
        .map_err(session_error)
}
