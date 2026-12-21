use super::legacy_pem::{self, is_legacy_encrypted};
use super::{needs_passphrase, public_line, wrong_passphrase};
use crate::error::{VResult, VaultError};
use russh::keys::ssh_key::{LineEnding, PrivateKey};
use zeroize::Zeroizing;

/// A private key as the vault keeps it.
pub(crate) enum ImportedKey {
    /// A key the vault could read, as OpenSSH text, with its public key line.
    Parsed {
        private_key: Zeroizing<Vec<u8>>,
        public_key: String,
        /// The stored text is still passphrase-protected (an encrypted OpenSSH key is kept as is).
        encrypted: bool,
    },
    /// Bytes in no format the vault reads: kept exactly as given, `moorline-ssh` reports them.
    Opaque,
}

enum Format {
    OpenSsh,
    /// PEM with traditional `DEK-Info` encryption: the vault decrypts it, then converts it.
    EncryptedTraditionalPem,
    /// Other PEM, or PPK: converted to OpenSSH.
    Foreign {
        encrypted: bool,
    },
    Unknown,
}

const OPENSSH_HEADER: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
const PPK_HEADER: &str = "PuTTY-User-Key-File-";

fn detect(text: &str) -> Format {
    let start = text.trim_start();
    if start.starts_with(OPENSSH_HEADER) {
        return Format::OpenSsh;
    }
    if start.starts_with(PPK_HEADER) {
        let encrypted = text.lines().any(|line| {
            line.strip_prefix("Encryption:")
                .is_some_and(|cipher| cipher.trim() != "none")
        });
        return Format::Foreign { encrypted };
    }
    if start.starts_with("-----BEGIN ") && start.contains("PRIVATE KEY-----") {
        if is_legacy_encrypted(text) {
            return Format::EncryptedTraditionalPem;
        }
        let encrypted = text.contains("-----BEGIN ENCRYPTED PRIVATE KEY-----");
        return Format::Foreign { encrypted };
    }
    Format::Unknown
}

/// Reads `bytes` as a private key. OpenSSH text is kept byte for byte (an encrypted one stays
/// encrypted; a given passphrase must open it); PEM and PPK keys are decrypted with `passphrase`
/// and converted to unencrypted OpenSSH text, which the vault itself encrypts.
pub(crate) fn import_private_key(bytes: &[u8], passphrase: Option<&str>) -> VResult<ImportedKey> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Ok(ImportedKey::Opaque);
    };
    match detect(text) {
        Format::OpenSsh => openssh(text, passphrase),
        Format::EncryptedTraditionalPem => traditional_pem(text, passphrase),
        Format::Foreign { encrypted } => convert(text, encrypted, passphrase),
        Format::Unknown => Ok(ImportedKey::Opaque),
    }
}

fn openssh(text: &str, passphrase: Option<&str>) -> VResult<ImportedKey> {
    // Blank lines around the key are common in pasted keys; the stored text stays as given.
    let Ok(key) = PrivateKey::from_openssh(text.trim()) else {
        return Ok(ImportedKey::Opaque);
    };
    let encrypted = key.is_encrypted();
    if encrypted && let Some(passphrase) = passphrase {
        key.decrypt(passphrase).map_err(|_| wrong_passphrase())?;
    }
    Ok(ImportedKey::Parsed {
        private_key: Zeroizing::new(text.as_bytes().to_vec()),
        public_key: public_line(&key)?,
        encrypted,
    })
}

/// A key under traditional PEM encryption: decrypted here, then read as plain PEM.
fn traditional_pem(text: &str, passphrase: Option<&str>) -> VResult<ImportedKey> {
    let pem = legacy_pem::decrypt(text, passphrase)?;
    let key = russh::keys::decode_secret_key(&pem.text, None).map_err(|_| {
        VaultError::Invalid(format!(
            "the passphrase opens the key, but a `{}` is not supported",
            pem.label
        ))
    })?;
    converted(&key)
}

fn convert(text: &str, encrypted: bool, passphrase: Option<&str>) -> VResult<ImportedKey> {
    if encrypted && passphrase.is_none() {
        return Err(needs_passphrase());
    }
    // A passphrase given for an unencrypted PKCS#8 key would make the decoder expect encryption.
    let key = match russh::keys::decode_secret_key(text, passphrase.filter(|_| encrypted)) {
        Ok(key) => key,
        Err(_) if encrypted => return Err(wrong_passphrase()),
        Err(error) => {
            tracing::warn!(%error, "keeping a private key that does not decode as it was given");
            return Ok(ImportedKey::Opaque);
        }
    };
    converted(&key)
}

/// `key` as unencrypted OpenSSH text, which the vault itself encrypts.
fn converted(key: &PrivateKey) -> VResult<ImportedKey> {
    let openssh = key
        .to_openssh(LineEnding::LF)
        .map_err(|e| VaultError::Internal(format!("encoding a private key: {e}")))?;
    Ok(ImportedKey::Parsed {
        private_key: Zeroizing::new(openssh.as_bytes().to_vec()),
        public_key: public_line(key)?,
        encrypted: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::generate_ed25519;

    #[test]
    fn openssh_text_is_kept_byte_for_byte() {
        let key = generate_ed25519("k").unwrap();
        let ImportedKey::Parsed {
            private_key,
            public_key,
            encrypted,
        } = import_private_key(key.private_key.as_bytes(), Some("ignored")).unwrap()
        else {
            panic!("an OpenSSH key parses");
        };
        assert_eq!(private_key.as_slice(), key.private_key.as_bytes());
        assert_eq!(public_key, key.public_key);
        assert!(!encrypted);
    }

    #[test]
    fn a_pasted_key_with_blank_lines_and_crlf_reads() {
        let key = generate_ed25519("k").unwrap();
        let pasted = format!("\r\n\n{}\r\n\r\n", key.private_key.replace('\n', "\r\n"));
        let imported = import_private_key(pasted.as_bytes(), None).unwrap();
        let ImportedKey::Parsed {
            private_key,
            public_key,
            ..
        } = imported
        else {
            panic!("a pasted OpenSSH key parses");
        };
        assert_eq!(public_key, key.public_key);
        assert_eq!(private_key.as_slice(), pasted.as_bytes(), "kept as given");
    }

    #[test]
    fn unreadable_bytes_are_opaque() {
        let garbage = b"-----BEGIN OPENSSH PRIVATE KEY-----\nconformance\n-----END OPENSSH PRIVATE KEY-----\n";
        for bytes in [&garbage[..], b"not a key", &[0xff, 0xfe, 0x00]] {
            assert!(matches!(
                import_private_key(bytes, None).unwrap(),
                ImportedKey::Opaque
            ));
        }
    }

    #[test]
    fn an_encrypted_foreign_key_needs_its_passphrase() {
        let pkcs8 =
            "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----\n";
        let ppk = "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: aes256-cbc\n";
        for text in [pkcs8, ppk] {
            assert!(matches!(
                import_private_key(text.as_bytes(), None),
                Err(VaultError::Invalid(_))
            ));
            assert!(matches!(
                import_private_key(text.as_bytes(), Some("pw")),
                Err(VaultError::Invalid(_))
            ));
        }
    }
}
