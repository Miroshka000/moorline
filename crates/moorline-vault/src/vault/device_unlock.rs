//! "Remember on this device": the vault key in the OS keyring, checked against `meta` before use.

use super::master_key::DEK_CHECK_PLAINTEXT;
use crate::crypto::{KEY_LEN, RecordCipher};
use crate::db::{Db, META_TABLE, meta};
use crate::device_keys::DeviceKeyStore;
use crate::error::{VResult, VaultError};
use zeroize::Zeroizing;

/// The vault key saved on this device, if there is one and it opens this vault. A key that does
/// not (the vault was re-created) is forgotten.
pub(super) fn load(db: &Db, keys: &dyn DeviceKeyStore) -> VResult<Option<RecordCipher>> {
    let (vault_id, check) = db.with(|conn| {
        Ok((
            meta::get(conn, meta::VAULT_ID)?,
            meta::get(conn, meta::DEK_CHECK)?,
        ))
    })?;
    let (Some(vault_id), Some(check)) = (vault_id, check) else {
        return Ok(None);
    };
    let vault_id = String::from_utf8(vault_id)
        .map_err(|_| VaultError::Corrupt("meta has no readable vault id".into()))?;
    let Some(saved) = keys.load(&vault_id).map_err(VaultError::keyring)? else {
        return Ok(None);
    };
    if let Some(cipher) = fitting(saved.expose(), &check)? {
        return Ok(Some(cipher));
    }
    tracing::warn!("the key remembered on this device does not open this vault: forgetting it");
    keys.forget(&vault_id).map_err(VaultError::keyring)?;
    Ok(None)
}

/// `key` as a record cipher if it opens the key check.
fn fitting(key: &[u8], check: &[u8]) -> VResult<Option<RecordCipher>> {
    if key.len() != KEY_LEN {
        return Ok(None);
    }
    let mut dek = Zeroizing::new([0u8; KEY_LEN]);
    dek.copy_from_slice(key);
    let cipher = RecordCipher::new(dek);
    match cipher.open(META_TABLE, meta::DEK_CHECK, check) {
        Ok(plaintext) if plaintext.as_slice() == DEK_CHECK_PLAINTEXT => Ok(Some(cipher)),
        Ok(_) | Err(VaultError::Corrupt(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Saves the vault key on this device, or forgets it, as the user chose when unlocking.
pub(super) fn remember(
    keys: &dyn DeviceKeyStore,
    vault_id: &str,
    cipher: &RecordCipher,
    remember: bool,
) -> VResult<()> {
    let result = if remember {
        keys.save(vault_id, cipher.dek())
    } else {
        keys.forget(vault_id)
    };
    result.map_err(VaultError::keyring)
}
