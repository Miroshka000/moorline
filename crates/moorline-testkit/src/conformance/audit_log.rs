//! `audit_log`: on an empty log. Rules: `seq` starts at 1 and has no gaps, also when appends
//! race; `mac` is 64 hex digits; records come back unchanged; `tail` is newest first, `limit`
//! caps it, `before_seq` pages back; `AuditAppended` follows each append; `verify` is `Intact`
//! with the entry count, `Truncated` when the tail is gone, `BrokenAt` the first changed record
//! (a changed record wins over a missing tail).

use super::{EventProbe, VaultFixture, expect_locked, ok};
use crate::fixtures::fixture_time;
use async_trait::async_trait;
use moorline_api::event::CoreEvent;
use moorline_api::ids::HostId;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::{AuditLog, AuditVerification};
use tokio::sync::broadcast;

const SUITE: &str = "audit_log";
/// Appends in the race of `concurrent_appends`.
const RACING_APPENDS: u64 = 8;

/// Damages the stored log the way an attacker with file access would. Implemented by the test
/// harness of each `AuditLog` (on the raw storage), so `verify` can be checked.
#[async_trait]
pub trait AuditTamper: Send + Sync {
    /// Changes the stored record `seq` without fixing its MAC.
    async fn alter(&self, seq: u64);
    /// Deletes the last `count` records, leaving the stored chain head alone.
    async fn drop_tail(&self, count: u64);
}

fn record(n: u64) -> NewAuditEntry {
    NewAuditEntry {
        at: fixture_time() + chrono::Duration::seconds(i64::try_from(n).unwrap_or(0)),
        client: "claude-code".into(),
        tool: "exec".into(),
        hosts: vec![HostId(uuid::Uuid::from_u128(u128::from(n)))],
        args_summary: format!("uptime #{n}"),
        outcome: if n.is_multiple_of(2) {
            AuditOutcome::Ok
        } else {
            AuditOutcome::DeniedByUser
        },
    }
}

/// Runs the `audit_log` suite on an empty log; `tamper` adds the `verify` checks.
pub async fn audit_log(
    log: &dyn AuditLog,
    fx: &VaultFixture<'_>,
    events: &broadcast::Sender<CoreEvent>,
    tamper: Option<&dyn AuditTamper>,
) {
    appends(log, events).await;
    tails(log).await;
    concurrent_appends(log).await;
    locked(log, fx).await;
    if let Some(tamper) = tamper {
        tampering(log, tamper).await;
    }
}

async fn appends(log: &dyn AuditLog, events: &broadcast::Sender<CoreEvent>) {
    let mut probe = EventProbe::new(events);
    let mut macs = Vec::new();
    for n in 1..=5 {
        let entry = ok(log.append(record(n)).await, "audit_log: append");
        assert_eq!(entry.seq, n, "{SUITE}: seq starts at 1 without gaps");
        assert_eq!(
            entry.record,
            record(n),
            "{SUITE}: the record is kept as given"
        );
        let hex = entry.mac.len() == 64 && entry.mac.chars().all(|c| c.is_ascii_hexdigit());
        assert!(hex, "{SUITE}: mac is HMAC-SHA256 in hex: {}", entry.mac);
        assert!(!macs.contains(&entry.mac), "{SUITE}: every mac differs");
        macs.push(entry.mac);
        probe
            .expect(
                "audit_log: AuditAppended",
                |e| matches!(e, CoreEvent::AuditAppended(a) if a.seq == n),
            )
            .await;
    }
}

async fn tails(log: &dyn AuditLog) {
    let seqs = |entries: Vec<moorline_api::model::AuditEntry>| {
        entries.iter().map(|e| e.seq).collect::<Vec<_>>()
    };
    assert_eq!(
        seqs(ok(log.tail(3, None).await, "audit_log: tail")),
        vec![5, 4, 3],
        "{SUITE}: tail is newest first"
    );
    assert_eq!(
        seqs(ok(log.tail(10, Some(3)).await, "audit_log: tail")),
        vec![2, 1],
        "{SUITE}: before_seq pages back"
    );
    assert!(
        ok(log.tail(0, None).await, "audit_log: tail").is_empty(),
        "{SUITE}: limit 0"
    );
    let all = ok(log.tail(100, None).await, "audit_log: tail");
    assert_eq!(seqs(all), vec![5, 4, 3, 2, 1]);
    let verified = ok(log.verify().await, "audit_log: verify");
    assert_eq!(
        verified,
        AuditVerification::Intact { entries: 5 },
        "{SUITE}: verify an intact log"
    );
}

async fn concurrent_appends(log: &dyn AuditLog) {
    let (a, b, c, d, e, f, g, h) = tokio::join!(
        log.append(record(10)),
        log.append(record(11)),
        log.append(record(12)),
        log.append(record(13)),
        log.append(record(14)),
        log.append(record(15)),
        log.append(record(16)),
        log.append(record(17)),
    );
    let mut seqs: Vec<u64> = [a, b, c, d, e, f, g, h]
        .into_iter()
        .map(|entry| ok(entry, "audit_log: racing append").seq)
        .collect();
    seqs.sort_unstable();
    assert_eq!(
        seqs,
        (6..6 + RACING_APPENDS).collect::<Vec<_>>(),
        "{SUITE}: racing appends get distinct seqs"
    );
    let verified = ok(log.verify().await, "audit_log: verify");
    assert_eq!(
        verified,
        AuditVerification::Intact {
            entries: 5 + RACING_APPENDS
        },
        "{SUITE}: the chain survives a race"
    );
}

async fn locked(log: &dyn AuditLog, fx: &VaultFixture<'_>) {
    fx.lock(SUITE).await;
    expect_locked(log.append(record(99)).await, "audit_log: append");
    expect_locked(log.tail(1, None).await, "audit_log: tail");
    expect_locked(log.verify().await, "audit_log: verify");
    fx.unlock(SUITE).await;
}

async fn tampering(log: &dyn AuditLog, tamper: &dyn AuditTamper) {
    let last = 5 + RACING_APPENDS;
    tamper.drop_tail(1).await;
    assert_eq!(
        ok(log.verify().await, "audit_log: verify"),
        AuditVerification::Truncated {
            expected_last_seq: last,
            found_last_seq: last - 1
        },
        "{SUITE}: a deleted tail"
    );
    tamper.alter(3).await;
    assert_eq!(
        ok(log.verify().await, "audit_log: verify"),
        AuditVerification::BrokenAt { seq: 3 },
        "{SUITE}: a changed record (reported before the missing tail)"
    );
}
