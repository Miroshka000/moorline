use super::{chain, verify};
use crate::crypto::RecordCipher;
use crate::error::VResult;
use crate::vault::SqliteVault;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::model::{AuditEntry, NewAuditEntry};
use moorline_api::store::{AuditLog, AuditVerification};
use rusqlite::{Connection, TransactionBehavior, params};

/// `append` takes `seq` and moves the head inside one `BEGIN IMMEDIATE` transaction, so the GUI
/// and a headless instance can append at the same time; `AuditAppended` follows each append.
/// While the head is missing or damaged, `append` fails (`Internal`) rather than start a chain
/// that would hide the removed one. `tail` is newest first and skips (with a warning) records
/// that fail authentication; `verify` reports them.
#[async_trait]
impl AuditLog for SqliteVault {
    async fn append(&self, entry: NewAuditEntry) -> KResult<AuditEntry> {
        let appended = self
            .with_records(move |conn, cipher| {
                let key = cipher.audit_key()?;
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let appended = chain::append(&tx, cipher, key.as_ref(), entry)?;
                tx.commit()?;
                Ok(appended)
            })
            .await?;
        self.publish(CoreEvent::AuditAppended(appended.clone()));
        Ok(appended)
    }

    async fn tail(&self, limit: usize, before_seq: Option<u64>) -> KResult<Vec<AuditEntry>> {
        Ok(self
            .with_records(move |conn, cipher| tail(conn, cipher, limit, before_seq))
            .await?)
    }

    async fn verify(&self) -> KResult<AuditVerification> {
        Ok(self.with_records(verify::verify).await?)
    }
}

fn tail(
    conn: &Connection,
    cipher: &RecordCipher,
    limit: usize,
    before_seq: Option<u64>,
) -> VResult<Vec<AuditEntry>> {
    let before = before_seq.map_or(i64::MAX, |seq| i64::try_from(seq).unwrap_or(i64::MAX));
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let mut stmt =
        conn.prepare("SELECT seq, mac, data FROM audit WHERE seq < ?1 ORDER BY seq DESC LIMIT ?2")?;
    let mut rows = stmt.query(params![before, limit])?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next()? {
        let (seq, mac, sealed): (i64, String, Vec<u8>) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let opened = match u64::try_from(seq) {
            Ok(seq) => chain::open_link(cipher, seq, &sealed)?,
            Err(_) => None,
        };
        match opened {
            Some((link, _)) => entries.push(AuditEntry {
                seq: link.seq,
                record: link.record,
                mac,
            }),
            None => tracing::warn!(seq, "skipping a damaged audit record; verify() reports it"),
        }
    }
    Ok(entries)
}
