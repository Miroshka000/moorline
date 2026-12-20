//! One end of a fake transfer: this machine's disk (blocking `std::fs`, run on a blocking
//! thread) or a fake server's tree.

use crate::sftp::FakeFsWorld;
use crate::sftp::tree::NodeKind;
use bytes::Bytes;
use moorline_api::ids::HostId;
use moorline_api::sftp::Endpoint;
use moorline_api::{KError, KResult};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone)]
pub(super) enum Side {
    Local,
    Remote { world: FakeFsWorld, host: HostId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    File,
    Dir,
    Symlink(String),
}

#[derive(Debug, Clone)]
pub(super) struct Meta {
    pub(super) kind: Kind,
    pub(super) size: u64,
    pub(super) mode: u32,
}

/// The side and path of an endpoint.
pub(super) fn side_of(endpoint: &Endpoint, world: &FakeFsWorld) -> (Side, String) {
    match endpoint {
        Endpoint::Local { path } => (Side::Local, path.clone()),
        Endpoint::Remote { host, path } => (
            Side::Remote {
                world: world.clone(),
                host: *host,
            },
            path.clone(),
        ),
    }
}

fn io_error(path: &str, error: std::io::Error) -> KError {
    if error.kind() == std::io::ErrorKind::NotFound {
        KError::NotFound(format!("no such file: {path}"))
    } else {
        KError::Io(format!("{path}: {error}"))
    }
}

impl Side {
    pub(super) fn is_local(&self) -> bool {
        matches!(self, Side::Local)
    }

    pub(super) fn join(&self, dir: &str, name: &str) -> String {
        match self {
            Side::Local => Path::new(dir).join(name).to_string_lossy().into_owned(),
            Side::Remote { .. } if dir.ends_with('/') => format!("{dir}{name}"),
            Side::Remote { .. } => format!("{dir}/{name}"),
        }
    }

    /// `None` when nothing is at `path`.
    pub(super) fn meta(&self, path: &str, follow: bool) -> KResult<Option<Meta>> {
        match self {
            Side::Local => local_meta(path, follow),
            Side::Remote { world, host } => world.with_tree(*host, |tree| {
                let Ok(real) = tree.resolve(path, follow) else {
                    return Ok(None);
                };
                Ok(tree.nodes.get(&real).map(|node| {
                    let (kind, size) = match &node.kind {
                        NodeKind::Dir => (Kind::Dir, 0),
                        NodeKind::File(data) => (Kind::File, data.len() as u64),
                        NodeKind::Symlink(target) => (Kind::Symlink(target.clone()), 0),
                    };
                    Meta {
                        kind,
                        size,
                        mode: node.mode,
                    }
                }))
            }),
        }
    }

    /// Names in a directory, sorted.
    pub(super) fn children(&self, dir: &str) -> KResult<Vec<String>> {
        let mut names = match self {
            Side::Local => std::fs::read_dir(dir)
                .map_err(|e| io_error(dir, e))?
                .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| io_error(dir, e))?,
            Side::Remote { world, host } => world.with_tree(*host, |tree| {
                Ok(tree
                    .list(dir)?
                    .into_iter()
                    .map(|entry| entry.name)
                    .collect())
            })?,
        };
        names.sort();
        Ok(names)
    }

    pub(super) fn read(&self, path: &str) -> KResult<Bytes> {
        match self {
            Side::Local => std::fs::read(path)
                .map(Bytes::from)
                .map_err(|e| io_error(path, e)),
            Side::Remote { world, host } => world.with_tree(*host, |tree| tree.read(path)),
        }
    }

    pub(super) fn append(&self, path: &str, data: &[u8]) -> KResult<()> {
        match self {
            Side::Local => std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut file| file.write_all(data))
                .map_err(|e| io_error(path, e)),
            Side::Remote { world, host } => world.with_tree(*host, |tree| {
                let mut current = tree.read(path).map(|b| b.to_vec()).unwrap_or_default();
                current.extend_from_slice(data);
                tree.write(path, Bytes::from(current), None, None, "tester")
            }),
        }
    }

    /// An empty file at `path`, replacing what was there.
    pub(super) fn truncate(&self, path: &str) -> KResult<()> {
        match self {
            Side::Local => std::fs::write(path, []).map_err(|e| io_error(path, e)),
            Side::Remote { world, host } => world.with_tree(*host, |tree| {
                tree.write(path, Bytes::new(), None, None, "tester")
            }),
        }
    }

    pub(super) fn mkdirs(&self, path: &str) -> KResult<()> {
        match self {
            Side::Local => std::fs::create_dir_all(path).map_err(|e| io_error(path, e)),
            Side::Remote { world, host } => {
                world.with_tree(*host, |tree| tree.mkdir(path, true, "tester"))
            }
        }
    }

    /// Moves `from` over `to`, replacing a file there.
    pub(super) fn rename(&self, from: &str, to: &str) -> KResult<()> {
        match self {
            Side::Local => std::fs::rename(from, to).map_err(|e| io_error(from, e)),
            Side::Remote { world, host } => world.with_tree(*host, |tree| tree.rename(from, to)),
        }
    }

    pub(super) fn remove(&self, path: &str) -> KResult<()> {
        match self {
            Side::Local => std::fs::remove_file(path).map_err(|e| io_error(path, e)),
            Side::Remote { world, host } => world.with_tree(*host, |tree| tree.remove(path, false)),
        }
    }

    /// Only between two fake servers: a local side never gets links.
    pub(super) fn symlink(&self, target: &str, link: &str) -> KResult<()> {
        match self {
            Side::Local => Err(KError::Unsupported("links on this machine".into())),
            Side::Remote { world, host } => {
                world.with_tree(*host, |tree| tree.symlink(target, link, "tester"))
            }
        }
    }

    /// Permission bits on a fake server; on this machine the mode is left alone.
    pub(super) fn set_mode(&self, path: &str, mode: u32) -> KResult<()> {
        match self {
            Side::Local => Ok(()),
            Side::Remote { world, host } => world.with_tree(*host, |tree| tree.chmod(path, mode)),
        }
    }
}

fn local_meta(path: &str, follow: bool) -> KResult<Option<Meta>> {
    let meta = if follow {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    let meta = match meta {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_error(path, e)),
    };
    let kind = if meta.file_type().is_symlink() {
        let target = std::fs::read_link(path).map_err(|e| io_error(path, e))?;
        Kind::Symlink(target.to_string_lossy().into_owned())
    } else if meta.is_dir() {
        Kind::Dir
    } else {
        Kind::File
    };
    Ok(Some(Meta {
        kind,
        size: meta.len(),
        mode: 0o644,
    }))
}
