use crate::VaultGate;
use crate::conformance::AuditTamper;
use crate::sync::{locked, publish};
use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use moorline_api::event::CoreEvent;
use moorline_api::model::{AuditEntry, AuditOutcome, NewAuditEntry};
use moorline_api::store::{AuditLog, AuditVerification};
use moorline_api::{KError, KResult};
use sha2::Sha256;
use std::sync::Mutex;
use tokio::sync::broadcast;

/// Key of the fake chain. The real log derives its key from the vault DEK.
const FAKE_AUDIT_KEY: &[u8] = b"moorline-testkit-audit-key";

#[derive(Default)]
struct Chain {
    entries: Vec<AuditEntry>,
    /// Last `seq` and `mac`, kept apart from the entries like the head in the vault's `meta`.
    head: Option<(u64, String)>,
}

/// In-memory [`AuditLog`] with a real HMAC-SHA256 chain, so `verify` reports `BrokenAt` and
/// `Truncated` like the vault's log. Implements [`AuditTamper`] for the conformance suite.
pub struct FakeAuditLog {
    gate: VaultGate,
    events: broadcast::Sender<CoreEvent>,
    chain: Mutex<Chain>,
}

impl FakeAuditLog {
    pub fn new(gate: VaultGate, events: broadcast::Sender<CoreEvent>) -> Self {
        Self {
            gate,
            events,
            chain: Mutex::new(Chain::default()),
        }
    }

    /// Appends without the vault check or an event: for seeding a fake core before it runs.
    pub fn append_unchecked(&self, record: NewAuditEntry) -> KResult<AuditEntry> {
        let mut chain = locked(&self.chain);
        let (seq, prev) = chain.head.clone().unwrap_or((0, String::new()));
        let entry = AuditEntry {
            seq: seq + 1,
            mac: mac(&prev, &record)?,
            record,
        };
        chain.head = Some((entry.seq, entry.mac.clone()));
        chain.entries.push(entry.clone());
        Ok(entry)
    }
}

/// `hex(HMAC-SHA256(key, prev_mac ‖ canonical JSON of the record))`.
fn mac(prev: &str, record: &NewAuditEntry) -> KResult<String> {
    let json = serde_json::to_vec(record)
        .map_err(|e| KError::Internal(format!("encoding an audit record: {e}")))?;
    let mut hmac = Hmac::<Sha256>::new_from_slice(FAKE_AUDIT_KEY)
        .map_err(|e| KError::Internal(format!("audit key: {e}")))?;
    hmac.update(prev.as_bytes());
    hmac.update(&json);
    Ok(hex::encode(hmac.finalize().into_bytes()))
}

fn verify_chain(chain: &Chain) -> KResult<AuditVerification> {
    let mut prev = String::new();
    for (expected_seq, entry) in (1u64..).zip(&chain.entries) {
        if entry.seq != expected_seq || mac(&prev, &entry.record)? != entry.mac {
            return Ok(AuditVerification::BrokenAt { seq: entry.seq });
        }
        prev.clone_from(&entry.mac);
    }
    let found = chain.entries.last().map_or(0, |entry| entry.seq);
    Ok(match &chain.head {
        Some((head_seq, _)) if *head_seq > found => AuditVerification::Truncated {
            expected_last_seq: *head_seq,
            found_last_seq: found,
        },
        Some((_, head_mac)) if *head_mac != prev => AuditVerification::BrokenAt { seq: found },
        _ => AuditVerification::Intact { entries: found },
    })
}

#[async_trait]
impl AuditLog for FakeAuditLog {
    async fn append(&self, record: NewAuditEntry) -> KResult<AuditEntry> {
        self.gate.check()?;
        let entry = self.append_unchecked(record)?;
        publish(&self.events, CoreEvent::AuditAppended(entry.clone()));
        Ok(entry)
    }

    async fn tail(&self, limit: usize, before_seq: Option<u64>) -> KResult<Vec<AuditEntry>> {
        self.gate.check()?;
        let chain = locked(&self.chain);
        Ok(chain
            .entries
            .iter()
            .rev()
            .filter(|entry| before_seq.is_none_or(|before| entry.seq < before))
            .take(limit)
            .cloned()
            .collect())
    }

    async fn verify(&self) -> KResult<AuditVerification> {
        self.gate.check()?;
        verify_chain(&locked(&self.chain))
    }
}

#[async_trait]
impl AuditTamper for FakeAuditLog {
    async fn alter(&self, seq: u64) {
        let mut chain = locked(&self.chain);
        if let Some(entry) = chain.entries.iter_mut().find(|entry| entry.seq == seq) {
            entry.record.outcome = AuditOutcome::Ok;
            entry.record.args_summary.push_str(" (edited)");
        }
    }

    async fn drop_tail(&self, count: u64) {
        let mut chain = locked(&self.chain);
        let keep = chain
            .entries
            .len()
            .saturating_sub(usize::try_from(count).unwrap_or(usize::MAX));
        chain.entries.truncate(keep);
    }
}
