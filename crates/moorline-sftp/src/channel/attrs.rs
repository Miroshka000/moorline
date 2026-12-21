//! SFTP attributes as `moorline_api` file entries.

use chrono::{DateTime, Utc};
use moorline_api::sftp::{FileEntry, FileKind};
use russh_sftp::protocol::FileAttributes;

/// File type bits of a Unix mode.
const TYPE_MASK: u32 = 0o170_000;
const TYPE_DIR: u32 = 0o040_000;
const TYPE_FILE: u32 = 0o100_000;
const TYPE_SYMLINK: u32 = 0o120_000;
/// Permission bits, including setuid, setgid and sticky.
pub(crate) const PERMISSION_MASK: u32 = 0o7777;

pub(crate) fn kind_of(attrs: &FileAttributes) -> FileKind {
    match attrs.permissions.map(|mode| mode & TYPE_MASK) {
        Some(TYPE_DIR) => FileKind::Dir,
        Some(TYPE_FILE) => FileKind::File,
        Some(TYPE_SYMLINK) => FileKind::Symlink,
        _ => FileKind::Other,
    }
}

/// Permission bits without the file type.
pub(crate) fn mode_of(attrs: &FileAttributes) -> Option<u32> {
    attrs.permissions.map(|mode| mode & PERMISSION_MASK)
}

pub(crate) fn modified_of(attrs: &FileAttributes) -> Option<DateTime<Utc>> {
    attrs
        .mtime
        .and_then(|secs| DateTime::from_timestamp(i64::from(secs), 0))
}

/// A [`FileEntry`] for `path` (named `name`); `longname` is the `ls -l` line of a listing,
/// where owner and group names come from.
pub(crate) fn file_entry(
    name: &str,
    path: String,
    attrs: &FileAttributes,
    longname: Option<&str>,
    symlink_target: Option<String>,
) -> FileEntry {
    let (owner, group) = longname.map(owner_and_group).unwrap_or_default();
    FileEntry {
        name: name.to_owned(),
        path,
        kind: kind_of(attrs),
        size: attrs.size.unwrap_or(0),
        mode: mode_of(attrs),
        uid: attrs.uid,
        gid: attrs.gid,
        owner,
        group,
        modified: modified_of(attrs),
        symlink_target,
    }
}

/// Owner and group from an `ls -l` style line (`-rw-r--r--  1 tester  tester  6 Dec 20 f`).
fn owner_and_group(longname: &str) -> (Option<String>, Option<String>) {
    let mut fields = longname.split_whitespace();
    let looks_like_ls = fields.next().is_some_and(|mode| {
        mode.len() >= 10 && mode.starts_with(['-', 'd', 'l', 'c', 'b', 'p', 's'])
    });
    if !looks_like_ls {
        return (None, None);
    }
    let _links = fields.next();
    let owner = fields.next().map(str::to_owned);
    let group = fields.next().map(str::to_owned);
    (owner, group)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(mode: u32) -> FileAttributes {
        FileAttributes {
            size: Some(6),
            uid: Some(1000),
            gid: Some(1000),
            permissions: Some(mode),
            mtime: Some(1_797_760_800),
            ..FileAttributes::default()
        }
    }

    #[test]
    fn modes_kinds_and_times() {
        let file = attrs(0o100_640);
        assert_eq!(kind_of(&file), FileKind::File);
        assert_eq!(mode_of(&file), Some(0o640));
        assert_eq!(kind_of(&attrs(0o040_755)), FileKind::Dir);
        assert_eq!(kind_of(&attrs(0o120_777)), FileKind::Symlink);
        assert_eq!(kind_of(&attrs(0o010_644)), FileKind::Other);
        assert_eq!(kind_of(&FileAttributes::default()), FileKind::Other);
        assert_eq!(mode_of(&attrs(0o104_755)), Some(0o4755));
        let modified = modified_of(&file).unwrap();
        assert_eq!(modified.timestamp(), 1_797_760_800);
    }

    #[test]
    fn owner_and_group_come_from_the_long_name() {
        let line = "-rw-r--r--    1 tester   staff           6 Dec 20 21:11 f.txt";
        let entry = file_entry(
            "f.txt",
            "/x/f.txt".into(),
            &attrs(0o100_644),
            Some(line),
            None,
        );
        assert_eq!(entry.owner.as_deref(), Some("tester"));
        assert_eq!(entry.group.as_deref(), Some("staff"));
        assert_eq!(entry.size, 6);
        assert_eq!(owner_and_group("f.txt"), (None, None));
    }
}
