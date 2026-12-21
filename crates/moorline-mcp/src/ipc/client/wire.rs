//! The wire under an [`IpcClient`](super::IpcClient): `Hello`, the task that reads replies and
//! the task that writes frames.

use super::incoming::Incoming;
use super::ipc_client::ClientIdentity;
use super::routes::Routes;
use crate::AgentToken;
use crate::ipc::frames::{FrameError, FrameReader, FrameWriter};
use crate::ipc::refusals::{BAD_TOKEN, HANDING_OVER};
use moorline_api::KError;
use moorline_api::KResult;
use moorline_api::ipc::{ClientFrame, Hello, IPC_PROTOCOL_VERSION};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use zeroize::Zeroize;

pub(super) async fn send_hello<W: AsyncWrite + Unpin>(
    writer: &mut FrameWriter<W>,
    token: &AgentToken,
    identity: &ClientIdentity,
) -> KResult<()> {
    let mut hello = ClientFrame::Hello(Hello {
        protocol: IPC_PROTOCOL_VERSION,
        token: token.expose().to_owned(),
        client: identity.name.clone(),
        bridge_version: identity.version.clone(),
    });
    let sent = writer.send_secret(&hello).await;
    if let ClientFrame::Hello(hello) = &mut hello {
        hello.token.zeroize();
    }
    sent.map_err(frame_error)
}

pub(super) async fn read_replies<R: AsyncRead + Unpin>(
    mut reader: FrameReader<R>,
    routes: Arc<Routes>,
) {
    loop {
        match reader.next::<Incoming>().await {
            Ok(Some(incoming)) => {
                if routes.deliver(incoming).is_break() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!(error = %e, "closing the connection to the app after a bad frame");
                break;
            }
        }
    }
    routes.close();
}

/// Writes queued frames until the client is dropped or the connection ends; either way the
/// stream is let go at once (on Windows an open client handle keeps the pipe name alive).
pub(super) async fn write_frames<W: AsyncWrite + Unpin>(
    mut writer: FrameWriter<W>,
    mut frames: mpsc::UnboundedReceiver<ClientFrame>,
    routes: Arc<Routes>,
) {
    loop {
        let frame = tokio::select! {
            frame = frames.recv() => frame,
            () = routes.closed() => None,
        };
        let Some(frame) = frame else {
            return;
        };
        match writer.send(&frame).await {
            Ok(()) => {}
            Err(FrameError::TooLong) => {
                if let ClientFrame::Request(request) = frame {
                    routes.fail(
                        request.id,
                        KError::Invalid("the request is larger than 4 MiB".to_owned()),
                    );
                }
            }
            Err(e) => {
                tracing::debug!(error = %e, "the connection to the app stopped taking frames");
                routes.close();
                return;
            }
        }
    }
}

/// What a `HelloErr` means for the caller.
pub(super) fn refused(message: String) -> KError {
    match message.as_str() {
        HANDING_OVER => KError::Disconnected,
        BAD_TOKEN => KError::AuthFailed(message),
        _ => KError::Connection(format!("the app refused the bridge: {message}")),
    }
}

pub(super) fn frame_error(error: FrameError) -> KError {
    match error {
        FrameError::Io(e) => KError::Io(e.to_string()),
        other => KError::Internal(other.to_string()),
    }
}
