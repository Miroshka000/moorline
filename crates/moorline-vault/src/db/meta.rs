//! The `meta` table: plain values (vault id, Argon2 parameters, the wrapped vault key) and values
//! sealed under the vault key (the key check, the audit chain head).

use super::META_TABLE;
use crate::crypto::RecordCipher;
use crate::error::VResult;
use rusqlite::{Connection, OptionalExtension, params};
use zeroize::Zeroizing;

/// Random id of this vault (plain): names its keyring entry.
pub(crate) const VAULT_ID: &str = "vault_id";
/// Argon2id parameters and salt as JSON (plain, bound into the wrapped key's AAD).
pub(crate) const KDF: &str = "kdf";
/// The vault key sealed under `Argon2id(master)`.
pub(crate) const WRAPPED_DEK: &str = "wrapped_dek";
/// A constant sealed under the vault key: tells a key from the keyring is this vault's.
pub(crate) const DEK_CHECK: &str = "dek_check";
/// Last `seq` and `mac` of the audit chain, sealed.
pub(crate) const AUDIT_HEAD: &str = "audit_head";

pub(crate) fn get(conn: &Connection, key: &str) -> VResult<Option<Vec<u8>>> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

pub(crate) fn put(conn: &Connection, key: &str, value: &[u8]) -> VResult<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// A sealed value; `Corrupt` when it fails authentication.
pub(crate) fn get_sealed(
    conn: &Connection,
    cipher: &RecordCipher,
    key: &str,
) -> VResult<Option<Zeroizing<Vec<u8>>>> {
    get(conn, key)?
        .map(|blob| cipher.open(META_TABLE, key, &blob))
        .transpose()
}

pub(crate) fn put_sealed(
    conn: &Connection,
    cipher: &RecordCipher,
    key: &str,
    plaintext: &[u8],
) -> VResult<()> {
    put(conn, key, &cipher.seal(META_TABLE, key, plaintext)?)
}
