//! Atomic replace of a remote file: write `<name>.moorline-tmp-<random>`, then rename over.

use crate::channel::{PERMISSION_MASK, RemoteFile, SftpChannel, SftpError, kind_of, mode_of};
use crate::hash::sha256_remote;
use crate::path::TMP_INFIX;
use bytes::Bytes;
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use moorline_api::sftp::{FileKind, TRANSFER_REQUESTS_IN_FLIGHT};
use moorline_api::{KError, KResult};
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use std::sync::Arc;

/// Mode of a new file when the caller gives none.
const DEFAULT_FILE_MODE: u32 = 0o644;
/// setuid and setgid never carry over to the content that replaces a file.
const SET_ID_BITS: u32 = 0o6000;

pub(super) async fn write_atomic(
    channel: &Arc<SftpChannel>,
    path: &str,
    data: Bytes,
    mode: Option<u32>,
    expect_sha256: Option<String>,
) -> KResult<()> {
    let (target, existing) = resolve_target(channel, path).await?;
    if let Some(expected) = expect_sha256 {
        check_unchanged(channel, &target, existing.is_some(), &expected).await?;
    }
    let mode = mode
        .or_else(|| {
            existing
                .as_ref()
                .and_then(mode_of)
                .map(|m| m & !SET_ID_BITS)
        })
        .unwrap_or(DEFAULT_FILE_MODE);
    let tmp = format!("{target}{TMP_INFIX}{:016x}", rand::random::<u64>());
    let written = match write_new(channel, &tmp, &data, mode).await {
        Ok(()) => channel.rename_replacing(&tmp, &target).await,
        Err(error) => Err(error),
    };
    if let Err(error) = written {
        if let Err(leftover) = channel.remove(&tmp).await
            && !matches!(leftover, SftpError::NotFound(_))
        {
            tracing::warn!(%leftover, "could not remove the temporary file of a failed write");
        }
        return Err(error.into());
    }
    Ok(())
}

/// Where the bytes go and what is there now. A symlink is written through, like an editor does:
/// the link stays and its target changes.
async fn resolve_target(
    channel: &SftpChannel,
    path: &str,
) -> KResult<(String, Option<FileAttributes>)> {
    let attrs = match channel.lstat(path).await {
        Ok(attrs) => attrs,
        Err(SftpError::NotFound(_)) => return Ok((path.to_owned(), None)),
        Err(error) => return Err(error.into()),
    };
    let (target, attrs) = if kind_of(&attrs) == FileKind::Symlink {
        let real = match channel.realpath(path).await {
            Ok(real) => real,
            Err(SftpError::NotFound(_)) => {
                return Err(KError::Invalid(format!(
                    "{path} is a symlink to a missing file"
                )));
            }
            Err(error) => return Err(error.into()),
        };
        let attrs = channel.lstat(&real).await?;
        (real, attrs)
    } else {
        (path.to_owned(), attrs)
    };
    match kind_of(&attrs) {
        FileKind::Dir => Err(KError::Invalid(format!("{path} is a directory"))),
        FileKind::Other => Err(KError::Invalid(format!("{path} is not a regular file"))),
        FileKind::File | FileKind::Symlink => Ok((target, Some(attrs))),
    }
}

/// `expect_sha256` must match the current content; a missing file never matches.
async fn check_unchanged(
    channel: &Arc<SftpChannel>,
    path: &str,
    exists: bool,
    expected: &str,
) -> KResult<()> {
    let current = if exists {
        match sha256_remote(Arc::clone(channel), path).await {
            Ok(hash) => Some(hash),
            Err(SftpError::NotFound(_)) => None,
            Err(error) => return Err(error.into()),
        }
    } else {
        None
    };
    match current {
        None => Err(KError::Conflict(format!("{path} does not exist any more"))),
        Some(hash) if !hash.eq_ignore_ascii_case(expected.trim()) => Err(KError::Conflict(
            format!("{path} changed since it was read"),
        )),
        Some(_) => Ok(()),
    }
}

/// Creates `path` (it must not exist) with `data` and exactly `mode`.
async fn write_new(
    channel: &Arc<SftpChannel>,
    path: &str,
    data: &[u8],
    mode: u32,
) -> Result<(), SftpError> {
    let attrs = FileAttributes {
        permissions: Some(mode & PERMISSION_MASK),
        ..FileAttributes::empty()
    };
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
    let file = RemoteFile::open(Arc::clone(channel), path, flags, attrs.clone()).await?;
    let written = async {
        write_all(&file, 0, data).await?;
        // The server applies its umask when creating; setting the mode again makes it exact.
        file.set_attrs(attrs).await
    }
    .await;
    let closed = file.close().await;
    written?;
    closed
}

/// Writes `data` at `offset` with up to `TRANSFER_REQUESTS_IN_FLIGHT` requests in flight.
async fn write_all(file: &RemoteFile, offset: u64, data: &[u8]) -> Result<(), SftpError> {
    let chunk = file.chunk_len() as usize;
    let mut acks = FuturesUnordered::new();
    let mut at = offset;
    for piece in data.chunks(chunk) {
        if acks.len() >= TRANSFER_REQUESTS_IN_FLIGHT
            && let Some(ack) = acks.next().await
        {
            ack?;
        }
        acks.push(file.write(at, piece)?);
        at += piece.len() as u64;
    }
    while let Some(ack) = acks.next().await {
        ack?;
    }
    Ok(())
}
