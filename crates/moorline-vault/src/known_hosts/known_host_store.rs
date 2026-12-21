use crate::db::{Table, records};
use crate::error::VaultError;
use crate::vault::SqliteVault;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ids::HostId;
use moorline_api::model::KnownHost;
use moorline_api::store::KnownHosts;
use rusqlite::TransactionBehavior;

fn same_place(entry: &KnownHost, host: Option<HostId>, endpoint: &str) -> bool {
    entry.host == host && entry.endpoint == endpoint
}

/// The order of [`KnownHosts::list`]: endpoint, host (none first), key type.
fn list_order(entry: &KnownHost) -> (&str, Option<HostId>, &str) {
    (&entry.endpoint, entry.host, &entry.key_type)
}

/// Keys of saved hosts are keyed by `(host, endpoint)`, quick connections by endpoint alone, and
/// the two never mix. One key per type: saving a type that is there replaces it (that is how
/// "trust the new key" works). Every call opens all entries: there are few, and an endpoint must
/// not sit in the open as a lookup key.
#[async_trait]
impl KnownHosts for SqliteVault {
    async fn lookup(&self, host: Option<HostId>, endpoint: &str) -> KResult<Vec<KnownHost>> {
        let endpoint = endpoint.to_owned();
        let mut found: Vec<KnownHost> = self
            .all::<KnownHost>(Table::KnownHosts)
            .await?
            .into_iter()
            .filter(|entry| same_place(entry, host, &endpoint))
            .collect();
        found.sort_by(|a, b| a.key_type.cmp(&b.key_type));
        Ok(found)
    }

    async fn list(&self) -> KResult<Vec<KnownHost>> {
        let mut all: Vec<KnownHost> = self.all(Table::KnownHosts).await?;
        all.sort_by(|a, b| list_order(a).cmp(&list_order(b)));
        Ok(all)
    }

    async fn save(&self, entry: KnownHost) -> KResult<()> {
        self.with_records(move |conn, cipher| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let existing = records::list::<KnownHost>(&tx, cipher, Table::KnownHosts)?
                .into_iter()
                .find(|(_, old)| {
                    same_place(old, entry.host, &entry.endpoint) && old.key_type == entry.key_type
                })
                .map(|(row, _)| row);
            let row = existing.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            records::put(&tx, cipher, Table::KnownHosts, &row, &entry)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
        Ok(())
    }

    async fn remove(&self, host: Option<HostId>, endpoint: &str) -> KResult<()> {
        let endpoint = endpoint.to_owned();
        self.with_records(move |conn, cipher| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut removed = false;
            for (row, entry) in records::list::<KnownHost>(&tx, cipher, Table::KnownHosts)? {
                if same_place(&entry, host, &endpoint) {
                    removed |= records::delete(&tx, Table::KnownHosts, &row)?;
                }
            }
            if !removed {
                return Err(VaultError::not_found("known host", &endpoint));
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
        Ok(())
    }
}
