//! The SFTP requests of [`MemoryHandler`], answered like OpenSSH's sftp-server.

use super::handler::{MAX_PACKET, MAX_READ, MemoryHandler, Open, ok, text};
use super::tree::{Fs, NodeKind, parent_of};
use bytes::Bytes;
use russh_sftp::extensions::{LimitsExtension, PosixRenameExtension};
use russh_sftp::protocol::{
    Attrs, Data, ExtendedReply, File, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle,
    SftpString, Status, StatusCode, Version,
};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

/// Extra bytes in a read reply of a server that sends more than asked.
const OVERSIZE: usize = 100;
const OVERSIZE_FILLER: u8 = 0xEE;

impl russh_sftp::server::Handler for MemoryHandler {
    type Error = StatusCode;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _version: u32, _extensions: HashMap<String, String>) -> Fs<Version> {
        let mut version = Version::new();
        if !self.openssh {
            return Ok(version);
        }
        for name in [
            "posix-rename@openssh.com",
            "limits@openssh.com",
            "hardlink@openssh.com",
            "fsync@openssh.com",
        ] {
            version.extensions.insert(name.to_owned(), "1".to_owned());
        }
        Ok(version)
    }

    async fn open(
        &mut self,
        id: u32,
        filename: SftpString,
        pflags: OpenFlags,
        attrs: FileAttributes,
    ) -> Fs<Handle> {
        let path = self.open_file(&text(&filename), pflags, &attrs)?;
        let append = pflags.contains(OpenFlags::APPEND);
        Ok(self.add_handle(id, Open::File { path, append }))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Fs<Status> {
        self.open
            .remove(handle.as_bytes())
            .ok_or(StatusCode::Failure)?;
        Ok(ok(id))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Fs<Data> {
        let (path, _) = self.file_path(&handle)?;
        let tree = self.tree();
        let NodeKind::File(data) = &tree.get(&path)?.kind else {
            return Err(StatusCode::Failure);
        };
        let start = offset as usize;
        if start >= data.len() {
            return Err(StatusCode::Eof);
        }
        let end = data.len().min(start + (len as u64).min(MAX_READ) as usize);
        let mut reply = data[start..end].to_vec();
        if self.oversized_reads.load(Ordering::SeqCst) {
            let more = data.len().min(end + OVERSIZE);
            reply.extend_from_slice(&data[end..more]);
            reply.resize(reply.len() + OVERSIZE - (more - end), OVERSIZE_FILLER);
        }
        Ok(Data { id, data: reply })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Fs<Status> {
        let (path, append) = self.file_path(&handle)?;
        let mut tree = self.tree();
        let content = tree.file_mut(&path)?;
        let start = if append {
            content.len()
        } else {
            offset as usize
        };
        if content.len() < start + data.len() {
            content.resize(start + data.len(), 0);
        }
        content[start..start + data.len()].copy_from_slice(&data);
        Ok(ok(id))
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Fs<Attrs> {
        let tree = self.tree();
        let real = tree.resolve(&text(&path), false)?;
        Ok(Attrs {
            id,
            attrs: tree.attrs(&real)?,
        })
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Fs<Attrs> {
        let tree = self.tree();
        let real = tree.resolve(&text(&path), true)?;
        Ok(Attrs {
            id,
            attrs: tree.attrs(&real)?,
        })
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Fs<Attrs> {
        let (path, _) = self.file_path(&handle)?;
        Ok(Attrs {
            id,
            attrs: self.tree().attrs(&path)?,
        })
    }

    async fn setstat(&mut self, id: u32, path: SftpString, attrs: FileAttributes) -> Fs<Status> {
        let mut tree = self.tree();
        let real = tree.resolve(&text(&path), true)?;
        tree.set_attrs(&real, &attrs)?;
        Ok(ok(id))
    }

    async fn fsetstat(&mut self, id: u32, handle: SftpHandle, attrs: FileAttributes) -> Fs<Status> {
        let (path, _) = self.file_path(&handle)?;
        self.tree().set_attrs(&path, &attrs)?;
        Ok(ok(id))
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Fs<Handle> {
        let entries = self.listing(&text(&path))?;
        Ok(self.add_handle(
            id,
            Open::Dir {
                entries: Some(entries),
            },
        ))
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Fs<Name> {
        match self.open.get_mut(handle.as_bytes()) {
            Some(Open::Dir { entries }) => match entries.take() {
                Some(files) => Ok(Name { id, files }),
                None => Err(StatusCode::Eof),
            },
            _ => Err(StatusCode::Failure),
        }
    }

    async fn remove(&mut self, id: u32, filename: SftpString) -> Fs<Status> {
        let mut tree = self.tree();
        let real = tree.resolve(&text(&filename), false)?;
        if tree.get(&real)?.kind == NodeKind::Dir {
            return Err(StatusCode::Failure);
        }
        tree.nodes.remove(&real);
        Ok(ok(id))
    }

    async fn mkdir(&mut self, id: u32, path: SftpString, _attrs: FileAttributes) -> Fs<Status> {
        let mut tree = self.tree();
        let real = tree.resolve(&text(&path), false)?;
        if tree.nodes.contains_key(&real) {
            return Err(StatusCode::Failure);
        }
        tree.require_dir(parent_of(&real))?;
        tree.put(&real, NodeKind::Dir, 0o755);
        Ok(ok(id))
    }

    async fn rmdir(&mut self, id: u32, path: SftpString) -> Fs<Status> {
        let mut tree = self.tree();
        let real = tree.resolve(&text(&path), false)?;
        if tree.get(&real)?.kind != NodeKind::Dir || !tree.children(&real).is_empty() {
            return Err(StatusCode::Failure);
        }
        tree.nodes.remove(&real);
        Ok(ok(id))
    }

    async fn realpath(&mut self, id: u32, path: SftpString) -> Fs<Name> {
        let tree = self.tree();
        let real = tree.resolve(&text(&path), true)?;
        tree.get(&real)?;
        Ok(Name {
            id,
            files: vec![File::dummy(real)],
        })
    }

    async fn rename(&mut self, id: u32, oldpath: SftpString, newpath: SftpString) -> Fs<Status> {
        self.move_path(&text(&oldpath), &text(&newpath), false)?;
        Ok(ok(id))
    }

    async fn readlink(&mut self, id: u32, path: SftpString) -> Fs<Name> {
        let tree = self.tree();
        let real = tree.resolve(&text(&path), false)?;
        match &tree.get(&real)?.kind {
            NodeKind::Link(target) => Ok(Name {
                id,
                files: vec![File::dummy(target.as_str())],
            }),
            _ => Err(StatusCode::Failure),
        }
    }

    /// OpenSSH reads the target first and the new link second.
    async fn symlink(
        &mut self,
        id: u32,
        linkpath: SftpString,
        targetpath: SftpString,
    ) -> Fs<Status> {
        let (target, link) = if self.openssh {
            (text(&linkpath), text(&targetpath))
        } else {
            (text(&targetpath), text(&linkpath))
        };
        let mut tree = self.tree();
        let real = tree.resolve(&link, false)?;
        if tree.nodes.contains_key(&real) {
            return Err(StatusCode::Failure);
        }
        tree.require_dir(parent_of(&real))?;
        tree.put(&real, NodeKind::Link(target), 0o777);
        Ok(ok(id))
    }

    async fn extended(&mut self, id: u32, request: String, data: Vec<u8>) -> Fs<Packet> {
        if !self.openssh {
            return Err(StatusCode::OpUnsupported);
        }
        match request.as_str() {
            "limits@openssh.com" => {
                let limits = LimitsExtension {
                    max_packet_len: MAX_PACKET,
                    max_read_len: MAX_READ,
                    max_write_len: MAX_READ,
                    max_open_handles: 1000,
                };
                let data = russh_sftp::ser::to_bytes(&limits).map_err(|_| StatusCode::Failure)?;
                Ok(Packet::ExtendedReply(ExtendedReply {
                    id,
                    data: data.to_vec(),
                }))
            }
            "posix-rename@openssh.com" => {
                let mut bytes = Bytes::from(data);
                let paths: PosixRenameExtension =
                    russh_sftp::de::from_bytes(&mut bytes).map_err(|_| StatusCode::BadMessage)?;
                self.move_path(&text(&paths.oldpath), &text(&paths.newpath), true)?;
                Ok(Packet::Status(ok(id)))
            }
            _ => Err(StatusCode::OpUnsupported),
        }
    }
}
