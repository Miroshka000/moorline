use super::DeviceKeyStore;
use moorline_api::KResult;
use moorline_api::secret::SecretBytes;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Keys kept in this process only: for tests and for runs that must not touch the OS keyring.
#[derive(Default)]
pub struct MemoryKeyStore {
    keys: Mutex<HashMap<String, SecretBytes>>,
}

impl MemoryKeyStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    fn keys(&self) -> std::sync::MutexGuard<'_, HashMap<String, SecretBytes>> {
        // A panic elsewhere cannot leave the map half-written: every change is one call.
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DeviceKeyStore for MemoryKeyStore {
    fn load(&self, vault_id: &str) -> KResult<Option<SecretBytes>> {
        Ok(self.keys().get(vault_id).cloned())
    }

    fn save(&self, vault_id: &str, key: &[u8]) -> KResult<()> {
        self.keys()
            .insert(vault_id.to_owned(), SecretBytes::new(key.to_vec()));
        Ok(())
    }

    fn forget(&self, vault_id: &str) -> KResult<()> {
        self.keys().remove(vault_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_and_forgets_keys_per_vault() {
        let store = MemoryKeyStore::new();
        store.save("a", &[1, 2]).unwrap();
        store.save("b", &[3]).unwrap();
        assert_eq!(store.load("a").unwrap().unwrap().expose(), &[1, 2]);
        store.forget("a").unwrap();
        store.forget("a").unwrap();
        assert!(store.load("a").unwrap().is_none());
        assert_eq!(store.load("b").unwrap().unwrap().expose(), &[3]);
    }
}
