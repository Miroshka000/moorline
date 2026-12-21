//! `AuditLog`: an append-only HMAC-SHA256 chain on `HKDF(DEK, "moorline-audit")`. Each record is
//! sealed like every vault record; the chain head (last `seq` and `mac`) is sealed in `meta` from
//! the moment the vault is created, so a removed tail, or a log removed with its head, is
//! detected too.

mod audit_log;
mod chain;
mod verify;

pub(crate) use chain::start_chain;
