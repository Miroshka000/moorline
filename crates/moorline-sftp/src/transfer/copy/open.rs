//! Opening both ends of a file copy, on one connection or on several (a big file).

use super::{Sink, Source};
use crate::channel::{RemoteFile, SftpChannel, SftpError};
use crate::transfer::local::{self, blocking};
use crate::transfer::side::{RemoteSide, Side};
use futures::future::try_join_all;
use moorline_api::{KError, KResult};
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use std::sync::Arc;

/// Removes whatever is under the part's name and creates the part exclusively. Both requests go
/// out together: a server answers a channel's requests in order (OpenSSH does), so this costs
/// one round trip; a server that reordered them only makes the creation fail once.
async fn create_part(channel: Arc<SftpChannel>, part: &str) -> KResult<RemoteFile> {
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
    let create = || RemoteFile::open(Arc::clone(&channel), part, flags, FileAttributes::empty());
    // `biased`: the removal is polled, and so queued on the channel, before the creation.
    let (removed, created) = tokio::join!(biased; channel.remove(part), create());
    match (removed, created) {
        (_, Ok(file)) => Ok(file),
        (Ok(()) | Err(SftpError::NotFound(_)), Err(_)) => Ok(create().await?),
        (Err(error), Err(_)) => Err(error.into()),
    }
}

/// Channels on `lanes` connections of a server (one, taking turns, when `lanes` is 1).
async fn lane_channels(remote: &RemoteSide, lanes: usize) -> KResult<Vec<Arc<SftpChannel>>> {
    if lanes > 1 {
        remote.pool.channels(lanes).await
    } else {
        Ok(vec![remote.pool.channel(remote.connections).await?])
    }
}

impl Source {
    /// Opens `path` for reading, on `lanes` connections when it is on a server.
    pub(crate) async fn open(side: &Side, path: &str, lanes: usize) -> KResult<Self> {
        match side {
            Side::Local => {
                let shown = path.to_owned();
                let file = blocking(move || local::open_read(&shown)).await?;
                Ok(Source::Local {
                    file: Arc::new(file),
                    path: path.to_owned(),
                })
            }
            Side::Remote(remote) => {
                let opened = lane_channels(remote, lanes)
                    .await?
                    .into_iter()
                    .map(|channel| {
                        RemoteFile::open(channel, path, OpenFlags::READ, FileAttributes::empty())
                    });
                Ok(Source::Remote(try_join_all(opened).await?))
            }
        }
    }
}

impl Sink {
    /// Opens `part` for writing. `fresh` starts it anew: what is under that name is removed and
    /// the file is created exclusively, never written through a planted symlink; otherwise the
    /// existing part is opened. On a server the first lane creates the file and the others open
    /// what it created.
    pub(crate) async fn open(side: &Side, part: &str, lanes: usize, fresh: bool) -> KResult<Self> {
        match side {
            Side::Local => {
                let shown = part.to_owned();
                let file = blocking(move || local::open_write(&shown, fresh)).await?;
                Ok(Sink::Local {
                    file: Arc::new(file),
                    path: part.to_owned(),
                })
            }
            Side::Remote(remote) => {
                let mut channels = lane_channels(remote, lanes).await?.into_iter();
                let first = channels
                    .next()
                    .ok_or_else(|| KError::Internal("no connection for the copy".to_owned()))?;
                let lead = if fresh {
                    create_part(first, part).await?
                } else {
                    RemoteFile::open(first, part, OpenFlags::WRITE, FileAttributes::empty()).await?
                };
                let others = channels.map(|channel| {
                    RemoteFile::open(channel, part, OpenFlags::WRITE, FileAttributes::empty())
                });
                let mut files = vec![lead];
                files.extend(try_join_all(others).await?);
                Ok(Sink::Remote(files))
            }
        }
    }
}
