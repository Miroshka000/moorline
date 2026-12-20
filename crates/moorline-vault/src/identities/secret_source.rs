use super::material::SecretMaterial;
use crate::db::{Table, records};
use crate::error::{VResult, VaultError};
use crate::vault::SqliteVault;
use async_trait::async_trait;
use moorline_api::ids::IdentityId;
use moorline_api::secret::{Secret, SecretBytes};
use moorline_api::store::SecretSource;
use moorline_api::{KError, KResult};

/// `NotFound` for an unknown identity, and from `private_key` for one without a private key.
#[async_trait]
impl SecretSource for SqliteVault {
    async fn private_key(&self, id: IdentityId) -> KResult<SecretBytes> {
        let mut material = self.material(id).await?;
        material
            .private_key
            .take()
            .map(SecretBytes::new)
            .ok_or_else(|| KError::NotFound(format!("private key of identity {id}")))
    }

    async fn secret(&self, id: IdentityId) -> KResult<Option<Secret>> {
        let mut material = self.material(id).await?;
        Ok(material.secret.take().map(Secret::new))
    }
}

impl SqliteVault {
    /// The secret material of identity `id` (empty when it has none).
    async fn material(&self, id: IdentityId) -> VResult<SecretMaterial> {
        self.with_records(move |conn, cipher| {
            let row = id.to_string();
            if !records::exists(conn, Table::Identities, &row)? {
                return Err(VaultError::not_found("identity", id));
            }
            match records::get_bytes(conn, cipher, Table::Secrets, &row)? {
                Some(bytes) => SecretMaterial::decode(&bytes),
                None => Ok(SecretMaterial::default()),
            }
        })
        .await
    }
}
