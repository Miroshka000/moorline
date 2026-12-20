//! Two connections append to the audit log at the same time, as the GUI and a headless instance
//! do: in one process, and from a second process. The chain stays whole and `seq` has no gaps.

mod support;

use chrono::Utc;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::{AuditLog, AuditVerification};
use moorline_vault::MemoryKeyStore;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use support::{MASTER, TestVault, secret};
use tokio::sync::broadcast;

const PER_WRITER: u64 = 40;
/// Folder of the vault the child process appends to.
const CHILD_DIR: &str = "MOORLINE_P4_AUDIT_CHILD_DIR";
/// File whose appearance tells the child to stop.
const CHILD_STOP: &str = "MOORLINE_P4_AUDIT_CHILD_STOP";
/// Upper bound of the child's appends, in case the parent never says stop.
const CHILD_MAX: u64 = 5_000;

fn record(client: &str, n: u64) -> NewAuditEntry {
    NewAuditEntry {
        at: Utc::now(),
        client: client.to_owned(),
        tool: "exec".into(),
        hosts: Vec::new(),
        args_summary: format!("{client} #{n}"),
        outcome: AuditOutcome::Ok,
    }
}

async fn append_many(log: Arc<dyn AuditLog>, client: &'static str, count: u64) -> Vec<u64> {
    let mut seqs = Vec::new();
    for n in 0..count {
        seqs.push(log.append(record(client, n)).await.unwrap().seq);
    }
    seqs
}

/// Appends with a short pause after each record, like agent tool calls arrive.
async fn append_paced(log: &dyn AuditLog, client: &'static str, count: u64) {
    for n in 0..count {
        log.append(record(client, n)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn assert_whole_chain(log: &dyn AuditLog, entries: u64) {
    let verified = log.verify().await.unwrap();
    assert_eq!(verified, AuditVerification::Intact { entries });
    let seqs: Vec<u64> = log
        .tail(usize::MAX, None)
        .await
        .unwrap()
        .iter()
        .map(|e| e.seq)
        .collect();
    assert_eq!(seqs, (1..=entries).rev().collect::<Vec<_>>());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_connections_append_at_once() {
    let tv = TestVault::unlocked().await;
    let other = tv.reopen().await;
    other.vault.unlock(secret(MASTER), false).await.unwrap();
    let (gui, headless) = tokio::join!(
        tokio::spawn(append_many(tv.parts.audit.clone(), "gui", PER_WRITER)),
        tokio::spawn(append_many(other.audit.clone(), "headless", PER_WRITER)),
    );
    let mut seqs: Vec<u64> = gui.unwrap().into_iter().chain(headless.unwrap()).collect();
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=2 * PER_WRITER).collect::<Vec<_>>());
    assert_whole_chain(&*tv.parts.audit, 2 * PER_WRITER).await;
    assert_whole_chain(&*other.audit, 2 * PER_WRITER).await;
}

/// The child half of `another_process_appends_at_the_same_time`; does nothing on its own.
#[tokio::test]
#[ignore = "helper: runs only as the child process of another test"]
async fn child_process_appends() {
    let (Ok(dir), Ok(stop)) = (std::env::var(CHILD_DIR), std::env::var(CHILD_STOP)) else {
        return;
    };
    let (events, _) = broadcast::channel(16);
    let keys = Arc::new(MemoryKeyStore::new());
    let parts = support::open(Path::new(&dir), &events, &keys).await;
    parts.vault.unlock(secret(MASTER), false).await.unwrap();
    for n in 0..CHILD_MAX {
        if Path::new(&stop).exists() {
            break;
        }
        parts.audit.append(record("child", n)).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_process_appends_at_the_same_time() {
    let tv = TestVault::unlocked().await;
    let stop = tv.dir.path().join("stop-child");
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "child_process_appends",
            "--exact",
            "--ignored",
            "--nocapture",
        ])
        .env(CHILD_DIR, tv.dir.path())
        .env(CHILD_STOP, &stop)
        .spawn()
        .unwrap();
    let log = tv.parts.audit.clone();
    let started = tokio::time::timeout(Duration::from_secs(60), async {
        while log.tail(1, None).await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(started.is_ok(), "the child never appended");
    append_paced(&*log, "parent", PER_WRITER).await;
    std::fs::write(&stop, b"").unwrap();
    assert!(child.wait().await.unwrap().success(), "the child failed");

    let all = log.tail(usize::MAX, None).await.unwrap();
    let total = u64::try_from(all.len()).unwrap();
    assert_whole_chain(&*log, total).await;
    let clients: Vec<&str> = all.iter().rev().map(|e| e.record.client.as_str()).collect();
    let first_parent = clients.iter().position(|c| *c == "parent").unwrap();
    let last_parent = clients.iter().rposition(|c| *c == "parent").unwrap();
    let child_between = clients[first_parent..last_parent].contains(&"child");
    assert!(
        child_between,
        "the two processes did not append at the same time: {clients:?}"
    );
}
