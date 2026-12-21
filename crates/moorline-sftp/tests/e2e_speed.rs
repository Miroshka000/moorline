//! e2e of speed under latency (PLAN.md P2): with 50 ms of `tc netem` delay, 1000 files of
//! 100 KiB copy at least three times faster than with `parallel_files = 1`, and a 1 GiB file
//! goes faster over two connections than over one. Figures print with `--nocapture`; build with
//! `--release` for realistic numbers.
//!
//! Netem slows everyone on the server, so it is on only while measuring, on one server:
//! `MOORLINE_P2_SPEED_SERVER` = `bastion` (default), `target-a` or `target-b`. When other people
//! or agents share the testenv, run this on a private copy of that one server, e.g.
//!
//!   MOORLINE_TESTENV_PROJECT=p2-speed MOORLINE_TESTENV_BASTION_PORT=24221 \
//!     docker compose -p p2-speed -f testenv/docker-compose.yml up -d --build --wait bastion
//!   MOORLINE_TESTENV_PROJECT=p2-speed MOORLINE_TESTENV_BASTION_PORT=24221 \
//!     cargo test --release -p moorline-sftp --test e2e_speed -- --ignored --nocapture --test-threads 1
//!   docker compose -p p2-speed -f testenv/docker-compose.yml down -v --rmi local

mod support;

use moorline_api::ids::HostId;
use moorline_api::settings::{Settings, SettingsStore};
use moorline_api::sftp::{ConflictPolicy, Endpoint, TransferEngine, TransferSpec, TransferState};
use moorline_testkit::env::{Server, TestEnv};
use std::path::Path;
use std::time::{Duration, Instant};
use support::data::{content, write_big_file};
use support::env_world::EnvWorld;
use support::world::wait_finished;

const DELAY: &str = "delay 50ms";
const SMALL_FILES: usize = 1000;
const SMALL_FILE_BYTES: usize = 100 * 1024;
const BIG_FILE_BYTES: u64 = 1024 * 1024 * 1024;
const LIMIT: Duration = Duration::from_secs(1800);

fn speed_server() -> Server {
    match std::env::var("MOORLINE_P2_SPEED_SERVER").as_deref() {
        Ok("target-a") => Server::TargetA,
        Ok("target-b") => Server::TargetB,
        _ => Server::Bastion,
    }
}

/// Netem on one server; cleared on [`Netem::off`], or when dropped (also by a failed assert).
struct Netem {
    env: TestEnv,
    server: Server,
    on: bool,
}

impl Netem {
    async fn on(env: &TestEnv, server: Server, rule: &str) -> Self {
        env.set_netem(server, rule).await.expect("netem");
        Self {
            env: env.clone(),
            server,
            on: true,
        }
    }

    async fn off(mut self) {
        self.env
            .clear_netem(self.server)
            .await
            .expect("clearing netem");
        self.on = false;
    }
}

