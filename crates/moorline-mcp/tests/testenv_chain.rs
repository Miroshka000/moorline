//! What Claude Code does on the testenv through the whole chain (see `chain/mod.rs`): lists the
//! app's tools, checks a host, reads logs, moves a file from this machine and between the
//! targets, and moves an image. Remote files and images are named `i3-*` and removed after.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-mcp -- --ignored

mod chain;
mod common;

use chain::support::{TARGET_A, TARGET_B};
use chain::{CLAUDE_CODE, Chain, run_id};
use moorline_api::agent::{AgentMode, ToolName};
use moorline_api::model::AuditOutcome;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::env::{ACTIVE_UNIT, APP_LOG, DOCKER_IMAGE};
use serde_json::{Value, json};
use std::sync::Arc;

const NOTE: &str = "deploy at 18:00\n";

/// A folder on both targets and a tag of the testenv image on target-a, for one test.
struct Scratch {
    root: String,
    image: String,
}

impl Scratch {
    async fn make(chain: &Chain) -> Self {
        let run = run_id();
        let scratch = Self {
            root: format!("/tmp/i3-chain-{run}"),
            image: format!("i3-busybox:{run}"),
        };
        for host in [TARGET_A, TARGET_B] {
            let made = chain
                .e2e
                .sh(host, &format!("mkdir -p {}", scratch.root))
                .await;
            assert_eq!(made.exit_code, Some(0), "{host}: {made:?}");
        }
        let tag = format!("docker tag {DOCKER_IMAGE} {}", scratch.image);
        let tagged = chain.e2e.sh(TARGET_A, &tag).await;
        assert_eq!(tagged.exit_code, Some(0), "{tagged:?}");
        scratch
    }

    async fn remove(self, chain: &Chain) {
        let clean = format!("docker rmi {}; rm -rf {}", self.image, self.root);
        for host in [TARGET_A, TARGET_B] {
            let cleaned = chain.e2e.sh(host, &clean).await;
            assert_eq!(cleaned.exit_code, Some(0), "{host}: {cleaned:?}");
        }
    }
}

fn lines(text: &Value) -> Vec<String> {
    let text = text["text"].as_str().unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

async fn lists_the_apps_tools_and_hosts(chain: &Chain) {
    let tools = chain.bridge.client.list_all_tools().await.unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    let catalog: Vec<&str> = ToolName::ALL.iter().map(|tool| tool.as_str()).collect();
    assert_eq!(names, catalog, "the app's catalog, in its order");
    let hosts = chain.ok("hosts_list", json!({})).await;
    let labels: Vec<&str> = hosts
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|host| host["label"].as_str())
        .collect();
    assert!(
        labels.contains(&TARGET_A) && labels.contains(&TARGET_B),
        "{hosts}"
    );
}

async fn checks_a_host_and_reads_logs(chain: &Chain) {
    let status = chain.ok("host_status", json!({"host": TARGET_A})).await;
    let os = status["os"].as_str().unwrap_or_default();
    assert!(os.contains("Debian"), "{status}");
    assert_eq!(status["docker_available"], true, "{status}");
    let journal =
        json!({"host": TARGET_A, "source": {"source": "journal", "unit": ACTIVE_UNIT}, "lines": 2});
    assert_eq!(lines(&chain.ok("logs", journal).await).len(), 2);
    let file = json!({"host": TARGET_A, "source": {"source": "file", "path": APP_LOG}, "lines": 1, "grep": "request 42"});
    let found = lines(&chain.ok("logs", file).await);
    assert!(
        found.len() == 1 && found[0].contains("request 429 handled"),
        "{found:?}"
    );
}

/// From this machine to target-a (its side asks, the app allows), then on to target-b (reads and
/// writes in "auto edits" ask nobody).
async fn moves_a_file(chain: &Chain, root: &str, approver: &ScriptedApprover) {
    let here = tempfile::tempdir().unwrap();
    let notes = here.path().join("notes.txt");
    std::fs::write(&notes, NOTE).unwrap();
    let up = format!("{root}/notes.txt");
    let local = json!({"type": "local", "path": notes.to_string_lossy()});
    let on_a = json!({"type": "remote", "host": TARGET_A, "path": up});
    let id = chain
        .ok(
            "transfer",
            json!({"source": local, "destination": on_a, "verify": true}),
        )
        .await;
    chain.wait_transfer(&id).await;
    let asked = approver.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let question = (asked[0].client.as_str(), asked[0].tool);
    assert_eq!(question, (CLAUDE_CODE, ToolName::Transfer));
    let copy = format!("{root}/notes-copy.txt");
    let on_b = json!({"type": "remote", "host": TARGET_B, "path": copy});
    let id = chain
        .ok(
            "transfer",
            json!({"source": on_a, "destination": on_b, "verify": true}),
        )
        .await;
    chain.wait_transfer(&id).await;
    let read = chain
        .ok("fs_read", json!({"host": TARGET_B, "path": copy}))
        .await;
    assert_eq!(read["content"], NOTE, "{read}");
}

async fn moves_an_image(chain: &Chain, image: &str) {
    let req = json!({"from": TARGET_A, "to": TARGET_B, "image": image});
    let job = chain.ok("docker_image_transfer", req).await;
    let done = chain.wait_job(&job).await;
    assert_eq!(done["result"]["exit_code"], 0, "{done}");
    let stdout = done["stdout"].as_str().unwrap_or_default();
    assert!(stdout.contains(&format!("Loaded image: {image}")), "{done}");
    let images = chain.ok("docker_images", json!({"host": TARGET_B})).await;
    let (repository, tag) = image.split_once(':').unwrap();
    let loaded = images
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["repository"] == repository && i["tag"] == tag);
    assert!(loaded, "{images}");
}

/// Every call is in the app's audit log under Claude Code's name, the approved one as such.
async fn the_audit_names_claude_code(chain: &Chain) {
    let audit = chain.e2e.audit_records().await;
    assert!(audit.iter().all(|record| record.client == CLAUDE_CODE));
    let outcome = |tool: &str| {
        let record = audit.iter().find(|record| record.tool == tool);
        record.map(|record| record.outcome.clone())
    };
    assert_eq!(outcome("host_status"), Some(AuditOutcome::Ok));
    assert_eq!(outcome("logs"), Some(AuditOutcome::Ok));
    assert_eq!(outcome("transfer"), Some(AuditOutcome::ApprovedByUser));
    assert_eq!(outcome("docker_image_transfer"), Some(AuditOutcome::Ok));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn claude_code_checks_a_host_reads_logs_and_moves_a_file_and_an_image() {
    let approver = Arc::new(ScriptedApprover::allowing());
    let chain = Chain::start(AgentMode::AutoEdits, approver.clone()).await;
    let scratch = Scratch::make(&chain).await;
    lists_the_apps_tools_and_hosts(&chain).await;
    checks_a_host_and_reads_logs(&chain).await;
    moves_a_file(&chain, &scratch.root, &approver).await;
    moves_an_image(&chain, &scratch.image).await;
    let asked = approver.requests().len();
    assert_eq!(asked, 1, "only the file on this machine asked");
    the_audit_names_claude_code(&chain).await;
    scratch.remove(&chain).await;
    chain.stop().await;
}
