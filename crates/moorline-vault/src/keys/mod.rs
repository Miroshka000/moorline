//! Private keys: ed25519 generation, and import of OpenSSH, PEM and PuTTY PPK keys into the
//! OpenSSH format `moorline-ssh` reads. PEM covers PKCS#1, PKCS#8 and SEC1, plain or encrypted:
//! PKCS#8 with its own encryption, PKCS#1 and SEC1 with traditional `DEK-Info` encryption
//! (AES-128/192/256-CBC, DES-EDE3-CBC, DES-CBC).

mod generate;
mod import;
mod legacy_pem;
mod pem_cipher;

pub(crate) use generate::*;
pub(crate) use import::*;

use crate::error::{VResult, VaultError};
use russh::keys::ssh_key::PrivateKey;

/// `type base64 [comment]` of the public half of `key`.
fn public_line(key: &PrivateKey) -> VResult<String> {
    key.public_key()
        .to_openssh()
        .map_err(|e| VaultError::Internal(format!("encoding a public key: {e}")))
}

/// Stable wording: the UI tells "ask for the passphrase" from other errors by it
/// (`docs/interface-requests/P4.md` §3).
fn needs_passphrase() -> VaultError {
    VaultError::Invalid("the key is encrypted: its passphrase is needed to import it".into())
}

/// Stable wording, like [`needs_passphrase`].
fn wrong_passphrase() -> VaultError {
    VaultError::Invalid("the passphrase does not open this key".into())
}
