//! e2e of interrupted copies against target-a (PLAN.md P2: a drop in the middle, then `Resume`
//! continues). Only the wires of this test's own connections are cut; other users of the
//! testenv keep theirs.
//!
//!   MOORLINE_TESTENV_PROJECT=<project> cargo test -p moorline-sftp --test e2e_resume -- --ignored

mod support;

use bytes::Bytes;
use moorline_api::ids::HostId;
use moorline_api::settings::Settings;
use moorline_api::sftp::{
    ConflictPolicy, Endpoint, TRANSFER_CHUNK_BYTES, TRANSFER_REQUESTS_IN_FLIGHT, TransferEngine,
    TransferSpec, TransferState,
};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use support::data::{sha256_file, write_big_file};
use support::env_world::EnvWorld;
use support::world::wait_finished;

const SIZE: u64 = 200 * 1000 * 1000;
/// Where an interrupted copy is cut: far enough in that a resume has something to skip.
const CUT_AFTER: u64 = 80 * 1024 * 1024;
/// How far before the end of a server-side part `Resume` starts (the engine's in-flight window).
const RESUME_BACKOFF: u64 = (TRANSFER_REQUESTS_IN_FLIGHT * TRANSFER_CHUNK_BYTES) as u64;
const LIMIT: Duration = Duration::from_secs(600);

fn upload(source: &Path, host: HostId, path: &str, on_conflict: ConflictPolicy) -> TransferSpec {
    TransferSpec {
        source: Endpoint::Local {
            path: source.to_string_lossy().into_owned(),
        },
        destination: Endpoint::Remote {
            host,
            path: path.to_owned(),
        },
        recursive: false,
        on_conflict,
        preserve: false,
        verify: true,
    }
}

/// Waits until at least `bytes` of transfer `id` are copied.
async fn wait_for_bytes(world: &EnvWorld, id: moorline_api::ids::TransferId, bytes: u64) {
    loop {
        let progress = world.engine.status(id).unwrap();
        assert!(
            matches!(
                progress.state,
                TransferState::Queued | TransferState::Running
            ),
            "{:?}",
            progress.state
        );
        if progress.bytes_done >= bytes {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_dropped_connection_is_retried_and_the_copy_completes() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_lease, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "retry").await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("big.bin");
    write_big_file(&source, SIZE, 31);
    let target = format!("{root}/big.bin");
    let id = world
        .engine
        .start(upload(&source, world.a, &target, ConflictPolicy::Fail))
        .await
        .unwrap();
    wait_for_bytes(&world, id, CUT_AFTER).await;
    let before = world.sessions.connects();
    world.sessions.cut_host(world.a);
    let done = wait_finished(world.engine.as_ref(), id, LIMIT).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    assert_eq!(
        done.bytes_done, SIZE,
        "re-sent chunks are not counted twice"
    );
    assert!(
        world.sessions.connects() > before,
        "the engine connected again"
    );
    // `verify` read both sides again and compared SHA-256.
    let (_lease, fs) = world.fs(world.a).await;
    fs.remove(&root, true).await.unwrap();
}

/// SHA-256 of `path` from byte `from` on, and whether everything before it is zero.
fn split_check(path: &Path, from: u64) -> (String, bool) {
    let mut file = std::fs::File::open(path).unwrap();
    let mut buf = vec![0u8; 1024 * 1024];
    let (mut at, mut zeros, mut tail) = (0u64, true, Sha256::new());
    loop {
        let read = file.read(&mut buf).unwrap();
        if read == 0 {
            return (hex::encode(tail.finalize()), zeros);
        }
        let block = &buf[..read];
        let split = from.saturating_sub(at).min(read as u64) as usize;
        zeros &= block[..split].iter().all(|b| *b == 0);
        tail.update(&block[split..]);
        at += read as u64;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_failed_copy_resumes_from_its_part() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_lease, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "resume").await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("big.bin");
    write_big_file(&source, SIZE, 32);
    let target = format!("{root}/big.bin");
    let part = format!("{target}.moorline-part");

    let first = world
        .engine
        .start(upload(&source, world.a, &target, ConflictPolicy::Fail))
        .await
        .unwrap();
    wait_for_bytes(&world, first, CUT_AFTER).await;
    world.sessions.set_offline(true);
    world.sessions.cut_host(world.a);
    let failed = wait_finished(world.engine.as_ref(), first, LIMIT).await;
    assert!(
        matches!(failed.state, TransferState::Failed { .. }),
        "{:?}",
        failed.state
    );
    world.sessions.set_offline(false);

    let (_lease, fs) = world.fs(world.a).await;
    let have = fs.stat(&part).await.unwrap().size;
    assert!(have >= CUT_AFTER, "the part keeps what was copied: {have}");
    // Zero the part: whatever the resumed copy does not send again stays zero.
    let zeros = Bytes::from(vec![0u8; have as usize]);
    fs.write_file(&part, zeros, None, None).await.unwrap();

    let mut resume = upload(&source, world.a, &target, ConflictPolicy::Resume);
    resume.verify = false;
    let second = world.engine.start(resume).await.unwrap();
    let done = wait_finished(world.engine.as_ref(), second, LIMIT).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    assert!(matches!(
        fs.stat(&part).await,
        Err(moorline_api::KError::NotFound(_))
    ));

    let back = local_dir.path().join("back.bin");
    let download = TransferSpec {
        source: Endpoint::Remote {
            host: world.a,
            path: target.clone(),
        },
        destination: Endpoint::Local {
            path: back.to_string_lossy().into_owned(),
        },
        recursive: false,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: false,
    };
    let id = world.engine.start(download).await.unwrap();
    assert_eq!(
        wait_finished(world.engine.as_ref(), id, LIMIT).await.state,
        TransferState::Done
    );
    let resumed_from = have - RESUME_BACKOFF;
    let (copy_tail, skipped_zero) = split_check(&back, resumed_from);
    let (source_tail, _) = split_check(&source, resumed_from);
    assert!(
        skipped_zero,
        "the first {resumed_from} bytes were not sent again"
    );
    assert_eq!(copy_tail, source_tail, "the rest came from the source");
    assert_ne!(sha256_file(&back), sha256_file(&source));
    println!("cut after {have} bytes, resumed from {resumed_from} of {SIZE}");
    fs.remove(&root, true).await.unwrap();
}
