//! Changes to the audit log made straight in the SQLite file, without the vault key, beyond the
//! conformance suite: removing the chain head, alone or with every record, never reads as an
//! intact log, and appending does not quietly start a new chain over it.

mod support;

use chrono::Utc;
use moorline_api::KError;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::AuditVerification;
use support::TestVault;

fn record(n: u64) -> NewAuditEntry {
    NewAuditEntry {
        at: Utc::now(),
        client: "claude-code".into(),
        tool: "exec".into(),
        hosts: Vec::new(),
        args_summary: format!("uptime #{n}"),
        outcome: AuditOutcome::Ok,
    }
}

async fn with_entries(count: u64) -> TestVault {
    let tv = TestVault::unlocked().await;
    for n in 1..=count {
        tv.parts.audit.append(record(n)).await.unwrap();
    }
    tv
}

fn remove_head(tv: &TestVault) {
    let removed = tv
        .raw()
        .execute("DELETE FROM meta WHERE key = 'audit_head'", [])
        .unwrap();
    assert_eq!(removed, 1, "a vault keeps its audit head in meta");
}

/// Appending over a missing head fails with a clear error instead of starting a new chain.
async fn assert_append_refused(tv: &TestVault) {
    let appended = tv.parts.audit.append(record(99)).await;
    let Err(KError::Internal(message)) = &appended else {
        panic!("append over a missing head: {appended:?}");
    };
    assert!(message.contains("audit log has no head"), "{message}");
}

#[tokio::test]
async fn a_new_vault_starts_an_empty_chain() {
    let tv = TestVault::unlocked().await;
    let audit = &tv.parts.audit;
    assert_eq!(
        audit.verify().await.unwrap(),
        AuditVerification::Intact { entries: 0 }
    );
    assert_eq!(audit.append(record(1)).await.unwrap().seq, 1);
    assert_eq!(
        audit.verify().await.unwrap(),
        AuditVerification::Intact { entries: 1 }
    );
}

#[tokio::test]
async fn wiping_every_record_and_the_head_is_detected() {
    let tv = with_entries(3).await;
    tv.raw().execute("DELETE FROM audit", []).unwrap();
    remove_head(&tv);
    assert_eq!(
        tv.parts.audit.verify().await.unwrap(),
        AuditVerification::BrokenAt { seq: 0 }
    );
    assert!(tv.parts.audit.tail(10, None).await.unwrap().is_empty());
    assert_append_refused(&tv).await;
    assert_eq!(
        tv.parts.audit.verify().await.unwrap(),
        AuditVerification::BrokenAt { seq: 0 },
        "a refused append leaves the evidence as it was"
    );
}

#[tokio::test]
async fn removing_the_head_of_a_new_vault_is_detected() {
    let tv = TestVault::unlocked().await;
    remove_head(&tv);
    assert_eq!(
        tv.parts.audit.verify().await.unwrap(),
        AuditVerification::BrokenAt { seq: 0 }
    );
    assert_append_refused(&tv).await;
}

#[tokio::test]
async fn an_older_head_put_back_is_detected_and_not_appended_over() {
    let tv = with_entries(1).await;
    let head_sql = "SELECT value FROM meta WHERE key = 'audit_head'";
    let old_head: Vec<u8> = tv.raw().query_row(head_sql, [], |r| r.get(0)).unwrap();
    for n in 2..=3 {
        tv.parts.audit.append(record(n)).await.unwrap();
    }
    tv.raw()
        .execute(
            "UPDATE meta SET value = ?1 WHERE key = 'audit_head'",
            [old_head],
        )
        .unwrap();
    assert_eq!(
        tv.parts.audit.verify().await.unwrap(),
        AuditVerification::BrokenAt { seq: 2 }
    );
    let appended = tv.parts.audit.append(record(4)).await;
    let Err(KError::Internal(message)) = &appended else {
        panic!("append over an older head: {appended:?}");
    };
    assert!(message.contains("past its head"), "{message}");
}

#[tokio::test]
async fn removing_only_the_head_is_detected() {
    let tv = with_entries(3).await;
    remove_head(&tv);
    assert_eq!(
        tv.parts.audit.verify().await.unwrap(),
        AuditVerification::BrokenAt { seq: 3 }
    );
    assert_eq!(tv.parts.audit.tail(10, None).await.unwrap().len(), 3);
    assert_append_refused(&tv).await;
}
