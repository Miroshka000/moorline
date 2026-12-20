use crate::crypto::RecordCipher;
use crate::db::{AUDIT_TABLE, meta};
use crate::error::{VResult, VaultError, json_error};
use hmac::{Hmac, KeyInit, Mac};
use moorline_api::model::{AuditEntry, NewAuditEntry};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// One link as it is sealed and MACed: the canonical JSON of `seq` and the record. The MAC covers
/// these exact bytes, so `verify` never depends on re-encoding old records.
#[derive(Serialize, Deserialize)]
pub(super) struct ChainRecord {
    pub(super) seq: u64,
    #[serde(flatten)]
    pub(super) record: NewAuditEntry,
}

/// Last `seq` and `mac` of the chain.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ChainHead {
    pub(super) seq: u64,
    pub(super) mac: String,
}

/// `hex(HMAC-SHA256(key, prev_mac ‖ record))`.
pub(super) fn link_mac(key: &[u8], prev_mac: &str, record: &[u8]) -> VResult<String> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key)
        .map_err(|_| VaultError::Internal("audit key length".into()))?;
    mac.update(prev_mac.as_bytes());
    mac.update(record);
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// The AAD id of record `seq`.
pub(super) fn row_id(seq: u64) -> String {
    seq.to_string()
}

pub(super) fn read_head(conn: &Connection, cipher: &RecordCipher) -> VResult<Option<ChainHead>> {
    meta::get_sealed(conn, cipher, meta::AUDIT_HEAD)?
        .map(|json| serde_json::from_slice(&json).map_err(|e| json_error("audit head", &e)))
        .transpose()
}

/// Appends `record` as the next link. Call inside a write transaction: the head is read and
/// moved in the same one.
pub(super) fn append(
    conn: &Connection,
    cipher: &RecordCipher,
    key: &[u8],
    record: NewAuditEntry,
) -> VResult<AuditEntry> {
    let head = read_head(conn, cipher)?.unwrap_or_default();
    let seq = head.seq + 1;
    let link = ChainRecord { seq, record };
    let canonical = serde_json::to_vec(&link).map_err(|e| json_error("audit record", &e))?;
    let mac = link_mac(key, &head.mac, &canonical)?;
    let sealed = cipher.seal(AUDIT_TABLE, &row_id(seq), &canonical)?;
    let row = i64::try_from(seq).map_err(|_| VaultError::Internal("audit seq overflow".into()))?;
    conn.execute(
        "INSERT INTO audit (seq, mac, data) VALUES (?1, ?2, ?3)",
        params![row, mac, sealed],
    )?;
    let new_head = ChainHead {
        seq,
        mac: mac.clone(),
    };
    let head_json = serde_json::to_vec(&new_head).map_err(|e| json_error("audit head", &e))?;
    meta::put_sealed(conn, cipher, meta::AUDIT_HEAD, &head_json)?;
    Ok(AuditEntry {
        seq,
        record: link.record,
        mac,
    })
}

/// Opens stored link `seq`: the record and the MAC input bytes; `None` when it fails
/// authentication or does not decode as link `seq`.
pub(super) fn open_link(
    cipher: &RecordCipher,
    seq: u64,
    sealed: &[u8],
) -> VResult<Option<(ChainRecord, zeroize::Zeroizing<Vec<u8>>)>> {
    let canonical = match cipher.open(AUDIT_TABLE, &row_id(seq), sealed) {
        Ok(canonical) => canonical,
        Err(VaultError::Corrupt(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    match serde_json::from_slice::<ChainRecord>(&canonical) {
        Ok(link) if link.seq == seq => Ok(Some((link, canonical))),
        Ok(_) | Err(_) => Ok(None),
    }
}