impl Drop for Netem {
    fn drop(&mut self) {
        if !self.on {
            return;
        }
        let compose = self.env.dir().join("docker-compose.yml");
        let cleared = std::process::Command::new("docker")
            .args(["compose", "-p", &self.env.project, "-f"])
            .arg(compose)
            .args(["exec", "-T", self.server.name(), "sh", "-c"])
            .arg("tc qdisc del dev eth0 root 2>/dev/null || true")
            .status();
        if !cleared.is_ok_and(|status| status.success()) {
            eprintln!("could not clear netem on {}", self.server.name());
        }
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

fn local(path: &Path) -> Endpoint {
    Endpoint::Local {
        path: path.to_string_lossy().into_owned(),
    }
}

fn remote(host: HostId, path: &str) -> Endpoint {
    Endpoint::Remote {
        host,
        path: path.to_owned(),
    }
}

async fn timed(world: &EnvWorld, spec: TransferSpec) -> Duration {
    let started = Instant::now();
    let id = world.engine.start(spec).await.unwrap();
    let done = wait_finished(world.engine.as_ref(), id, LIMIT).await;
    assert_eq!(done.state, TransferState::Done, "{:?}", done.state);
    started.elapsed()
}

async fn with(world: &EnvWorld, change: impl FnOnce(&mut Settings)) {
    let mut settings = Settings::default();
    change(&mut settings);
    world.fake.settings.update(settings).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "needs testenv"]
async fn small_files_copy_three_times_faster_in_parallel() {
    let server = speed_server();
    let world = EnvWorld::on(Settings::default(), [server, server]).await;
    let (_lease, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "speed-files").await;
    let local_dir = tempfile::tempdir().unwrap();
    let files = local_dir.path().join("files");
    std::fs::create_dir(&files).unwrap();
    for n in 0..SMALL_FILES {
        std::fs::write(
            files.join(format!("{n:04}.bin")),
            content(SMALL_FILE_BYTES, n as u64),
        )
        .unwrap();
    }
    let netem = Netem::on(world.env(), server, DELAY).await;
    with(&world, |s| s.transfer_parallel_files = 1).await;
    let serial = timed(
        &world,
        spec(
            local(&files),
            remote(world.a, &format!("{root}/serial")),
            true,
        ),
    )
    .await;
    with(&world, |_| {}).await;
    let parallel = timed(
        &world,
        spec(
            local(&files),
            remote(world.a, &format!("{root}/parallel")),
            true,
        ),
    )
    .await;
    with(&world, |s| s.transfer_parallel_files = 10).await;
    let widest = timed(
        &world,
        spec(
            local(&files),
            remote(world.a, &format!("{root}/widest")),
            true,
        ),
    )
    .await;
    netem.off().await;
    fs.remove(&root, true).await.unwrap();
    let defaults = Settings::default();
    println!(
        "{SMALL_FILES} x {} KiB with {DELAY} on {}: 1 file at a time {serial:.1?}, {} at a time {parallel:.1?} \
         ({:.1}x), 10 at a time {widest:.1?} ({:.1}x); {} connections",
        SMALL_FILE_BYTES / 1024,
        server.name(),
        defaults.parallel_files(),
        serial.as_secs_f64() / parallel.as_secs_f64(),
        serial.as_secs_f64() / widest.as_secs_f64(),
        defaults.connections_per_host(),
    );
    assert!(
        serial >= parallel * 3,
        "parallel {parallel:?} is not three times faster than serial {serial:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "needs testenv"]
async fn a_big_file_is_faster_over_two_connections() {
    let server = speed_server();
    let world = EnvWorld::on(Settings::default(), [server, server]).await;
    let (_lease, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "speed-big").await;
    let local_dir = tempfile::tempdir().unwrap();
    let source = local_dir.path().join("big.bin");
    write_big_file(&source, BIG_FILE_BYTES, 51);
    let mut figures = Vec::new();
    let netem = Netem::on(world.env(), server, DELAY).await;
    for connections in [1, 2] {
        with(&world, |s| s.transfer_connections_per_host = connections).await;
        let remote_path = format!("{root}/big-{connections}.bin");
        let up = timed(
            &world,
            spec(local(&source), remote(world.a, &remote_path), false),
        )
        .await;
        let back = local_dir.path().join(format!("back-{connections}.bin"));
        let down = timed(
            &world,
            spec(remote(world.a, &remote_path), local(&back), false),
        )
        .await;
        std::fs::remove_file(&back).unwrap();
        figures.push((connections, up, down));
    }
    netem.off().await;
    fs.remove(&root, true).await.unwrap();
    let mib = BIG_FILE_BYTES as f64 / (1024.0 * 1024.0);
    for (connections, up, down) in &figures {
        println!(
            "1 GiB with {DELAY} on {}, {connections} connection(s): up {up:.1?} ({:.1} MiB/s), down {down:.1?} ({:.1} MiB/s)",
            server.name(),
            mib / up.as_secs_f64(),
            mib / down.as_secs_f64()
        );
    }
    let (one, two) = (&figures[0], &figures[1]);
    assert!(
        two.1 < one.1,
        "upload: two connections {:?} vs one {:?}",
        two.1,
        one.1
    );
    assert!(
        two.2 < one.2,
        "download: two connections {:?} vs one {:?}",
        two.2,
        one.2
    );
}
