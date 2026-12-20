//! SHA-256 of remote and local files (`expect_sha256`, transfer `verify`).

use crate::channel::{RemoteFile, SftpChannel, SftpError};
use futures::StreamExt;
use moorline_api::sftp::TRANSFER_REQUESTS_IN_FLIGHT;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// Buffer of one local read while hashing.
const LOCAL_READ_BYTES: usize = 1024 * 1024;

/// Lowercase hex SHA-256 of a remote file, read with a full pipeline.
pub(crate) async fn sha256_remote(
    channel: Arc<SftpChannel>,
    path: &str,
) -> Result<String, SftpError> {
    let file = RemoteFile::open(channel, path, OpenFlags::READ, FileAttributes::empty()).await?;
    // Without a size the span ends at the first short read, which is the end of the file.
    let size = file.stat().await?.size.unwrap_or(u64::MAX);
    let mut hasher = Sha256::new();
    {
        let mut chunks = std::pin::pin!(file.read_span(0, size, TRANSFER_REQUESTS_IN_FLIGHT));
        while let Some(chunk) = chunks.next().await {
            hasher.update(chunk?);
        }
    }
    file.close().await?;
    Ok(hex::encode(hasher.finalize()))
}

/// Lowercase hex SHA-256 of a local file. Blocking: run it in `spawn_blocking`.
pub(crate) fn sha256_local(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; LOCAL_READ_BYTES];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            return Ok(hex::encode(hasher.finalize()));
        }
        hasher.update(&buf[..read]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_hash_matches_the_known_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_local(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
