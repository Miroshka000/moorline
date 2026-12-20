//! Keys: the host's identity (stored key, key file, certificate, password, agent key) and the
//! default keys in `~/.ssh`.

use super::ask::Asker;
use super::attempt::Attempt;
use crate::keys::{file_key_text, unlock, vault_key_text};
use moorline_api::model::{Identity, IdentityKind};
use moorline_api::{KError, KResult};
use russh::MethodKind;
use russh::keys::{Certificate, PrivateKey};
use std::path::{Path, PathBuf};

/// Default keys in the order they are tried.
const DEFAULT_KEYS: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// A vault answer about one identity. A broken identity is skipped (logged) so the next
/// method can still log in; a locked vault ends the login.
fn usable<T>(result: KResult<T>, label: &str) -> KResult<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(KError::VaultLocked) => Err(KError::VaultLocked),
        Err(error) => {
            tracing::warn!(identity = %label, %error, "identity skipped");
            Ok(None)
        }
    }
}

impl Attempt<'_> {
    /// The host's own identity, if it has one.
    pub(super) async fn identity(&mut self) -> KResult<bool> {
        let Some(id) = self.cx.host.identity else {
            return Ok(false);
        };
        let listed = usable(self.cx.identities.identities().await, &self.cx.host.label)?;
        let Some(identity) = listed.into_iter().flatten().find(|i| i.id == id) else {
            tracing::warn!(host = %self.cx.host.label, "the host's identity no longer exists");
            return Ok(false);
        };
        match &identity.kind {
            IdentityKind::StoredKey { .. } => self.stored_key(&identity, None).await,
            IdentityKind::Certificate { certificate, .. } => {
                let cert = parse_certificate(certificate);
                self.stored_key(&identity, cert).await
            }
            IdentityKind::KeyFile { path, .. } => {
                self.key_file(Path::new(path), Some(&identity)).await
            }
            IdentityKind::Password => {
                let secret = usable(self.cx.secrets.secret(id).await, &identity.label)?;
                self.stored_password = secret.flatten();
                self.stored_password_once().await
            }
            IdentityKind::Agent { fingerprint } => self.system_agent(fingerprint.as_deref()).await,
        }
    }

    async fn stored_key(
        &mut self,
        identity: &Identity,
        cert: Option<Certificate>,
    ) -> KResult<bool> {
        if !self.allows(MethodKind::PublicKey) {
            return Ok(false);
        }
        let label = identity.label.as_str();
        let Some(text) = usable(vault_key_text(self.cx.secrets, identity.id).await, label)? else {
            return Ok(false);
        };
        let stored = usable(self.cx.secrets.secret(identity.id).await, label)?.flatten();
        let asker = Asker { cx: self.cx };
        let Some(key) = unlock(text, &identity.label, stored, &asker).await else {
            return Ok(false);
        };
        self.key_and_certificate(key, cert).await
    }

    /// A key file; its `-cert.pub` certificate is tried first when there is one.
    async fn key_file(&mut self, path: &Path, identity: Option<&Identity>) -> KResult<bool> {
        if !self.allows(MethodKind::PublicKey) {
            return Ok(false);
        }
        let Some(text) = file_key_text(path).await else {
            return Ok(false);
        };
        let stored = match identity {
            Some(identity) => {
                usable(self.cx.secrets.secret(identity.id).await, &identity.label)?.flatten()
            }
            None => None,
        };
        let label = identity.map_or_else(|| path.display().to_string(), |i| i.label.clone());
        let asker = Asker { cx: self.cx };
        let Some(key) = unlock(text, &label, stored, &asker).await else {
            return Ok(false);
        };
        let cert = read_certificate(&certificate_path(path)).await;
        self.key_and_certificate(key, cert).await
    }

    async fn key_and_certificate(
        &mut self,
        key: PrivateKey,
        cert: Option<Certificate>,
    ) -> KResult<bool> {
        match cert {
            Some(cert) => self.certificate(key, cert).await,
            None => self.key(key).await,
        }
    }

    /// `id_ed25519`, `id_ecdsa`, `id_rsa` from the default keys folder.
    pub(super) async fn default_keys(&mut self) -> KResult<bool> {
        let Some(dir) = self.cx.options.default_keys_dir.clone() else {
            return Ok(false);
        };
        for name in DEFAULT_KEYS {
            let path = dir.join(name);
            if !self.allows(MethodKind::PublicKey) {
                break;
            }
            if tokio::fs::try_exists(&path).await.unwrap_or(false)
                && self.key_file(&path, None).await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn certificate_path(key: &Path) -> PathBuf {
    let mut name = key.as_os_str().to_owned();
    name.push("-cert.pub");
    PathBuf::from(name)
}

async fn read_certificate(path: &Path) -> Option<Certificate> {
    let text = tokio::fs::read_to_string(path).await.ok()?;
    parse_certificate(&text)
}

fn parse_certificate(text: &str) -> Option<Certificate> {
    match Certificate::from_openssh(text.trim()) {
        Ok(cert) => Some(cert),
        Err(error) => {
            tracing::warn!(%error, "certificate cannot be read");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::env::TestEnv;

    #[test]
    fn broken_identities_are_skipped_but_a_locked_vault_stops_the_login() {
        let locked = usable::<()>(Err(KError::VaultLocked), "k");
        assert!(matches!(locked, Err(KError::VaultLocked)));
        let missing = usable::<()>(Err(KError::NotFound("private key".into())), "k");
        assert!(matches!(missing, Ok(None)));
        assert!(matches!(usable(Ok(3), "k"), Ok(Some(3))));
    }

    #[test]
    fn certificates_sit_next_to_their_keys() {
        assert_eq!(
            certificate_path(Path::new("/home/u/.ssh/id_ed25519")),
            PathBuf::from("/home/u/.ssh/id_ed25519-cert.pub")
        );
        let cert = TestEnv::from_env().certificate().unwrap();
        assert!(parse_certificate(&cert).is_some());
        assert!(parse_certificate("ssh-ed25519 AAAA").is_none());
    }
}
