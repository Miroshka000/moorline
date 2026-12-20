//! The `remote_fs` checks that change things: optimistic writes, links, moves, modes, removal.

use super::ok;
use super::remote_fs::{SUITE, read_all};
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::sftp::{FileKind, RemoteFs};
use sha2::{Digest, Sha256};

fn sha256(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub(super) async fn hashes(fs: &dyn RemoteFs, root: &str) {
    let path = format!("{root}/f.txt");
    let fresh = Some(sha256(b"hello\n"));
    let replaced = fs
        .write_file(&path, Bytes::from_static(b"second\n"), None, fresh)
        .await;
    ok(
        replaced,
        "remote_fs: write_file with the right expect_sha256",
    );
    let stale = Some(sha256(b"hello\n"));
    let conflict = fs
        .write_file(&path, Bytes::from_static(b"third\n"), None, stale.clone())
        .await;
    expect_err!(
        conflict,
        KError::Conflict(_),
        "{SUITE}: write_file with a stale expect_sha256"
    );
    let kept = read_all(fs, &path).await;
    assert_eq!(
        kept.as_ref(),
        b"second\n",
        "{SUITE}: a conflict changes nothing"
    );
    let gone = fs
        .write_file(&format!("{root}/new.txt"), Bytes::new(), None, stale)
        .await;
    expect_err!(
        gone,
        KError::Conflict(_),
        "{SUITE}: expect_sha256 on a missing file"
    );
}

pub(super) async fn links_and_moves(fs: &dyn RemoteFs, root: &str) {
    let target = format!("{root}/f.txt");
    let link = format!("{root}/link");
    ok(fs.symlink(&target, &link).await, "remote_fs: symlink");
    let entry = ok(fs.stat(&link).await, "remote_fs: stat a link");
    assert_eq!(
        entry.kind,
        FileKind::Symlink,
        "{SUITE}: stat does not follow a final symlink"
    );
    let points_to = entry.symlink_target.as_deref();
    assert_eq!(points_to, Some(target.as_str()), "{SUITE}: symlink_target");
    let through = read_all(fs, &link).await;
    assert_eq!(
        through.as_ref(),
        b"second\n",
        "{SUITE}: read through a link"
    );

    let moved = format!("{root}/g.txt");
    ok(fs.rename(&target, &moved).await, "remote_fs: rename");
    expect_err!(
        fs.stat(&target).await,
        KError::NotFound(_),
        "{SUITE}: the old name after rename"
    );
    ok(fs.chmod(&moved, 0o600).await, "remote_fs: chmod");
    let mode = ok(fs.stat(&moved).await, "remote_fs: stat")
        .mode
        .map(|m| m & 0o777);
    assert_eq!(mode, Some(0o600), "{SUITE}: chmod changes the mode");
}

/// `root/tree` with a file and a link to `root/outside`, which holds `keep.txt`.
/// Returns the tree and the kept file.
async fn tree_with_outside_link(fs: &dyn RemoteFs, root: &str) -> (String, String) {
    let outside = format!("{root}/outside");
    let tree = format!("{root}/tree");
    let keep = format!("{outside}/keep.txt");
    let (inner, file, link) = (
        format!("{tree}/inner"),
        format!("{tree}/inner/x"),
        format!("{tree}/out"),
    );
    ok(fs.mkdir(&outside, false).await, "remote_fs: mkdir");
    let kept = fs
        .write_file(&keep, Bytes::from_static(b"keep"), None, None)
        .await;
    ok(kept, "remote_fs: write");
    ok(fs.mkdir(&inner, true).await, "remote_fs: mkdir");
    let written = fs
        .write_file(&file, Bytes::from_static(b"x"), None, None)
        .await;
    ok(written, "remote_fs: write");
    ok(
        fs.symlink(&outside, &link).await,
        "remote_fs: link to a folder outside",
    );
    (tree, keep)
}

pub(super) async fn removal(fs: &dyn RemoteFs, root: &str) {
    let (tree, keep) = tree_with_outside_link(fs, root).await;

    let shallow = fs.remove(&tree, false).await;
    assert!(
        shallow.is_err(),
        "{SUITE}: remove of a full folder without recursive"
    );
    ok(fs.remove(&tree, true).await, "remote_fs: recursive remove");
    expect_err!(
        fs.stat(&tree).await,
        KError::NotFound(_),
        "{SUITE}: a removed tree is gone"
    );
    let kept = read_all(fs, &keep).await;
    assert_eq!(
        kept.as_ref(),
        b"keep",
        "{SUITE}: recursive remove never follows a link"
    );

    ok(fs.remove(&keep, false).await, "remote_fs: remove a file");
    let again = fs.remove(&keep, false).await;
    expect_err!(again, KError::NotFound(_), "{SUITE}: remove a missing file");
}
