//! What the engine knows about a path on either side of a transfer.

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

/// An entry of a folder.
#[derive(Debug, Clone)]
pub(crate) struct Child {
    pub(crate) name: String,
    /// False when the name is not valid UTF-8: it cannot be addressed and is left out.
    pub(crate) exact: bool,
    pub(crate) meta: Meta,
}
