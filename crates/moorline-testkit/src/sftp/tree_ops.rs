//! `RemoteFs` operations on a [`Tree`], with the errors the `remote_fs` conformance suite expects.

use super::tree::{Node, NodeKind, Tree, parent_of};
use bytes::Bytes;
use chrono::Utc;
use moorline_api::sftp::FileEntry;
use moorline_api::{KError, KResult};
use sha2::{Digest, Sha256};

/// Mode of new files and directories when none is given.
const DEFAULT_FILE_MODE: u32 = 0o644;
const DEFAULT_DIR_MODE: u32 = 0o755;

fn not_found(path: &str) -> KError {
    KError::NotFound(format!("no such file: {path}"))
}

impl Tree {
    pub(crate) fn canonicalize(&self, path: &str) -> KResult<String> {
        let real = self.resolve(path, true)?;
        self.get(&real)?;
        Ok(real)
    }

    pub(crate) fn list(&self, path: &str) -> KResult<Vec<FileEntry>> {
        let dir = self.resolve(path, true)?;
        if self.get(&dir)?.kind != NodeKind::Dir {
            return Err(KError::Invalid(format!("{path} is not a directory")));
        }
        self.children(&dir)
            .iter()
            .map(|child| self.entry(child))
            .collect()
    }

    /// `stat` does not follow a symlink at the end of the path (it is `lstat`).
    pub(crate) fn stat(&self, path: &str) -> KResult<FileEntry> {
        self.entry(&self.resolve(path, false)?)
    }

    pub(crate) fn read(&self, path: &str) -> KResult<Bytes> {
        let real = self.resolve(path, true)?;
        match &self.get(&real)?.kind {
            NodeKind::File(data) => Ok(data.clone()),
            _ => Err(KError::Invalid(format!("{path} is not a file"))),
        }
    }

    pub(crate) fn write(
        &mut self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<&str>,
        owner: &str,
    ) -> KResult<()> {
        if let Some(expected) = expect_sha256 {
            let current = self
                .read(path)
                .map_err(|_| KError::Conflict(format!("{path} is gone")))?;
            if !hex::encode(Sha256::digest(&current)).eq_ignore_ascii_case(expected) {
                return Err(KError::Conflict(format!(
                    "{path} changed since it was read"
                )));
            }
        }
        let real = self.resolve(path, false)?;
        self.require_dir(parent_of(&real))?;
        if matches!(
            self.nodes.get(&real),
            Some(Node {
                kind: NodeKind::Dir,
                ..
            })
        ) {
            return Err(KError::Invalid(format!("{path} is a directory")));
        }
        let mode = mode
            .or_else(|| self.nodes.get(&real).map(|node| node.mode))
            .unwrap_or(DEFAULT_FILE_MODE);
        self.put(real, NodeKind::File(data), mode, owner);
        Ok(())
    }

    pub(crate) fn mkdir(&mut self, path: &str, recursive: bool, owner: &str) -> KResult<()> {
        let real = self.resolve(path, true)?;
        match self.nodes.get(&real).map(|node| &node.kind) {
            Some(NodeKind::Dir) if recursive => return Ok(()),
            Some(_) => return Err(KError::Conflict(format!("{path} already exists"))),
            None => {}
        }
        let parent = parent_of(&real).to_owned();
        if recursive && !self.nodes.contains_key(&parent) {
            self.mkdir(&parent, true, owner)?;
        }
        self.require_dir(&parent)?;
        self.put(real, NodeKind::Dir, DEFAULT_DIR_MODE, owner);
        Ok(())
    }

    /// Never follows symlinks: a link is removed, not what it points to.
    pub(crate) fn remove(&mut self, path: &str, recursive: bool) -> KResult<()> {
        let real = self.resolve(path, false)?;
        if real == "/" {
            return Err(KError::Invalid("refusing to remove /".into()));
        }
        let node = self.get(&real)?;
        if node.kind == NodeKind::Dir && !recursive && !self.children(&real).is_empty() {
            return Err(KError::Invalid(format!("{path} is not empty")));
        }
        for doomed in self.subtree(&real) {
            self.nodes.remove(&doomed);
        }
        Ok(())
    }

