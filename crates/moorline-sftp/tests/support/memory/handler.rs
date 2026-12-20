//! [`MemoryHandler`]: one client connection of an in-memory server, with its open handles.
//! The requests themselves are answered in `requests.rs`, like OpenSSH's sftp-server: OpenSSH
//! extensions and limits, SYMLINK with its paths swapped, lstat attributes in listings,
//! NoSuchFile for missing paths and Failure for the rest.

use super::tree::{Fs, NodeKind, Tree, name_of, parent_of};
use russh_sftp::protocol::{
    File, FileAttributes, Handle, OpenFlags, SftpHandle, SftpString, Status, StatusCode,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// OpenSSH's limits: 256 KiB packets, 255 KiB reads and writes.
pub const MAX_PACKET: u64 = 256 * 1024;
pub const MAX_READ: u64 = MAX_PACKET - 1024;

pub(super) enum Open {
    File { path: String, append: bool },
    Dir { entries: Option<Vec<File>> },
}

pub struct MemoryHandler {
    tree: Arc<Mutex<Tree>>,
    /// Like OpenSSH: its extensions and its SYMLINK order. Otherwise a bare draft-02 server.
    pub(super) openssh: bool,
    pub(super) open: HashMap<Vec<u8>, Open>,
    next_handle: u64,
}

pub(super) fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Success".to_owned(),
        language_tag: "en-US".to_owned(),
    }
}

pub(super) fn text(path: &SftpString) -> String {
    path.to_string_lossy().into_owned()
}

impl MemoryHandler {
    pub fn new(tree: Arc<Mutex<Tree>>, openssh: bool) -> Self {
        Self {
            tree,
            openssh,
            open: HashMap::new(),
            next_handle: 1,
        }
    }

    pub(super) fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn add_handle(&mut self, id: u32, open: Open) -> Handle {
        let handle = format!("h{}", self.next_handle).into_bytes();
        self.next_handle += 1;
        self.open.insert(handle.clone(), open);
        Handle {
            id,
            handle: SftpHandle::from(handle),
        }
    }

    pub(super) fn file_path(&self, handle: &SftpHandle) -> Fs<(String, bool)> {
        match self.open.get(handle.as_bytes()) {
            Some(Open::File { path, append }) => Ok((path.clone(), *append)),
            _ => Err(StatusCode::Failure),
        }
    }

    pub(super) fn open_file(
        &mut self,
        path: &str,
        flags: OpenFlags,
        attrs: &FileAttributes,
    ) -> Fs<String> {
        let mut tree = self.tree();
        let real = tree.resolve(path, true)?;
        match tree.nodes.get(&real).map(|node| &node.kind) {
            Some(_) if flags.contains(OpenFlags::CREATE | OpenFlags::EXCLUDE) => {
                return Err(StatusCode::Failure);
            }
            Some(NodeKind::Dir) => return Err(StatusCode::Failure),
            Some(_) => {}
            None if flags.contains(OpenFlags::CREATE) => tree.create(&real, attrs.permissions)?,
            None => return Err(StatusCode::NoSuchFile),
        }
        if flags.contains(OpenFlags::TRUNCATE) {
            tree.file_mut(&real)?.clear();
        }
        Ok(real)
    }

    pub(super) fn listing(&self, path: &str) -> Fs<Vec<File>> {
        let tree = self.tree();
        let dir = tree.resolve(path, true)?;
        tree.require_dir(&dir)?;
        let mut files = Vec::new();
        for (name, real) in [(".", dir.clone()), ("..", parent_of(&dir).to_owned())] {
            files.push(File {
                filename: SftpString::from(name),
                longname: tree.longname(&real)?,
                attrs: tree.attrs(&real)?,
            });
        }
        for child in tree.children(&dir) {
            files.push(File {
                filename: SftpString::from(name_of(&child)),
                longname: tree.longname(&child)?,
                attrs: tree.attrs(&child)?,
            });
        }
        // A forged name looks like a small regular file.
        let file_attrs = FileAttributes {
            size: Some(4),
            permissions: Some(0o100_644),
            ..FileAttributes::default()
        };
        for name in tree.forged.get(&dir).into_iter().flatten() {
            files.push(File {
                filename: SftpString::from(name.as_str()),
                longname: format!("-rw-r--r--    1 tester   tester          4 Jan  1 00:00 {name}"),
                attrs: file_attrs.clone(),
            });
        }
        Ok(files)
    }

    pub(super) fn move_path(&self, from: &str, to: &str, replace: bool) -> Fs<()> {
        let mut tree = self.tree();
        let from = tree.resolve(from, false)?;
        let to = tree.resolve(to, false)?;
        tree.get(&from)?;
        tree.require_dir(parent_of(&to))?;
        if from == to {
            return Ok(());
        }
        if to.starts_with(&format!("{from}/")) {
            return Err(StatusCode::Failure);
        }
        match tree.nodes.get(&to).map(|node| &node.kind) {
            None => {}
            Some(NodeKind::Dir) => return Err(StatusCode::Failure),
            Some(_) if replace => {
                tree.nodes.remove(&to);
            }
            Some(_) => return Err(StatusCode::Failure),
        }
        tree.move_tree(&from, &to);
        Ok(())
    }
}
