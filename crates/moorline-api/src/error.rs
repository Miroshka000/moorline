use serde::{Deserialize, Serialize};

/// The single error type that crosses crate boundaries. Crates keep their own
/// internal errors and convert at the boundary. Messages must not contain secrets.
#[derive(Debug, Clone, thiserror::Error, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum KError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("vault is locked")]
    VaultLocked,
    #[error("authentication failed: {0}")]
    AuthFailed(String),
    #[error("host key rejected for {host}")]
    HostKeyRejected { host: String },
    #[error("connection failed: {0}")]
    Connection(String),
    #[error("disconnected")]
    Disconnected,
    #[error("timed out after {secs}s")]
    Timeout { secs: u64 },
    #[error("remote command failed: {0}")]
    Remote(String),
    #[error("sftp: {0}")]
    Sftp(String),
    #[error("io: {0}")]
    Io(String),
    #[error("denied by policy: {0}")]
    PolicyDenied(String),
    #[error("denied by user")]
    UserDenied,
    /// Nobody answered the approval in time; the request was withdrawn and nothing ran.
    #[error("approval timed out after {secs}s")]
    ApprovalTimeout { secs: u64 },
    #[error("cancelled")]
    Cancelled,
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("internal: {0}")]
    Internal(String),
}

pub type KResult<T> = Result<T, KError>;

impl From<std::io::Error> for KError {
    fn from(e: std::io::Error) -> Self {
        KError::Io(e.to_string())
    }
}
