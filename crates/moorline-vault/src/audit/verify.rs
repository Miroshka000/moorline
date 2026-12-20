use super::chain::{ChainHead, link_mac, open_link, read_head};
use crate::crypto::RecordCipher;
use crate::error::{VResult, VaultError};
use moorline_api::store::AuditVerification;
use rusqlite::Connection;

/// Re-checks the whole chain on one snapshot and reports the earliest problem: a record that was
/// changed, moved or removed from the middle (`BrokenAt`), then a removed tail (`Truncated`), or
/// a removed or damaged head (`BrokenAt` the last record found, 0 when there is none).
pub(super) fn verify(conn: &mut Connection, cipher: &RecordCipher) -> VResult<AuditVerification> {
    let tx = conn.transaction()?;
    let key = cipher.audit_key()?;
    let head = match read_head(&tx, cipher) {
        Ok(head) => Some(head),
        // A missing or damaged head is reported after the records it follows.
        Err(VaultError::Corrupt(_)) => None,
        Err(error) => return Err(error),
    };
    let mut stmt = tx.prepare("SELECT seq, mac, data FROM audit ORDER BY seq")?;
    let mut rows = stmt.query([])?;
    let (mut found, mut prev) = (0u64, String::new());
    while let Some(row) = rows.next()? {
        let (seq, mac, sealed): (i64, String, Vec<u8>) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let expected = found + 1;
        if u64::try_from(seq).ok() != Some(expected) {
            return Ok(AuditVerification::BrokenAt {
                seq: u64::try_from(seq).unwrap_or(expected),
            });
        }
        let intact = match open_link(cipher, expected, &sealed)? {
            Some((_, canonical)) => link_mac(key.as_ref(), &prev, &canonical)? == mac,
            None => false,
        };
        if !intact {
            return Ok(AuditVerification::BrokenAt { seq: expected });
        }
        (found, prev) = (expected, mac);
    }
    Ok(judge_head(head, found, &prev))
}

/// What the head in `meta` says about the `found` records whose last MAC is `last_mac`.
/// `head` is `None` when the head is missing or damaged: every vault has one from the start.
fn judge_head(head: Option<ChainHead>, found: u64, last_mac: &str) -> AuditVerification {
    let broken = AuditVerification::BrokenAt { seq: found };
    match head {
        None => broken,
        Some(head) if head.seq > found => AuditVerification::Truncated {
            expected_last_seq: head.seq,
            found_last_seq: found,
        },
        Some(head) if head.seq < found => AuditVerification::BrokenAt { seq: head.seq + 1 },
        Some(head) if head.mac != last_mac => broken,
        Some(_) => AuditVerification::Intact { entries: found },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(seq: u64, mac: &str) -> Option<ChainHead> {
        Some(ChainHead {
            seq,
            mac: mac.into(),
        })
    }

    #[test]
    fn the_head_decides_the_end_of_the_chain() {
        use AuditVerification::*;
        assert_eq!(judge_head(head(0, ""), 0, ""), Intact { entries: 0 });
        assert_eq!(judge_head(head(3, "c"), 3, "c"), Intact { entries: 3 });
        assert_eq!(
            judge_head(head(5, "e"), 3, "c"),
            Truncated {
                expected_last_seq: 5,
                found_last_seq: 3
            }
        );
        assert_eq!(judge_head(head(2, "b"), 3, "c"), BrokenAt { seq: 3 });
        assert_eq!(judge_head(head(3, "x"), 3, "c"), BrokenAt { seq: 3 });
        assert_eq!(judge_head(head(0, ""), 2, "b"), BrokenAt { seq: 1 });
    }

    #[test]
    fn a_missing_head_is_never_intact() {
        use AuditVerification::*;
        assert_eq!(judge_head(None, 0, ""), BrokenAt { seq: 0 });
        assert_eq!(judge_head(None, 2, "b"), BrokenAt { seq: 2 });
    }
}
