//! The file system behind a pane: this machine's disk, or SFTP on a host's session.

use super::listing::{self, sort_entries};
use super::location::Location;
use moorline_api::core::Core;
use moorline_api::sftp::{FileEntry, FileKind, RemoteFs};
use moorline_api::ssh::{ConnectOptions, SessionLease};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::Duration;

/// How long connecting a pane's host may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// One side's file operations. Cheap to clone; a remote side holds its session lease.
#[derive(Clone)]
pub enum PaneFs {
    Local,
    Remote {
        /// Keeps the session up while the pane shows the host.
        _session: SessionLease,
        fs: Arc<dyn RemoteFs>,
    },
}

impl PaneFs {
    /// Connects (reusing the host's session) and opens SFTP for a remote location.
    pub async fn open(core: &Core, location: Location) -> KResult<Self> {
        let Location::Remote(host) = location else {
            return Ok(PaneFs::Local);
        };
        let options = ConnectOptions {
            reuse: true,
            timeout: Some(CONNECT_TIMEOUT),
            initiator: None,
        };
        let session = core.sessions.connect(host, options).await?;
        let fs = core.fs.fs(session.id).await?;
        Ok(PaneFs::Remote {
            _session: session,
            fs,
        })
    }

    /// The folder the pane opens in: the home folder on either side.
    pub async fn home(&self) -> KResult<String> {
        match self {
            PaneFs::Local => dirs::home_dir()
                .or_else(|| std::env::current_dir().ok())
                .map(|home| home.to_string_lossy().into_owned())
                .ok_or_else(|| KError::NotFound("home folder".into())),
            PaneFs::Remote { fs, .. } => fs.home_dir().await,
        }
    }

    /// A typed path made absolute: `~` is the home folder, a relative path starts there
    /// (servers) or in the working folder (this machine).
    pub async fn resolve(&self, path: String) -> KResult<String> {
        let home_relative = match path.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => Some(rest.to_owned()),
            _ => None,
        };
        if let Some(rest) = home_relative {
            let home = self.home().await?;
            let rest = rest.trim_start_matches(['/', '\\']);
            return Ok(match self {
                PaneFs::Local => std::path::Path::new(&home)
                    .join(rest)
                    .to_string_lossy()
                    .into_owned(),
                PaneFs::Remote { .. } if rest.is_empty() => home,
                PaneFs::Remote { .. } => format!("{}/{rest}", home.trim_end_matches('/')),
            });
        }
        match self {
            PaneFs::Remote { fs, .. } if !path.starts_with('/') => fs.canonicalize(&path).await,
            PaneFs::Remote { .. } => Ok(path),
            PaneFs::Local => {
                blocking(move || {
                    std::path::absolute(&path)
                        .map(|path| path.to_string_lossy().into_owned())
                        .map_err(|e| io(&path, &e))
                })
                .await
            }
        }
    }

    /// The folder's entries, folders first.
    pub async fn list(&self, path: String) -> KResult<Vec<FileEntry>> {
        match self {
            PaneFs::Local => blocking(move || listing::list_local(&path)).await,
            PaneFs::Remote { fs, .. } => {
                let mut entries = fs.list(&path).await?;
                entries.retain(|entry| entry.name != "." && entry.name != "..");
                sort_entries(&mut entries);
                Ok(entries)
            }
        }
    }

    /// Where opening `entry` leads: its path for a folder, the resolved folder for a link to
    /// one, `None` for anything else.
    pub async fn folder_of(&self, entry: &FileEntry) -> KResult<Option<String>> {
        match entry.kind {
            FileKind::Dir => Ok(Some(entry.path.clone())),
            FileKind::File | FileKind::Other => Ok(None),
            FileKind::Symlink => {
                let path = entry.path.clone();
                let target = match self {
                    PaneFs::Local => blocking(move || listing::stat_local(&path)).await?,
                    PaneFs::Remote { fs, .. } => {
                        let real = fs.canonicalize(&path).await?;
                        fs.stat(&real).await?
                    }
                };
                Ok((target.kind == FileKind::Dir).then_some(target.path))
            }
        }
    }

    /// Creates the folder `path` (not its parents).
    pub async fn mkdir(&self, path: String) -> KResult<()> {
        match self {
            PaneFs::Local => {
                blocking(move || std::fs::create_dir(&path).map_err(|e| io(&path, &e))).await
            }
            PaneFs::Remote { fs, .. } => fs.mkdir(&path, false).await,
        }
    }

    /// Renames or moves `from` to `to`.
    pub async fn rename(&self, from: String, to: String) -> KResult<()> {
        match self {
            PaneFs::Local => {
                blocking(move || std::fs::rename(&from, &to).map_err(|e| io(&from, &e))).await
            }
            PaneFs::Remote { fs, .. } => fs.rename(&from, &to).await,
        }
    }

    /// Removes a file, a link (never what it points to) or a whole folder.
    pub async fn remove(&self, entry: FileEntry) -> KResult<()> {
        let recursive = entry.kind == FileKind::Dir;
        match self {
            PaneFs::Local => blocking(move || remove_local(&entry.path, recursive)).await,
            PaneFs::Remote { fs, .. } => fs.remove(&entry.path, recursive).await,
        }
    }
}

