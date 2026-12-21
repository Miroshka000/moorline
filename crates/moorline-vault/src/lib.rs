//! moorline-vault: the encrypted vault behind `Vault`, `HostStore`, `IdentityStore`,
//! `SecretSource`, `KnownHosts` and `AuditLog` (ARCHITECTURE §6, §9).
//!
//! - [`open()`] opens or creates `<data_dir>/vault.sqlite` and hands out every view of it as
//!   [`VaultParts`]; a new file starts uninitialized, an existing one locked.
//! - Every record is sealed with XChaCha20-Poly1305 under a random vault key (DEK), with AAD
//!   `table ‖ id ‖ record version`; only `id`, `updated_at` and `deleted` stay readable. The DEK
//!   is wrapped by `Argon2id(master)`, whose parameters and salt live in `meta`.
//! - "Remember on this device" keeps the DEK in a [`DeviceKeyStore`], by default the OS keyring.
//! - The audit log is an HMAC-SHA256 chain on `HKDF(DEK, "moorline-audit")` with its head sealed
//!   in `meta`; appends run in `BEGIN IMMEDIATE`, so the GUI and a headless instance can share it.
//! - `add_identity` reads OpenSSH, PEM and PPK private keys; `generate_key` makes ed25519 keys.
//!
//! The stores are async; SQLite and Argon2 run on blocking threads, keyring calls on their own
//! thread with a timeout.

mod audit;
mod config;
mod crypto;
mod db;
mod device_keys;
mod error;
mod hosts;
mod identities;
mod keys;
mod known_hosts;
mod open;
mod vault;

pub use config::*;
pub use device_keys::*;
pub use open::*;
