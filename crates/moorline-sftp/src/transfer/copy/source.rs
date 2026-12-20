//! Reading a file in chunks: on this machine one after another, on a server with a pipeline of
//! read requests on each of its connections.

use super::dispenser::Dispenser;
use super::{Chunk, CopyEnv};
use crate::channel::RemoteFile;
use crate::transfer::budget::{MemoryBudget, Reservation, reserve};
use crate::transfer::control::ControlRx;
use crate::transfer::local::{self, blocking};
use futures::StreamExt;
use futures::future::{join_all, try_join_all};
use futures::stream::FuturesUnordered;
use moorline_api::sftp::TRANSFER_CHUNK_BYTES;
use moorline_api::{KError, KResult};
use std::fs::File;
use std::sync::Arc;
use tokio::sync::{Semaphore, mpsc};

pub(crate) enum Source {
    Local {
        file: Arc<File>,
        path: String,
    },
    /// The same file opened on one or more connections.
    Remote(Vec<RemoteFile>),
}

fn shorter(path: &str) -> KError {
    KError::Io(format!("{path}: the file got shorter during the copy"))
}

impl Source {
    /// The largest chunk every lane can read.
    pub(crate) fn chunk_len(&self) -> u32 {
        let full = TRANSFER_CHUNK_BYTES as u32;
        match self {
            Source::Local { .. } => full,
            Source::Remote(lanes) => lanes
                .iter()
                .map(RemoteFile::chunk_len)
                .min()
                .unwrap_or(full),
        }
    }

    pub(super) async fn produce(
        &self,
        dispenser: &Dispenser,
        window: &Arc<Semaphore>,
        env: &CopyEnv<'_>,
        tx: mpsc::Sender<Chunk>,
    ) -> KResult<()> {
        match self {
            Source::Local { file, path } => {
                read_local(file, path, dispenser, window, env, tx).await
            }
            Source::Remote(lanes) => {
                let readers: Vec<_> = lanes
                    .iter()
                    .map(|lane| read_remote(lane, dispenser, window, env, tx.clone()))
                    .collect();
                // Only the readers keep the channel open: it closes when the last one is done.
                drop(tx);
                try_join_all(readers).await.map(drop)
            }
        }
    }

    /// Closes the remote handles; a reader's close cannot lose data, so errors are only logged.
    pub(crate) async fn close(self) {
        let Source::Remote(lanes) = self else {
            return;
        };
        for closed in join_all(lanes.into_iter().map(RemoteFile::close)).await {
            if let Err(error) = closed {
                tracing::debug!(%error, "closing a source handle");
            }
        }
    }
}

async fn read_local(
    file: &Arc<File>,
    path: &str,
    dispenser: &Dispenser,
    window: &Arc<Semaphore>,
    env: &CopyEnv<'_>,
    tx: mpsc::Sender<Chunk>,
) -> KResult<()> {
    let mut control = env.control.clone();
    loop {
        let reservation = next_slot(&mut control, window, env.budget, dispenser.chunk()).await?;
        let Some((offset, len)) = dispenser.next() else {
            return Ok(());
        };
        let (file, shown) = (Arc::clone(file), path.to_owned());
        let data = blocking(move || {
            local::read_at(&file, offset, len).map_err(|e| local::io_error(&shown, e))
        })
        .await?;
        if data.len() < len as usize {
            return Err(shorter(path));
        }
        let chunk = Chunk {
            offset,
            data,
            reservation,
        };
        if tx.send(chunk).await.is_err() {
            // The writer stopped; its error is the one reported.
            return Ok(());
        }
    }
}

/// One connection's reader: keeps asking for chunks while the window has room.
async fn read_remote(
    file: &RemoteFile,
    dispenser: &Dispenser,
    window: &Arc<Semaphore>,
    env: &CopyEnv<'_>,
    tx: mpsc::Sender<Chunk>,
) -> KResult<()> {
    let mut control = env.control.clone();
    let mut reads = FuturesUnordered::new();
    let mut exhausted = false;
    loop {
        if exhausted && reads.is_empty() {
            return Ok(());
        }
        tokio::select! {
            biased;
            Some(read) = reads.next(), if !reads.is_empty() => {
                if tx.send(read?).await.is_err() {
                    return Ok(());
                }
            }
            reserved = next_slot(&mut control, window, env.budget, dispenser.chunk()), if !exhausted => {
                let reservation = reserved?;
                match dispenser.next() {
                    Some((offset, len)) => reads.push(read_chunk(file, offset, len, reservation)),
                    None => exhausted = true,
                }
            }
        }
    }
}

/// Waits while paused, then for room in the window and the budget.
async fn next_slot(
    control: &mut ControlRx,
    window: &Arc<Semaphore>,
    budget: &MemoryBudget,
    len: u32,
) -> KResult<Reservation> {
    control.proceed().await?;
    reserve(window, budget, len).await
}

async fn read_chunk(
    file: &RemoteFile,
    offset: u64,
    len: u32,
    reservation: Reservation,
) -> KResult<Chunk> {
    let data = file.read_full(offset, len).await?;
    if data.len() < len as usize {
        return Err(shorter(file.path()));
    }
    Ok(Chunk {
        offset,
        data,
        reservation,
    })
}
