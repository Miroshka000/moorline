//! e2e of `SftpTransferEngine` against the docker testenv (target-a and target-b): the
//! `transfer_engine` conformance suite between two servers, a 200 MB file up and back, a folder
//! from target-a to target-b, and a tree with a symlink that points outside it. Remote files live
//! in `/tmp/r3-sftp-*` folders that the tests remove. Timings print with `--nocapture`.
//!
//!   docker compose -f testenv/docker-compose.yml up -d --build --wait
//!   MOORLINE_TESTENV_PROJECT=<project> cargo test -p moorline-sftp -- --ignored --nocapture

mod support;

use bytes::Bytes;
use moorline_api::ids::{HostId, TransferId};
use moorline_api::settings::Settings;
use moorline_api::sftp::{
    ConflictPolicy, Endpoint, FileKind, RemoteFs, TransferEngine, TransferProgress, TransferSpec,
    TransferState,
};
use moorline_testkit::conformance::{RemoteSide, TransferFixture, transfer_engine};
use std::path::Path;
use std::time::{Duration, Instant};
use support::data::{sha256_file, write_big_file};
use support::env_world::EnvWorld;
use support::world::wait_finished;

/// The big-file check of PLAN.md: 200 MB.
const BIG_FILE_BYTES: u64 = 200 * 1000 * 1000;
const LIMIT: Duration = Duration::from_secs(600);

fn remote(host: HostId, path: &str) -> Endpoint {
    Endpoint::Remote {
        host,
        path: path.to_owned(),
    }
}

fn local(path: &Path) -> Endpoint {
    Endpoint::Local {
        path: path.to_string_lossy().into_owned(),
    }
}

fn spec(source: Endpoint, destination: Endpoint, recursive: bool) -> TransferSpec {
    TransferSpec {
        source,
        destination,
        recursive,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: false,
    }
}

async fn run(world: &EnvWorld, spec: TransferSpec) -> (TransferId, TransferProgress, Duration) {
    let started = Instant::now();
    let id = world.engine.start(spec).await.unwrap();
    let done = wait_finished(world.engine.as_ref(), id, LIMIT).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    (id, done, started.elapsed())
}

fn mb_per_sec(bytes: u64, elapsed: Duration) -> f64 {
    bytes as f64 / 1e6 / elapsed.as_secs_f64()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn transfer_engine_conformance_between_two_servers() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_a, fs_a) = world.fs(world.a).await;
    let (_b, fs_b) = world.fs(world.b).await;
    let dir_a = world.scratch(fs_a.as_ref(), "conformance").await;
    let dir_b = world.scratch(fs_b.as_ref(), "conformance").await;
    let local_dir = tempfile::tempdir().unwrap();
    let fixture = TransferFixture {
        engine: world.engine.as_ref(),
        events: &world.fake.core.events,
        a: RemoteSide {
            host: world.a,
            fs: fs_a.as_ref(),
            dir: &dir_a,
        },
        b: RemoteSide {
            host: world.b,
            fs: fs_b.as_ref(),
            dir: &dir_b,
        },
        local_dir: local_dir.path(),
    };
    transfer_engine(&fixture).await;
    fs_a.remove(&dir_a, true).await.unwrap();
    fs_b.remove(&dir_b, true).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_200_mb_file_goes_up_and_back_unchanged() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_a, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "big").await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("big.bin");
    let expected = write_big_file(&source, BIG_FILE_BYTES, 21);
    let remote_path = format!("{root}/big.bin");
    let (_, up, up_time) = run(
        &world,
        spec(local(&source), remote(world.a, &remote_path), false),
    )
    .await;
    assert_eq!(up.bytes_done, BIG_FILE_BYTES);
    let back = local_dir.path().join("back.bin");
    let (_, _, down_time) = run(
        &world,
        spec(remote(world.a, &remote_path), local(&back), false),
    )
    .await;
    assert_eq!(sha256_file(&back), expected, "SHA-256 after the round trip");
    println!(
        "200 MB: up {:.1} MB/s ({up_time:?}), down {:.1} MB/s ({down_time:?})",
        mb_per_sec(BIG_FILE_BYTES, up_time),
        mb_per_sec(BIG_FILE_BYTES, down_time)
    );
    fs.remove(&root, true).await.unwrap();
}

