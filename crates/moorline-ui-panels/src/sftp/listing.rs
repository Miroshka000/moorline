//! Folder listings: reading this machine's folders and the order every pane shows.

use chrono::{DateTime, Utc};
use moorline_api::sftp::{FileEntry, FileKind};
use moorline_api::{KError, KResult};
use std::cmp::Ordering;
use std::fs::Metadata;
use std::path::Path;

/// Folders first, then names without regard to case; `.` and `..` never appear.
pub fn sort_entries(entries: &mut [FileEntry]) {
    entries.sort_by(|a, b| match (is_dir(a), is_dir(b)) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => a
            .name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name)),
    });
}

/// A folder, or a link the pane treats like one (its target is resolved on open).
pub fn is_dir(entry: &FileEntry) -> bool {
    entry.kind == FileKind::Dir
}

/// Hidden in the Unix sense: the name starts with a dot.
pub fn is_hidden(entry: &FileEntry) -> bool {
    entry.name.starts_with('.')
}

/// Lists a folder on this machine. Blocking: run it on a blocking thread.
pub fn list_local(dir: &str) -> KResult<Vec<FileEntry>> {
    let read = std::fs::read_dir(dir).map_err(|e| io_error(dir, &e))?;
    let mut entries = Vec::new();
    for item in read {
        let item = item.map_err(|e| io_error(dir, &e))?;
        let path = item.path();
        let name = item.file_name().to_string_lossy().into_owned();
        // Entries that vanish or deny access while listing are left out, like `ls` does.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        entries.push(local_entry(name, &path, &meta));
    }
    sort_entries(&mut entries);
    Ok(entries)
}

/// What is at `path` on this machine, following links. Blocking.
pub fn stat_local(path: &str) -> KResult<FileEntry> {
    let meta = std::fs::metadata(path).map_err(|e| io_error(path, &e))?;
    let path = Path::new(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    Ok(local_entry(name, path, &meta))
}

fn local_entry(name: String, path: &Path, meta: &Metadata) -> FileEntry {
    let file_type = meta.file_type();
    let (kind, symlink_target) = if file_type.is_symlink() {
        let target = std::fs::read_link(path)
            .ok()
            .map(|t| t.to_string_lossy().into_owned());
        (FileKind::Symlink, target)
    } else if file_type.is_dir() {
        (FileKind::Dir, None)
    } else if file_type.is_file() {
        (FileKind::File, None)
    } else {
        (FileKind::Other, None)
    };
    FileEntry {
        name,
        path: path.to_string_lossy().into_owned(),
        size: if kind == FileKind::File {
            meta.len()
        } else {
            0
        },
        kind,
        mode: unix_mode(meta),
        uid: None,
        gid: None,
        owner: None,
        group: None,
        modified: meta.modified().ok().map(DateTime::<Utc>::from),
        symlink_target,
    }
}

#[cfg(unix)]
fn unix_mode(meta: &Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn unix_mode(_: &Metadata) -> Option<u32> {
    None
}

fn io_error(path: &str, error: &std::io::Error) -> KError {
    if error.kind() == std::io::ErrorKind::NotFound {
        KError::NotFound(path.to_owned())
    } else {
        KError::Io(format!("{path}: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: FileKind) -> FileEntry {
        FileEntry {
            name: name.into(),
            path: format!("/x/{name}"),
            kind,
            size: 0,
            mode: None,
            uid: None,
            gid: None,
            owner: None,
            group: None,
            modified: None,
            symlink_target: None,
        }
    }

    #[test]
    fn folders_come_first_then_names_ignoring_case() {
        let mut entries = vec![
            entry("b.txt", FileKind::File),
            entry("Zeta", FileKind::Dir),
            entry("A.txt", FileKind::File),
            entry("alpha", FileKind::Dir),
            entry("link", FileKind::Symlink),
        ];
        sort_entries(&mut entries);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Zeta", "A.txt", "b.txt", "link"]);
    }

    #[test]
    fn lists_a_local_folder_with_sizes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "hello").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let listing = list_local(&dir.path().to_string_lossy()).unwrap();
        assert_eq!(listing.len(), 2);
        assert_eq!(
            (listing[0].name.as_str(), &listing[0].kind),
            ("sub", &FileKind::Dir)
        );
        assert_eq!(listing[1].size, 5);
        assert!(listing[1].modified.is_some());
        let file = stat_local(&listing[1].path).unwrap();
        assert_eq!(file.name, "notes.txt");
    }

    #[test]
    fn a_missing_folder_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("gone");
        assert!(matches!(
            list_local(&missing.to_string_lossy()),
            Err(KError::NotFound(_))
        ));
    }
}
