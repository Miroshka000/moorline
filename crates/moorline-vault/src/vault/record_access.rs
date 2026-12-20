use super::SqliteVault;
use crate::db::{Table, records};
use crate::error::{VResult, VaultError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt::Display;

/// Single-record operations the stores share. All fail with `Locked` unless unlocked.
impl SqliteVault {
    /// Every live record of `table`.
    pub(crate) async fn all<T>(&self, table: Table) -> VResult<Vec<T>>
    where
        T: DeserializeOwned + Send + 'static,
    {
        let rows = self
            .with_records(move |conn, cipher| records::list::<T>(conn, cipher, table))
            .await?;
        Ok(rows.into_iter().map(|(_, value)| value).collect())
    }

    /// Record `id` of `table`; `NotFound` names it `<what> <id>`.
    pub(crate) async fn one<T>(
        &self,
        table: Table,
        what: &'static str,
        id: impl Display,
    ) -> VResult<T>
    where
        T: DeserializeOwned + Send + 'static,
    {
        let id = id.to_string();
        self.with_records(move |conn, cipher| {
            records::get::<T>(conn, cipher, table, &id)?
                .ok_or_else(|| VaultError::not_found(what, &id))
        })
        .await
    }

    /// Creates or replaces record `id` of `table`.
    pub(crate) async fn store<T>(&self, table: Table, id: impl Display, value: T) -> VResult<()>
    where
        T: Serialize + Send + 'static,
    {
        let id = id.to_string();
        self.with_records(move |conn, cipher| records::put(conn, cipher, table, &id, &value))
            .await
    }

    /// Deletes record `id` of `table`; `NotFound` when there is none.
    pub(crate) async fn remove(
        &self,
        table: Table,
        what: &'static str,
        id: impl Display,
    ) -> VResult<()> {
        let id = id.to_string();
        self.with_records(move |conn, _| {
            if records::delete(conn, table, &id)? {
                Ok(())
            } else {
                Err(VaultError::not_found(what, &id))
            }
        })
        .await
    }
}
