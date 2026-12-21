//! The single agent-settings record. A new vault saves it with the defaults, so a missing record
//! means the file was changed outside Moorline: that is an error, never the defaults, or anyone
//! with the file could drop the user's deny rules without the vault key.

use crate::crypto::RecordCipher;
use crate::db::{Table, records};
use crate::error::{VResult, VaultError};
use moorline_api::agent::AgentSettings;
use moorline_api::store::AgentSettingsChange;
use rusqlite::{Connection, TransactionBehavior};

/// Row id of the record (the nil UUID: the same on every device).
const AGENT_SETTINGS_ID: &str = "00000000-0000-0000-0000-000000000000";

/// Saves the defaults; part of creating a vault.
pub(crate) fn save_default_agent_settings(conn: &Connection, cipher: &RecordCipher) -> VResult<()> {
    save(conn, cipher, &AgentSettings::default())
}

/// Replaces the record, also one that was removed.
pub(super) fn save(
    conn: &Connection,
    cipher: &RecordCipher,
    settings: &AgentSettings,
) -> VResult<()> {
    records::put(
        conn,
        cipher,
        Table::AgentSettings,
        AGENT_SETTINGS_ID,
        settings,
    )
}

/// Reads, changes and saves the record in one `BEGIN IMMEDIATE` transaction, so a writer in
/// another process waits instead of overwriting the change.
pub(super) fn update(
    conn: &mut Connection,
    cipher: &RecordCipher,
    change: AgentSettingsChange,
) -> VResult<AgentSettings> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut settings = load(&tx, cipher)?;
    change(&mut settings);
    save(&tx, cipher, &settings)?;
    tx.commit()?;
    Ok(settings)
}

/// The saved settings; `Corrupt` when the record is missing, deleted or damaged.
pub(super) fn load(conn: &Connection, cipher: &RecordCipher) -> VResult<AgentSettings> {
    records::get(conn, cipher, Table::AgentSettings, AGENT_SETTINGS_ID)?.ok_or_else(|| {
        VaultError::Corrupt(
            "the agent settings are missing: the vault was changed outside Moorline".into(),
        )
    })
}
