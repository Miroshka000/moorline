//! The audit log never gives one MCP client a way to guess what another wrote: no hash of the
//! text `fs_write` sent (docs/security/findings.md, I5-05). A short password hashes to a value
//! anyone with `audit_tail` can look up offline, which is why `fs_read` already hides `sha256`
//! when it redacts.

mod security_support;

use moorline_api::agent::ToolName;
use moorline_testkit::ScriptedApprover;
use security_support::Rig;
use serde_json::json;
use sha2::{Digest, Sha256};

/// A secret short enough to find from its hash.
const WRITTEN: &str = "DB_PASSWORD=i5-hunter2\n";
const FILE: &str = "/tmp/i5-audit/.env";

#[tokio::test]
#[should_panic(expected = "open finding I5-05")]
async fn audit_tail_shows_no_hash_of_written_text() {
    let rig = Rig::new(ScriptedApprover::denying());
    let write = json!({"host": "staging", "path": FILE, "content": WRITTEN, "create_dirs": true});
    rig.call_as("i5-writer", ToolName::FsWrite, write)
        .await
        .expect("`staging` asks nothing: the write runs");
    let tail = rig
        .call_as("i5-other-client", ToolName::AuditTail, json!({"limit": 20}))
        .await
        .expect("audit_tail")
        .to_string();
    assert!(tail.contains(FILE), "the write was audited: {tail}");
    let hash: String = Sha256::digest(WRITTEN.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert!(
        !tail.contains(&hash),
        "open finding I5-05: another client reads the sha256 of the written text: {tail}"
    );
}
