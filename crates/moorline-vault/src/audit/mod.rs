//! `AuditLog`: an append-only HMAC-SHA256 chain on `HKDF(DEK, "moorline-audit")`. Each record is
//! sealed like every vault record; the chain head (last `seq` and `mac`) is sealed in `meta`, so a
//! removed tail is detected too.

mod audit_log;
mod chain;
mod verify;
