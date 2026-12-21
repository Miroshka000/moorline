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
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::{E2e, TARGET_A, TARGET_B};

const TRANSFER_WAIT: Duration = Duration::from_secs(120);
const REPORT: &str = "uptime 42 days\n";

/// What one test moves: `<root>/tree/{a.txt, sub/c.txt}` on target-a, an empty `<root>` on
/// target-b and a report in a folder on this machine.
struct Scratch {
    root: String,
    here: tempfile::TempDir,
    report: PathBuf,
}

impl Scratch {
    async fn make(e2e: &E2e) -> Self {
        let run = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
        let root = format!("/tmp/i3-transfer-{run}");
        let tree = format!(
            "mkdir -p {root}/up {root}/tree/sub && printf alpha > {root}/tree/a.txt \
             && printf gamma > {root}/tree/sub/c.txt"
        );
        let made = e2e.sh(TARGET_A, &tree).await;
        assert_eq!(made.exit_code, Some(0), "{made:?}");
        e2e.sh(TARGET_B, &format!("mkdir -p {root}")).await;
        let here = tempfile::tempdir().unwrap();
        let report = here.path().join("report.txt");
        std::fs::write(&report, REPORT).unwrap();
        Self { root, here, report }
    }

    async fn remove(self, e2e: &E2e) {
        for host in [TARGET_A, TARGET_B] {
            let removed = e2e.sh(host, &format!("rm -rf {}", self.root)).await;
            assert_eq!(removed.exit_code, Some(0), "{host}: {removed:?}");
        }
    }
}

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

fn questions(e2e: &E2e) -> usize {
    e2e.approver.requests().len()
}

async fn a_file_goes_up_and_its_side_asks(e2e: &E2e, s: &Scratch) {
    let up = format!("{}/up/report.txt", s.root);
    let done = transfer(e2e, local(&s.report), remote(TARGET_A, &up), false).await;
    let counted = (&done["files_done"], &done["bytes_done"]);
    assert_eq!(counted, (&json!(1), &json!(REPORT.len())), "{done}");
    assert_eq!(remote_text(e2e, TARGET_A, &up).await, REPORT);
    let asked = e2e.approver.requests();
    assert_eq!(asked.len(), 1, "the file on this machine asks: {asked:?}");
    assert_eq!(asked[0].tool, ToolName::Transfer);
    assert!(
        asked[0].detail.contains("report.txt"),
        "{}",
        asked[0].detail
    );
}

/// target-a → target-b (remote sides in Bypass ask nobody), then down here (this side asks).
async fn a_folder_goes_across_and_comes_down(e2e: &E2e, s: &Scratch) {
    let copy = format!("{}/copy", s.root);
    let tree = format!("{}/tree", s.root);
    let done = transfer(e2e, remote(TARGET_A, &tree), remote(TARGET_B, &copy), true).await;
    assert_eq!(done["files_done"], 2, "{done}");
    let copied = remote_text(e2e, TARGET_B, &format!("{copy}/sub/c.txt")).await;
    assert_eq!(copied, "gamma");
    assert_eq!(questions(e2e), 1, "remote sides in Bypass do not ask");

    let down = s.here.path().join("down");
    transfer(e2e, remote(TARGET_B, &copy), local(&down), true).await;
    let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
    assert_eq!(read(down.join("a.txt")), "alpha");
    assert_eq!(read(down.join("sub").join("c.txt")), "gamma");
    assert_eq!(questions(e2e), 2, "the folder on this machine asks");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn files_and_folders_move_between_this_machine_and_both_targets() {
    let e2e = E2e::start(ScriptedApprover::allowing()).await;
    let scratch = Scratch::make(&e2e).await;
    a_file_goes_up_and_its_side_asks(&e2e, &scratch).await;
    a_folder_goes_across_and_comes_down(&e2e, &scratch).await;

    e2e.update_settings(|settings| settings.local_access = LocalAccessMode::Auto)
        .await;
    let again = format!("{}/up/again.txt", scratch.root);
    transfer(
        &e2e,
        local(&scratch.report),
        remote(TARGET_A, &again),
        false,
    )
    .await;
    assert_eq!(questions(&e2e), 2, "auto local access does not ask");
    scratch.remove(&e2e).await;
}
