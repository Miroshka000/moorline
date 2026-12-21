//! An in-memory SFTP server that behaves like OpenSSH's sftp-server, so the `RemoteFs` and
//! `TransferEngine` conformance suites and the engine's behaviour run without docker.

mod handler;
mod requests;
mod tree;

pub use tree::{NodeKind, Tree};

use handler::MemoryHandler;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::io::{AsyncRead, AsyncWrite};

/// One server's files, shared by every connection to it.
#[derive(Clone)]
pub struct MemoryServer {
    tree: Arc<Mutex<Tree>>,
    openssh: bool,
    oversized_reads: Arc<AtomicBool>,
}

impl MemoryServer {
    /// A server that behaves like OpenSSH's sftp-server.
    pub fn new(user: &str) -> Self {
        Self {
            tree: Arc::new(Mutex::new(Tree::new(user))),
            openssh: true,
            oversized_reads: Arc::new(AtomicBool::new(false)),
        }
    }

    /// A bare draft-02 server: no extensions (no limits, no posix-rename), SYMLINK as drafted.
    pub fn plain(user: &str) -> Self {
        Self {
            openssh: false,
            ..Self::new(user)
        }
    }

    /// Serves SFTP on `stream` until it ends.
    pub async fn serve<S>(&self, stream: S)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let handler = MemoryHandler::new(
            Arc::clone(&self.tree),
            self.openssh,
            Arc::clone(&self.oversized_reads),
        );
        russh_sftp::server::run(stream, handler).await;
    }

    /// From now on every read is answered with more bytes than asked (the file's next bytes, or
    /// filler at its end), like a broken server.
    pub fn send_oversized_reads(&self) {
        self.oversized_reads.store(true, Ordering::SeqCst);
    }

    /// The tree's name for the raw bytes of a name that need not be UTF-8: listings send it
    /// back as exactly these bytes.
    pub fn name_from_bytes(bytes: &[u8]) -> String {
        handler::name_from_bytes(bytes)
    }

    pub fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The content of a file (links followed), `None` if it is not a file.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let tree = self.tree();
        let real = tree.resolve(path, true).ok()?;
        match &tree.nodes.get(&real)?.kind {
            NodeKind::File(data) => Some(data.clone()),
            _ => None,
        }
    }

    /// Writes a file, creating its folders.
    pub fn write(&self, path: &str, data: &[u8]) {
        let parent = path
            .rsplit_once('/')
            .map_or("/", |(p, _)| if p.is_empty() { "/" } else { p });
        self.mkdir_all(parent);
        self.tree().put(path, NodeKind::File(data.to_vec()), 0o644);
    }

    pub fn mkdir_all(&self, path: &str) {
        let mut tree = self.tree();
        let mut current = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            current = format!("{current}/{part}");
            if !tree.nodes.contains_key(&current) {
                tree.put(&current, NodeKind::Dir, 0o755);
            }
        }
    }

    pub fn symlink(&self, target: &str, link: &str) {
        self.tree()
            .put(link, NodeKind::Link(target.to_owned()), 0o777);
    }

    pub fn exists(&self, path: &str) -> bool {
        self.tree().nodes.contains_key(path)
    }

    /// Names in a folder.
    pub fn names(&self, dir: &str) -> Vec<String> {
        let tree = self.tree();
        tree.children(dir)
            .iter()
            .map(|path| tree::name_of(path).to_owned())
            .collect()
    }

    /// Makes listings of `dir` also show `name` (which may be `../x`, like a malicious server).
    pub fn forge_entry(&self, dir: &str, name: &str) {
        self.tree()
            .forged
            .entry(dir.to_owned())
            .or_default()
            .push(name.to_owned());
    }

    pub fn set_mtime(&self, path: &str, mtime: u32) {
        if let Some(node) = self.tree().nodes.get_mut(path) {
            node.mtime = mtime;
        }
    }
}
