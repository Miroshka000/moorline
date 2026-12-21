//! e2e on the testenv: `transfer` through the agent and the real transfer engine. A file goes up
//! from this machine to target-a, a folder from target-a to target-b and back down here. Sides
//! on this machine ask while local access is "ask" and stop asking in "auto"; the hosts are in
//! `Bypass`, so remote sides never ask. Remote files live in `/tmp/i3-transfer-*`, removed after.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored

mod support;

use moorline_api::agent::{LocalAccessMode, ToolName};
use moorline_testkit::ScriptedApprover;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use support::{E2e, TARGET_A, TARGET_B};

const TRANSFER_WAIT: Duration = Duration::from_secs(120);

fn local(path: &Path) -> Value {
    json!({"type": "local", "path": path.to_string_lossy()})
}

fn remote(host: &str, path: &str) -> Value {
    json!({"type": "remote", "host": host, "path": path})
}

/// Starts a transfer and waits until it is done.
async fn transfer(e2e: &E2e, source: Value, destination: Value, recursive: bool) -> Value {
    let req = json!({"source": source, "destination": destination, "recursive": recursive, "verify": true});
    let id = e2e.call(ToolName::Transfer, req).await.unwrap();
    e2e.wait_transfer(&id, TRANSFER_WAIT).await
}

async fn remote_text(e2e: &E2e, host: &str, path: &str) -> String {
    let read = json!({"host": host, "path": path});
    let page = e2e.call(ToolName::FsRead, read).await.unwrap();
    page["content"].as_str().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn files_and_folders_move_between_this_machine_and_both_targets() {
    let e2e = E2e::start(ScriptedApprover::allowing()).await;
    let run = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
    let root = format!("/tmp/i3-transfer-{run}");
    let made = e2e
        .sh(
            TARGET_A,
            &format!("mkdir -p {root}/up {root}/tree/sub && printf alpha > {root}/tree/a.txt && printf gamma > {root}/tree/sub/c.txt"),
        )
        .await;
    assert_eq!(made.exit_code, Some(0), "{made:?}");
    e2e.sh(TARGET_B, &format!("mkdir -p {root}")).await;
    let here = tempfile::tempdir().unwrap();
    let report = here.path().join("report.txt");
    std::fs::write(&report, "uptime 42 days\n").unwrap();

    let up = format!("{root}/up/report.txt");
    let done = transfer(&e2e, local(&report), remote(TARGET_A, &up), false).await;
    assert_eq!(
        (&done["files_done"], &done["bytes_done"]),
        (&json!(1), &json!(15))
    );
    assert_eq!(remote_text(&e2e, TARGET_A, &up).await, "uptime 42 days\n");
    let asked = e2e.approver.requests();
    assert_eq!(asked.len(), 1, "the file on this machine asks: {asked:?}");
    assert_eq!(asked[0].tool, ToolName::Transfer);
    assert!(
        asked[0].detail.contains("report.txt"),
        "{}",
        asked[0].detail
    );

    let copy = format!("{root}/copy");
    let tree = format!("{root}/tree");
    let done = transfer(&e2e, remote(TARGET_A, &tree), remote(TARGET_B, &copy), true).await;
    assert_eq!(done["files_done"], 2, "{done}");
    assert_eq!(
        remote_text(&e2e, TARGET_B, &format!("{copy}/sub/c.txt")).await,
        "gamma"
    );
    assert_eq!(
        e2e.approver.requests().len(),
        1,
        "remote sides in Bypass do not ask"
    );

    let down = here.path().join("down");
    transfer(&e2e, remote(TARGET_B, &copy), local(&down), true).await;
    assert_eq!(
        std::fs::read_to_string(down.join("a.txt")).unwrap(),
        "alpha"
    );
    assert_eq!(
        std::fs::read_to_string(down.join("sub").join("c.txt")).unwrap(),
        "gamma"
    );
    assert_eq!(
        e2e.approver.requests().len(),
        2,
        "the folder on this machine asks"
    );

    e2e.update_settings(|settings| settings.local_access = LocalAccessMode::Auto)
        .await;
    let again = format!("{root}/up/again.txt");
    transfer(&e2e, local(&report), remote(TARGET_A, &again), false).await;
    assert_eq!(
        e2e.approver.requests().len(),
        2,
        "auto local access does not ask"
    );

    for host in [TARGET_A, TARGET_B] {
        let removed = e2e.sh(host, &format!("rm -rf {root}")).await;
        assert_eq!(removed.exit_code, Some(0), "{host}: {removed:?}");
    }
}
