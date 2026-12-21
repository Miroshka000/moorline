use crate::ipc::frames::{FrameError, FrameWriter};
use moorline_api::KError;
use moorline_api::ipc::{Outcome, Response, ServerFrame};
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// Answers one connection may have waiting to be written. A bridge that stops reading them is
/// disconnected when this many pile up, so the queue never grows without bound.
const QUEUED_FRAMES: usize = 256;
/// How long a closing connection may take to write its last answers.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

/// Frames queued for one connection; a task writes them in order.
#[derive(Clone)]
pub(super) struct Outbox {
    frames: mpsc::Sender<ServerFrame>,
    overflow: CancellationToken,
}

/// The task writing an [`Outbox`]; it ends after the last `Outbox` clone is dropped and every
/// queued frame is written.
pub(super) struct OutboxWriter(JoinHandle<()>);

impl Outbox {
    pub(super) fn spawn<W>(write: W) -> (Self, OutboxWriter)
    where
        W: AsyncWrite + Send + Unpin + 'static,
    {
        let (frames, queued) = mpsc::channel(QUEUED_FRAMES);
        let task = tokio::spawn(write_frames(FrameWriter::new(write), queued));
        let outbox = Self {
            frames,
            overflow: CancellationToken::new(),
        };
        (outbox, OutboxWriter(task))
    }

    /// Queues `frame`. A connection that is already gone has nobody to tell; one whose queue is
    /// full is marked for disconnecting (see [`Outbox::overflowed`]).
    pub(super) fn send(&self, frame: ServerFrame) {
        match self.frames.try_send(frame) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                if !self.overflow.is_cancelled() {
                    tracing::warn!("disconnecting a bridge that stopped reading its answers");
                }
                self.overflow.cancel();
            }
            Err(TrySendError::Closed(_)) => {
                tracing::debug!("dropping a frame for a closed bridge connection");
            }
        }
    }

    /// Resolves once the bridge has stopped reading and the connection must close.
    pub(super) async fn overflowed(&self) {
        self.overflow.cancelled().await;
    }
}

impl OutboxWriter {
    /// Waits until the queued frames are written, or gives up on a bridge that does not read.
    pub(super) async fn finish(self) {
        let mut task = self.0;
        match tokio::time::timeout(FLUSH_TIMEOUT, &mut task).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!(error = %e, "the writer of a bridge connection failed"),
            Err(_) => {
                task.abort();
                tracing::debug!("a bridge did not take its last answers in time");
            }
        }
    }
}

async fn write_frames<W>(mut writer: FrameWriter<W>, mut frames: mpsc::Receiver<ServerFrame>)
where
    W: AsyncWrite + Send + Unpin,
{
    while let Some(frame) = frames.recv().await {
        let sent = match writer.send(&frame).await {
            Err(FrameError::TooLong) => writer.send(&oversized(&frame)).await,
            sent => sent,
        };
        if let Err(e) = sent {
            tracing::debug!(error = %e, "a bridge connection stopped taking frames");
            return;
        }
    }
    if let Err(e) = writer.into_inner().shutdown().await {
        tracing::debug!(error = %e, "closing a bridge connection");
    }
}

/// The answer that replaces a reply too big for one frame (results are budgeted far below it).
fn oversized(frame: &ServerFrame) -> ServerFrame {
    let id = match frame {
        ServerFrame::Response(response) => response.id,
        ServerFrame::Tools { id, .. } => *id,
        _ => 0,
    };
    ServerFrame::Response(Response {
        id,
        outcome: Outcome::Err(KError::Internal(
            "the result does not fit in one IPC frame".to_owned(),
        )),
    })
}
