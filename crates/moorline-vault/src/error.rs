use moorline_api::KError;

/// Errors inside the vault; [`KError`] at the trait boundary. Messages never carry secrets or
/// decrypted record contents.
#[derive(Debug, thiserror::Error)]
pub(crate) enum VaultError {
    #[error("the vault is locked")]
    Locked,
    #[error("wrong master password")]
    WrongMaster,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    /// A stored record or value failed authentication or does not decode: the file was changed
    /// outside Moorline or is damaged.
    #[error("vault data is damaged: {0}")]
    Corrupt(String),
    #[error("vault database: {0}")]
    Db(#[from] rusqlite::Error),
    /// A [`crate::DeviceKeyStore`] failure, as the store words it.
    #[error("{0}")]
    Keyring(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("internal: {0}")]
    Internal(String),
}

pub(crate) type VResult<T> = Result<T, VaultError>;

impl VaultError {
    pub(crate) fn not_found(what: &str, id: impl std::fmt::Display) -> Self {
        Self::NotFound(format!("{what} {id}"))
    }

    /// A [`crate::DeviceKeyStore`] error, keeping its wording.
    pub(crate) fn keyring(error: KError) -> Self {
        match error {
            KError::Io(message) => Self::Keyring(message),
            other => Self::Keyring(other.to_string()),
        }
    }
}

impl From<VaultError> for KError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Locked => KError::VaultLocked,
            VaultError::WrongMaster => KError::AuthFailed(error.to_string()),
            VaultError::NotFound(what) => KError::NotFound(what),
            VaultError::Invalid(what) => KError::Invalid(what),
            VaultError::Conflict(what) => KError::Conflict(what),
            VaultError::Keyring(message) => KError::Io(message),
            VaultError::Db(_) | VaultError::Io(_) => KError::Io(error.to_string()),
            VaultError::Corrupt(_) | VaultError::Internal(_) => KError::Internal(error.to_string()),
        }
    }
}

/// A JSON (de)serialization failure, without the message: serde_json quotes input values in its
/// errors, and the input may be a decrypted record.
pub(crate) fn json_error(what: &str, error: &serde_json::Error) -> VaultError {
    VaultError::Corrupt(format!(
        "{what} does not decode ({:?} at line {}, column {})",
        error.classify(),
        error.line(),
        error.column()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_the_api_kinds() {
        assert!(matches!(
            KError::from(VaultError::Locked),
            KError::VaultLocked
        ));
        assert!(matches!(
            KError::from(VaultError::WrongMaster),
            KError::AuthFailed(_)
        ));
        assert!(matches!(
            KError::from(VaultError::not_found("host", 7)),
            KError::NotFound(what) if what == "host 7"
        ));
        assert!(matches!(
            KError::from(VaultError::Corrupt("x".into())),
            KError::Internal(_)
        ));
    }

    #[test]
    fn json_errors_do_not_quote_the_input() {
        let secret = "hunter2-secret";
        let error = serde_json::from_str::<u64>(&format!("\"{secret}\"")).unwrap_err();
        let message = json_error("record", &error).to_string();
        assert!(!message.contains(secret), "{message}");
    }
}
