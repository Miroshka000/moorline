//! Keys the forwarded agent offers: the vault's keys (stored keys, certificates, key files with
//! a `.pub` next to them) and whatever the system agent holds.

use crate::options::SystemAgent;
use crate::system_agent::{self, AgentStream};
use moorline_api::ids::IdentityId;
use moorline_api::model::IdentityKind;
use moorline_api::store::IdentityStore;
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::AgentClient;
use russh::keys::{Certificate, HashAlg, PublicKey};
use std::path::PathBuf;

/// Where the private half of an offered key lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeySource {
    /// `StoredKey` or `Certificate` identity: the vault holds the private key.
    Vault(IdentityId),
    KeyFile {
        identity: IdentityId,
        path: PathBuf,
    },
    /// The system agent signs.
    System,
}

/// One key as the remote side sees it, plus what the confirmation shows.
#[derive(Debug, Clone)]
pub(crate) struct OfferedKey {
    pub blob: Vec<u8>,
    pub comment: String,
    pub label: String,
    /// `SHA256:…` of the public key (of the certified key for a certificate).
    pub fingerprint: String,
    pub source: KeySource,
}

/// Every key on offer, vault keys first, each blob once.
pub(crate) async fn offered(
    identities: &dyn IdentityStore,
    system: &SystemAgent,
) -> Vec<OfferedKey> {
    let mut keys = vault_keys(identities).await;
    for key in system_keys(system).await {
        if !keys.iter().any(|k| k.blob == key.blob) {
            keys.push(key);
        }
    }
    keys
}

async fn vault_keys(identities: &dyn IdentityStore) -> Vec<OfferedKey> {
    let list = match identities.identities().await {
        Ok(list) => list,
        Err(error) => {
            tracing::debug!(%error, "vault keys are not offered to the forwarded agent");
            return Vec::new();
        }
    };
    let mut keys = Vec::new();
    for identity in list {
        let (key_text, cert_text, source) = match &identity.kind {
            IdentityKind::StoredKey { public_key, .. } => (
                Some(public_key.clone()),
                None,
                KeySource::Vault(identity.id),
            ),
            IdentityKind::Certificate {
                public_key,
                certificate,
            } => (
                Some(public_key.clone()),
                Some(certificate.clone()),
                KeySource::Vault(identity.id),
            ),
            IdentityKind::KeyFile { path, .. } => {
                let public = tokio::fs::read_to_string(format!("{path}.pub")).await.ok();
                let source = KeySource::KeyFile {
                    identity: identity.id,
                    path: PathBuf::from(path),
                };
                (public, None, source)
            }
            IdentityKind::Password | IdentityKind::Agent { .. } => continue,
        };
        if let Some(cert) = cert_text
            .as_deref()
            .and_then(|t| Certificate::from_openssh(t.trim()).ok())
        {
            keys.extend(certificate_key(&cert, &identity.label, source.clone()));
        }
        if let Some(public) = key_text
            .as_deref()
            .and_then(|t| PublicKey::from_openssh(t.trim()).ok())
        {
            keys.extend(public_key(&public, &identity.label, source));
        }
    }
    keys
}

async fn system_keys(system: &SystemAgent) -> Vec<OfferedKey> {
    let Some(stream) = system_agent::connect(system).await else {
        return Vec::new();
    };
    let mut agent: AgentClient<AgentStream> = AgentClient::connect(stream);
    let listed = tokio::time::timeout(system_agent::LIST_TIMEOUT, agent.request_identities()).await;
    let identities = listed.ok().and_then(Result::ok).unwrap_or_default();
    identities
        .into_iter()
        .filter_map(|identity| match identity {
            AgentIdentity::PublicKey { key, comment } => {
                public_key(&key, &comment, KeySource::System)
            }
            AgentIdentity::Certificate {
                certificate,
                comment,
            } => certificate_key(&certificate, &comment, KeySource::System),
        })
        .collect()
}

fn public_key(key: &PublicKey, label: &str, source: KeySource) -> Option<OfferedKey> {
    Some(OfferedKey {
        blob: key.to_bytes().ok()?,
        comment: label.to_owned(),
        label: label.to_owned(),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        source,
    })
}

fn certificate_key(cert: &Certificate, label: &str, source: KeySource) -> Option<OfferedKey> {
    let certified = PublicKey::new(cert.public_key().clone(), "");
    Some(OfferedKey {
        blob: cert.to_bytes().ok()?,
        comment: label.to_owned(),
        label: format!("{label} (certificate)"),
        fingerprint: certified.fingerprint(HashAlg::Sha256).to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::secret::SecretBytes;
    use moorline_testkit::env::{TestEnv, TestKey};
    use moorline_testkit::{FakeIdentityStore, VaultGate};

    #[tokio::test]
    async fn vault_keys_and_certificates_are_offered_but_passwords_are_not() {
        let env = TestEnv::from_env();
        let store = FakeIdentityStore::new(VaultGate::unlocked("m"), &[]);
        let key = env.public_key(TestKey::Ed25519).unwrap();
        let kind = IdentityKind::StoredKey {
            public_key: key.clone(),
            has_passphrase: false,
        };
        let private = SecretBytes::new(env.private_key(TestKey::Ed25519).unwrap().into_bytes());
        let stored = store
            .add_identity("main".into(), kind, Some(private), None)
            .await
            .unwrap();
        let cert_kind = IdentityKind::Certificate {
            public_key: env.public_key(TestKey::Certificate).unwrap(),
            certificate: env.certificate().unwrap(),
        };
        let private = SecretBytes::new(env.private_key(TestKey::Certificate).unwrap().into_bytes());
        store
            .add_identity("cert".into(), cert_kind, Some(private), None)
            .await
            .unwrap();
        let password = Some(moorline_api::secret::Secret::new("pw".into()));
        store
            .add_identity("pw".into(), IdentityKind::Password, None, password)
            .await
            .unwrap();

        let keys = offered(&store, &SystemAgent::Off).await;
        let labels: Vec<&str> = keys.iter().map(|k| k.label.as_str()).collect();
        assert_eq!(labels, ["cert (certificate)", "cert", "main"]);
        let main = keys.iter().find(|k| k.label == "main").unwrap();
        assert_eq!(main.source, KeySource::Vault(stored));
        assert_eq!(
            main.fingerprint,
            moorline_testkit::ssh_keys::fingerprint(&key).unwrap()
        );
    }
}
