use super::{KEY_LEN, Key, aead};
use crate::error::{VResult, VaultError};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

/// Layout version of a sealed record and of the JSON inside it; part of every record's AAD, so
/// a record cannot be read back as another version.
pub(crate) const RECORD_VERSION: u8 = 1;
/// HKDF info of the audit chain key (ARCHITECTURE §9).
const AUDIT_KEY_INFO: &[u8] = b"moorline-audit";

/// Seals vault records under the vault key (DEK): `version ‖ nonce ‖ ciphertext ‖ tag`, with
/// AAD = `table ‖ id ‖ version`, so a record moved to another row or table no longer opens.
#[derive(Clone)]
pub(crate) struct RecordCipher {
    dek: Key,
}

fn aad(table: &str, id: &str, version: u8) -> Vec<u8> {
    let mut aad = Vec::with_capacity(table.len() + id.len() + 3);
    aad.extend_from_slice(table.as_bytes());
    aad.push(0);
    aad.extend_from_slice(id.as_bytes());
    aad.push(0);
    aad.push(version);
    aad
}

impl RecordCipher {
    pub(crate) fn new(dek: Key) -> Self {
        Self { dek }
    }

    /// The vault key itself, for "remember on this device".
    pub(crate) fn dek(&self) -> &[u8] {
        self.dek.as_ref()
    }

    pub(crate) fn seal(&self, table: &str, id: &str, plaintext: &[u8]) -> VResult<Vec<u8>> {
        let sealed = aead::seal(self.dek(), &aad(table, id, RECORD_VERSION), plaintext)?;
        let mut blob = Vec::with_capacity(sealed.len() + 1);
        blob.push(RECORD_VERSION);
        blob.extend_from_slice(&sealed);
        Ok(blob)
    }

    /// The plaintext of a sealed record; `Corrupt` when it fails authentication.
    pub(crate) fn open(&self, table: &str, id: &str, blob: &[u8]) -> VResult<Zeroizing<Vec<u8>>> {
        let damaged = || VaultError::Corrupt(format!("record {table}/{id} failed authentication"));
        let (&version, sealed) = blob.split_first().ok_or_else(damaged)?;
        if version != RECORD_VERSION {
            return Err(VaultError::Corrupt(format!(
                "record {table}/{id} has unknown version {version}"
            )));
        }
        aead::open(self.dek(), &aad(table, id, version), sealed)?.ok_or_else(damaged)
    }

    /// `HKDF-SHA256(DEK, "moorline-audit")`: the key of the audit MAC chain.
    pub(crate) fn audit_key(&self) -> VResult<Key> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        Hkdf::<Sha256>::new(None, self.dek())
            .expand(AUDIT_KEY_INFO, key.as_mut())
            .map_err(|_| VaultError::Internal("HKDF output length".into()))?;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cipher(byte: u8) -> RecordCipher {
        RecordCipher::new(Zeroizing::new([byte; KEY_LEN]))
    }

    #[test]
    fn a_record_opens_only_in_its_own_row() {
        let c = cipher(1);
        let blob = c.seal("hosts", "a", b"{}").unwrap();
        assert_eq!(blob[0], RECORD_VERSION);
        assert_eq!(c.open("hosts", "a", &blob).unwrap().as_slice(), b"{}");
        for (table, id) in [("hosts", "b"), ("groups", "a")] {
            assert!(matches!(
                c.open(table, id, &blob),
                Err(VaultError::Corrupt(_))
            ));
        }
        assert!(cipher(2).open("hosts", "a", &blob).is_err());
        let mut newer = blob.clone();
        newer[0] = RECORD_VERSION + 1;
        assert!(c.open("hosts", "a", &newer).is_err());
        assert!(c.open("hosts", "a", &[]).is_err());
    }

    #[test]
    fn the_audit_key_is_derived_not_the_vault_key() {
        let c = cipher(1);
        let key = c.audit_key().unwrap();
        assert_ne!(key.as_slice(), c.dek());
        assert_eq!(*key, *cipher(1).audit_key().unwrap());
        assert_ne!(*key, *cipher(2).audit_key().unwrap());
    }
}
