//! `SftpTransferEngine` against in-memory servers when copies are interrupted: dropped and hung
//! connections, pause, cancel, and `Resume` from a part.

mod support;

use moorline_api::settings::Settings;
use moorline_api::sftp::{
    ConflictPolicy, SEGMENTED_FILE_BYTES, TRANSFER_CHUNK_BYTES, TRANSFER_REQUESTS_IN_FLIGHT,
    TransferEngine, TransferState,
};
use std::time::Duration;
use support::data::{content, sha256, write_big_file};
use support::memory::NodeKind;
use support::transfers::{local, remote, spec, wait_bytes};
use support::world::{World, wait_finished};

/// How far before the end of a server-side part `Resume` starts (the engine's in-flight window).
const RESUME_BACKOFF: u64 = (TRANSFER_REQUESTS_IN_FLIGHT * TRANSFER_CHUNK_BYTES) as u64;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dropped_connection_is_retried_from_where_it_stopped() {
    let world = World::new().await;
    let data = content(24 * 1024 * 1024, 12);
    world.server(world.a).write("/srv/f.bin", &data);
    let local_dir = tempfile::tempdir().unwrap();
    let target = local_dir.path().join("f.bin");
    let id = world
        .engine
        .start(spec(remote(world.a, "/srv/f.bin"), local(&target)))
        .await
        .unwrap();
    loop {
        let progress = world.engine.status(id).unwrap();
        if progress.bytes_done > 2 * 1024 * 1024
            || progress.state != TransferState::Queued && progress.state != TransferState::Running
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    world.sessions.drop_host_connections(world.a);
    let done = world.wait(id).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    assert_eq!(
        done.bytes_done,
        data.len() as u64,
        "retried chunks are not counted twice"
    );
    assert_eq!(sha256(&std::fs::read(&target).unwrap()), sha256(&data));
}

#[tokio::test(start_paused = true)]
async fn a_hung_connection_is_left_for_a_new_one() {
    let world = World::new().await;
    let data = content(24 * 1024 * 1024, 15);
    world.server(world.a).write("/srv/h.bin", &data);
    let copy = spec(remote(world.a, "/srv/h.bin"), remote(world.b, "/srv/h.bin"));
    let id = world.engine.start(copy).await.unwrap();
    wait_bytes(&world, id, 2 * 1024 * 1024).await;
    let before = world.sessions.connects();
    world.sessions.freeze_host_connections(world.a);
    let done = wait_finished(world.engine.as_ref(), id, Duration::from_secs(600)).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    assert!(
        world.sessions.connects() > before,
        "the retry opened a new connection"
    );
    let copied = world.server(world.b).read("/srv/h.bin").unwrap();
    assert_eq!(sha256(&copied), sha256(&data));
}

#[tokio::test]
async fn a_paused_transfer_lets_others_run() {
    let settings = Settings {
        transfer_parallel_files: 1,
        ..Settings::default()
    };
    let world = World::with_settings(settings).await;
    let big = content(24 * 1024 * 1024, 16);
    world.server(world.a).write("/srv/big.bin", &big);
    world.server(world.a).write("/srv/small.txt", b"small");
    let first = spec(
        remote(world.a, "/srv/big.bin"),
        remote(world.b, "/srv/big.bin"),
    );
    let paused = world.engine.start(first).await.unwrap();
    wait_bytes(&world, paused, 1024 * 1024).await;
    world.engine.pause(paused).await.unwrap();
    let second = spec(
        remote(world.a, "/srv/small.txt"),
        remote(world.b, "/srv/small.txt"),
    );
    let other = world.engine.start(second).await.unwrap();
    let done = wait_finished(world.engine.as_ref(), other, Duration::from_secs(10)).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    world.engine.resume(paused).await.unwrap();
    assert_eq!(world.wait(paused).await.state, TransferState::Done);
    let copied = world.server(world.b).read("/srv/big.bin").unwrap();
    assert_eq!(sha256(&copied), sha256(&big));
}

#[tokio::test]
async fn resume_trusts_the_bytes_already_in_the_part() {
    let world = World::new().await;
    let data = content(3 * 1024 * 1024, 13);
    world.server(world.a).write("/srv/r.bin", &data);
    world.server(world.a).set_mtime("/srv/r.bin", 1_000_000);
    let local_dir = tempfile::tempdir().unwrap();
    let target = local_dir.path().join("r.bin");
    // A part with a wrong first half: a real resume keeps it, a restart would not.
    let half = data.len() / 2;
    let mut part = vec![0xAA; half];
    std::fs::write(local_dir.path().join("r.bin.moorline-part"), &part).unwrap();
    let mut resume = spec(remote(world.a, "/srv/r.bin"), local(&target));
    resume.on_conflict = ConflictPolicy::Resume;
    let id = world.engine.start(resume).await.unwrap();
    assert_eq!(world.wait(id).await.state, TransferState::Done);
    part.extend_from_slice(&data[half..]);
    assert_eq!(std::fs::read(&target).unwrap(), part);
    assert!(!local_dir.path().join("r.bin.moorline-part").exists());
}

#[tokio::test]
async fn a_part_older_than_the_source_is_not_resumed() {
    let world = World::new().await;
    let data = content(1024 * 1024, 14);
    world.server(world.a).write("/srv/s.bin", &data);
    let local_dir = tempfile::tempdir().unwrap();
    let target = local_dir.path().join("s.bin");
    std::fs::write(
        local_dir.path().join("s.bin.moorline-part"),
        vec![0xAA; 1000],
    )
    .unwrap();
    // The source changed after the part was written.
    let later = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as u32
        + 3600;
    world.server(world.a).set_mtime("/srv/s.bin", later);
    let mut resume = spec(remote(world.a, "/srv/s.bin"), local(&target));
    resume.on_conflict = ConflictPolicy::Resume;
    let id = world.engine.start(resume).await.unwrap();
    assert_eq!(world.wait(id).await.state, TransferState::Done);
    assert_eq!(std::fs::read(&target).unwrap(), data);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_upload_over_several_connections_cancelled_then_resumed() {
    let settings = Settings {
        transfer_connections_per_host: 3,
        ..Settings::default()
    };
    let world = World::with_settings(settings).await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("big.bin");
    let size = SEGMENTED_FILE_BYTES + 8 * 1024 * 1024 + 3;
    write_big_file(&source, size, 17);
    let data = std::fs::read(&source).unwrap();
    let first = world
        .engine
        .start(spec(local(&source), remote(world.b, "/up/big.bin")))
        .await
        .unwrap();
    wait_bytes(&world, first, 24 * 1024 * 1024).await;
    world.engine.cancel(first).await.unwrap();
    assert_eq!(world.wait(first).await.state, TransferState::Cancelled);
    // Writes already sent still land; let them.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let b = world.server(world.b);
    let part = "/up/big.bin.moorline-part";
    let have = b
        .read(part)
        .expect("the cancelled copy left its part")
        .len() as u64;
    assert!(
        have > RESUME_BACKOFF,
        "the part keeps what was copied: {have}"
    );
    // Zero the part: what the resumed copy does not send again stays zero.
    if let Some(NodeKind::File(bytes)) = b.tree().nodes.get_mut(part).map(|node| &mut node.kind) {
        bytes.fill(0);
    }
    let mut resume = spec(local(&source), remote(world.b, "/up/big.bin"));
    resume.on_conflict = ConflictPolicy::Resume;
    let second = world.engine.start(resume).await.unwrap();
    let done = world.wait(second).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    assert!(!b.exists(part));
    let copy = b.read("/up/big.bin").unwrap();
    let from = (have - RESUME_BACKOFF) as usize;
    assert_eq!(copy.len(), data.len());
    assert!(
        copy[..from].iter().all(|byte| *byte == 0),
        "kept, not sent again"
    );
    assert!(
        copy[from..] == data[from..],
        "the rest came from the source"
    );
}
