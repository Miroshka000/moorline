use moorline_api::KError;
use std::path::Path;

/// Errors inside the crate; [`KError`] at the trait boundary.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("io: {0}")]
    Io(String),
    #[error("internal: {0}")]
    Internal(String),
}

pub(crate) type CResult<T> = Result<T, ConfigError>;

impl ConfigError {
    /// A file error, naming the file.
    pub(crate) fn file(path: &Path, error: &std::io::Error) -> Self {
        let message = format!("{}: {error}", path.display());
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound(message),
            _ => Self::Io(message),
        }
    }
}

impl From<ConfigError> for KError {
    fn from(error: ConfigError) -> Self {
        match error {
            ConfigError::NotFound(what) => KError::NotFound(what),
            ConfigError::Invalid(what) => KError::Invalid(what),
            ConfigError::Io(what) => KError::Io(what),
            ConfigError::Internal(what) => KError::Internal(what),
        }
    }
}

/// Runs blocking file work off the async worker threads.
pub(crate) async fn blocking<T, F>(work: F) -> CResult<T>
where
    F: FnOnce() -> CResult<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ConfigError::Internal(format!("blocking config task: {e}")))?
}
