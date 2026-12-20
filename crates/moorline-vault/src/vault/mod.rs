//! The vault object: lock state, master password and device key, and the shared helpers every
//! store uses (`SqliteVault` implements all six vault traits).

mod device_unlock;
mod lifecycle;
mod master_key;
mod record_access;
mod seed;
mod sqlite_vault;

pub(crate) use sqlite_vault::*;
