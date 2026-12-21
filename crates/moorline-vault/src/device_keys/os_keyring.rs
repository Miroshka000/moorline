use super::DeviceKeyStore;
use moorline_api::secret::SecretBytes;
use moorline_api::{KError, KResult};

/// Service name of the keyring entries; the user name is `vault-<vault id>`.
const KEYRING_SERVICE: &str = "moorline";

/// The OS keyring: Windows Credential Manager, macOS Keychain, Secret Service on Linux.
#[derive(Debug, Clone, Copy, Default)]
pub struct OsKeyring;

fn entry(vault_id: &str) -> KResult<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("vault-{vault_id}")).map_err(keyring_error)
}

/// A keyring failure without any secret bytes some variants carry.
fn keyring_error(error: keyring::Error) -> KError {
    let reason = match &error {
        keyring::Error::NoEntry => "no saved key".to_owned(),
        keyring::Error::NoDefaultStore => "no keyring on this system".to_owned(),
        keyring::Error::BadEncoding(_) | keyring::Error::BadDataFormat(..) => {
            "the saved key is malformed".to_owned()
        }
        keyring::Error::PlatformFailure(_)
        | keyring::Error::NoStorageAccess(_)
        | keyring::Error::BadStoreFormat(_)
        | keyring::Error::TooLong(..)
        | keyring::Error::Invalid(..)
        | keyring::Error::Ambiguous(_)
        | keyring::Error::NotSupportedByStore(_) => error.to_string(),
        _ => "unknown keyring error".to_owned(),
    };
    KError::Io(format!("OS keyring: {reason}"))
}

impl DeviceKeyStore for OsKeyring {
    fn load(&self, vault_id: &str) -> KResult<Option<SecretBytes>> {
        match entry(vault_id)?.get_secret() {
            Ok(key) => Ok(Some(SecretBytes::new(key))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keyring_error(error)),
        }
    }

    fn save(&self, vault_id: &str, key: &[u8]) -> KResult<()> {
        entry(vault_id)?.set_secret(key).map_err(keyring_error)
    }

    fn forget(&self, vault_id: &str) -> KResult<()> {
        match entry(vault_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keyring_error(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes, reads and removes one throwaway entry in the real OS keyring. Opt-in, because it
    /// touches the user's credential store: `MOORLINE_TEST_OS_KEYRING=1 cargo test -- --ignored`.
    #[test]
    #[ignore = "touches the OS keyring"]
    fn the_os_keyring_keeps_and_forgets_a_key() {
        if std::env::var("MOORLINE_TEST_OS_KEYRING").as_deref() != Ok("1") {
            eprintln!("skipped: set MOORLINE_TEST_OS_KEYRING=1 to use the OS keyring");
            return;
        }
        let vault_id = format!("test-{}", uuid::Uuid::new_v4());
        let store = OsKeyring;
        assert!(store.load(&vault_id).unwrap().is_none());
        store.save(&vault_id, &[7u8; 32]).unwrap();
        let loaded = store.load(&vault_id).unwrap().unwrap();
        store.forget(&vault_id).unwrap();
        assert_eq!(loaded.expose(), &[7u8; 32]);
        assert!(store.load(&vault_id).unwrap().is_none());
        store.forget(&vault_id).unwrap();
    }
}
