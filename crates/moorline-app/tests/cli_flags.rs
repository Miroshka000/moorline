//! `moorline --version` and `--help` print and exit instead of opening the window. Fake builds
//! only: if a regression opens the window anyway, it must not touch a real installation.
#![cfg(feature = "fake")]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Longest a print-and-exit may take on a loaded machine; a window would never exit by itself.
const LIMIT: Duration = Duration::from_secs(30);

fn run(flag: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_moorline"))
        .arg(flag)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let started = Instant::now();
    while child
        .try_wait()
        .expect("the child can be waited for")
        .is_none()
    {
        if started.elapsed() > LIMIT {
            let _already_gone = child.kill();
            panic!("`moorline {flag}` did not exit: it opened the window");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().expect("the output")
}

#[test]
fn version_prints_and_exits() {
    let output = run("--version");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.trim(),
        format!("moorline {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_prints_and_exits() {
    let output = run("--help");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--headless-agent"), "{stdout}");
}
