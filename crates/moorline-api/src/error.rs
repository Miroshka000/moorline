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
    /// The target changed since it was read (e.g. `expect_sha256` did not match): read it again.
    #[error("conflict: {0}")]
    Conflict(String),
    /// A reference (e.g. a host label) matched several objects: pick one by id. Only objects the
    /// caller may see are candidates (never a hidden host).
    #[error("ambiguous {what}: {} candidates", .candidates.len())]
    Ambiguous {
        what: String,
        candidates: Vec<Candidate>,
    },
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("internal: {0}")]
    Internal(String),
}

/// One of the objects an ambiguous reference matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Candidate {
    pub id: String,
    pub label: String,
}

pub type KResult<T> = Result<T, KError>;

impl From<std::io::Error> for KError {
    fn from(e: std::io::Error) -> Self {
        KError::Io(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_round_trips_through_json() {
        let all = [
            KError::NotFound("host web".into()),
            KError::VaultLocked,
            KError::AuthFailed("publickey".into()),
            KError::HostKeyRejected { host: "web".into() },
            KError::Connection("refused".into()),
            KError::Disconnected,
            KError::Timeout { secs: 60 },
            KError::Remote("exit 1".into()),
            KError::Sftp("no such file".into()),
            KError::Io("broken pipe".into()),
            KError::PolicyDenied("exec(rm *)".into()),
            KError::UserDenied,
            KError::ApprovalTimeout { secs: 45 },
            KError::Cancelled,
            KError::Invalid("path must be absolute".into()),
            KError::Conflict("file changed".into()),
            KError::Ambiguous {
                what: "host `prod`".into(),
                candidates: vec![Candidate {
                    id: "1".into(),
                    label: "prod".into(),
                }],
            },
            KError::Unsupported("x11".into()),
            KError::Internal("bug".into()),
        ];
        for error in all {
            let json = serde_json::to_value(&error).unwrap();
            let back: KError = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(serde_json::to_value(&back).unwrap(), json);
            assert_eq!(back.to_string(), error.to_string());
        }
    }
}
