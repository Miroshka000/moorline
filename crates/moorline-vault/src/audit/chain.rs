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

/// The chain head. Every vault starts its chain when it is created, so a missing head means the
/// log was removed outside Moorline: `Corrupt`, like a head that fails authentication.
pub(super) fn read_head(conn: &Connection, cipher: &RecordCipher) -> VResult<ChainHead> {
    let json = meta::get_sealed(conn, cipher, meta::AUDIT_HEAD)?.ok_or_else(|| {
        VaultError::Corrupt("the audit log has no head: it was removed outside Moorline".into())
    })?;
    serde_json::from_slice(&json).map_err(|e| json_error("audit head", &e))
}

fn write_head(conn: &Connection, cipher: &RecordCipher, head: &ChainHead) -> VResult<()> {
    let json = serde_json::to_vec(head).map_err(|e| json_error("audit head", &e))?;
    meta::put_sealed(conn, cipher, meta::AUDIT_HEAD, &json)
}

/// Starts the chain of a new vault: the head of an empty log (`seq` 0, no MAC).
pub(crate) fn start_chain(conn: &Connection, cipher: &RecordCipher) -> VResult<()> {
    write_head(conn, cipher, &ChainHead::default())
}

/// Appends `record` as the next link. Call inside a write transaction: the head is read and
/// moved in the same one. Without a valid head, or with records past it (an older head put
/// back), nothing is appended: a chain going on from there would hide what was changed.
pub(super) fn append(
    conn: &Connection,
    cipher: &RecordCipher,
    key: &[u8],
    record: NewAuditEntry,
) -> VResult<AuditEntry> {
    let head = read_head(conn, cipher)?;
    let seq = head.seq + 1;
    let row = i64::try_from(seq).map_err(|_| VaultError::Internal("audit seq overflow".into()))?;
    let past_head: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit WHERE seq >= ?1)",
        [row],
        |r| r.get(0),
    )?;
    if past_head {
        return Err(VaultError::Corrupt(
            "the audit log goes on past its head: it was changed outside Moorline".into(),
        ));
    }
    let link = ChainRecord { seq, record };
    let canonical = serde_json::to_vec(&link).map_err(|e| json_error("audit record", &e))?;
    let mac = link_mac(key, &head.mac, &canonical)?;
    let sealed = cipher.seal(AUDIT_TABLE, &row_id(seq), &canonical)?;
    conn.execute(
        "INSERT INTO audit (seq, mac, data) VALUES (?1, ?2, ?3)",
        params![row, mac, sealed],
    )?;
    let new_head = ChainHead {
        seq,
        mac: mac.clone(),
    };
    write_head(conn, cipher, &new_head)?;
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
