//! e2e of memory (PLAN.md P2): while copying, the process holds less than 64 MB over its
//! baseline per connection. A test binary of its own, so the process's peak counter belongs to
//! this test. The figures print with `--nocapture`.
//!
//!   MOORLINE_TESTENV_PROJECT=<project> cargo test -p moorline-sftp --test e2e_memory -- --ignored --nocapture

mod support;

use moorline_api::ids::HostId;
use moorline_api::settings::Settings;
use moorline_api::sftp::{ConflictPolicy, Endpoint, TransferEngine, TransferSpec, TransferState};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use support::data::write_big_file;
use support::env_world::EnvWorld;
use support::rss::resident;
use support::world::wait_finished;

const SIZE: u64 = 512 * 1024 * 1024;
/// The limit of PLAN.md, per connection.
const PER_CONNECTION: u64 = 64 * 1000 * 1000;
const LIMIT: Duration = Duration::from_secs(900);

fn spec(source: Endpoint, destination: Endpoint) -> TransferSpec {
    TransferSpec {
        source,
        destination,
        recursive: false,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: false,
    }
}

fn remote(host: HostId, path: &str) -> Endpoint {
    Endpoint::Remote {
        host,
        path: path.to_owned(),
    }
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn memory_stays_bounded_while_copying() {
    if resident().is_none() {
        println!("resident memory cannot be read on this platform");
        return;
    }
    let world = EnvWorld::new(Settings::default()).await;
    let connections = u64::from(Settings::default().connections_per_host());
    let (_la, fs_a) = world.fs(world.a).await;
    let (_lb, fs_b) = world.fs(world.b).await;
    let root_a = world.scratch(fs_a.as_ref(), "memory").await;
    let root_b = world.scratch(fs_b.as_ref(), "memory").await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("big.bin");
    write_big_file(&source, SIZE, 41);
    let local = |name: &str| Endpoint::Local {
        path: local_dir.path().join(name).to_string_lossy().into_owned(),
    };

    let (baseline, _) = resident().unwrap();
    let highest = Arc::new(AtomicU64::new(baseline));
    let running = Arc::new(AtomicBool::new(true));
    let sampler = tokio::spawn({
        let (highest, running) = (Arc::clone(&highest), Arc::clone(&running));
        async move {
            while running.load(Ordering::SeqCst) {
                if let Some((now, _)) = resident() {
                    highest.fetch_max(now, Ordering::SeqCst);
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    });
    let at_a = format!("{root_a}/big.bin");
    let steps = [
        (
            "this machine -> target-a",
            spec(local("big.bin"), remote(world.a, &at_a)),
        ),
        (
            "target-a -> target-b",
            spec(
                remote(world.a, &at_a),
                remote(world.b, &format!("{root_b}/big.bin")),
            ),
        ),
        (
            "target-a -> this machine",
            spec(remote(world.a, &at_a), local("back.bin")),
        ),
    ];
    for (name, step) in steps {
        let id = world.engine.start(step).await.unwrap();
        let done = wait_finished(world.engine.as_ref(), id, LIMIT).await;
        assert_eq!(done.state, TransferState::Done, "{name}: {:?}", done.state);
        let sampled = highest.load(Ordering::SeqCst);
        println!(
            "{name}: highest sample {:.1} MB over the baseline",
            mb(sampled - baseline)
        );
    }
    running.store(false, Ordering::SeqCst);
    sampler.await.unwrap();
    let (_, peak) = resident().unwrap();
    let over = peak.saturating_sub(baseline);
    println!(
        "baseline {:.1} MB, peak {:.1} MB: {:.1} MB over it, limit {:.0} MB ({connections} connections per host)",
        mb(baseline),
        mb(peak),
        mb(over),
        mb(PER_CONNECTION * connections)
    );
    assert!(
        over < PER_CONNECTION * connections,
        "{:.1} MB over the baseline",
        mb(over)
    );
    fs_a.remove(&root_a, true).await.unwrap();
    fs_b.remove(&root_b, true).await.unwrap();
}
