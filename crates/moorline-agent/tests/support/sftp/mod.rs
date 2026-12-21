//! A test-only `RemoteFs` over SFTP (`russh-sftp` on the channel of `ssh -s sftp`), for e2e tests
//! of the agent before `moorline-sftp` exists.

use async_trait::async_trait;
use bytes::Bytes;
use chrono::DateTime;
use moorline_api::ids::SessionId;
use moorline_api::sftp::{FileEntry, FileKind, RemoteFs, RemoteFsFactory};
use moorline_api::ssh::SessionManager;
use moorline_api::{KError, KResult};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileAttributes, StatusCode};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::SeekFrom;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

mod remote_fs;

pub struct SftpFactory {
    sessions: Arc<dyn SessionManager>,
    open: tokio::sync::Mutex<HashMap<SessionId, Arc<SftpFs>>>,
}

impl SftpFactory {
    pub fn new(sessions: Arc<dyn SessionManager>) -> Self {
        Self {
            sessions,
            open: Default::default(),
        }
    }
}

#[async_trait]
impl RemoteFsFactory for SftpFactory {
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>> {
        let mut open = self.open.lock().await;
        if let Some(fs) = open.get(&session) {
            return Ok(fs.clone());
        }
        let channel = self.sessions.open_subsystem(session, "sftp").await?;
        let sftp = SftpSession::new(channel).await.map_err(error)?;
        let fs = Arc::new(SftpFs { sftp });
        open.insert(session, fs.clone());
        Ok(fs)
    }
}

pub struct SftpFs {
    sftp: SftpSession,
}

fn error(e: SftpError) -> KError {
    match &e {
        SftpError::Status(status) if status.status_code == StatusCode::NoSuchFile => {
            KError::NotFound(e.to_string())
        }
        _ => KError::Sftp(e.to_string()),
    }
}

fn entry(path: &str, attrs: &FileAttributes) -> FileEntry {
    let file_type = attrs.file_type();
    let kind = if file_type.is_dir() {
        FileKind::Dir
    } else if file_type.is_symlink() {
        FileKind::Symlink
    } else if file_type.is_file() {
        FileKind::File
    } else {
        FileKind::Other
    };
    FileEntry {
        name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        path: path.to_owned(),
        kind,
        size: attrs.size.unwrap_or(0),
        mode: attrs.permissions.map(|p| p & 0o7777),
        uid: attrs.uid,
        gid: attrs.gid,
        owner: attrs.user.clone(),
        group: attrs.group.clone(),
        modified: attrs
            .mtime
            .and_then(|t| DateTime::from_timestamp(i64::from(t), 0)),
        symlink_target: None,
    }
}

fn join(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

impl SftpFs {
    fn remove_tree<'a>(
        &'a self,
        path: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = KResult<()>> + Send + 'a>> {
        Box::pin(async move {
            let attrs = self.sftp.symlink_metadata(path).await.map_err(error)?;
            if !attrs.file_type().is_dir() {
                return self.sftp.remove_file(path).await.map_err(error);
            }
            for child in self.sftp.read_dir(path).await.map_err(error)? {
                let child_path = join(path, &child.file_name().to_string_lossy());
                self.remove_tree(&child_path).await?;
            }
            self.sftp.remove_dir(path).await.map_err(error)
        })
    }
}
