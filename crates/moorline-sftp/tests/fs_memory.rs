//! `SftpFs` and `SftpFsFactory` against in-memory servers that behave like OpenSSH's
//! sftp-server: the testkit's `remote_fs` conformance suite, then what it does not cover.

mod support;

use bytes::Bytes;
use moorline_api::KError;
use moorline_api::sftp::{FileKind, RemoteFsFactory};
use support::data::content;
use support::memory::MemoryServer;
use support::world::World;

#[tokio::test]
async fn remote_fs_conformance() {
    let world = World::new().await;
    let (_lease, fs) = world.fs(world.a).await;
    moorline_testkit::conformance::remote_fs(fs.as_ref(), "/tmp").await;
}

#[tokio::test]
async fn write_file_keeps_the_mode_but_not_setuid() {
    let world = World::new().await;
    let (_lease, fs) = world.fs(world.a).await;
    let data = || Bytes::from_static(b"v1");
    fs.write_file("/tmp/secret", data(), Some(0o600), None)
        .await
        .unwrap();
    fs.write_file("/tmp/secret", data(), None, None)
        .await
        .unwrap();
    assert_eq!(fs.stat("/tmp/secret").await.unwrap().mode, Some(0o600));
    fs.write_file("/tmp/tool", data(), Some(0o4755), None)
        .await
        .unwrap();
    assert_eq!(fs.stat("/tmp/tool").await.unwrap().mode, Some(0o4755));
    fs.write_file("/tmp/tool", data(), None, None)
        .await
        .unwrap();
    assert_eq!(fs.stat("/tmp/tool").await.unwrap().mode, Some(0o755));
    fs.write_file("/tmp/new", data(), None, None).await.unwrap();
    assert_eq!(fs.stat("/tmp/new").await.unwrap().mode, Some(0o644));
    let names = world.server(world.a).names("/tmp");
    assert!(
        names.iter().all(|name| !name.contains(".moorline-tmp-")),
        "no temporary files stay behind: {names:?}"
    );
}

#[tokio::test]
async fn write_file_writes_through_a_symlink() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/conf/real.conf", b"old");
    server.symlink("../conf/real.conf", "/srv/conf/link.conf");
    let (_lease, fs) = world.fs(world.a).await;
    fs.write_file(
        "/srv/conf/link.conf",
        Bytes::from_static(b"new"),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(server.read("/srv/conf/real.conf").unwrap(), b"new");
    let link = fs.stat("/srv/conf/link.conf").await.unwrap();
    assert_eq!(link.kind, FileKind::Symlink, "the link stays a link");
    server.symlink("/srv/missing", "/srv/dangling");
    let dangling = fs
        .write_file("/srv/dangling", Bytes::new(), None, None)
        .await;
    assert!(matches!(dangling, Err(KError::Invalid(_))), "{dangling:?}");
    let folder = fs.write_file("/srv/conf", Bytes::new(), None, None).await;
    assert!(matches!(folder, Err(KError::Invalid(_))), "{folder:?}");
}

#[tokio::test]
async fn read_range_streams_big_files_and_odd_lengths() {
    let world = World::new().await;
    let data = content(3 * 1024 * 1024 + 11, 7);
    world.server(world.a).write("/tmp/big.bin", &data);
    let (_lease, fs) = world.fs(world.a).await;
    let all = fs.read_range("/tmp/big.bin", 0, u64::MAX).await.unwrap();
    assert_eq!(all.as_ref(), data.as_slice());
    let middle = fs
        .read_range("/tmp/big.bin", 1_000_000, 300_000)
        .await
        .unwrap();
    assert_eq!(middle.as_ref(), &data[1_000_000..1_300_000]);
    let tail = fs
        .read_range("/tmp/big.bin", data.len() as u64 - 5, 100)
        .await
        .unwrap();
    assert_eq!(tail.as_ref(), &data[data.len() - 5..]);
    let past = fs
        .read_range("/tmp/big.bin", u64::MAX - 1, 10)
        .await
        .unwrap();
    assert!(past.is_empty());
}

#[tokio::test]
async fn list_reports_link_targets_owner_and_group() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/app/a.txt", b"a");
    server.symlink("a.txt", "/srv/app/b");
    let (_lease, fs) = world.fs(world.a).await;
    let entries = fs.list("/srv/app/").await.unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["a.txt", "b"]);
    assert_eq!(entries[0].path, "/srv/app/a.txt");
    assert_eq!(entries[0].owner.as_deref(), Some("tester"));
    assert_eq!(entries[1].symlink_target.as_deref(), Some("a.txt"));
}

