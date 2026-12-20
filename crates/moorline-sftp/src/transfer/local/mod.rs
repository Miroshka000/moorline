//! This machine's files for the engine. Everything here blocks: run it through [`blocking`].

use super::side::{Child, Kind, Meta};

mod positioned;

use moorline_api::{KError, KResult};
pub(crate) use positioned::*;
use std::fs::{FileTimes, OpenOptions};
use std::io;
use std::path::{Component, Path};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A name that stays one plain component on this machine too: on Windows a `\`, a drive
/// (`C:x`) or an NTFS stream (`name:stream`) in a server's name would write elsewhere.
pub(crate) fn is_plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    let single = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    single && !(cfg!(windows) && name.contains(':'))
}

/// Runs blocking file work on tokio's blocking pool.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> KResult<T> + Send + 'static,
) -> KResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| KError::Internal(format!("a file task stopped: {error}")))?
}

pub(crate) fn io_error(path: &str, error: io::Error) -> KError {
    if error.kind() == io::ErrorKind::NotFound {
        KError::NotFound(format!("no such file: {path}"))
    } else {
        KError::Io(format!("{path}: {error}"))
    }
}

fn seconds(time: io::Result<SystemTime>) -> Option<u32> {
    let since = time.ok()?.duration_since(UNIX_EPOCH).ok()?;
    u32::try_from(since.as_secs()).ok()
}

#[cfg(unix)]
fn mode_of(meta: &std::fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & crate::channel::PERMISSION_MASK)
}

#[cfg(not(unix))]
fn mode_of(_meta: &std::fs::Metadata) -> Option<u32> {
    None
}

fn meta_of(meta: &std::fs::Metadata) -> Meta {
    let kind = if meta.file_type().is_symlink() {
        Kind::Symlink
    } else if meta.is_dir() {
        Kind::Dir
    } else if meta.is_file() {
        Kind::File
    } else {
        Kind::Other
    };
    Meta {
        kind,
        size: meta.len(),
        mode: mode_of(meta),
        mtime: seconds(meta.modified()),
        atime: seconds(meta.accessed()),
    }
}

/// What is at `path` (`None` if nothing); `follow` decides about a final symlink.
pub(crate) fn meta(path: &str, follow: bool) -> KResult<Option<Meta>> {
    let found = if follow {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    match found {
        Ok(meta) => Ok(Some(meta_of(&meta))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

/// The entries of `dir`, links not followed, by name.
pub(crate) fn children(dir: &str) -> KResult<Vec<Child>> {
    let mut children = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| io_error(dir, e))? {
        let entry = entry.map_err(|e| io_error(dir, e))?;
        let meta = std::fs::symlink_metadata(entry.path()).map_err(|e| io_error(dir, e))?;
        let (name, exact) = match entry.file_name().into_string() {
            Ok(name) => (name, true),
            Err(raw) => (raw.to_string_lossy().into_owned(), false),
        };
        children.push(Child {
            name,
            exact,
            meta: meta_of(&meta),
        });
    }
    children.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(children)
}

pub(crate) fn read_link(path: &str) -> KResult<String> {
    let target = std::fs::read_link(path).map_err(|e| io_error(path, e))?;
    Ok(target.to_string_lossy().into_owned())
}

pub(crate) fn make_dirs(path: &str) -> KResult<()> {
    std::fs::create_dir_all(path).map_err(|e| io_error(path, e))
}

pub(crate) fn remove_file(path: &str) -> KResult<()> {
    std::fs::remove_file(path).map_err(|e| io_error(path, e))
}

/// Moves `from` over `to`, replacing a file there (also on Windows).
pub(crate) fn rename_over(from: &str, to: &str) -> KResult<()> {
    std::fs::rename(from, to).map_err(|e| io_error(to, e))
}

pub(crate) fn truncate(path: &str, len: u64) -> KResult<()> {
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| io_error(path, e))?;
    file.set_len(len).map_err(|e| io_error(path, e))
}

/// Times first (they need the file writable), then the mode; the mode only exists on Unix.
pub(crate) fn set_meta(path: &str, mode: Option<u32>, times: Option<(u32, u32)>) -> KResult<()> {
    if let Some((atime, mtime)) = times {
        let at = |secs: u32| UNIX_EPOCH + Duration::from_secs(u64::from(secs));
        let file = OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| io_error(path, e))?;
        let times = FileTimes::new()
            .set_accessed(at(atime))
            .set_modified(at(mtime));
        file.set_times(times).map_err(|e| io_error(path, e))?;
    }
    set_mode(path, mode)
}

#[cfg(unix)]
fn set_mode(path: &str, mode: Option<u32>) -> KResult<()> {
    use std::os::unix::fs::PermissionsExt;
    let Some(mode) = mode else {
        return Ok(());
    };
    let permissions = std::fs::Permissions::from_mode(mode & crate::channel::PERMISSION_MASK);
    std::fs::set_permissions(path, permissions).map_err(|e| io_error(path, e))
}

#[cfg(not(unix))]
fn set_mode(_path: &str, _mode: Option<u32>) -> KResult<()> {
    Ok(())
}

/// The path of `name` inside `dir` on this machine.
pub(crate) fn join(dir: &str, name: &str) -> String {
    Path::new(dir).join(name).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_names_must_stay_one_local_component() {
        assert!(is_plain_name("report.pdf") && is_plain_name(".env"));
        for odd in ["..", ".", "", "/etc/passwd", "a/b"] {
            assert!(!is_plain_name(odd), "{odd:?}");
        }
        if cfg!(windows) {
            for odd in ["..\\x", "C:x", "file:stream", "C:\\x"] {
                assert!(!is_plain_name(odd), "{odd:?}");
            }
        }
    }

    #[test]
    fn positioned_io_and_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = join(&dir.path().to_string_lossy(), "f.bin");
        let file = open_write(&path, true).unwrap();
        write_at(&file, 3, b"def").unwrap();
        write_at(&file, 0, b"abc").unwrap();
        drop(file);
        let file = open_read(&path).unwrap();
        assert_eq!(read_at(&file, 2, 10).unwrap(), b"cdef");
        let meta = meta(&path, false).unwrap().unwrap();
        assert_eq!((meta.kind, meta.size), (Kind::File, 6));
        set_meta(&path, Some(0o600), Some((1_000_000, 2_000_000))).unwrap();
        assert_eq!(
            super::meta(&path, true).unwrap().unwrap().mtime,
            Some(2_000_000)
        );
        truncate(&path, 2).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"ab");
        let root = dir.path().to_string_lossy().into_owned();
        assert!(
            super::meta(&join(&root, "missing"), true)
                .unwrap()
                .is_none()
        );
        let names: Vec<_> = children(&root)
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["f.bin"]);
    }
}
