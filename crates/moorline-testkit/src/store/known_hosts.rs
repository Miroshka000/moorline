use crate::VaultGate;
use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::ids::HostId;
use moorline_api::model::KnownHost;
use moorline_api::store::KnownHosts;
use moorline_api::{KError, KResult};
use std::sync::Mutex;

/// In-memory [`KnownHosts`] keyed by `(host, endpoint)`, one entry per key type: saving a key
/// of a type already there replaces it (that is how "trust the new key" works).
pub struct FakeKnownHosts {
    gate: VaultGate,
    entries: Mutex<Vec<KnownHost>>,
}

impl FakeKnownHosts {
    pub fn new(gate: VaultGate, entries: &[KnownHost]) -> Self {
        Self {
            gate,
            entries: Mutex::new(entries.to_vec()),
        }
    }
}

fn same_key(entry: &KnownHost, host: Option<HostId>, endpoint: &str) -> bool {
    entry.host == host && entry.endpoint == endpoint
}

/// The order of [`KnownHosts::list`]: endpoint, host (none first), key type.
fn list_order(entry: &KnownHost) -> (&str, Option<HostId>, &str) {
    (&entry.endpoint, entry.host, &entry.key_type)
}

#[async_trait]
impl KnownHosts for FakeKnownHosts {
    async fn lookup(&self, host: Option<HostId>, endpoint: &str) -> KResult<Vec<KnownHost>> {
        self.gate.check()?;
        let mut found: Vec<KnownHost> = locked(&self.entries)
            .iter()
            .filter(|entry| same_key(entry, host, endpoint))
            .cloned()
            .collect();
        found.sort_by(|a, b| a.key_type.cmp(&b.key_type));
        Ok(found)
    }

    async fn list(&self) -> KResult<Vec<KnownHost>> {
        self.gate.check()?;
        let mut all = locked(&self.entries).to_vec();
        all.sort_by(|a, b| list_order(a).cmp(&list_order(b)));
        Ok(all)
    }

    async fn save(&self, entry: KnownHost) -> KResult<()> {
        self.gate.check()?;
        let mut entries = locked(&self.entries);
        entries.retain(|old| {
            !(same_key(old, entry.host, &entry.endpoint) && old.key_type == entry.key_type)
        });
        entries.push(entry);
        Ok(())
    }

    async fn remove(&self, host: Option<HostId>, endpoint: &str) -> KResult<()> {
        self.gate.check()?;
        let mut entries = locked(&self.entries);
        let before = entries.len();
        entries.retain(|entry| !same_key(entry, host, endpoint));
        if entries.len() == before {
            return Err(KError::NotFound(format!("known host {endpoint}")));
        }
        Ok(())
    }
}
