//! Private keys: ed25519 generation, and import of OpenSSH, PEM (PKCS#1, PKCS#8, SEC1, their
//! encrypted forms) and PuTTY PPK keys into the OpenSSH format `moorline-ssh` reads.

mod generate;
mod import;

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
