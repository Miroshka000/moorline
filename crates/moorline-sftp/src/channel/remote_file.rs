//! [`RemoteFile`]: an open handle with offset-addressed, pipelinable reads and writes.

use super::error::SftpError;
use super::sftp_channel::{SftpChannel, guarded};
use futures::{Stream, StreamExt};
use russh_sftp::client::error::Error as ClientError;
use russh_sftp::protocol::{FileAttributes, OpenFlags, SftpHandle, StatusCode};
use std::future::Future;
use std::sync::Arc;

/// An open remote file. Requests on it may run concurrently; dropping it without
/// [`RemoteFile::close`] closes the handle in the background.
pub(crate) struct RemoteFile {
    channel: Arc<SftpChannel>,
    handle: Option<SftpHandle>,
    path: String,
}

impl RemoteFile {
    pub(crate) async fn open(
        channel: Arc<SftpChannel>,
        path: &str,
        flags: OpenFlags,
        attrs: FileAttributes,
    ) -> Result<Self, SftpError> {
        let handle = channel.open(path, flags, attrs).await?;
        Ok(Self {
            channel,
            handle: Some(handle),
            path: path.to_owned(),
        })
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn chunk_len(&self) -> u32 {
        self.channel.chunk_len()
    }

    fn handle(&self) -> Result<&SftpHandle, SftpError> {
        self.handle.as_ref().ok_or(SftpError::Closed)
    }

    /// Up to `len` bytes at `offset`: fewer when the server sends a short reply, none at the end
    /// of the file. A reply longer than asked is cut to `len`.
    pub(crate) async fn read(&self, offset: u64, len: u32) -> Result<Vec<u8>, SftpError> {
        let handle = self.handle()?.clone();
        let raw = self.channel.raw();
        match guarded(self.channel.activity(), raw.read(handle, offset, len)).await? {
            Ok(mut data) => {
                data.data.truncate(len as usize);
                Ok(data.data)
            }
            Err(ClientError::Status(status)) if status.status_code == StatusCode::Eof => {
                Ok(Vec::new())
            }
            Err(error) => Err(self.channel.error(error, &self.path)),
        }
    }

    /// Exactly `len` bytes at `offset`, or fewer only when the file ends first.
    pub(crate) async fn read_full(&self, offset: u64, len: u32) -> Result<Vec<u8>, SftpError> {
        let mut data = self.read(offset, len).await?;
        while data.len() < len as usize && !data.is_empty() {
            let have = data.len() as u64;
            let more = self.read(offset + have, len - have as u32).await?;
            if more.is_empty() {
                break;
            }
            data.extend_from_slice(&more);
        }
        Ok(data)
    }

    /// `[start, end)` in order, `depth` requests in flight. Ends after the first short chunk (the
    /// file ended) or the first error.
    pub(crate) fn read_span(
        &self,
        start: u64,
        end: u64,
        depth: usize,
    ) -> impl Stream<Item = Result<Vec<u8>, SftpError>> + '_ {
        let chunk = u64::from(self.chunk_len());
        let offsets = (start..end).step_by(usize::try_from(chunk).unwrap_or(usize::MAX));
        futures::stream::iter(offsets)
            .map(move |offset| {
                let len = (end - offset).min(chunk) as u32;
                async move {
                    let data = self.read_full(offset, len).await?;
                    Ok((data.len() < len as usize, data))
                }
            })
            .buffered(depth.max(1))
            .scan(false, |ended, item: Result<(bool, Vec<u8>), SftpError>| {
                let next = match item {
                    _ if *ended => None,
                    Ok((short, data)) => {
                        *ended = short;
                        Some(Ok(data))
                    }
                    Err(error) => {
                        *ended = true;
                        Some(Err(error))
                    }
                };
                futures::future::ready(next)
            })
    }

    /// Sends a write of `data` at `offset` and returns the wait for its acknowledgement, so
    /// writes can be pipelined. The data is copied into the request before this returns.
    pub(crate) fn write(
        &self,
        offset: u64,
        data: &[u8],
    ) -> Result<impl Future<Output = Result<(), SftpError>> + Send + 'static, SftpError> {
        let handle = self.handle()?;
        let pending = self
            .channel
            .raw()
            .write_nowait(handle.as_bytes(), offset, data)
            .map_err(|e| self.channel.error(e, &self.path))?;
        let channel = Arc::clone(&self.channel);
        let path = self.path.clone();
        Ok(async move {
            guarded(channel.activity(), pending)
                .await?
                .map(drop)
                .map_err(|e| channel.error(e, &path))
        })
    }

    pub(crate) async fn stat(&self) -> Result<FileAttributes, SftpError> {
        let handle = self.handle()?.clone();
        let raw = self.channel.raw();
        Ok(self
            .channel
            .call(&self.path, raw.fstat(handle))
            .await?
            .attrs)
    }

    pub(crate) async fn set_attrs(&self, attrs: FileAttributes) -> Result<(), SftpError> {
        let handle = self.handle()?.clone();
        let raw = self.channel.raw();
        self.channel
            .call(&self.path, raw.fsetstat(handle, attrs))
            .await
            .map(drop)
    }

    /// Closes the handle; on a write handle the server reports late write errors here.
    pub(crate) async fn close(mut self) -> Result<(), SftpError> {
        let Some(handle) = self.handle.take() else {
            return Ok(());
        };
        let raw = self.channel.raw();
        self.channel
            .call(&self.path, raw.close(handle))
            .await
            .map(drop)
    }
}

impl Drop for RemoteFile {
    fn drop(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        if !self.channel.is_alive() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let channel = Arc::clone(&self.channel);
        let path = std::mem::take(&mut self.path);
        runtime.spawn(async move {
            if let Err(error) = channel.call(&path, channel.raw().close(handle)).await {
                tracing::debug!(%error, "closing an abandoned sftp handle");
            }
        });
    }
}
