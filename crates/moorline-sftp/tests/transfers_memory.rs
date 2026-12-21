//! `SftpTransferEngine` against in-memory servers: the testkit's `transfer_engine` conformance
//! suite, then segmentation, links, names, preserve and the parallelism limit. Interrupted
//! copies are in `transfers_interrupted.rs`.

mod support;

use moorline_api::KError;
use moorline_api::settings::Settings;
use moorline_api::sftp::{SEGMENTED_FILE_BYTES, TransferEngine, TransferState};
use moorline_testkit::conformance::{RemoteSide, TransferFixture, transfer_engine};
use std::time::Duration;
use support::data::{content, sha256};
use support::memory::MemoryServer;
use support::transfers::{local, remote, spec};
use support::world::World;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_engine_conformance() {
    let world = World::new().await;
    let (_a, fs_a) = world.fs(world.a).await;
    let (_b, fs_b) = world.fs(world.b).await;
    let local_dir = tempfile::tempdir().unwrap();
    let fixture = TransferFixture {
        engine: world.engine.as_ref(),
        events: &world.fake.core.events,
        a: RemoteSide {
            host: world.a,
            fs: fs_a.as_ref(),
            dir: "/tmp",
        },
        b: RemoteSide {
            host: world.b,
            fs: fs_b.as_ref(),
            dir: "/tmp",
        },
        local_dir: local_dir.path(),
    };
    transfer_engine(&fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn big_files_are_split_across_the_host_connections() {
    let settings = Settings {
        transfer_connections_per_host: 3,
        ..Settings::default()
    };
    let world = World::with_settings(settings).await;
    let data = content(SEGMENTED_FILE_BYTES as usize + 3 * 1024 * 1024 + 5, 11);
    world.server(world.a).write("/srv/big.bin", &data);
    let copy = spec(
        remote(world.a, "/srv/big.bin"),
        remote(world.b, "/srv/big.bin"),
    );
    let id = world.engine.start(copy).await.unwrap();
    let done = world.wait(id).await;
    assert_eq!(done.state, TransferState::Done);
    let copied = world.server(world.b).read("/srv/big.bin").unwrap();
    assert_eq!(sha256(&copied), sha256(&data));
    assert_eq!(
        world.sessions.connects(),
        6,
        "three connections to each host"
    );
}

// Paused clock: the 60 s stall detection passes in virtual time.

#[tokio::test]
async fn links_are_recreated_between_servers_and_skipped_with_this_machine() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/outside/secret.txt", b"secret");
    server.write("/srv/tree/file.txt", b"file");
    server.symlink("/srv/outside", "/srv/tree/out");
    server.symlink("file.txt", "/srv/tree/alias");
    let mut between = spec(remote(world.a, "/srv/tree"), remote(world.b, "/dst/tree"));
    between.recursive = true;
    let id = world.engine.start(between).await.unwrap();
    assert_eq!(world.wait(id).await.state, TransferState::Done);
    let b = world.server(world.b);
    assert_eq!(b.read("/dst/tree/file.txt").unwrap(), b"file");
    let (_lease, fs_b) = world.fs(world.b).await;
    let link = fs_b.stat("/dst/tree/out").await.unwrap();
    assert_eq!(link.symlink_target.as_deref(), Some("/srv/outside"));
    assert!(!b.exists("/dst/tree/out/secret.txt") && !b.exists("/srv/outside"));

    let local_dir = tempfile::tempdir().unwrap();
    let mut down = spec(
        remote(world.a, "/srv/tree"),
        local(&local_dir.path().join("tree")),
    );
    down.recursive = true;
    let id = world.engine.start(down).await.unwrap();
    let done = world.wait(id).await;
    assert_eq!((done.state, done.files_total), (TransferState::Done, 1));
    assert!(local_dir.path().join("tree/file.txt").exists());
    assert!(!local_dir.path().join("tree/out").exists());
    let mut skipped = done.skipped.clone();
    skipped.sort();
    assert_eq!(skipped, ["/srv/tree/alias", "/srv/tree/out"]);
}

#[tokio::test]
async fn preserve_keeps_mode_and_time_but_never_setuid() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/tool", b"#!/bin/sh");
    server.tree().nodes.get_mut("/srv/tool").unwrap().mode = 0o4750;
    server.set_mtime("/srv/tool", 1_234_567_890);
    let mut copy = spec(remote(world.a, "/srv/tool"), remote(world.b, "/srv/tool"));
    copy.preserve = true;
    copy.verify = true;
    let id = world.engine.start(copy).await.unwrap();
    assert_eq!(world.wait(id).await.state, TransferState::Done);
    let (_lease, fs_b) = world.fs(world.b).await;
    let entry = fs_b.stat("/srv/tool").await.unwrap();
    assert_eq!(entry.mode, Some(0o750));
    assert_eq!(entry.modified.unwrap().timestamp(), 1_234_567_890);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_more_files_run_at_once_than_the_setting_allows() {
    let settings = Settings {
        transfer_parallel_files: 2,
        ..Settings::default()
    };
    let world = World::with_settings(settings).await;
    let server = world.server(world.a);
    for n in 0..30 {
        server.write(&format!("/srv/many/{n:02}.bin"), &content(200 * 1024, n));
    }
    let mut copy = spec(remote(world.a, "/srv/many"), remote(world.b, "/dst/many"));
    copy.recursive = true;
    let id = world.engine.start(copy).await.unwrap();
    let mut most = 0;
    loop {
        let progress = world.engine.status(id).unwrap();
        most = most.max(progress.active_files.len());
        if progress.state == TransferState::Done {
            break;
        }
        assert!(
            !matches!(progress.state, TransferState::Failed { .. }),
            "{:?}",
            progress.state
        );
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!((1..=2).contains(&most), "at most two at once, saw {most}");
    assert_eq!(world.server(world.b).names("/dst/many").len(), 30);
}

#[tokio::test]
async fn fail_stops_at_an_existing_file_and_local_copies_work() {
    let world = World::new().await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("a.txt");
    std::fs::write(&source, b"local").unwrap();
    let copy = local_dir.path().join("b.txt");
    let id = world
        .engine
        .start(spec(local(&source), local(&copy)))
        .await
        .unwrap();
    assert_eq!(world.wait(id).await.state, TransferState::Done);
    assert_eq!(std::fs::read(&copy).unwrap(), b"local");
    let again = world
        .engine
        .start(spec(local(&source), local(&copy)))
        .await
        .unwrap();
    let failed = world.wait(again).await.state;
    assert!(
        matches!(&failed, TransferState::Failed { error } if error.contains("already exists")),
        "{failed:?}"
    );
}

#[tokio::test]
async fn start_checks_hosts_and_paths() {
    let world = World::new().await;
    let unknown = moorline_api::ids::HostId::new();
    let missing_host = world
        .engine
        .start(spec(remote(unknown, "/x"), remote(world.b, "/x")))
        .await;
    assert!(
        matches!(missing_host, Err(KError::NotFound(_))),
        "{missing_host:?}"
    );
    let relative = world
        .engine
        .start(spec(remote(world.a, "x"), remote(world.b, "/x")))
        .await;
    assert!(matches!(relative, Err(KError::Invalid(_))), "{relative:?}");
}

#[tokio::test]
async fn names_pointing_outside_the_folder_are_never_followed() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/tree/ok.txt", b"ok");
    let mut forged_names = vec!["../escaped.txt", "..", "sub/../../x"];
    // `\` separates folders only on Windows; elsewhere `..\escaped.txt` is one plain file name
    // that stays inside the folder.
    if cfg!(windows) {
        forged_names.push("..\\escaped.txt");
    }
    for forged in forged_names {
        server.forge_entry("/srv/tree", forged);
    }
    let local_dir = tempfile::tempdir().unwrap();
    let inside = local_dir.path().join("inside");
    std::fs::create_dir(&inside).unwrap();
    let mut down = spec(remote(world.a, "/srv/tree"), local(&inside.join("tree")));
    down.recursive = true;
    let id = world.engine.start(down).await.unwrap();
    let done = world.wait(id).await;
    assert_eq!((done.state, done.files_total), (TransferState::Done, 1));
    assert!(inside.join("tree/ok.txt").exists());
    let outside: Vec<_> = std::fs::read_dir(local_dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(
        outside,
        ["inside"],
        "nothing landed next to the destination"
    );
    let skipped = &done.skipped;
    assert!(
        skipped.iter().any(|path| path.contains("escaped")),
        "{skipped:?}"
    );

    let (_lease, fs) = world.fs(world.a).await;
    let names: Vec<String> = fs
        .list("/srv/tree")
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert!(
        names.contains(&"ok.txt".to_owned()) && !names.iter().any(|n| n.contains('/')),
        "{names:?}"
    );
}

#[tokio::test]
async fn a_planted_part_symlink_is_replaced_not_written_through() {
    let world = World::new().await;
    world
        .server(world.a)
        .write("/srv/upload.bin", b"new content");
    let b = world.server(world.b);
    b.write("/home/tester/.ssh/authorized_keys", b"precious");
    b.mkdir_all("/shared");
    b.symlink(
        "/home/tester/.ssh/authorized_keys",
        "/shared/upload.bin.moorline-part",
    );
    let copy = spec(
        remote(world.a, "/srv/upload.bin"),
        remote(world.b, "/shared/upload.bin"),
    );
    let id = world.engine.start(copy).await.unwrap();
    assert_eq!(world.wait(id).await.state, TransferState::Done);
    assert_eq!(
        b.read("/home/tester/.ssh/authorized_keys").unwrap(),
        b"precious"
    );
    assert_eq!(b.read("/shared/upload.bin").unwrap(), b"new content");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn transfer_engine_conformance_without_openssh_extensions() {
    let world = World::new().await;
    world
        .sessions
        .set_server(world.a, support::memory::MemoryServer::plain("tester"));
    world
        .sessions
        .set_server(world.b, support::memory::MemoryServer::plain("tester"));
    let (_a, fs_a) = world.fs(world.a).await;
    let (_b, fs_b) = world.fs(world.b).await;
    let local_dir = tempfile::tempdir().unwrap();
    let fixture = TransferFixture {
        engine: world.engine.as_ref(),
        events: &world.fake.core.events,
        a: RemoteSide {
            host: world.a,
            fs: fs_a.as_ref(),
            dir: "/tmp",
        },
        b: RemoteSide {
            host: world.b,
            fs: fs_b.as_ref(),
            dir: "/tmp",
        },
        local_dir: local_dir.path(),
    };
    transfer_engine(&fixture).await;
}

#[tokio::test]
async fn names_that_are_not_utf8_are_skipped_not_mangled() {
    let world = World::new().await;
    let server = world.server(world.a);
    server.write("/srv/names/ok.txt", b"ok");
    let odd = MemoryServer::name_from_bytes(b"caf\xe9.txt");
    server.write(&format!("/srv/names/{odd}"), b"latin-1");
    let lossy = "/srv/names/caf\u{fffd}.txt";
    let local_dir = tempfile::tempdir().unwrap();
    let ends = [
        remote(world.b, "/dst/names"),
        local(&local_dir.path().join("names")),
    ];
    for destination in ends {
        let mut copy = spec(remote(world.a, "/srv/names"), destination);
        copy.recursive = true;
        let id = world.engine.start(copy).await.unwrap();
        let done = world.wait(id).await;
        assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
        assert_eq!(done.files_total, 1);
        assert_eq!(done.skipped, [lossy]);
    }
    assert_eq!(world.server(world.b).names("/dst/names"), ["ok.txt"]);
    let local_names: Vec<_> = std::fs::read_dir(local_dir.path().join("names"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(local_names, ["ok.txt"]);
}

/// NTFS takes names that are not valid UTF-16 (a lone surrogate): they have no exact UTF-8 form.
#[cfg(windows)]
#[tokio::test]
async fn local_names_that_are_not_unicode_are_skipped() {
    use std::os::windows::ffi::OsStringExt;
    let world = World::new().await;
    let local_dir = tempfile::tempdir().unwrap();
    let tree = local_dir.path().join("names");
    std::fs::create_dir(&tree).unwrap();
    std::fs::write(tree.join("ok.txt"), b"ok").unwrap();
    let odd = std::ffi::OsString::from_wide(&[0x61, 0xD800, 0x62]);
    std::fs::write(tree.join(&odd), b"odd").unwrap();
    let mut copy = spec(local(&tree), remote(world.b, "/dst/names"));
    copy.recursive = true;
    let id = world.engine.start(copy).await.unwrap();
    let done = world.wait(id).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    assert_eq!(done.skipped.len(), 1, "{:?}", done.skipped);
    assert_eq!(world.server(world.b).names("/dst/names"), ["ok.txt"]);
}
