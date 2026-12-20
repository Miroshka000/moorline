//! The master password: the vault key (DEK) sealed under `Argon2id(master)`. Argon2 always runs
//! before a write transaction starts, so the other process (GUI or headless) never waits on it.

use super::seed::seed_new_vault;
use crate::config::KdfParams;
use crate::crypto::{KEY_LEN, Key, RecordCipher, StoredKdf, aead, random_key};
use crate::db::{Db, META_TABLE, meta};
use crate::error::{VResult, VaultError};
use rusqlite::{Connection, TransactionBehavior};
use zeroize::Zeroizing;

/// AAD prefix of the wrapped vault key; the vault id and the exact KDF JSON follow, so changing
/// the stored parameters or salt makes the key unopenable instead of weaker.
const DEK_AAD_PREFIX: &[u8] = b"moorline-vault-dek\0";
/// Sealed under the vault key as [`meta::DEK_CHECK`].
pub(super) const DEK_CHECK_PLAINTEXT: &[u8] = b"moorline-dek-check";

/// An unlocked vault key and the id of its vault.
pub(super) struct Opened {
    pub(super) cipher: RecordCipher,
    pub(super) vault_id: String,
}

/// What `meta` holds about the master password.
struct MasterRecord {
    vault_id: String,
    kdf_json: Vec<u8>,
    kdf: StoredKdf,
    wrapped: Vec<u8>,
}

fn dek_aad(vault_id: &str, kdf_json: &[u8]) -> Vec<u8> {
    [DEK_AAD_PREFIX, vault_id.as_bytes(), b"\0", kdf_json].concat()
}

pub(super) fn check_new_master(master: &[u8]) -> VResult<()> {
    if master.is_empty() {
        return Err(VaultError::Invalid("the master password is empty".into()));
    }
    Ok(())
}

fn read_master(conn: &Connection) -> VResult<Option<MasterRecord>> {
    let Some(wrapped) = meta::get(conn, meta::WRAPPED_DEK)? else {
        return Ok(None);
    };
    let missing = |what: &str| VaultError::Corrupt(format!("meta has no {what}"));
    let vault_id = meta::get(conn, meta::VAULT_ID)?.ok_or_else(|| missing("vault id"))?;
    let vault_id = String::from_utf8(vault_id).map_err(|_| missing("readable vault id"))?;
    let kdf_json = meta::get(conn, meta::KDF)?.ok_or_else(|| missing("KDF parameters"))?;
    let kdf = StoredKdf::from_json(&kdf_json)?;
    Ok(Some(MasterRecord {
        vault_id,
        kdf_json,
        kdf,
        wrapped,
    }))
}

/// The master record from one snapshot: a master change by the other process must not hand us
/// the new key with the old parameters (that would look like a wrong password).
fn read_initialized(db: &Db) -> VResult<MasterRecord> {
    let record = db.with(|conn| {
        let snapshot = conn.transaction()?;
        read_master(&snapshot)
    })?;
    record.ok_or_else(|| VaultError::Invalid("the vault is not initialized".into()))
}

fn already_exists() -> VaultError {
    VaultError::Conflict("the vault already exists".into())
}

/// Creates the vault: a random vault key sealed under `master`, and the records every vault
/// starts with. `Conflict` if it exists.
pub(super) fn create(db: &Db, master: &[u8], params: KdfParams) -> VResult<Opened> {
    // Checked again inside the write transaction; this only spares Argon2 an obvious conflict.
    if db
        .with(|conn| meta::get(conn, meta::WRAPPED_DEK))?
        .is_some()
    {
        return Err(already_exists());
    }
    let vault_id = uuid::Uuid::new_v4().to_string();
    let dek = random_key()?;
    let kdf = StoredKdf::fresh(params)?;
    let kdf_json = kdf.to_json()?;
    let kek = kdf.derive(master)?;
    let wrapped = aead::seal(kek.as_ref(), &dek_aad(&vault_id, &kdf_json), dek.as_ref())?;
    let cipher = RecordCipher::new(dek);
    let check = cipher.seal(META_TABLE, meta::DEK_CHECK, DEK_CHECK_PLAINTEXT)?;
    db.with(|conn| {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if meta::get(&tx, meta::WRAPPED_DEK)?.is_some() {
            return Err(already_exists());
        }
        meta::put(&tx, meta::VAULT_ID, vault_id.as_bytes())?;
        meta::put(&tx, meta::KDF, &kdf_json)?;
        meta::put(&tx, meta::WRAPPED_DEK, &wrapped)?;
        meta::put(&tx, meta::DEK_CHECK, &check)?;
        seed_new_vault(&tx, &cipher)?;
        tx.commit()?;
        Ok(())
    })?;
    Ok(Opened { cipher, vault_id })
}