fn remove_local(path: &str, recursive: bool) -> KResult<()> {
    // `remove_dir_all` does not follow links inside the tree.
    let removed = if recursive {
        std::fs::remove_dir_all(path)
    } else {
        // Windows removes a link to a folder (symlink or junction) like a folder: the link
        // goes, its target stays.
        std::fs::remove_file(path).or_else(|error| match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_dir(path),
            _ => Err(error),
        })
    };
    removed.map_err(|e| io(path, &e))
}

fn io(path: &str, error: &std::io::Error) -> KError {
    KError::Io(format!("{path}: {error}"))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> KResult<T> + Send + 'static,
) -> KResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(KError::Internal(format!("blocking task failed: {error}"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fake_core;
    use moorline_testkit::fixtures::ids;

    #[tokio::test]
    async fn a_remote_pane_lists_the_fake_host_and_follows_links() {
        let core = fake_core();
        let fs = PaneFs::open(&core, Location::Remote(ids::WEB_1))
            .await
            .unwrap();
        assert_eq!(fs.home().await.unwrap(), "/home/deploy");
        let srv = fs.list("/srv".into()).await.unwrap();
        let names: Vec<&str> = srv.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["releases", "www", "current"]);
        let link = srv.iter().find(|e| e.name == "current").unwrap();
        assert_eq!(
            fs.folder_of(link).await.unwrap().as_deref(),
            Some("/srv/releases/2")
        );
        assert_eq!(fs.resolve("~".into()).await.unwrap(), "/home/deploy");
        assert_eq!(
            fs.resolve("~/app".into()).await.unwrap(),
            "/home/deploy/app"
        );
        assert_eq!(
            fs.resolve("/srv/../etc".into()).await.unwrap(),
            "/srv/../etc"
        );
        fs.mkdir("/tmp/p10".into()).await.unwrap();
        fs.rename("/tmp/p10".into(), "/tmp/p10-renamed".into())
            .await
            .unwrap();
        let tmp = fs.list("/tmp".into()).await.unwrap();
        let folder = tmp.into_iter().find(|e| e.name == "p10-renamed").unwrap();
        fs.remove(folder).await.unwrap();
        assert!(fs.list("/tmp".into()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_local_pane_works_on_this_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let fs = PaneFs::Local;
        let sub = Location::Local.join(&root, "sub");
        fs.mkdir(sub.clone()).await.unwrap();
        std::fs::write(Location::Local.join(&sub, "a.txt"), "a").unwrap();
        let listed = fs.list(root.clone()).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(fs.folder_of(&listed[0]).await.unwrap(), Some(sub.clone()));
        fs.remove(listed[0].clone()).await.unwrap();
        assert!(fs.list(root).await.unwrap().is_empty());
    }
}
