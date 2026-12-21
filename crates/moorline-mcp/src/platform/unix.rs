//! Unix: the current uid, private directories (0700) and owner-only files (0600).

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Mode of a file only its owner may read and write.
pub(crate) const OWNER_ONLY_FILE_MODE: u32 = 0o600;
const PRIVATE_DIR_MODE: u32 = 0o700;

/// The real uid of this process.
pub(crate) fn current_uid() -> u32 {
    nix::unistd::getuid().as_raw()
}

/// Creates `dir` (with missing parents) as a private directory: it must belong to this user,
/// and group and others lose any access they had.
pub(crate) fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR_MODE)
        .create(dir)?;
    let meta = fs::metadata(dir)?;
    if meta.uid() != current_uid() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} belongs to another user", dir.display()),
        ));
    }
    if meta.mode() & 0o077 != 0 {
        fs::set_permissions(dir, Permissions::from_mode(PRIVATE_DIR_MODE))?;
    }
    Ok(())
}

/// Creates `path` for writing, readable only by its owner. Fails if it exists.
pub(crate) fn create_owner_only_file(path: &Path) -> io::Result<fs::File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(OWNER_ONLY_FILE_MODE)
        .open(path)
}

/// Takes group and others' access away from an existing file of this user.
pub(crate) fn restrict_to_owner(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, Permissions::from_mode(OWNER_ONLY_FILE_MODE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_dirs_lose_group_and_other_access() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("a/b");
        ensure_private_dir(&dir).unwrap();
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        fs::set_permissions(&dir, Permissions::from_mode(0o755)).unwrap();
        ensure_private_dir(&dir).unwrap();
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
    }

    #[test]
    fn owner_only_files_are_0600_and_never_reused() {
        let base = tempfile::tempdir().unwrap();
        let path = base.path().join("secret");
        drop(create_owner_only_file(&path).unwrap());
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert!(create_owner_only_file(&path).is_err());
    }
}
