//! The rest of `transfer_engine`. Conflict rules: `Fail` ends `Failed` and leaves the
//! destination alone; `Skip` ends `Done` without touching it; `Overwrite` replaces it; `Rename`
//! writes a new name in the same folder; `Resume` continues `<name>.moorline-part` and removes it.
//! A cancelled transfer never leaves a file under the destination name; pause and resume keep
//! the content right.

use super::ok;
use super::transfer_engine::{Dirs, SUITE, TransferFixture, content, local_endpoint, remote, spec};
use super::transfer_wait::{expect_failure, read_remote, wait_done, wait_finished, wait_state};
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{ConflictPolicy, FileKind, TransferState};
use std::time::Duration;

/// Size of the file the pause and cancel checks copy: big enough to still be running.
const BIG_FILE_BYTES: usize = 8 * 1024 * 1024;

pub(super) async fn folders(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let src = format!("{}/tree", dirs.a);
    for (path, data) in [("x.txt", &b"x"[..]), ("sub/y.txt", &b"yy"[..])] {
        let full = format!("{src}/{path}");
        let parent = full
            .rsplit_once('/')
            .map_or(src.clone(), |(p, _)| p.to_owned());
        ok(fx.a.fs.mkdir(&parent, true).await, "transfer_engine: mkdir");
        let written =
            fx.a.fs
                .write_file(&full, Bytes::from_static(data), None, None)
                .await;
        ok(written, "transfer_engine: write");
    }
    ok(
        fx.a.fs.mkdir(&format!("{src}/empty"), true).await,
        "transfer_engine: mkdir",
    );
    copy_folder(fx, dirs, &src).await;
    let missing_src = format!("{}/missing", dirs.a);
    let missing = spec(
        remote(fx.a.host, &missing_src),
        remote(fx.b.host, &format!("{}/m", dirs.b)),
    );
    let started = fx.engine.start(missing).await;
    expect_failure(fx.engine, started, "a missing source").await;
}

async fn copy_folder(fx: &TransferFixture<'_>, dirs: &Dirs, src: &str) {
    let dst = format!("{}/tree-copy", dirs.b);
    let flat = fx
        .engine
        .start(spec(remote(fx.a.host, src), remote(fx.b.host, &dst)))
        .await;
    expect_failure(fx.engine, flat, "a folder without recursive").await;
    let mut deep = spec(remote(fx.a.host, src), remote(fx.b.host, &dst));
    deep.recursive = true;
    let id = ok(
        fx.engine.start(deep).await,
        "transfer_engine: start a folder copy",
    );
    let done = wait_done(fx.engine, id, "folder copy").await;
    assert_eq!(
        done.files_total, 2,
        "{SUITE}: a folder copy counts its files"
    );
    let copied = read_remote(fx.b.fs, &format!("{dst}/sub/y.txt")).await;
    assert_eq!(copied.as_ref(), b"yy", "{SUITE}: nested files are copied");
    let empty = fx.b.fs.stat(&format!("{dst}/empty")).await;
    let empty = ok(empty, "transfer_engine: stat an empty folder");
    assert_eq!(
        empty.kind,
        FileKind::Dir,
        "{SUITE}: empty folders are copied"
    );
}

pub(super) async fn conflicts(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let src = format!("{}/new.txt", dirs.a);
    let written =
        fx.a.fs
            .write_file(&src, Bytes::from_static(b"new"), None, None)
            .await;
    ok(written, "transfer_engine: write");
    for (policy, expected) in [
        (ConflictPolicy::Fail, &b"old"[..]),
        (ConflictPolicy::Skip, b"old"),
        (ConflictPolicy::Overwrite, b"new"),
        (ConflictPolicy::Rename, b"old"),
    ] {
        conflict(fx, dirs, &src, policy, expected).await;
    }
}

async fn conflict(
    fx: &TransferFixture<'_>,
    dirs: &Dirs,
    src: &str,
    policy: ConflictPolicy,
    expected: &[u8],
) {
    let folder = format!(
        "{}/conflict-{}",
        dirs.b,
        format!("{policy:?}").to_lowercase()
    );
    ok(fx.b.fs.mkdir(&folder, true).await, "transfer_engine: mkdir");
    let dst = format!("{folder}/file.txt");
    let old =
        fx.b.fs
            .write_file(&dst, Bytes::from_static(b"old"), None, None)
            .await;
    ok(old, "transfer_engine: write");
    let mut transfer = spec(remote(fx.a.host, src), remote(fx.b.host, &dst));
    transfer.on_conflict = policy;
    let started = fx.engine.start(transfer).await;
    let what = format!("{policy:?} over an existing file");
    if policy == ConflictPolicy::Fail {
        expect_failure(fx.engine, started, &what).await;
    } else {
        wait_done(fx.engine, ok(started, "transfer_engine: start"), &what).await;
    }
    let kept = read_remote(fx.b.fs, &dst).await;
    assert_eq!(
        kept.as_ref(),
        expected,
        "{SUITE}: {policy:?} and the existing file"
    );
    if policy == ConflictPolicy::Rename {
        renamed_copy(fx, &folder).await;
    }
}

