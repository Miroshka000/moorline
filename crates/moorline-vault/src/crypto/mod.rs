//! Crypto of the vault: XChaCha20-Poly1305 sealing, Argon2id key derivation, the record cipher
//! and its audit key, all on keys that are zeroized when dropped.

pub(crate) mod aead;
mod kdf;
mod random;
mod record_cipher;

pub(crate) use kdf::*;
pub(crate) use random::*;
pub(crate) use record_cipher::*;

/// Length of the vault key (DEK) and of every key derived from it.
pub(crate) const KEY_LEN: usize = 32;

/// A 256-bit key, zeroized on drop.
pub(crate) type Key = zeroize::Zeroizing<[u8; KEY_LEN]>;