/// Opens the vault key with `master`; re-wraps it when the stored cost is below `wanted`.
pub(super) fn unlock(db: &Db, master: &[u8], wanted: KdfParams) -> VResult<Opened> {
    let record = read_initialized(db)?;
    let dek = unwrap_dek(&record, master)?;
    if record.kdf.weaker_than(wanted)
        && let Err(error) = rewrap(db, &record, &dek, master, wanted)
    {
        tracing::warn!(%error, "kept the old Argon2id parameters of the vault");
    }
    Ok(Opened {
        cipher: RecordCipher::new(dek),
        vault_id: record.vault_id,
    })
}

/// Re-wraps the vault key of `current` under `new`; `WrongMaster` unless `old` opens it.
pub(super) fn change(
    db: &Db,
    current: &RecordCipher,
    old: &[u8],
    new: &[u8],
    wanted: KdfParams,
) -> VResult<()> {
    let record = read_initialized(db)?;
    let dek = unwrap_dek(&record, old)?;
    if dek.as_slice() != current.dek() {
        return Err(VaultError::Conflict(
            "the vault key differs from the unlocked one".into(),
        ));
    }
    rewrap(db, &record, &dek, new, wanted)
}

fn unwrap_dek(record: &MasterRecord, master: &[u8]) -> VResult<Key> {
    let kek = record.kdf.derive(master)?;
    let aad = dek_aad(&record.vault_id, &record.kdf_json);
    let opened = aead::open(kek.as_ref(), &aad, &record.wrapped)?.ok_or(VaultError::WrongMaster)?;
    if opened.len() != KEY_LEN {
        return Err(VaultError::Corrupt(
            "the vault key has the wrong length".into(),
        ));
    }
    let mut dek = Zeroizing::new([0u8; KEY_LEN]);
    dek.copy_from_slice(&opened);
    Ok(dek)
}

/// Seals the vault key under `master` with fresh `params` and a new salt, replacing `old` only if
/// nobody (another process) changed it meanwhile.
fn rewrap(db: &Db, old: &MasterRecord, dek: &Key, master: &[u8], params: KdfParams) -> VResult<()> {
    let kdf = StoredKdf::fresh(params)?;
    let kdf_json = kdf.to_json()?;
    let kek = kdf.derive(master)?;
    let wrapped = aead::seal(
        kek.as_ref(),
        &dek_aad(&old.vault_id, &kdf_json),
        dek.as_ref(),
    )?;
    db.with(|conn| {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if meta::get(&tx, meta::WRAPPED_DEK)?.as_deref() != Some(old.wrapped.as_slice()) {
            return Err(VaultError::Conflict(
                "the master password changed meanwhile: try again".into(),
            ));
        }
        meta::put(&tx, meta::KDF, &kdf_json)?;
        meta::put(&tx, meta::WRAPPED_DEK, &wrapped)?;
        tx.commit()?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: KdfParams = KdfParams {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    fn db() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        (dir, db)
    }

    #[test]
    fn create_unlock_and_change() {
        let (_dir, db) = db();
        let created = create(&db, b"one", FAST).unwrap();
        assert!(matches!(
            create(&db, b"two", FAST),
            Err(VaultError::Conflict(_))
        ));
        let opened = unlock(&db, b"one", FAST).unwrap();
        assert_eq!(opened.vault_id, created.vault_id);
        assert_eq!(opened.cipher.dek(), created.cipher.dek());
        assert!(matches!(
            unlock(&db, b"two", FAST),
            Err(VaultError::WrongMaster)
        ));
        assert!(matches!(
            change(&db, &opened.cipher, b"bad", b"two", FAST),
            Err(VaultError::WrongMaster)
        ));
        change(&db, &opened.cipher, b"one", b"two", FAST).unwrap();
        assert!(matches!(
            unlock(&db, b"one", FAST),
            Err(VaultError::WrongMaster)
        ));
        assert_eq!(
            unlock(&db, b"two", FAST).unwrap().cipher.dek(),
            created.cipher.dek()
        );
    }

    #[test]
    fn unlock_raises_weak_parameters() {
        let (_dir, db) = db();
        create(&db, b"pw", FAST).unwrap();
        let stronger = KdfParams {
            memory_kib: 128,
            iterations: 2,
            parallelism: 1,
        };
        unlock(&db, b"pw", stronger).unwrap();
        let stored = db.with(|c| read_master(c)).unwrap().unwrap();
        assert_eq!(stored.kdf.params(), stronger);
        unlock(&db, b"pw", FAST).unwrap();
    }

    #[test]
    fn tampered_parameters_do_not_open_the_key() {
        let (_dir, db) = db();
        create(&db, b"pw", FAST).unwrap();
        db.with(|conn| {
            let kdf = meta::get(conn, meta::KDF)?.unwrap();
            let weaker = String::from_utf8(kdf)
                .unwrap()
                .replace("\"iterations\":1", "\"iterations\":2");
            meta::put(conn, meta::KDF, weaker.as_bytes())
        })
        .unwrap();
        assert!(matches!(
            unlock(&db, b"pw", FAST),
            Err(VaultError::WrongMaster)
        ));
    }

    #[test]
    fn an_empty_master_is_refused() {
        assert!(check_new_master(b"").is_err());
        assert!(check_new_master(b"x").is_ok());
    }
}
