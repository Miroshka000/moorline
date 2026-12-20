//! Host key checks: known keys by `HostId` through `KnownHosts`, anything else is a question to
//! the user through `Interaction`.

use crate::connect::ConnectClock;
use chrono::Utc;
use moorline_api::ids::HostId;
use moorline_api::interact::{HostKeyDecision, HostKeyQuestion, Interaction};
use moorline_api::model::KnownHost;
use moorline_api::store::KnownHosts;
use moorline_api::{KError, KResult};
use russh::keys::{HashAlg, PublicKey};
use std::sync::Arc;

/// One hop of a connection as the host key check and the questions see it.
#[derive(Debug, Clone)]
pub(crate) struct Hop {
    pub host: HostId,
    pub label: String,
    /// `address:port` as seen on the wire, after the jump.
    pub endpoint: String,
    /// Reached straight from this machine (no jump host in front).
    pub direct: bool,
    pub initiator: Option<String>,
}

/// A presented host key in the form `KnownHosts` stores.
pub(crate) struct PresentedKey {
    pub key_type: String,
    pub fingerprint: String,
    pub public_key: String,
}

impl PresentedKey {
    pub(crate) fn new(key: &PublicKey) -> KResult<Self> {
        let public_key = key
            .to_openssh()
            .map_err(|e| KError::Connection(format!("unreadable host key: {e}")))?;
        Ok(Self {
            key_type: key.algorithm().as_str().to_owned(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
            public_key,
        })
    }
}

pub(crate) struct HostKeyCheck {
    pub known_hosts: Arc<dyn KnownHosts>,
    pub interaction: Arc<dyn Interaction>,
    pub clock: ConnectClock,
}

impl HostKeyCheck {
    /// Known keys of `hop`: by host id; for a direct hop without them, by endpoint alone
    /// (imported or quick-connect entries).
    pub(crate) async fn known(&self, hop: &Hop) -> KResult<Vec<KnownHost>> {
        let by_host = self
            .known_hosts
            .lookup(Some(hop.host), &hop.endpoint)
            .await?;
        if !by_host.is_empty() || !hop.direct {
            return Ok(by_host);
        }
        self.known_hosts.lookup(None, &hop.endpoint).await
    }

    /// `Ok` when `key` is trusted for `hop`, by `KnownHosts` or by the user.
    pub(crate) async fn verify(&self, hop: &Hop, key: &PublicKey) -> KResult<()> {
        let presented = PresentedKey::new(key)?;
        let known = self.known(hop).await?;
        if known.iter().any(|k| k.fingerprint == presented.fingerprint) {
            return Ok(());
        }
        let changed_from = known
            .iter()
            .find(|k| k.key_type == presented.key_type)
            .or_else(|| known.first())
            .map(|k| k.fingerprint.clone());
        let question = HostKeyQuestion {
            host: hop.host,
            endpoint: hop.endpoint.clone(),
            key_type: presented.key_type.clone(),
            fingerprint: presented.fingerprint.clone(),
            changed_from,
            initiator: hop.initiator.clone(),
        };
        let decision = self
            .clock
            .human(self.interaction.confirm_host_key(question))
            .await;
        match decision {
            HostKeyDecision::TrustOnce => Ok(()),
            HostKeyDecision::TrustAndSave => self.save(hop, presented).await,
            HostKeyDecision::Reject => Err(KError::HostKeyRejected {
                host: hop.label.clone(),
            }),
        }
    }

    async fn save(&self, hop: &Hop, presented: PresentedKey) -> KResult<()> {
        let entry = KnownHost {
            host: Some(hop.host),
            endpoint: hop.endpoint.clone(),
            key_type: presented.key_type,
            fingerprint: presented.fingerprint,
            public_key: presented.public_key,
            first_seen: Utc::now(),
        };
        self.known_hosts.save(entry).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::{Asked, AutoInteraction, FakeKnownHosts, VaultGate};

    const KEY_A: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJfRd9S9whhVei/oBgXs3or/yRlfz+C6FOe42cnyS6hc a";

    fn hop(direct: bool) -> Hop {
        Hop {
            host: HostId::new(),
            label: "web".into(),
            endpoint: "10.0.0.5:22".into(),
            direct,
            initiator: Some("claude-code".into()),
        }
    }

    fn check(answer: HostKeyDecision) -> (HostKeyCheck, Arc<AutoInteraction>, Arc<FakeKnownHosts>) {
        let interaction = Arc::new(AutoInteraction::trusting("").with_host_key(answer));
        let known = Arc::new(FakeKnownHosts::new(VaultGate::unlocked("m"), &[]));
        let check = HostKeyCheck {
            known_hosts: known.clone(),
            interaction: interaction.clone(),
            clock: ConnectClock::default(),
        };
        (check, interaction, known)
    }

    fn key() -> PublicKey {
        PublicKey::from_openssh(KEY_A).unwrap()
    }

    fn entry(host: Option<HostId>, fingerprint: &str) -> KnownHost {
        KnownHost {
            host,
            endpoint: "10.0.0.5:22".into(),
            key_type: "ssh-ed25519".into(),
            fingerprint: fingerprint.into(),
            public_key: String::new(),
            first_seen: Utc::now(),
        }
    }

    #[tokio::test]
    async fn new_keys_are_asked_and_saved_by_host_id() {
        let (check, interaction, known) = check(HostKeyDecision::TrustAndSave);
        let hop = hop(true);
        check.verify(&hop, &key()).await.unwrap();
        let saved = known.lookup(Some(hop.host), &hop.endpoint).await.unwrap();
        assert_eq!(
            saved[0].fingerprint,
            "SHA256:cSnWz+6o+1TS80Dei7719o2+DbL2IabtDlUnDffAa0M"
        );
        assert!(matches!(interaction.asked().as_slice(),
            [Asked::HostKey(q)] if q.changed_from.is_none() && q.initiator.as_deref() == Some("claude-code")));
        // Known now: no second question.
        check.verify(&hop, &key()).await.unwrap();
        assert_eq!(interaction.asked().len(), 1);
    }

    #[tokio::test]
    async fn a_changed_key_names_the_old_fingerprint_and_can_be_rejected() {
        let (check, interaction, known) = check(HostKeyDecision::Reject);
        let hop = hop(false);
        known
            .save(entry(Some(hop.host), "SHA256:old"))
            .await
            .unwrap();
        let rejected = check.verify(&hop, &key()).await;
        assert!(matches!(rejected, Err(KError::HostKeyRejected { host }) if host == "web"));
        assert!(matches!(interaction.asked().as_slice(),
            [Asked::HostKey(q)] if q.changed_from.as_deref() == Some("SHA256:old")));
    }

    #[tokio::test]
    async fn endpoint_entries_count_only_for_direct_hops() {
        let (check, interaction, known) = check(HostKeyDecision::TrustOnce);
        let fingerprint = PresentedKey::new(&key()).unwrap().fingerprint;
        known.save(entry(None, &fingerprint)).await.unwrap();
        check.verify(&hop(true), &key()).await.unwrap();
        assert!(interaction.asked().is_empty());
        check.verify(&hop(false), &key()).await.unwrap();
        assert_eq!(
            interaction.asked().len(),
            1,
            "behind a jump the endpoint means another machine"
        );
    }
}
