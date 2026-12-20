use super::tree::{NodeKind, Tree};
use crate::fixtures::{FixtureFile, FixtureFileKind, demo_files};
use crate::sync::locked;
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The file systems of every fake server, one tree per host, shared by all its sessions, the
/// fake `RemoteFs` and the fake `TransferEngine`.
#[derive(Debug, Clone, Default)]
pub struct FakeFsWorld(Arc<Mutex<HashMap<HostId, Tree>>>);

impl FakeFsWorld {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the tree of `host` with `files`.
    pub fn seed(&self, host: HostId, files: &[FixtureFile]) {
        let mut tree = Tree::new();
        for file in files {
            let kind = match &file.kind {
                FixtureFileKind::Dir => NodeKind::Dir,
                FixtureFileKind::File(data) => NodeKind::File(Bytes::from(data.clone())),
                FixtureFileKind::Symlink(target) => NodeKind::Symlink(target.clone()),
            };
            tree.put(file.path.clone(), kind, file.mode, &file.owner);
        }
        locked(&self.0).insert(host, tree);
    }

    /// [`demo_files`] on every host.
    pub fn seed_demo(&self, hosts: &[Host]) {
        for host in hosts {
            self.seed(host.id, &demo_files(host));
        }
    }

    /// Gives `host` a minimal tree (`/`, `/tmp`, its home) unless it has one.
    pub fn ensure_host(&self, host: &Host) {
        let mut trees = locked(&self.0);
        trees.entry(host.id).or_insert_with(|| {
            let mut tree = Tree::new();
            tree.put("/tmp".into(), NodeKind::Dir, 0o1777, "root");
            tree.put("/home".into(), NodeKind::Dir, 0o755, "root");
            let home = format!("/home/{}", host.username);
            tree.put(home, NodeKind::Dir, 0o750, &host.username);
            tree
        });
    }

    /// Runs `f` on the tree of `host` (an empty one if the host has none yet).
    pub(crate) fn with_tree<T>(
        &self,
        host: HostId,
        f: impl FnOnce(&mut Tree) -> KResult<T>,
    ) -> KResult<T> {
        let mut trees = locked(&self.0);
        f(trees.entry(host).or_insert_with(Tree::new))
    }

    /// Test helper: the content of a file, following symlinks.
    pub fn read_file(&self, host: HostId, path: &str) -> Option<Bytes> {
        self.with_tree(host, |tree| tree.read(path)).ok()
    }

    /// Test helper: writes a file, creating its parent folders.
    pub fn write_file(&self, host: HostId, path: &str, data: impl Into<Bytes>) -> KResult<()> {
        let data = data.into();
        self.with_tree(host, |tree| {
            let parent = path
                .rsplit_once('/')
                .map_or("/", |(p, _)| if p.is_empty() { "/" } else { p });
            tree.mkdir(parent, true, "root")?;
            tree.write(path, data, None, None, "root")
        })
    }
}
