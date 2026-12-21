use super::public_line;
use crate::crypto::random_key;
use crate::error::{VResult, VaultError};
use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
use russh::keys::ssh_key::{LineEnding, PrivateKey};
use zeroize::Zeroizing;

/// A new key pair: OpenSSH private key text and the public key line.
pub(crate) struct GeneratedKey {
    pub(crate) private_key: Zeroizing<String>,
    pub(crate) public_key: String,
}

/// An ed25519 key from the OS random source, commented with `label`.
pub(crate) fn generate_ed25519(label: &str) -> VResult<GeneratedKey> {
    let seed = random_key()?;
    let keypair = Ed25519Keypair::from_seed(&seed);
    let key = PrivateKey::new(KeypairData::Ed25519(keypair), key_comment(label))
        .map_err(|e| VaultError::Internal(format!("building an ed25519 key: {e}")))?;
    let private_key = key
        .to_openssh(LineEnding::LF)
        .map_err(|e| VaultError::Internal(format!("encoding an ed25519 key: {e}")))?;
    Ok(GeneratedKey {
        private_key,
        public_key: public_line(&key)?,
    })
}

/// The label as a key comment: one line without control characters, since the public key line
/// ends up in `authorized_keys`.
fn key_comment(label: &str) -> String {
    let flat: String = label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_distinct_ed25519_keys() {
        let a = generate_ed25519("deploy\nkey").unwrap();
        let b = generate_ed25519("deploy").unwrap();
        assert!(
            a.public_key
                .starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI")
        );
        assert!(a.public_key.ends_with(" deploy key"), "{}", a.public_key);
        assert!(!a.public_key.contains('\n'));
        assert_ne!(a.public_key, b.public_key);
        assert!(
            a.private_key
                .starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n")
        );
        let parsed = PrivateKey::from_openssh(a.private_key.as_bytes()).unwrap();
        assert_eq!(public_line(&parsed).unwrap(), a.public_key);
        assert!(!parsed.is_encrypted());
    }
}
