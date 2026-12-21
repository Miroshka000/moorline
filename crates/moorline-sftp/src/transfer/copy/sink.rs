//! Writing chunks: on this machine strictly in offset order, on a server with a pipeline of
//! write requests on each of its connections.

use super::{Chunk, CopyEnv};
use crate::channel::RemoteFile;
use crate::transfer::budget::Reservation;
use crate::transfer::local::{self, blocking};
use futures::StreamExt;
use futures::future::{join_all, try_join_all};
use futures::stream::FuturesUnordered;
use moorline_api::KResult;
use moorline_api::sftp::TRANSFER_CHUNK_BYTES;
use std::collections::BTreeMap;
use std::fs::File;
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc};

pub(crate) enum Sink {
    Local {
        file: Arc<File>,
        path: String,
    },
    /// The same file opened on one or more connections.
    Remote(Vec<RemoteFile>),
}

impl Sink {
    /// The largest chunk every lane can write.
    pub(crate) fn chunk_len(&self) -> u32 {
        let full = TRANSFER_CHUNK_BYTES as u32;
        match self {
            Sink::Local { .. } => full,
            Sink::Remote(lanes) => lanes
                .iter()
                .map(RemoteFile::chunk_len)
                .min()
                .unwrap_or(full),
        }
    }

    pub(super) async fn consume(
        &self,
        rx: mpsc::Receiver<Chunk>,
        env: &CopyEnv<'_>,
    ) -> KResult<()> {
        match self {
            Sink::Local { file, path } => write_local(file, path, rx, env).await,
            Sink::Remote(lanes) => {
                let rx = Mutex::new(rx);
                try_join_all(lanes.iter().map(|lane| write_remote(lane, &rx, env)))
                    .await
                    .map(drop)
            }
        }
    }

    /// Closes the file; a server reports late write errors here.
    pub(crate) async fn close(self) -> KResult<()> {
        match self {
            Sink::Local { file, .. } => {
                drop(file);
                Ok(())
            }
            Sink::Remote(lanes) => {
                let mut first_error = None;
                for closed in join_all(lanes.into_iter().map(RemoteFile::close)).await {
                    if let Err(error) = closed {
                        first_error.get_or_insert(error);
                    }
                }
                first_error.map_or(Ok(()), |error| Err(error.into()))
            }
        }
    }
}

/// Writes in offset order, holding chunks that arrive early; a local part never has holes.
async fn write_local(
    file: &Arc<File>,
    path: &str,
    mut rx: mpsc::Receiver<Chunk>,
    env: &CopyEnv<'_>,
) -> KResult<()> {
    let mut early: BTreeMap<u64, Chunk> = BTreeMap::new();
    let mut next = env.frontier.contiguous();
    while let Some(chunk) = rx.recv().await {
        early.insert(chunk.offset, chunk);
        while let Some(Chunk {
            offset,
            data,
            reservation,
        }) = early.remove(&next)
        {
            let len = data.len() as u64;
            let (file, shown) = (Arc::clone(file), path.to_owned());
            blocking(move || {
                local::write_at(&file, offset, &data).map_err(|e| local::io_error(&shown, e))
            })
            .await?;
            next += len;
            env.frontier.mark(offset, len, reservation);
            env.job.add_bytes(len);
        }
    }
    Ok(())
}

/// One connection's writer: sends each chunk as it comes and counts it when acknowledged.
async fn write_remote(
    file: &RemoteFile,
    rx: &Mutex<mpsc::Receiver<Chunk>>,
    env: &CopyEnv<'_>,
) -> KResult<()> {
    let mut acks = FuturesUnordered::new();
    let mut open = true;
    loop {
        if !open && acks.is_empty() {
            return Ok(());
        }
        tokio::select! {
            biased;
            Some(ack) = acks.next(), if !acks.is_empty() => {
                let (offset, len, reservation): (u64, u64, Reservation) = ack?;
                // The slot stays taken until the frontier passes this chunk: see `Frontier`.
                env.frontier.mark(offset, len, reservation);
                env.job.add_bytes(len);
            }
            chunk = next_chunk(rx), if open => match chunk {
                Some(Chunk { offset, data, reservation }) => {
                    let len = data.len() as u64;
                    let written = file.write(offset, &data)?;
                    drop(data);
                    acks.push(async move { written.await.map(|()| (offset, len, reservation)) });
                }
                None => open = false,
            },
        }
    }
}

async fn next_chunk(rx: &Mutex<mpsc::Receiver<Chunk>>) -> Option<Chunk> {
    rx.lock().await.recv().await
}