/// `dir/{a.txt, sub/b.bin, sub/deeper/c.txt, empty/}`.
async fn make_tree(fs: &dyn RemoteFs, dir: &str) {
    fs.mkdir(&format!("{dir}/sub/deeper"), true).await.unwrap();
    fs.mkdir(&format!("{dir}/empty"), true).await.unwrap();
    let files = [
        ("a.txt", Bytes::from_static(b"alpha")),
        (
            "sub/b.bin",
            Bytes::from(support::data::content(700 * 1024, 22)),
        ),
        ("sub/deeper/c.txt", Bytes::from_static(b"gamma")),
    ];
    for (name, data) in files {
        fs.write_file(&format!("{dir}/{name}"), data, None, None)
            .await
            .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_folder_is_copied_from_target_a_to_target_b() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_a, fs_a) = world.fs(world.a).await;
    let (_b, fs_b) = world.fs(world.b).await;
    let root_a = world.scratch(fs_a.as_ref(), "tree").await;
    let root_b = world.scratch(fs_b.as_ref(), "tree").await;
    let tree = format!("{root_a}/tree");
    make_tree(fs_a.as_ref(), &tree).await;
    let copy = format!("{root_b}/copy");
    let (_, done, _) = run(
        &world,
        spec(remote(world.a, &tree), remote(world.b, &copy), true),
    )
    .await;
    assert_eq!(done.files_total, 3);
    for name in ["a.txt", "sub/b.bin", "sub/deeper/c.txt"] {
        let original = fs_a
            .read_range(&format!("{tree}/{name}"), 0, u64::MAX >> 1)
            .await
            .unwrap();
        let copied = fs_b
            .read_range(&format!("{copy}/{name}"), 0, u64::MAX >> 1)
            .await
            .unwrap();
        assert_eq!(original, copied, "{name}");
    }
    assert_eq!(
        fs_b.stat(&format!("{copy}/empty")).await.unwrap().kind,
        FileKind::Dir
    );
    fs_a.remove(&root_a, true).await.unwrap();
    fs_b.remove(&root_b, true).await.unwrap();
}

/// Every file and link under `root` on this machine, as `/`-separated paths relative to it.
fn local_files(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                dirs.push(entry.path());
                continue;
            }
            let relative = entry.path().strip_prefix(root).unwrap().to_owned();
            found.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_link_pointing_out_of_a_copied_tree_is_not_followed() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_a, fs_a) = world.fs(world.a).await;
    let (_b, fs_b) = world.fs(world.b).await;
    let root_a = world.scratch(fs_a.as_ref(), "links").await;
    let root_b = world.scratch(fs_b.as_ref(), "links").await;
    let (outside, tree) = (format!("{root_a}/outside"), format!("{root_a}/tree"));
    fs_a.mkdir(&outside, true).await.unwrap();
    let secret = Bytes::from_static(b"must not be copied");
    fs_a.write_file(&format!("{outside}/secret.txt"), secret, None, None)
        .await
        .unwrap();
    make_tree(fs_a.as_ref(), &tree).await;
    fs_a.symlink(&outside, &format!("{tree}/sub/out"))
        .await
        .unwrap();

    let copy = format!("{root_b}/copy");
    run(
        &world,
        spec(remote(world.a, &tree), remote(world.b, &copy), true),
    )
    .await;
    let link = fs_b.stat(&format!("{copy}/sub/out")).await.unwrap();
    assert_eq!(
        link.kind,
        FileKind::Symlink,
        "between servers the link stays a link"
    );
    assert_eq!(link.symlink_target.as_deref(), Some(outside.as_str()));
    let through = fs_b.stat(&format!("{copy}/sub/out/secret.txt")).await;
    assert!(
        matches!(through, Err(moorline_api::KError::NotFound(_))),
        "the linked folder was not copied: {through:?}"
    );
    let listed = fs_b.list(&root_b).await.unwrap();
    let names: Vec<_> = listed.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["copy"], "nothing but the copy on target-b");

    let local_dir = tempfile::tempdir().unwrap();
    let down = local_dir.path().join("tree");
    let (_, done, _) = run(&world, spec(remote(world.a, &tree), local(&down), true)).await;
    assert_eq!(done.files_total, 3);
    // symlink_metadata, not exists(): a dangling link would pass `!exists()` too.
    let out = std::fs::symlink_metadata(down.join("sub").join("out"));
    assert!(
        out.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),
        "the link is left out on this machine, neither a link nor a folder"
    );
    let mut copied = local_files(&down);
    copied.sort();
    assert_eq!(copied, ["a.txt", "sub/b.bin", "sub/deeper/c.txt"]);
    assert_eq!(done.skipped, [format!("{tree}/sub/out")]);
    assert_eq!(done.skipped_total, 1);
    fs_a.remove(&root_a, true).await.unwrap();
    fs_b.remove(&root_b, true).await.unwrap();
}
