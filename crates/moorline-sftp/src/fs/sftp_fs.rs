//! [`SftpFs`]: `RemoteFs` over one SFTP channel.

use super::{tree, write_file};
use crate::channel::{DirEntry, PERMISSION_MASK, RemoteFile, SftpChannel, file_entry, kind_of};
use crate::path::{file_name, is_plain_name, join};
use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures::StreamExt;
use moorline_api::KResult;
use moorline_api::sftp::{FileEntry, FileKind, RemoteFs, TRANSFER_REQUESTS_IN_FLIGHT};
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use std::sync::Arc;

/// Symlink targets of a listing read at once.
const READLINKS_IN_FLIGHT: usize = 64;
/// Largest buffer `read_range` reserves up front; bigger reads grow as data arrives.
const RESERVE_LIMIT: u64 = 16 * 1024 * 1024;

/// The file system of one session. `stat` does not follow a final symlink; `write_file` is an
/// atomic replace that writes through a symlink and keeps the mode of the file it replaces
/// (without setuid/setgid); recursive `remove` never follows symlinks.
pub struct SftpFs {
    channel: Arc<SftpChannel>,
}

impl SftpFs {
    pub(crate) fn new(channel: Arc<SftpChannel>) -> Self {
        Self { channel }
    }

    /// False once the channel has died with its connection: ask the factory again.
    pub fn is_alive(&self) -> bool {
        self.channel.is_alive()
    }
}

impl SftpFs {
    /// The target of each entry of `dir` that is a symlink (`None` for the others, and for a
    /// link the server would not read).
    async fn link_targets(&self, dir: &str, entries: &[DirEntry]) -> Vec<Option<String>> {
        // Owned paths first: a stream of futures borrowing the entries trips the `Send` check.
        let links: Vec<Option<String>> = entries
            .iter()
            .map(|entry| {
                (kind_of(&entry.attrs) == FileKind::Symlink).then(|| join(dir, &entry.name))
            })
            .collect();
        let channel = &self.channel;
        futures::stream::iter(links)
            .map(|link| async move { channel.readlink(&link?).await.ok() })
            .buffered(READLINKS_IN_FLIGHT)
            .collect()
            .await
    }
}

#[async_trait]
impl RemoteFs for SftpFs {
    async fn canonicalize(&self, path: &str) -> KResult<String> {
        let real = self.channel.realpath(path).await?;
        // Some servers resolve a missing last component; a canonical path names something real.
        self.channel.lstat(&real).await?;
        Ok(real)
    }

    async fn home_dir(&self) -> KResult<String> {
        // The server starts in the user's home folder.
        Ok(self.channel.realpath(".").await?)
    }

    async fn list(&self, path: &str) -> KResult<Vec<FileEntry>> {
        let mut entries = self.channel.read_dir(path).await?;
        // A name with `/` or `..` would point outside this folder: no honest server sends one.
        entries.retain(|entry| {
            let plain = is_plain_name(&entry.name);
            if !plain {
                tracing::warn!(name = %entry.name.escape_debug(), "the server listed an impossible name");
            }
            plain
        });
        let targets = self.link_targets(path, &entries).await;
        let mut files: Vec<FileEntry> = entries
            .iter()
            .zip(targets)
            .map(|(entry, target)| {
                let full = join(path, &entry.name);
                file_entry(
                    &entry.name,
                    full,
                    &entry.attrs,
                    Some(&entry.longname),
                    target,
                )
            })
            .collect();
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(files)
    }

    async fn stat(&self, path: &str) -> KResult<FileEntry> {
        let attrs = self.channel.lstat(path).await?;
        let target = if kind_of(&attrs) == FileKind::Symlink {
            self.channel.readlink(path).await.ok()
        } else {
            None
        };
        Ok(file_entry(
            file_name(path),
            path.to_owned(),
            &attrs,
            None,
            target,
        ))
    }

    async fn read_range(&self, path: &str, offset: u64, len: u64) -> KResult<Bytes> {
        let channel = Arc::clone(&self.channel);
        let file =
            RemoteFile::open(channel, path, OpenFlags::READ, FileAttributes::empty()).await?;
        let mut end = offset.saturating_add(len);
        if let Some(size) = file.stat().await?.size {
            end = end.min(size);
        }
        let mut data =
            BytesMut::with_capacity(end.saturating_sub(offset).min(RESERVE_LIMIT) as usize);
        {
            let mut chunks =
                std::pin::pin!(file.read_span(offset, end, TRANSFER_REQUESTS_IN_FLIGHT));
            while let Some(chunk) = chunks.next().await {
                data.extend_from_slice(&chunk?);
            }
        }
        file.close().await?;
        Ok(data.freeze())
    }

    async fn write_file(
        &self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<String>,
    ) -> KResult<()> {
        write_file::write_atomic(&self.channel, path, data, mode, expect_sha256).await
    }

    async fn mkdir(&self, path: &str, recursive: bool) -> KResult<()> {
        tree::mkdir(&self.channel, path, recursive).await
    }

    async fn remove(&self, path: &str, recursive: bool) -> KResult<()> {
        tree::remove(&self.channel, path, recursive).await
    }

    async fn rename(&self, from: &str, to: &str) -> KResult<()> {
        Ok(self.channel.rename_replacing(from, to).await?)
    }

    async fn chmod(&self, path: &str, mode: u32) -> KResult<()> {
        let attrs = FileAttributes {
            permissions: Some(mode & PERMISSION_MASK),
            ..FileAttributes::empty()
        };
        Ok(self.channel.setstat(path, attrs).await?)
    }

    async fn symlink(&self, target: &str, link: &str) -> KResult<()> {
        Ok(self.channel.symlink(target, link).await?)
    }
}
