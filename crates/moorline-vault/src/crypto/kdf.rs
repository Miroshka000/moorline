use super::{KEY_LEN, Key, random_bytes};
use crate::config::KdfParams;
use crate::error::{VResult, VaultError, json_error};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

const ALGORITHM: &str = "argon2id";
const SALT_LEN: usize = 16;
/// Limits for parameters read from a vault file: a crafted file must not make unlocking
/// allocate several gigabytes or spin for hours. 1 GiB is 16 times the default memory.
const MAX_MEMORY_KIB: u32 = 1024 * 1024;
const MAX_ITERATIONS: u32 = 64;
const MAX_PARALLELISM: u32 = 16;

/// Argon2id parameters and salt of the key that wraps the vault key, kept in `meta` as JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredKdf {
    algorithm: String,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
    /// Hex.
    salt: String,
}

/// Why `params` cannot be used, if they cannot.
fn out_of_range(params: KdfParams) -> Option<String> {
    let fits = (1..=MAX_MEMORY_KIB).contains(&params.memory_kib)
        && (1..=MAX_ITERATIONS).contains(&params.iterations)
        && (1..=MAX_PARALLELISM).contains(&params.parallelism);
    let argon = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEY_LEN),
    );
    match (fits, argon) {
        (true, Ok(_)) => None,
        (false, _) => Some(format!("Argon2id parameters out of range: {params:?}")),
        (true, Err(error)) => Some(format!("Argon2id parameters {params:?}: {error}")),
    }
}

impl StoredKdf {
    /// New parameters with a fresh salt.
    pub(crate) fn fresh(params: KdfParams) -> VResult<Self> {
        if let Some(reason) = out_of_range(params) {
            return Err(VaultError::Invalid(reason));
        }
        Ok(Self {
            algorithm: ALGORITHM.to_owned(),
            memory_kib: params.memory_kib,
            iterations: params.iterations,
            parallelism: params.parallelism,
            salt: hex::encode(random_bytes::<SALT_LEN>()?),
        })
    }

    pub(crate) fn params(&self) -> KdfParams {
        KdfParams {
            memory_kib: self.memory_kib,
            iterations: self.iterations,
            parallelism: self.parallelism,
        }
    }

    /// Cheaper than `wanted` in memory or passes: the next unlock re-wraps with `wanted`.
    pub(crate) fn weaker_than(&self, wanted: KdfParams) -> bool {
        self.memory_kib < wanted.memory_kib || self.iterations < wanted.iterations
    }

    /// The key-encryption key for `master`. Slow by design: call it off the async threads.
    pub(crate) fn derive(&self, master: &[u8]) -> VResult<Key> {
        if self.algorithm != ALGORITHM {
            return Err(VaultError::Corrupt(format!(
                "unknown key derivation `{}`",
                self.algorithm
            )));
        }
        if let Some(reason) = out_of_range(self.params()) {
            return Err(VaultError::Corrupt(reason));
        }
        let salt = hex::decode(&self.salt)
            .map_err(|_| VaultError::Corrupt("the key derivation salt is not hex".into()))?;
        let params = Params::new(
            self.memory_kib,
            self.iterations,
            self.parallelism,
            Some(KEY_LEN),
        )
        .map_err(|e| VaultError::Corrupt(format!("Argon2id parameters: {e}")))?;
        let mut kek = Zeroizing::new([0u8; KEY_LEN]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(master, &salt, kek.as_mut())
            .map_err(|e| VaultError::Internal(format!("Argon2id: {e}")))?;
        Ok(kek)
    }

    pub(crate) fn to_json(&self) -> VResult<Vec<u8>> {
        serde_json::to_vec(self).map_err(|e| json_error("key derivation parameters", &e))
    }

    pub(crate) fn from_json(bytes: &[u8]) -> VResult<Self> {
        serde_json::from_slice(bytes).map_err(|e| json_error("key derivation parameters", &e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: KdfParams = KdfParams {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    #[test]
    fn derives_the_same_key_from_the_same_salt_only() {
        let kdf = StoredKdf::fresh(FAST).unwrap();
        let again = StoredKdf::from_json(&kdf.to_json().unwrap()).unwrap();
        assert_eq!(
            *kdf.derive(b"master").unwrap(),
            *again.derive(b"master").unwrap()
        );
        assert_ne!(
            *kdf.derive(b"master").unwrap(),
            *kdf.derive(b"other").unwrap()
        );
        let other_salt = StoredKdf::fresh(FAST).unwrap();
        assert_ne!(
            *kdf.derive(b"master").unwrap(),
            *other_salt.derive(b"master").unwrap()
        );
    }

    #[test]
    fn rejects_parameters_out_of_range() {
        let huge = KdfParams {
            memory_kib: u32::MAX,
            ..FAST
        };
        assert!(matches!(
            StoredKdf::fresh(huge),
            Err(VaultError::Invalid(_))
        ));
        let mut stored = StoredKdf::fresh(FAST).unwrap();
        stored.iterations = 10_000;
        assert!(matches!(stored.derive(b"x"), Err(VaultError::Corrupt(_))));
        stored.iterations = 1;
        stored.algorithm = "scrypt".into();
        assert!(matches!(stored.derive(b"x"), Err(VaultError::Corrupt(_))));
    }

    #[test]
    fn the_default_cost_is_the_documented_one() {
        let params = KdfParams::default();
        assert_eq!(params.memory_kib, 65_536);
        assert_eq!((params.iterations, params.parallelism), (3, 1));
        assert!(out_of_range(params).is_none());
        let stored = StoredKdf::fresh(FAST).unwrap();
        assert!(stored.weaker_than(params));
        assert!(!stored.weaker_than(FAST));
    }
}
