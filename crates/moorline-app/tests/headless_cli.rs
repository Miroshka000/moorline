//! The `moorline` binary started the way the bridge starts it: `--headless-agent`, no window.
//! Fake builds only: they keep their files in a scratch folder, never in the user's.
#![cfg(feature = "fake")]

use std::process::Command;
use std::time::{Duration, Instant};

/// Longest a headless start may take on a loaded machine.
const START_LIMIT: Duration = Duration::from_secs(60);

#[test]
fn headless_agent_prepares_the_token_and_says_why_it_cannot_serve_yet() {
    let started = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_moorline"))
        .arg("--headless-agent")
        .env("RUST_LOG", "info")
        .output();
    let Ok(output) = output else {
        panic!("the binary did not start");
    };
    assert!(started.elapsed() < START_LIMIT, "no window, no waiting");
    let stderr = String::from_utf8_lossy(&output.stderr);
    // Round 1: the bridge library is wired in round 2, so serving ends with that reason.
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("round 2"), "{stderr}");
    assert!(
        stderr.contains("headless: the vault stays locked"),
        "{stderr}"
    );
    let token = std::env::temp_dir()
        .join("moorline-fake")
        .join("config")
        .join("agent.token");
    let contents = std::fs::read(&token).unwrap_or_default();
    assert_eq!(contents.len(), 64, "a hex token exists for the bridge");
    assert!(
        !stderr.contains(&String::from_utf8_lossy(&contents).into_owned()),
        "never logged"
    );
}
