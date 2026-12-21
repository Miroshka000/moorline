use super::{KEY_LEN, Key};
use crate::error::{VResult, VaultError};
use rand::TryRngCore;
use rand::rngs::OsRng;
use zeroize::Zeroizing;

fn fill(bytes: &mut [u8]) -> VResult<()> {
    OsRng
        .try_fill_bytes(bytes)
        .map_err(|e| VaultError::Internal(format!("OS random source: {e}")))
}

/// `N` bytes from the OS random source (nonces, salts).
pub(crate) fn random_bytes<const N: usize>() -> VResult<[u8; N]> {
    let mut bytes = [0u8; N];
    fill(&mut bytes)?;
    Ok(bytes)
}

/// A fresh random key.
pub(crate) fn random_key() -> VResult<Key> {
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    fill(key.as_mut())?;
    Ok(key)
}
