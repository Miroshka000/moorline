use crate::VaultGate;
use crate::fixtures::{FixtureIdentity, fixture_time};
use crate::ssh_keys::{fake_ed25519_public_key, fake_private_key};
use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Identity, IdentityKind};
use moorline_api::secret::{Secret, SecretBytes};
use moorline_api::store::{IdentityStore, SecretSource};
use moorline_api::{KError, KResult};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// In-memory [`IdentityStore`] and [`SecretSource`] over the same records, like the vault.
/// `generate_key` makes a well-formed `ssh-ed25519` public key whose private half is only a
/// look-alike: fine for UI and agent work, useless against a real server.
pub struct FakeIdentityStore {
    gate: VaultGate,
    records: Mutex<BTreeMap<IdentityId, FixtureIdentity>>,
}

impl FakeIdentityStore {
    pub fn new(gate: VaultGate, identities: &[FixtureIdentity]) -> Self {
        let records = identities
            .iter()
            .map(|record| (record.identity.id, record.clone()))
            .collect();
        Self {
            gate,
            records: Mutex::new(records),
        }
    }

    fn record<T>(&self, id: IdentityId, f: impl FnOnce(&FixtureIdentity) -> T) -> KResult<T> {
        self.gate.check()?;
        let records = locked(&self.records);
        let record = records
            .get(&id)
            .ok_or_else(|| KError::NotFound(format!("identity {id}")))?;
        Ok(f(record))
    }
}

/// The kinds that need secret material, and which.
fn check_material(kind: &IdentityKind, key: bool, secret: bool) -> KResult<()> {
    let needs_key = matches!(
        kind,
        IdentityKind::StoredKey { .. } | IdentityKind::Certificate { .. }
    );
    if needs_key && !key {
        return Err(KError::Invalid("a stored key needs its private key".into()));
    }
    if matches!(kind, IdentityKind::Password) && !secret {
        return Err(KError::Invalid(
            "a password identity needs the password".into(),
        ));
    }
    Ok(())
}

#[async_trait]
impl IdentityStore for FakeIdentityStore {
    async fn identities(&self) -> KResult<Vec<Identity>> {
        self.gate.check()?;
        let mut identities: Vec<Identity> = locked(&self.records)
            .values()
            .map(|record| record.identity.clone())
            .collect();
        identities.sort_by_key(|i| (i.label.to_lowercase(), i.id));
        Ok(identities)
    }

    async fn add_identity(
        &self,
        label: String,
        kind: IdentityKind,
        private_key: Option<SecretBytes>,
        secret: Option<Secret>,
    ) -> KResult<IdentityId> {
        self.gate.check()?;
        check_material(&kind, private_key.is_some(), secret.is_some())?;
        let id = IdentityId::new();
        let identity = Identity {
            id,
            label,
            kind,
            created_at: fixture_time(),
        };
        let record = FixtureIdentity {
            identity,
            private_key,
            secret,
        };
        locked(&self.records).insert(id, record);
        Ok(id)
    }

    async fn delete_identity(&self, id: IdentityId) -> KResult<()> {
        self.gate.check()?;
        locked(&self.records)
            .remove(&id)
            .map(drop)
            .ok_or_else(|| KError::NotFound(format!("identity {id}")))
    }

    async fn generate_key(&self, label: String) -> KResult<(IdentityId, String)> {
        let seed = IdentityId::new().to_string();
        let public_key = fake_ed25519_public_key(&seed, &label);
        let kind = IdentityKind::StoredKey {
            public_key: public_key.clone(),
            has_passphrase: false,
        };
        let private_key = SecretBytes::new(fake_private_key(&seed).into_bytes());
        let id = self
            .add_identity(label, kind, Some(private_key), None)
            .await?;
        Ok((id, public_key))
    }
}

#[async_trait]
impl SecretSource for FakeIdentityStore {
    async fn private_key(&self, id: IdentityId) -> KResult<SecretBytes> {
        self.record(id, |record| record.private_key.clone())?
            .ok_or_else(|| KError::NotFound(format!("private key of identity {id}")))
    }

    async fn secret(&self, id: IdentityId) -> KResult<Option<Secret>> {
        self.record(id, |record| record.secret.clone())
    }
}
