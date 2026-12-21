//! Path requests of [`SftpChannel`]. Names from a listing may not be UTF-8, so the requests a
//! recursive remove sends for them take raw bytes.

use super::error::SftpError;
use super::sftp_channel::{SftpChannel, guarded};
use russh_sftp::client::error::Error as ClientError;
use russh_sftp::protocol::{FileAttributes, Name, OpenFlags, SftpHandle, SftpString, StatusCode};
use std::borrow::Cow;

/// One entry of a directory listing; `.` and `..` are left out.
#[derive(Debug, Clone)]
pub(crate) struct DirEntry {
    /// The name, with invalid UTF-8 replaced when `exact` is false.
    pub(crate) name: String,
    /// The name exactly as the server sent it.
    pub(crate) raw_name: SftpString,
    pub(crate) exact: bool,
    pub(crate) longname: String,
    pub(crate) attrs: FileAttributes,
}

/// A path for messages.
fn shown(path: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(path)
}

fn first_name(name: Name, path: &str) -> Result<String, SftpError> {
    name.files
        .into_iter()
        .next()
        .map(|file| file.filename.to_string_lossy().into_owned())
        .ok_or_else(|| SftpError::Protocol(format!("no name in the reply about {path}")))
}

impl SftpChannel {
    pub(crate) async fn realpath(&self, path: &str) -> Result<String, SftpError> {
        let name = self.call(path, self.raw().realpath(path)).await?;
        first_name(name, path)
    }

    pub(crate) async fn readlink(&self, path: &str) -> Result<String, SftpError> {
        let name = self.call(path, self.raw().readlink(path)).await?;
        first_name(name, path)
    }

    /// Attributes of `path` itself, not of what a final symlink points to.
    pub(crate) async fn lstat(&self, path: impl AsRef<[u8]>) -> Result<FileAttributes, SftpError> {
        let path = path.as_ref();
        let request = self.raw().lstat(SftpString::from(path));
        Ok(self.call(&shown(path), request).await?.attrs)
    }

    /// Attributes of what `path` points to.
    pub(crate) async fn stat(&self, path: impl AsRef<[u8]>) -> Result<FileAttributes, SftpError> {
        let path = path.as_ref();
        let request = self.raw().stat(SftpString::from(path));
        Ok(self.call(&shown(path), request).await?.attrs)
    }

    pub(crate) async fn setstat(&self, path: &str, attrs: FileAttributes) -> Result<(), SftpError> {
        self.call(path, self.raw().setstat(path, attrs))
            .await
            .map(drop)
    }

    pub(crate) async fn mkdir(&self, path: &str) -> Result<(), SftpError> {
        let attrs = FileAttributes::empty();
        self.call(path, self.raw().mkdir(path, attrs))
            .await
            .map(drop)
    }

    pub(crate) async fn rmdir(&self, path: impl AsRef<[u8]>) -> Result<(), SftpError> {
        let path = path.as_ref();
        let request = self.raw().rmdir(SftpString::from(path));
        self.call(&shown(path), request).await.map(drop)
    }

    /// Removes a file or a symlink (never what the link points to).
    pub(crate) async fn remove(&self, path: impl AsRef<[u8]>) -> Result<(), SftpError> {
        let path = path.as_ref();
        let request = self.raw().remove(SftpString::from(path));
        self.call(&shown(path), request).await.map(drop)
    }

    /// Creates `link` pointing at `target`.
    pub(crate) async fn symlink(&self, target: &str, link: &str) -> Result<(), SftpError> {
        let request = if self.features().reversed_symlink {
            self.raw().symlink(target, link)
        } else {
            self.raw().symlink(link, target)
        };
        self.call(link, request).await.map(drop)
    }

    /// Moves `from` to `to`, replacing a file at `to` (atomically with `posix-rename`).
    pub(crate) async fn rename_replacing(&self, from: &str, to: &str) -> Result<(), SftpError> {
        if self.features().posix_rename {
            let request = self.raw().posix_rename(from, to);
            return self.call(from, request).await.map(drop);
        }
        match self.call(from, self.raw().rename(from, to)).await {
            Ok(_) => Ok(()),
            // Plain SFTP v3 rename refuses an existing target: remove a file there and retry.
            Err(error) if error.is_failure() => {
                let target_is_file = self.lstat(to).await.is_ok_and(|a| !a.is_dir());
                if !target_is_file {
                    return Err(error);
                }
                self.remove(to).await?;
                self.call(from, self.raw().rename(from, to)).await.map(drop)
            }
            Err(error) => Err(error),
        }
    }

    pub(crate) async fn open(
        &self,
        path: &str,
        flags: OpenFlags,
        attrs: FileAttributes,
    ) -> Result<SftpHandle, SftpError> {
        let request = self.raw().open(path, flags, attrs);
        Ok(self.call(path, request).await?.handle)
    }

    /// The entries of a directory, without `.` and `..`, in the server's order.
    pub(crate) async fn read_dir(
        &self,
        path: impl AsRef<[u8]>,
    ) -> Result<Vec<DirEntry>, SftpError> {
        let path = path.as_ref();
        let request = self.raw().opendir(SftpString::from(path));
        let handle = self.call(&shown(path), request).await?.handle;
        let listed = self.read_entries(&handle, &shown(path)).await;
        let closed = self.call(&shown(path), self.raw().close(handle)).await;
        let entries = listed?;
        closed?;
        Ok(entries)
    }

    async fn read_entries(
        &self,
        handle: &SftpHandle,
        path: &str,
    ) -> Result<Vec<DirEntry>, SftpError> {
        let mut entries = Vec::new();
        loop {
            match guarded(self.activity(), self.raw().readdir(handle.clone())).await? {
                Ok(name) => entries.extend(name.files.into_iter().filter_map(|file| {
                    let raw_name = file.filename.clone();
                    let (name, exact) = match file.filename.into_string() {
                        Ok(name) => (name, true),
                        Err(raw) => (raw.to_string_lossy().into_owned(), false),
                    };
                    let dot = name == "." || name == "..";
                    (!dot).then_some(DirEntry {
                        name,
                        raw_name,
                        exact,
                        longname: file.longname,
                        attrs: file.attrs,
                    })
                })),
                Err(ClientError::Status(status)) if status.status_code == StatusCode::Eof => {
                    return Ok(entries);
                }
                Err(error) => return Err(self.error(error, path)),
            }
        }
    }
}
