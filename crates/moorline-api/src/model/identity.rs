use crate::ids::IdentityId;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Identity {
    pub id: IdentityId,
    pub label: String,
    pub kind: IdentityKind,
    pub created_at: DateTime<Utc>,
}

/// What kind of credential an identity is. The secret part lives encrypted in the vault.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IdentityKind {
    /// Private key stored (encrypted) in the vault. `public_key` is OpenSSH text.
    StoredKey {
        public_key: String,
        has_passphrase: bool,
    },
    /// Private key file on disk; vault may hold its passphrase.
    KeyFile { path: String, has_passphrase: bool },
    /// Password stored in the vault.
    Password,
    /// Use the system SSH agent (optionally pin one key by fingerprint).
    Agent { fingerprint: Option<String> },
    /// Stored key + OpenSSH certificate.
    Certificate {
        public_key: String,
        certificate: String,
    },
}
