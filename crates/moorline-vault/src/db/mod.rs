//! The SQLite file: connection and pragmas, schema migrations, sealed records and `meta`.

mod connection;
pub(crate) mod meta;
pub(crate) mod records;
mod schema;
mod table;

pub(crate) use connection::*;
pub(crate) use table::*;

use crate::error::{VResult, VaultError};

/// Runs blocking work (SQLite, Argon2, the OS keyring) off the async worker threads.
pub(crate) async fn blocking<T, F>(work: F) -> VResult<T>
where
    F: FnOnce() -> VResult<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| VaultError::Internal(format!("blocking vault task: {e}")))?
}

/// Unix milliseconds: `updated_at` of the rows (last write wins when devices sync later).
pub(crate) fn now_millis() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
