//! What the engine knows about a path on either side of a transfer.

use crate::channel::{kind_of, mode_of};
use moorline_api::sftp::FileKind;
use russh_sftp::protocol::FileAttributes;

/// What a path is; links are not followed unless asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Dir,
    Symlink,
    Other,
}

/// What the engine needs to know about a path.
#[derive(Debug, Clone)]
pub(crate) struct Meta {
    pub(crate) kind: Kind,
    pub(crate) size: u64,
    /// Permission bits; `None` on this machine when it is not Unix.
    pub(crate) mode: Option<u32>,
    /// Seconds since the epoch.
    pub(crate) mtime: Option<u32>,
    pub(crate) atime: Option<u32>,
}

impl Meta {
    /// What a server's attributes say.
    pub(crate) fn from_remote(attrs: &FileAttributes) -> Self {
        let kind = match kind_of(attrs) {
            FileKind::File => Kind::File,
            FileKind::Dir => Kind::Dir,
            FileKind::Symlink => Kind::Symlink,
            FileKind::Other => Kind::Other,
        };
        Self {
            kind,
            size: attrs.size.unwrap_or(0),
            mode: mode_of(attrs),
            mtime: attrs.mtime,
            atime: attrs.atime,
        }
    }
}

/// An entry of a folder.
#[derive(Debug, Clone)]
pub(crate) struct Child {
    pub(crate) name: String,
    /// False when the name is not valid UTF-8: it cannot be addressed and is left out.
    pub(crate) exact: bool,
    pub(crate) meta: Meta,
}
