//! [`Side`]: one end of a transfer, this machine or a server, with the operations the planner
//! and the file tasks need.

use super::local::{self, blocking};
pub(crate) use super::meta::{Child, Kind, Meta};
use super::pool::HostUse;
use crate::channel::{PERMISSION_MASK, SftpChannel, SftpError, kind_of, mode_of};
use crate::hash::{sha256_local, sha256_remote};
use crate::path;
use moorline_api::sftp::FileKind;
use moorline_api::{KError, KResult};
use russh_sftp::protocol::FileAttributes;
use std::path::PathBuf;
use std::sync::Arc;

/// A server end: its connection pool and how many connections a transfer may use.
#[derive(Clone)]
pub(crate) struct RemoteSide {
    pub(crate) pool: Arc<HostUse>,
    pub(crate) connections: usize,
}

#[derive(Clone)]
pub(crate) enum Side {
    Local,
    Remote(RemoteSide),
}

fn remote_meta(attrs: &FileAttributes) -> Meta {
    let kind = match kind_of(attrs) {
        FileKind::File => Kind::File,
        FileKind::Dir => Kind::Dir,
        FileKind::Symlink => Kind::Symlink,
        FileKind::Other => Kind::Other,
    };
    Meta {
        kind,
        size: attrs.size.unwrap_or(0),
        mode: mode_of(attrs),
        mtime: attrs.mtime,
        atime: attrs.atime,
    }
}

impl Side {
    pub(crate) fn is_local(&self) -> bool {
        matches!(self, Side::Local)
    }

    pub(crate) fn join(&self, dir: &str, name: &str) -> String {
        match self {
            Side::Local => local::join(dir, name),
            Side::Remote(_) => path::join(dir, name),
        }
    }

    /// The folder holding `path`, if it has one.
    pub(crate) fn parent(&self, path: &str) -> Option<String> {
        match self {
            Side::Local => std::path::Path::new(path)
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(|parent| parent.to_string_lossy().into_owned()),
            Side::Remote(_) => Some(path::parent(path))
                .filter(|p| *p != ".")
                .map(str::to_owned),
        }
    }

    /// A channel of this server for one request (taking turns over its connections).
    pub(crate) async fn channel(&self) -> KResult<Arc<SftpChannel>> {
        match self {
            Side::Local => Err(KError::Internal("no channel on this machine".to_owned())),
            Side::Remote(remote) => remote.pool.channel(remote.connections).await,
        }
    }

    /// What is at `path`, `None` if nothing.
    pub(crate) async fn meta(&self, path: &str, follow: bool) -> KResult<Option<Meta>> {
        if self.is_local() {
            let path = path.to_owned();
            return blocking(move || local::meta(&path, follow)).await;
        }
        let channel = self.channel().await?;
        let found = if follow {
            channel.stat(path).await
        } else {
            channel.lstat(path).await
        };
        match found {
            Ok(attrs) => Ok(Some(remote_meta(&attrs))),
            Err(SftpError::NotFound(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The entries of a folder; links are reported as links, not followed.
    pub(crate) async fn children(&self, dir: &str) -> KResult<Vec<Child>> {
        if self.is_local() {
            let dir = dir.to_owned();
            return blocking(move || local::children(&dir)).await;
        }
        let entries = self.channel().await?.read_dir(dir).await?;
        let mut children: Vec<Child> = entries
            .into_iter()
            .map(|entry| Child {
                meta: remote_meta(&entry.attrs),
                name: entry.name,
                exact: entry.exact,
            })
            .collect();
        children.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(children)
    }

    pub(crate) async fn read_link(&self, path: &str) -> KResult<String> {
        if self.is_local() {
            let path = path.to_owned();
            return blocking(move || local::read_link(&path)).await;
        }
        Ok(self.channel().await?.readlink(path).await?)
    }

    /// Makes `path` a folder unless it is one already (one request when it is).
    pub(crate) async fn ensure_dir(&self, path: &str) -> KResult<()> {
        match self.meta(path, true).await? {
            Some(meta) if meta.kind == Kind::Dir => Ok(()),
            _ => self.make_dirs(path).await,
        }
    }

    /// `mkdir -p`.
    pub(crate) async fn make_dirs(&self, path: &str) -> KResult<()> {
        if self.is_local() {
            let path = path.to_owned();
            return blocking(move || local::make_dirs(&path)).await;
        }
        let channel = self.channel().await?;
        crate::fs::make_dirs(&channel, path).await
    }

    /// Only servers get links (see `plan`).
    pub(crate) async fn symlink(&self, target: &str, link: &str) -> KResult<()> {
        if self.is_local() {
            return Err(KError::Unsupported("links on this machine".to_owned()));
        }
        Ok(self.channel().await?.symlink(target, link).await?)
    }

    pub(crate) async fn remove_file(&self, path: &str) -> KResult<()> {
        if self.is_local() {
            let path = path.to_owned();
            return blocking(move || local::remove_file(&path)).await;
        }
        Ok(self.channel().await?.remove(path).await?)
    }

    /// Moves `from` over `to`, replacing a file there.
    pub(crate) async fn rename_over(&self, from: &str, to: &str) -> KResult<()> {
        if self.is_local() {
            let (from, to) = (from.to_owned(), to.to_owned());
            return blocking(move || local::rename_over(&from, &to)).await;
        }
        Ok(self.channel().await?.rename_replacing(from, to).await?)
    }

    /// Cuts `path` to `len` bytes.
    pub(crate) async fn truncate(&self, path: &str, len: u64) -> KResult<()> {
        if self.is_local() {
            let path = path.to_owned();
            return blocking(move || local::truncate(&path, len)).await;
        }
        let attrs = FileAttributes {
            size: Some(len),
            ..FileAttributes::empty()
        };
        Ok(self.channel().await?.setstat(path, attrs).await?)
    }

    /// Sets permission bits and `(atime, mtime)`.
    pub(crate) async fn set_meta(
        &self,
        path: &str,
        mode: Option<u32>,
        times: Option<(u32, u32)>,
    ) -> KResult<()> {
        if self.is_local() {
            let path = path.to_owned();
            return blocking(move || local::set_meta(&path, mode, times)).await;
        }
        let attrs = FileAttributes {
            permissions: mode.map(|mode| mode & PERMISSION_MASK),
            atime: times.map(|(atime, _)| atime),
            mtime: times.map(|(_, mtime)| mtime),
            ..FileAttributes::empty()
        };
        Ok(self.channel().await?.setstat(path, attrs).await?)
    }

    pub(crate) async fn sha256(&self, path: &str) -> KResult<String> {
        if self.is_local() {
            let path = PathBuf::from(path);
            let shown = path.to_string_lossy().into_owned();
            return blocking(move || sha256_local(&path).map_err(|e| local::io_error(&shown, e)))
                .await;
        }
        Ok(sha256_remote(self.channel().await?, path).await?)
    }
}