    /// Replaces a file at `to` (like `posix-rename`); a directory moves with what is inside.
    pub(crate) fn rename(&mut self, from: &str, to: &str) -> KResult<()> {
        let from = self.resolve(from, false)?;
        let to = self.resolve(to, false)?;
        self.get(&from)?;
        self.require_dir(parent_of(&to))?;
        if from == to {
            // POSIX: renaming a path onto itself changes nothing.
            return Ok(());
        }
        if to.starts_with(&format!("{from}/")) {
            return Err(KError::Invalid(format!("cannot move {from} into itself")));
        }
        if let Some(Node {
            kind: NodeKind::Dir,
            ..
        }) = self.nodes.get(&to)
            && !self.children(&to).is_empty()
        {
            return Err(KError::Conflict(format!(
                "{to} is a directory that is not empty"
            )));
        }
        self.nodes.remove(&to);
        for old in self.subtree(&from) {
            if let Some(node) = self.nodes.remove(&old) {
                self.nodes
                    .insert(format!("{to}{}", &old[from.len()..]), node);
            }
        }
        Ok(())
    }

    pub(crate) fn chmod(&mut self, path: &str, mode: u32) -> KResult<()> {
        let real = self.resolve(path, true)?;
        let node = self.nodes.get_mut(&real).ok_or_else(|| not_found(path))?;
        node.mode = mode & 0o7777;
        node.modified = Utc::now();
        Ok(())
    }

    pub(crate) fn symlink(&mut self, target: &str, link: &str, owner: &str) -> KResult<()> {
        let real = self.resolve(link, false)?;
        if self.nodes.contains_key(&real) {
            return Err(KError::Conflict(format!("{link} already exists")));
        }
        self.require_dir(parent_of(&real))?;
        self.put(real, NodeKind::Symlink(target.to_owned()), 0o777, owner);
        Ok(())
    }

    fn require_dir(&self, path: &str) -> KResult<()> {
        match self.nodes.get(path).map(|node| &node.kind) {
            Some(NodeKind::Dir) => Ok(()),
            Some(_) => Err(KError::Invalid(format!("{path} is not a directory"))),
            None => Err(not_found(path)),
        }
    }

    pub(crate) fn put(&mut self, path: String, kind: NodeKind, mode: u32, owner: &str) {
        let node = Node {
            kind,
            mode,
            owner: owner.to_owned(),
            modified: Utc::now(),
        };
        self.nodes.insert(path, node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let mut tree = Tree::new();
        tree.mkdir("/srv/app", true, "root").unwrap();
        let data = Bytes::from_static(b"v1");
        tree.write("/srv/app/a.txt", data, None, None, "root")
            .unwrap();
        tree
    }

    #[test]
    fn rename_onto_itself_keeps_the_file() {
        let mut tree = tree();
        tree.rename("/srv/app/a.txt", "/srv/app/a.txt").unwrap();
        assert_eq!(tree.read("/srv/app/a.txt").unwrap().as_ref(), b"v1");
    }

    #[test]
    fn folders_move_with_their_contents_but_not_into_themselves() {
        let mut tree = tree();
        tree.rename("/srv/app", "/srv/app2").unwrap();
        assert_eq!(tree.read("/srv/app2/a.txt").unwrap().as_ref(), b"v1");
        assert!(matches!(tree.stat("/srv/app"), Err(KError::NotFound(_))));
        assert!(tree.rename("/srv/app2", "/srv/app2/inner").is_err());
    }

    #[test]
    fn expect_sha256_guards_writes() {
        let mut tree = tree();
        let stale = hex::encode(Sha256::digest(b"other"));
        let write = tree.write("/srv/app/a.txt", Bytes::new(), None, Some(&stale), "root");
        assert!(matches!(write, Err(KError::Conflict(_))));
        let missing = tree.write("/srv/app/b.txt", Bytes::new(), None, Some(&stale), "root");
        assert!(matches!(missing, Err(KError::Conflict(_))));
    }
}
