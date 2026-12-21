//! Files only this user may read (0600 / user-only DACL), never seen half written: the content
//! goes into a new private file next to the target, which is then linked or renamed into place.

use crate::platform::create_owner_only_file;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Publishes `contents` at `path` unless a file is already there (`AlreadyExists`).
pub(crate) fn create_new(path: &Path, contents: &[u8]) -> io::Result<()> {
    let staged = stage(path, contents)?;
    // A hard link never replaces an existing file: of two processes starting at once exactly one
    // publishes, and nobody reads a file that is still being written.
    let linked = fs::hard_link(&staged, path);
    remove_staged(&staged);
    match linked {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
            tracing::debug!(error = %e, "no hard links here: writing the file in place");
            let mut file = create_owner_only_file(path)?;
            file.write_all(contents)?;
            file.sync_all()
        }
        other => other,
    }
}

/// Puts `contents` at `path` in one step, replacing what was there.
pub(crate) fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    let staged = stage(path, contents)?;
    let renamed = fs::rename(&staged, path);
    if renamed.is_err() {
        remove_staged(&staged);
    }
    renamed
}

/// Writes `contents` into a new private file next to `path` and returns its path.
fn stage(path: &Path, contents: &[u8]) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut suffix = [0u8; 8];
    rand::fill(&mut suffix[..]);
    let staged = path.with_file_name(format!("{name}.{}.tmp", hex::encode(suffix)));
    let mut file = create_owner_only_file(&staged)?;
    let written = file.write_all(contents).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        remove_staged(&staged);
        return Err(e);
    }
    Ok(staged)
}

fn remove_staged(staged: &Path) {
    if let Err(e) = fs::remove_file(staged) {
        tracing::warn!(path = %staged.display(), error = %e, "could not remove a staged file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_new_never_replaces_and_leaves_no_staged_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.token");
        create_new(&path, b"first").unwrap();
        let second = create_new(&path, b"second").unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"first");
        replace(&path, b"third").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"third");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["agent.token"]);
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_0600() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.token");
        create_new(&path, b"t").unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        replace(&path, b"u").unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    }
}
