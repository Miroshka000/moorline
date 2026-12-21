//! The file system of an in-memory test server: absolute paths → nodes, symlinks resolved the
//! way a kernel does.

use russh_sftp::protocol::{FileAttributes, StatusCode};
use std::collections::{BTreeMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LINK_HOPS: usize = 40;
const UMASK: u32 = 0o022;
const TYPE_DIR: u32 = 0o040_000;
const TYPE_FILE: u32 = 0o100_000;
const TYPE_LINK: u32 = 0o120_000;

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Dir,
    File(Vec<u8>),
    Link(String),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub kind: NodeKind,
    pub mode: u32,
    pub atime: u32,
    pub mtime: u32,
}

pub type Fs<T> = Result<T, StatusCode>;

pub fn now() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as u32)
}

#[derive(Debug, Clone)]
pub struct Tree {
    pub nodes: BTreeMap<String, Node>,
    pub home: String,
    /// Names a listing of a folder also shows, like a malicious server would (`../x`).
    pub forged: BTreeMap<String, Vec<String>>,
}

fn components(path: &str) -> impl Iterator<Item = String> + '_ {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .map(str::to_owned)
}

fn join(parts: &[String]) -> String {
    format!("/{}", parts.join("/"))
}

pub fn parent_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) | None => "/",
        Some((parent, _)) => parent,
    }
}

pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

impl Tree {
    /// `/`, `/tmp` and the user's home.
    pub fn new(user: &str) -> Self {
        let home = format!("/home/{user}");
        let mut tree = Self {
            nodes: BTreeMap::new(),
            home: home.clone(),
            forged: BTreeMap::new(),
        };
        for (path, mode) in [
            ("/", 0o755),
            ("/tmp", 0o1777),
            ("/home", 0o755),
            (home.as_str(), 0o750),
        ] {
            tree.put(path, NodeKind::Dir, mode);
        }
        tree
    }

    pub fn put(&mut self, path: &str, kind: NodeKind, mode: u32) {
        let time = now();
        let node = Node {
            kind,
            mode,
            atime: time,
            mtime: time,
        };
        self.nodes.insert(path.to_owned(), node);
    }

    /// The real path of `path` (relative paths start at home); the last component is followed
    /// only with `follow_last`. The path does not have to exist; its parents do.
    pub fn resolve(&self, path: &str, follow_last: bool) -> Fs<String> {
        let start = if path.starts_with('/') {
            "/"
        } else {
            self.home.as_str()
        };
        let mut resolved: Vec<String> = components(start).collect();
        let mut queue: VecDeque<String> = components(path).collect();
        let mut hops = 0;
        while let Some(part) = queue.pop_front() {
            if part == ".." {
                resolved.pop();
                continue;
            }
            let parent = join(&resolved);
            match self.nodes.get(&parent).map(|n| &n.kind) {
                Some(NodeKind::Dir) => {}
                _ => return Err(StatusCode::NoSuchFile),
            }
            resolved.push(part);
            let Some(Node {
                kind: NodeKind::Link(target),
                ..
            }) = self.nodes.get(&join(&resolved))
            else {
                continue;
            };
            if queue.is_empty() && !follow_last {
                break;
            }
            hops += 1;
            if hops > MAX_LINK_HOPS {
                return Err(StatusCode::Failure);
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

    pub fn get(&self, real: &str) -> Fs<&Node> {
        self.nodes.get(real).ok_or(StatusCode::NoSuchFile)
    }

    pub fn get_mut(&mut self, real: &str) -> Fs<&mut Node> {
        self.nodes.get_mut(real).ok_or(StatusCode::NoSuchFile)
    }

    /// Real paths of the direct children of the folder `dir`.
    pub fn children(&self, dir: &str) -> Vec<String> {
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

    pub fn attrs(&self, real: &str) -> Fs<FileAttributes> {
        let node = self.get(real)?;
        let (kind, size) = match &node.kind {
            NodeKind::Dir => (TYPE_DIR, 4096),
            NodeKind::File(data) => (TYPE_FILE, data.len() as u64),
            NodeKind::Link(target) => (TYPE_LINK, target.len() as u64),
        };
        Ok(FileAttributes {
            size: Some(size),
            uid: Some(1000),
            gid: Some(1000),
            permissions: Some(kind | node.mode),
            atime: Some(node.atime),
            mtime: Some(node.mtime),
            ..FileAttributes::default()
        })
    }

    /// An `ls -l` line like OpenSSH's.
    pub fn longname(&self, real: &str) -> Fs<String> {
        let node = self.get(real)?;
        let (kind, size) = match &node.kind {
            NodeKind::Dir => ('d', 4096),
            NodeKind::File(data) => ('-', data.len()),
            NodeKind::Link(target) => ('l', target.len()),
        };
        let bits = ["---", "--x", "-w-", "-wx", "r--", "r-x", "rw-", "rwx"];
        let mode = |shift: u32| bits[((node.mode >> shift) & 7) as usize];
        Ok(format!(
            "{kind}{}{}{}    1 tester   tester   {size:>8} Jan  1 00:00 {}",
            mode(6),
            mode(3),
            mode(0),
            name_of(real)
        ))
    }

    /// A new, empty file with `mode` minus the umask; the parent must be a folder.
    pub fn create(&mut self, real: &str, mode: Option<u32>) -> Fs<()> {
        self.require_dir(parent_of(real))?;
        let mode = mode.map_or(0o666, |m| m & 0o7777) & !UMASK;
        self.put(real, NodeKind::File(Vec::new()), mode);
        Ok(())
    }

    pub fn require_dir(&self, real: &str) -> Fs<()> {
        match self.get(real)?.kind {
            NodeKind::Dir => Ok(()),
            _ => Err(StatusCode::NoSuchFile),
        }
    }

    pub fn file_mut(&mut self, real: &str) -> Fs<&mut Vec<u8>> {
        let node = self.get_mut(real)?;
        node.mtime = now();
        match &mut node.kind {
            NodeKind::File(data) => Ok(data),
            _ => Err(StatusCode::Failure),
        }
    }

    /// Moves `from` (and what is under it) to `to`.
    pub fn move_tree(&mut self, from: &str, to: &str) {
        let prefix = format!("{from}/");
        let moving: Vec<String> = self
            .nodes
            .keys()
            .filter(|key| *key == from || key.starts_with(&prefix))
            .cloned()
            .collect();
        for old in moving {
            if let Some(node) = self.nodes.remove(&old) {
                self.nodes
                    .insert(format!("{to}{}", &old[from.len()..]), node);
            }
        }
    }

    pub fn set_attrs(&mut self, real: &str, attrs: &FileAttributes) -> Fs<()> {
        let node = self.get_mut(real)?;
        if let Some(size) = attrs.size {
            match &mut node.kind {
                NodeKind::File(data) => data.resize(size as usize, 0),
                _ => return Err(StatusCode::Failure),
            }
        }
        if let Some(mode) = attrs.permissions {
            node.mode = mode & 0o7777;
        }
        if let Some(mtime) = attrs.mtime {
            node.mtime = mtime;
        }
        if let Some(atime) = attrs.atime {
            node.atime = atime;
        }
        Ok(())
    }
}
