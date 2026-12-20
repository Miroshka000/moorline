//! One bridge connection: `Hello`, then requests, cancels and catalog queries until the bridge
//! leaves, its token is rotated away or the server closes. Calls it left running are cancelled.

use super::calls::Calls;
use super::control::TokenState;
use super::handshake::handshake;
use super::outbox::Outbox;
use super::shared::{Phase, Shared, reached};
use crate::ipc::frames::FrameReader;
use moorline_api::agent::tool_catalog;
use moorline_api::ipc::{ClientFrame, ServerFrame};
use std::ops::ControlFlow;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

pub(super) async fn serve_connection<S>(stream: S, shared: Arc<Shared>)
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let (read, write) = tokio::io::split(stream);
    let mut reader = FrameReader::new(read);
    let (outbox, writer) = Outbox::spawn(write);
    if let Some(session) = handshake(&mut reader, &outbox, &shared).await {
        let calls = Calls::new(Arc::clone(&shared), outbox.clone(), session.cx);
        read_frames(
            &mut reader,
            &calls,
            &outbox,
            &shared,
            session.token_generation,
        )
        .await;
        calls.cancel_all();
    }
    drop(outbox);
    writer.finish().await;
}

async fn read_frames<R: AsyncRead + Unpin>(
    reader: &mut FrameReader<R>,
    calls: &Calls,
    outbox: &Outbox,
    shared: &Shared,
    token_generation: u64,
) {
    let mut phase = shared.phase.subscribe();
    let mut token = shared.token.clone();
    loop {
        let frame = tokio::select! {
            frame = reader.next::<ClientFrame>() => frame,
            () = reached(&mut phase, Phase::Closing) => return,
            () = outbox.overflowed() => return,
            () = rotated(&mut token, token_generation) => {
                tracing::info!("disconnecting a bridge: the agent token was rotated");
                return;
            }
        };
        match frame {
            Ok(Some(frame)) => {
                if handle(frame, calls, outbox, shared).is_break() {
                    return;
                }
            }
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(error = %e, "closing a bridge connection after a bad frame");
                return;
            }
        }
    }
}

fn handle(frame: ClientFrame, calls: &Calls, outbox: &Outbox, shared: &Shared) -> ControlFlow<()> {
    match frame {
        ClientFrame::Request(request) => calls.start(request),
        ClientFrame::Cancel { id } => calls.cancel(id),
        ClientFrame::ListTools { id } => outbox.send(ServerFrame::Tools {
            id,
            tools: tool_catalog(),
        }),
        ClientFrame::Handover => return hand_over(outbox, shared),
        ClientFrame::Hello(_) => {
            tracing::warn!("closing a bridge connection that sent Hello twice");
            return ControlFlow::Break(());
        }
    }
    ControlFlow::Continue(())
}

/// A starting GUI asks for the endpoint. Only a headless instance gives it up: from now on it
/// refuses new requests, lets the calls in flight finish, then releases the endpoint and closes.
fn hand_over(outbox: &Outbox, shared: &Shared) -> ControlFlow<()> {
    if !shared.headless {
        tracing::warn!("refusing to hand the agent endpoint over: this instance has a window");
        return ControlFlow::Break(());
    }
    shared.advance(Phase::HandingOver);
    let in_flight = u32::try_from(shared.in_flight.current()).unwrap_or(u32::MAX);
    tracing::info!(
        in_flight,
        "handing the agent endpoint over to the app window"
    );
    outbox.send(ServerFrame::HandoverAccepted { in_flight });
    ControlFlow::Continue(())
}

/// Resolves once the token that let this connection in has been replaced.
async fn rotated(token: &mut watch::Receiver<TokenState>, generation: u64) {
    if token
        .wait_for(|state| state.generation != generation)
        .await
        .is_err()
    {
        // Every `ServerControl` is gone, so no rotation can come any more.
        std::future::pending::<()>().await;
    }
}
