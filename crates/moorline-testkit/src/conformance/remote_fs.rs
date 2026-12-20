//! `remote_fs`: works in a fresh folder under `scratch` and removes it at the end. Rules:
//! missing paths are `NotFound` (stat, list, read, remove, canonicalize, mkdir under a missing
//! parent); `stat` does not follow a final symlink; `list` gives absolute `path`s and never `.`
//! or `..`; reading past the end gives fewer bytes, not an error; `write_file` leaves no temp
//! file and checks `expect_sha256` (`Conflict` on a mismatch or a missing file, file unchanged);
//! recursive `remove` deletes a link inside the tree, never what it points to.

use super::remote_fs_changes::{hashes, links_and_moves, removal};
use super::{ok, unique};
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::sftp::{FileKind, RemoteFs};

pub(super) const SUITE: &str = "remote_fs";

/// Runs the `remote_fs` suite in a new folder inside `scratch` (an existing, writable,
/// absolute directory).
pub async fn remote_fs(fs: &dyn RemoteFs, scratch: &str) {
    let home = ok(fs.home_dir().await, "remote_fs: home_dir");
    assert!(
        home.starts_with('/'),
        "{SUITE}: home_dir is absolute: {home}"
    );
    let root = format!(
        "{}/{}",
        scratch.trim_end_matches('/'),
        unique("moorline-conformance")
    );
    folders(fs, &root).await;
    write_and_read(fs, &root).await;
    listing(fs, &root).await;
    missing_paths(fs, &root).await;
    hashes(fs, &root).await;
    links_and_moves(fs, &root).await;
    removal(fs, &root).await;
    ok(fs.remove(&root, true).await, "remote_fs: clean up");
}

pub(super) async fn read_all(fs: &dyn RemoteFs, path: &str) -> Bytes {
    ok(
        fs.read_range(path, 0, 1 << 20).await,
        &format!("remote_fs: read {path}"),
    )
}

async fn folders(fs: &dyn RemoteFs, root: &str) {
    ok(fs.mkdir(root, false).await, "remote_fs: mkdir");
    let again = fs.mkdir(root, false).await;
    assert!(again.is_err(), "{SUITE}: mkdir of an existing folder fails");
    ok(
        fs.mkdir(root, true).await,
        "remote_fs: recursive mkdir of an existing folder",
    );
    ok(
        fs.mkdir(&format!("{root}/a/b/c"), true).await,
        "remote_fs: recursive mkdir",
    );
    let orphan = fs.mkdir(&format!("{root}/x/y"), false).await;
    expect_err!(
        orphan,
        KError::NotFound(_),
        "{SUITE}: mkdir under a missing parent"
    );
    let entry = ok(
        fs.stat(&format!("{root}/a/b")).await,
        "remote_fs: stat a folder",
    );
    assert_eq!(entry.kind, FileKind::Dir, "{SUITE}: stat of a folder");
}

async fn write_and_read(fs: &dyn RemoteFs, root: &str) {
    let path = format!("{root}/f.txt");
    let data = Bytes::from_static(b"hello\n");
    ok(
        fs.write_file(&path, data, Some(0o640), None).await,
        "remote_fs: write_file",
    );
    let entry = ok(fs.stat(&path).await, "remote_fs: stat");
    assert_eq!(
        (entry.kind, entry.size),
        (FileKind::File, 6),
        "{SUITE}: stat of a new file"
    );
    let mode = entry.mode.map(|m| m & 0o777);
    assert_eq!(mode, Some(0o640), "{SUITE}: the mode of a new file");
    assert_eq!(
        read_all(fs, &path).await.as_ref(),
        b"hello\n",
        "{SUITE}: read"
    );
    let range = ok(fs.read_range(&path, 2, 2).await, "remote_fs: read a range");
    assert_eq!(range.as_ref(), b"ll", "{SUITE}: read a range");
    let past = ok(
        fs.read_range(&path, 100, 10).await,
        "remote_fs: read past the end",
    );
    assert!(
        past.is_empty(),
        "{SUITE}: reading past the end gives nothing"
    );
}

async fn listing(fs: &dyn RemoteFs, root: &str) {
    let entries = ok(fs.list(root).await, "remote_fs: list");
    let mut names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["a", "f.txt"],
        "{SUITE}: list has no `.`, `..` or temp files"
    );
    for entry in &entries {
        let expected = format!("{root}/{}", entry.name);
        assert_eq!(entry.path, expected, "{SUITE}: list gives absolute paths");
    }
    let canonical = ok(
        fs.canonicalize(&format!("{root}/a/../f.txt")).await,
        "remote_fs: canonicalize",
    );
    let real_root = ok(fs.canonicalize(root).await, "remote_fs: canonicalize");
    let expected = format!("{real_root}/f.txt");
    assert_eq!(canonical, expected, "{SUITE}: canonicalize resolves `..`");
}

async fn missing_paths(fs: &dyn RemoteFs, root: &str) {
    let missing = format!("{root}/missing");
    let canonical = fs.canonicalize(&missing).await;
    expect_err!(
        canonical,
        KError::NotFound(_),
        "{SUITE}: canonicalize a missing path"
    );
    expect_err!(
        fs.stat(&missing).await,
        KError::NotFound(_),
        "{SUITE}: stat a missing path"
    );
    expect_err!(
        fs.list(&missing).await,
        KError::NotFound(_),
        "{SUITE}: list a missing path"
    );
    let read = fs.read_range(&missing, 0, 1).await;
    expect_err!(read, KError::NotFound(_), "{SUITE}: read a missing path");
}
