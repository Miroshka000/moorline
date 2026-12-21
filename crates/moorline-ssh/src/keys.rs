//! Private keys: decoding (OpenSSH, PEM, PKCS#8, PPK) with a passphrase from the vault or the
//! user, off the async workers because the key derivation of encrypted keys is slow.

use async_trait::async_trait;
use moorline_api::ids::IdentityId;
use moorline_api::secret::Secret;
use moorline_api::store::SecretSource;
use moorline_api::{KError, KResult};
use russh::keys::PrivateKey;
use std::sync::Arc;
use zeroize::Zeroizing;

/// Passphrases the user may type before a key is given up.
const PASSPHRASE_TRIES: usize = 3;

/// Asks the user for the passphrase of the key called `label`; `None` = cancelled.
#[async_trait]
pub(crate) trait AskPassphrase: Send + Sync {
    async fn passphrase(&self, label: &str) -> Option<Secret>;
}

/// The private key in `text`, unlocked with `stored` or with a passphrase the user types.
/// `None` when the key cannot be read or the user gives up; the reason goes to the log only.
pub(crate) async fn unlock(
    text: Zeroizing<String>,
    label: &str,
    stored: Option<Secret>,
    ask: &dyn AskPassphrase,
) -> Option<PrivateKey> {
    let text = Arc::new(text);
    match decode(Arc::clone(&text), None).await {
        Ok(key) => return Some(key),
        Err(error) if !is_encrypted(&error, &text) => {
            tracing::warn!(key = %label, %error, "private key cannot be read");
            return None;
        }
        Err(_) => {}
    }
    if let Some(stored) = stored
        && let Ok(key) = decode(Arc::clone(&text), Some(stored)).await
    {
        return Some(key);
    }
    for _ in 0..PASSPHRASE_TRIES {
        let typed = ask.passphrase(label).await?;
        if let Ok(key) = decode(Arc::clone(&text), Some(typed)).await {
            return Some(key);
        }
    }
    None
}

/// The private key text of a vault identity (`StoredKey`, `Certificate`).
pub(crate) async fn vault_key_text(
    secrets: &dyn SecretSource,
    identity: IdentityId,
) -> KResult<Zeroizing<String>> {
    let bytes = secrets.private_key(identity).await?;
    let text = std::str::from_utf8(bytes.expose())
        .map_err(|_| KError::Invalid(format!("the key of identity {identity} is not text")))?;
    Ok(Zeroizing::new(text.to_owned()))
}

/// The text of a key file, or `None` (logged) when it cannot be read.
pub(crate) async fn file_key_text(path: &std::path::Path) -> Option<Zeroizing<String>> {
    match tokio::fs::read_to_string(path).await {
        Ok(text) => Some(Zeroizing::new(text)),
        Err(error) => {
            tracing::debug!(path = %path.display(), %error, "key file not read");
            None
        }
    }
}

async fn decode(
    text: Arc<Zeroizing<String>>,
    passphrase: Option<Secret>,
) -> Result<PrivateKey, russh::keys::Error> {
    let work = move || {
        russh::keys::decode_secret_key(text.as_str(), passphrase.as_ref().map(Secret::expose))
    };
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or(Err(russh::keys::Error::CouldNotReadKey))
}

fn is_encrypted(error: &russh::keys::Error, text: &str) -> bool {
    matches!(error, russh::keys::Error::KeyIsEncrypted)
        || text.contains("ENCRYPTED")
        || (text.trim_start().starts_with("PuTTY-User-Key-File-")
            && !text.contains("Encryption: none"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::env::{TestEnv, TestKey};
    use std::sync::Mutex;

    /// Answers with the given passphrases in turn, then cancels; counts the questions.
    struct Typed(Mutex<Vec<&'static str>>, Mutex<usize>);

    #[async_trait]
    impl AskPassphrase for Typed {
        async fn passphrase(&self, _label: &str) -> Option<Secret> {
            *self.1.lock().unwrap() += 1;
            let mut answers = self.0.lock().unwrap();
            (!answers.is_empty()).then(|| Secret::new(answers.remove(0).to_owned()))
        }
    }

    fn typed(answers: &[&'static str]) -> Typed {
        Typed(Mutex::new(answers.to_vec()), Mutex::new(0))
    }

    fn text(key: TestKey) -> Zeroizing<String> {
        Zeroizing::new(TestEnv::from_env().private_key(key).unwrap())
    }

    #[tokio::test]
    async fn plain_keys_need_no_passphrase() {
        let ask = typed(&[]);
        assert!(
            unlock(text(TestKey::Ed25519), "k", None, &ask)
                .await
                .is_some()
        );
        assert!(unlock(text(TestKey::Rsa), "k", None, &ask).await.is_some());
        assert_eq!(*ask.1.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn encrypted_keys_take_the_stored_passphrase_then_ask() {
        let passphrase = TestEnv::from_env().passphrase().unwrap();
        let stored = Some(Secret::new(passphrase.clone()));
        let ask = typed(&[]);
        let key = unlock(text(TestKey::Ed25519Passphrase), "k", stored, &ask).await;
        assert!(key.is_some());
        assert_eq!(*ask.1.lock().unwrap(), 0);

        let leaked: &'static str = Box::leak(passphrase.into_boxed_str());
        let ask = typed(&["wrong", leaked]);
        let wrong_stored = Some(Secret::new("nope".into()));
        let key = unlock(text(TestKey::Ed25519Passphrase), "k", wrong_stored, &ask).await;
        assert!(key.is_some());
        assert_eq!(*ask.1.lock().unwrap(), 2);
    }

    #[tokio::test]
    async fn a_cancelled_or_garbage_key_is_none() {
        let ask = typed(&[]);
        assert!(
            unlock(text(TestKey::Ed25519Passphrase), "k", None, &ask)
                .await
                .is_none()
        );
        let garbage = Zeroizing::new("not a key".to_owned());
        assert!(unlock(garbage, "k", None, &ask).await.is_none());
    }
}
