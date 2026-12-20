//! One fake server's file system: absolute paths → nodes, symlinks resolved like a kernel does.

use bytes::Bytes;
use chrono::{DateTime, Utc};
use moorline_api::sftp::{FileEntry, FileKind};
use moorline_api::{KError, KResult};
use std::collections::{BTreeMap, VecDeque};

/// Symlinks followed while resolving one path, like Linux's limit.
const MAX_SYMLINK_HOPS: usize = 40;
/// `size` reported for directories, as most servers do.
const DIR_SIZE: u64 = 4096;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NodeKind {
    Dir,
    File(Bytes),
    Symlink(String),
}

#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    /// Permission bits only.
    pub(crate) mode: u32,
    pub(crate) owner: String,
    pub(crate) modified: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub(crate) struct Tree {
    pub(crate) nodes: BTreeMap<String, Node>,
}

impl Tree {
    /// A tree with only `/`.
    pub(crate) fn new() -> Self {
        let root = Node {
            kind: NodeKind::Dir,
            mode: 0o755,
            owner: "root".to_owned(),
            modified: Utc::now(),
        };
        Self {
            nodes: BTreeMap::from([("/".to_owned(), root)]),
        }
    }

    /// The real path of `path`: symlinks in it are followed (the last one only with
    /// `follow_last`), `.` and `..` resolved. The path does not have to exist.
    pub(crate) fn resolve(&self, path: &str, follow_last: bool) -> KResult<String> {
        if !path.starts_with('/') {
            return Err(KError::Invalid(format!("path `{path}` must be absolute")));
        }
        let mut queue: VecDeque<String> = components(path).collect();
        let mut resolved: Vec<String> = Vec::new();
        let mut hops = 0;
        while let Some(component) = queue.pop_front() {
            if component == ".." {
                resolved.pop();
                continue;
            }
            resolved.push(component);
            let Some(Node {
                kind: NodeKind::Symlink(target),
                ..
            }) = self.nodes.get(&join(&resolved))
            else {
                continue;
            };
            if queue.is_empty() && !follow_last {
                break;
            }
            hops += 1;
            if hops > MAX_SYMLINK_HOPS {
                return Err(KError::Sftp(format!(
                    "{path}: too many levels of symbolic links"
                )));
            }
            resolved.pop();
            if target.starts_with('/') {
                resolved.clear();
            }
            for part in components(target).collect::<Vec<_>>().into_iter().rev() {
                queue.push_front(part);
            }
        }
        Ok(join(&resolved))
    }

    pub(crate) fn get(&self, path: &str) -> KResult<&Node> {
        self.nodes
            .get(path)
            .ok_or_else(|| KError::NotFound(format!("no such file: {path}")))
    }

    /// Direct children of the directory at the real path `dir`, by name.
    pub(crate) fn children(&self, dir: &str) -> Vec<String> {
        let prefix = if dir == "/" {
            "/".to_owned()
        } else {
            format!("{dir}/")
        };
        self.nodes
            .range(prefix.clone()..)
            .take_while(|(path, _)| path.starts_with(&prefix))
            .filter(|(path, _)| path.len() > prefix.len() && !path[prefix.len()..].contains('/'))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Every path at or below `path`.
    pub(crate) fn subtree(&self, path: &str) -> Vec<String> {
        let prefix = format!("{path}/");
        self.nodes
            .keys()
            .filter(|key| *key == path || key.starts_with(&prefix))
            .cloned()
            .collect()
    }

    /// The node at a real path as a [`FileEntry`].
    pub(crate) fn entry(&self, path: &str) -> KResult<FileEntry> {
        let node = self.get(path)?;
        let (kind, size, symlink_target) = match &node.kind {
            NodeKind::Dir => (FileKind::Dir, DIR_SIZE, None),
            NodeKind::File(data) => (FileKind::File, data.len() as u64, None),
            NodeKind::Symlink(target) => {
                (FileKind::Symlink, target.len() as u64, Some(target.clone()))
            }
        };
        let uid = if node.owner == "root" { 0 } else { 1000 };
        Ok(FileEntry {
            name: name_of(path).to_owned(),
            path: path.to_owned(),
            kind,
            size,
            mode: Some(node.mode),
            uid: Some(uid),
            gid: Some(uid),
            owner: Some(node.owner.clone()),
            group: Some(node.owner.clone()),
            modified: Some(node.modified),
            symlink_target,
        })
    }
}

fn components(path: &str) -> impl Iterator<Item = String> + '_ {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .map(str::to_owned)
}

fn join(parts: &[String]) -> String {
    format!("/{}", parts.join("/"))
}

/// Last component of a real path; `/` for the root.
pub(crate) fn name_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((_, "")) | None => "/",
        Some((_, name)) => name,
    }
}

/// Parent of a real path; the root is its own parent.
pub(crate) fn parent_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) | None => "/",
        Some((parent, _)) => parent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let mut tree = Tree::new();
        let node = |kind| Node {
            kind,
            mode: 0o755,
            owner: "root".into(),
            modified: Utc::now(),
        };
        tree.nodes.insert("/srv".into(), node(NodeKind::Dir));
        tree.nodes
            .insert("/srv/releases".into(), node(NodeKind::Dir));
        tree.nodes
            .insert("/srv/releases/2".into(), node(NodeKind::Dir));
        tree.nodes.insert(
            "/srv/current".into(),
            node(NodeKind::Symlink("releases/2".into())),
        );
        tree.nodes
            .insert("/loop".into(), node(NodeKind::Symlink("/loop".into())));
        tree
    }

    #[test]
    fn resolves_relative_and_absolute_links_and_dots() {
        let tree = tree();
        assert_eq!(
            tree.resolve("/srv/current/x", true).unwrap(),
            "/srv/releases/2/x"
        );
        assert_eq!(tree.resolve("/srv/current", false).unwrap(), "/srv/current");
        assert_eq!(
            tree.resolve("/srv/current", true).unwrap(),
            "/srv/releases/2"
        );
        assert_eq!(
            tree.resolve("/../srv/./releases/../current/", true)
                .unwrap(),
            "/srv/releases/2"
        );
        assert!(tree.resolve("/loop", true).is_err());
        assert!(tree.resolve("relative", true).is_err());
        assert_eq!(tree.children("/srv"), vec!["/srv/current", "/srv/releases"]);
        assert_eq!(
            (name_of("/srv/x"), parent_of("/srv/x"), parent_of("/srv")),
            ("x", "/srv", "/")
        );
    }
}
