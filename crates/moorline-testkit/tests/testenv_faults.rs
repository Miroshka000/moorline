//! e2e for the helpers that disturb the testenv: netem delay and dropping every SSH session of a
//! server. They live in their own test binary because cargo runs test binaries one at a time:
//! killing the sessions of `target-a` while `testenv.rs` runs would drop its ssh logins. Here the
//! two tests touch different servers, so they may run in parallel.
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! cargo test -p moorline-testkit -- --ignored

use moorline_testkit::env::{Server, TestEnv};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

async fn banner_time(env: &TestEnv, server: Server) -> Duration {
    let started = Instant::now();
    env.banner(server).await.unwrap();
    started.elapsed()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn netem_delays_a_server_until_cleared() {
    let env = TestEnv::from_env();
    let netem = env.netem(Server::TargetB, "delay 100ms").await.unwrap();
    let delayed = banner_time(&env, Server::TargetB).await;
    netem.off().await.unwrap();
    let cleared = banner_time(&env, Server::TargetB).await;
    assert!(
        delayed >= Duration::from_millis(150),
        "delayed: {delayed:?}"
    );
    assert!(cleared < Duration::from_millis(150), "cleared: {cleared:?}");

    // A test that panics with the guard alive leaves no delay behind.
    let panicking_env = env.clone();
    let panicked = tokio::spawn(async move {
        let _netem = panicking_env
            .netem(Server::TargetB, "delay 100ms")
            .await
            .unwrap();
        panic!("a failed measurement");
    })
    .await;
    assert!(panicked.is_err_and(|e| e.is_panic()));
    let after_panic = banner_time(&env, Server::TargetB).await;
    assert!(
        after_panic < Duration::from_millis(150),
        "after a panic: {after_panic:?}"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn killing_ssh_sessions_drops_open_connections() {
    let env = TestEnv::from_env();
    let mut stream = tokio::net::TcpStream::connect((env.host.as_str(), env.port(Server::TargetA)))
        .await
        .unwrap();
    let mut banner = [0u8; 8];
    stream.read_exact(&mut banner).await.unwrap();
    assert_eq!(&banner, b"SSH-2.0-");
    env.kill_ssh_sessions(Server::TargetA).await.unwrap();
    let mut rest = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut rest)).await;
    assert!(closed.is_ok(), "the connection was not dropped");
    assert!(
        env.banner(Server::TargetA)
            .await
            .unwrap()
            .starts_with("SSH-2.0-"),
        "sshd still listens"
    );
}
