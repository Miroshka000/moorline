//! Where replies go: one waiter per request id and one for a handover. The reader task delivers;
//! when the connection ends every waiter is dropped, which callers see as `Disconnected`.

use super::incoming::{CatalogEntry, Incoming, outcome};
use crate::sync::locked;
use moorline_api::{KError, KResult};
use serde_json::Value;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Mutex;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

pub(super) enum Reply {
    Outcome(KResult<Value>),
    Tools(Vec<CatalogEntry>),
}

#[derive(Default)]
pub(super) struct Routes {
    waiting: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    handover: Mutex<Option<oneshot::Sender<u32>>>,
    closed: CancellationToken,
}

impl Routes {
    /// Registers a waiter for the reply to request `id`.
    pub(super) fn expect(&self, id: u64) -> KResult<oneshot::Receiver<Reply>> {
        let (sender, receiver) = oneshot::channel();
        let mut waiting = locked(&self.waiting);
        if self.closed.is_cancelled() {
            return Err(KError::Disconnected);
        }
        waiting.insert(id, sender);
        Ok(receiver)
    }

    pub(super) fn expect_handover(&self) -> KResult<oneshot::Receiver<u32>> {
        let (sender, receiver) = oneshot::channel();
        let mut handover = locked(&self.handover);
        if self.closed.is_cancelled() {
            return Err(KError::Disconnected);
        }
        *handover = Some(sender);
        Ok(receiver)
    }

    /// Nobody waits for request `id` any more.
    pub(super) fn forget(&self, id: u64) {
        locked(&self.waiting).remove(&id);
    }

    /// Answers request `id` without the server (e.g. a request too big to send).
    pub(super) fn fail(&self, id: u64, error: KError) {
        self.reply(id, Reply::Outcome(Err(error)));
    }

    pub(super) fn deliver(&self, incoming: Incoming) -> ControlFlow<()> {
        match incoming {
            Incoming::Response { id, outcome: raw } => {
                self.reply(id, Reply::Outcome(outcome(&raw)))
            }
            Incoming::Tools { id, tools } => self.reply(id, Reply::Tools(tools)),
            Incoming::HandoverAccepted { in_flight } => {
                if let Some(waiter) = locked(&self.handover).take() {
                    let _no_longer_waiting = waiter.send(in_flight);
                }
            }
            Incoming::HelloOk { .. } | Incoming::HelloErr { .. } => {
                tracing::warn!("the app repeated its Hello answer: closing the connection");
                return ControlFlow::Break(());
            }
            Incoming::Unknown => tracing::debug!("ignoring a frame type this bridge does not know"),
        }
        ControlFlow::Continue(())
    }

    /// The connection ended: wake everybody with `Disconnected`.
    pub(super) fn close(&self) {
        self.closed.cancel();
        locked(&self.waiting).clear();
        locked(&self.handover).take();
    }

    pub(super) fn is_closed(&self) -> bool {
        self.closed.is_cancelled()
    }

    pub(super) async fn closed(&self) {
        self.closed.cancelled().await;
    }

    fn reply(&self, id: u64, reply: Reply) {
        if let Some(waiter) = locked(&self.waiting).remove(&id) {
            // The caller may have given up meanwhile; its reply has nowhere to go.
            let _no_longer_waiting = waiter.send(reply);
        }
    }
}