/// `Rename` left the old file alone and wrote the copy under another name in `folder`.
async fn renamed_copy(fx: &TransferFixture<'_>, folder: &str) {
    let listing = ok(fx.b.fs.list(folder).await, "transfer_engine: list");
    let renamed = listing
        .iter()
        .find(|e| e.name != "file.txt")
        .map(|e| e.path.clone());
    let renamed =
        renamed.unwrap_or_else(|| panic!("{SUITE}: Rename writes a new name next to the file"));
    let copy = read_remote(fx.b.fs, &renamed).await;
    assert_eq!(copy.as_ref(), b"new", "{SUITE}: the renamed copy");
}

pub(super) async fn resume_and_verify(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let data = content(512 * 1024, 3);
    let src = format!("{}/resume.bin", dirs.a);
    let dst = format!("{}/resume.bin", dirs.b);
    ok(
        fx.a.fs.write_file(&src, data.clone(), None, None).await,
        "transfer_engine: write",
    );
    let part = format!("{dst}.moorline-part");
    let half = data.slice(..data.len() / 2);
    ok(
        fx.b.fs.write_file(&part, half, None, None).await,
        "transfer_engine: write a part",
    );
    let mut transfer = spec(remote(fx.a.host, &src), remote(fx.b.host, &dst));
    transfer.on_conflict = ConflictPolicy::Resume;
    transfer.verify = true;
    let id = ok(
        fx.engine.start(transfer).await,
        "transfer_engine: start a resume",
    );
    wait_done(fx.engine, id, "resume with verify").await;
    assert_eq!(
        read_remote(fx.b.fs, &dst).await,
        data,
        "{SUITE}: a resumed copy equals the source"
    );
    let leftover = fx.b.fs.stat(&part).await;
    expect_err!(
        leftover,
        KError::NotFound(_),
        "{SUITE}: the part file is gone after a resume"
    );

    let mut download = spec(
        remote(fx.a.host, &src),
        local_endpoint(&dirs.local.join("verified.bin")),
    );
    download.verify = true;
    let id = ok(
        fx.engine.start(download).await,
        "transfer_engine: start a verified download",
    );
    wait_done(fx.engine, id, "verified download").await;
}

/// Starts copying a big file to `name` on b.
async fn start_big(
    fx: &TransferFixture<'_>,
    dirs: &Dirs,
    name: &str,
) -> (TransferId, Bytes, String) {
    let data = content(BIG_FILE_BYTES, 4);
    let src = format!("{}/big.bin", dirs.a);
    ok(
        fx.a.fs.write_file(&src, data.clone(), None, None).await,
        "transfer_engine: write",
    );
    let dst = format!("{}/{name}", dirs.b);
    let started = fx
        .engine
        .start(spec(remote(fx.a.host, &src), remote(fx.b.host, &dst)))
        .await;
    (ok(started, "transfer_engine: start"), data, dst)
}

pub(super) async fn pause_resume(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let (id, data, dst) = start_big(fx, dirs, "paused.bin").await;
    ok(fx.engine.pause(id).await, "transfer_engine: pause");
    let paused_or_done =
        |s: &TransferState| matches!(s, TransferState::Paused | TransferState::Done);
    let state = wait_state(fx.engine, id, "pause", paused_or_done)
        .await
        .state;
    if state == TransferState::Paused {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let still = fx.engine.status(id).map(|p| p.state);
        assert_eq!(
            still,
            Some(TransferState::Paused),
            "{SUITE}: a paused transfer stays paused"
        );
    }
    ok(fx.engine.resume(id).await, "transfer_engine: resume");
    wait_done(fx.engine, id, "pause and resume").await;
    assert_eq!(
        read_remote(fx.b.fs, &dst).await,
        data,
        "{SUITE}: content after pause and resume"
    );
}

pub(super) async fn cancel(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let (id, _, dst) = start_big(fx, dirs, "cancelled.bin").await;
    ok(fx.engine.cancel(id).await, "transfer_engine: cancel");
    let end = wait_finished(fx.engine, id, "cancel").await.state;
    if end == TransferState::Cancelled {
        let at_destination = fx.b.fs.stat(&dst).await;
        expect_err!(
            at_destination,
            KError::NotFound(_),
            "{SUITE}: no file under the destination name after cancel"
        );
    } else {
        assert_eq!(
            end,
            TransferState::Done,
            "{SUITE}: cancel ends Cancelled (or Done if it was too late)"
        );
    }
}

pub(super) async fn unknown_ids(fx: &TransferFixture<'_>) {
    let unknown = TransferId::new();
    assert!(
        fx.engine.status(unknown).is_none(),
        "{SUITE}: status of an unknown id"
    );
    expect_err!(
        fx.engine.pause(unknown).await,
        KError::NotFound(_),
        "{SUITE}: pause an unknown id"
    );
    expect_err!(
        fx.engine.resume(unknown).await,
        KError::NotFound(_),
        "{SUITE}: resume an unknown id"
    );
    expect_err!(
        fx.engine.cancel(unknown).await,
        KError::NotFound(_),
        "{SUITE}: cancel an unknown id"
    );
}
