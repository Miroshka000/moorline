use super::material::SecretMaterial;
use super::prepare::{Prepared, prepare};
use crate::db::{Table, blocking, records};
use crate::error::{VResult, VaultError};
use crate::keys::generate_ed25519;
use crate::vault::SqliteVault;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Identity, IdentityKind};
use moorline_api::secret::{Secret, SecretBytes};
use moorline_api::store::IdentityStore;
use rusqlite::TransactionBehavior;

/// `add_identity` reads stored keys (see `prepare`): PEM and PPK keys are kept as OpenSSH text, a
/// key's public half is filled in, a wrong passphrase or a certificate of another key is
/// `Invalid`. Identities are listed by label without case, then id.
#[async_trait]
impl IdentityStore for SqliteVault {
    async fn identities(&self) -> KResult<Vec<Identity>> {
        let mut identities: Vec<Identity> = self.all(Table::Identities).await?;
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
        self.cipher()?;
        let prepared = blocking(move || prepare(kind, private_key, secret)).await?;
        Ok(self.insert_identity(label, prepared).await?)
    }

    async fn delete_identity(&self, id: IdentityId) -> KResult<()> {
        self.with_records(move |conn, _| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let row = id.to_string();
            if !records::delete(&tx, Table::Identities, &row)? {
                return Err(VaultError::not_found("identity", id));
            }
            records::delete(&tx, Table::Secrets, &row)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
        Ok(())
    }

    async fn generate_key(&self, label: String) -> KResult<(IdentityId, String)> {
        self.cipher()?;
        let generated = generate_ed25519(&label)?;
        let prepared = Prepared {
            kind: IdentityKind::StoredKey {
                public_key: generated.public_key.clone(),
                has_passphrase: false,
            },
            material: SecretMaterial {
                private_key: Some(generated.private_key.as_bytes().to_vec()),
                secret: None,
            },
        };
        let id = self.insert_identity(label, prepared).await?;
        Ok((id, generated.public_key))
    }
}

impl SqliteVault {
    /// Stores a new identity and its material in one transaction.
    async fn insert_identity(&self, label: String, prepared: Prepared) -> VResult<IdentityId> {
        let id = IdentityId::new();
        let Prepared { kind, material } = prepared;
        let identity = Identity {
            id,
            label,
            kind,
            created_at: chrono::Utc::now(),
        };
        self.with_records(move |conn, cipher| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let row = id.to_string();
            records::put(&tx, cipher, Table::Identities, &row, &identity)?;
            if !material.is_empty() {
                records::put_bytes(&tx, cipher, Table::Secrets, &row, &material.encode()?)?;
            }
            tx.commit()?;
            Ok(id)
        })
        .await
    }
}
