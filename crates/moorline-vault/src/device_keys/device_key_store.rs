use moorline_api::KResult;
use moorline_api::secret::SecretBytes;

/// Keeps the vault key (DEK) of each vault on this device, by vault id. The calls block (the OS
/// keyring may talk to a daemon): the vault makes them on blocking threads.
pub trait DeviceKeyStore: Send + Sync + 'static {
    /// The key saved for `vault_id`, if any.
    fn load(&self, vault_id: &str) -> KResult<Option<SecretBytes>>;
    /// Saves `key` for `vault_id`, replacing an older one.
    fn save(&self, vault_id: &str, key: &[u8]) -> KResult<()>;
    /// Forgets the key of `vault_id`; nothing saved is fine.
    fn forget(&self, vault_id: &str) -> KResult<()>;
}