#[tokio::test]
async fn mkdir_and_remove_refuse_the_odd_cases() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/file", b"x");
    server.write("/srv/outside/keep", b"keep");
    server.mkdir_all("/srv/tree");
    server.symlink("/srv/outside", "/srv/tree/link");
    let (_lease, fs) = world.fs(world.a).await;
    let again = fs.mkdir("/srv/tree", false).await;
    assert!(matches!(again, Err(KError::Conflict(_))), "{again:?}");
    let through_file = fs.mkdir("/srv/file/sub", true).await;
    assert!(through_file.is_err());
    fs.mkdir("/srv/tree/", true).await.unwrap();
    let root = fs.remove("/", true).await;
    assert!(matches!(root, Err(KError::Invalid(_))));
    // A trailing slash must not turn the link into the folder it points to.
    fs.remove("/srv/tree/link/", true).await.unwrap();
    assert_eq!(server.read("/srv/outside/keep").unwrap(), b"keep");
    assert!(!server.exists("/srv/tree/link"));
    let full = fs.remove("/srv", false).await;
    assert!(matches!(full, Err(KError::Invalid(_))), "{full:?}");
}

#[tokio::test]
async fn names_that_are_not_utf8_are_removed_too() {
    let world = World::new().await;
    let server = world.server(world.a);
    // Latin-1 `café` and a folder named `\xff`: the server lists the raw bytes, and only the
    // raw path (not its lossy UTF-8 form) names them.
    let file = MemoryServer::name_from_bytes(b"caf\xe9");
    let folder = MemoryServer::name_from_bytes(b"\xff");
    server.write(&format!("/srv/odd/{file}"), b"x");
    server.write(&format!("/srv/odd/{folder}/{file}"), b"y");
    let (_lease, fs) = world.fs(world.a).await;
    let listed = fs.list("/srv/odd").await.unwrap();
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed.iter().any(|entry| entry.name == "caf\u{fffd}"));
    fs.remove("/srv/odd", true).await.unwrap();
    assert!(!server.exists("/srv/odd"));
}

#[tokio::test]
async fn a_recursive_remove_ignores_names_pointing_outside() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/escaped.txt", b"keep");
    server.write("/srv/tree/inside.txt", b"x");
    server.forge_entry("/srv/tree", "../escaped.txt");
    let (_lease, fs) = world.fs(world.a).await;
    fs.remove("/srv/tree", true).await.unwrap();
    assert!(!server.exists("/srv/tree"));
    assert_eq!(server.read("/srv/escaped.txt").unwrap(), b"keep");
}

#[tokio::test]
async fn a_read_reply_longer_than_asked_is_cut_to_the_request() {
    let world = World::new().await;
    let server = world.server(world.a);
    let data = content(3 * 256 * 1024 + 17, 21);
    server.write("/srv/long.bin", &data);
    server.send_oversized_reads();
    let (_lease, fs) = world.fs(world.a).await;
    let all = fs.read_range("/srv/long.bin", 0, u64::MAX).await.unwrap();
    assert_eq!(all.len(), data.len());
    assert!(all == data, "the extra bytes of each reply are dropped");
    let middle = fs.read_range("/srv/long.bin", 1000, 300_000).await.unwrap();
    assert!(middle == data[1000..301_000]);
}

#[tokio::test]
async fn the_factory_reopens_the_channel_after_a_reconnect() {
    let world = World::new().await;
    world.server(world.a).write("/tmp/f", b"data");
    let (lease, fs) = world.fs(world.a).await;
    assert_eq!(
        fs.read_range("/tmp/f", 0, 10).await.unwrap().as_ref(),
        b"data"
    );
    world.sessions.drop_connection(lease.id).unwrap();
    let stale = fs.stat("/tmp/f").await;
    assert!(matches!(stale, Err(KError::Disconnected)), "{stale:?}");
    let fresh = world.factory.fs(lease.id).await.unwrap();
    assert_eq!(
        fresh.read_range("/tmp/f", 0, 10).await.unwrap().as_ref(),
        b"data"
    );
    let same = world.factory.fs(lease.id).await.unwrap();
    assert_eq!(world.sessions.channels(), 2, "a live channel is reused");
    drop(same);
}

#[tokio::test]
async fn a_server_without_openssh_extensions_works_too() {
    let world = World::new().await;
    world
        .sessions
        .set_server(world.a, MemoryServer::plain("tester"));
    let (_lease, fs) = world.fs(world.a).await;
    // No limits: 32 KiB requests; no posix-rename: replacing goes remove + rename; draft
    // SYMLINK order. The suite checks all of it.
    moorline_testkit::conformance::remote_fs(fs.as_ref(), "/tmp").await;
    let data = Bytes::from(content(1024 * 1024 + 3, 9));
    fs.write_file("/tmp/big", data.clone(), None, None)
        .await
        .unwrap();
    fs.write_file("/tmp/big", data.clone(), None, None)
        .await
        .unwrap();
    assert_eq!(fs.read_range("/tmp/big", 0, u64::MAX).await.unwrap(), data);
}
