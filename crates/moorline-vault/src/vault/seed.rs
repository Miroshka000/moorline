//! Records every vault holds from the moment it is created, written in the same transaction as
//! its key: the head of the empty audit chain and the default agent settings. Their absence
//! later shows the file was changed outside Moorline, instead of reading as "nothing yet".

use crate::crypto::RecordCipher;
use crate::error::VResult;
use rusqlite::Connection;

pub(super) fn seed_new_vault(conn: &Connection, cipher: &RecordCipher) -> VResult<()> {
    crate::audit::start_chain(conn, cipher)?;
    crate::hosts::save_default_agent_settings(conn, cipher)
}
