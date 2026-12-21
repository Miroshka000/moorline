use moorline_api::KError;
use std::io;
use std::net::SocketAddr;

/// Errors of this crate; callers see them as [`KError`].
#[derive(Debug, thiserror::Error)]
pub(crate) enum ForwardError {
    /// The spec asks for something no forward can do.
    #[error("{0}")]
    Invalid(String),
    /// The local listener could not be opened (port in use, no permission, no such address).
    #[error("cannot listen on {addr}: {source}")]
    Listen { addr: SocketAddr, source: io::Error },
}

impl From<ForwardError> for KError {
    fn from(error: ForwardError) -> Self {
        match error {
            ForwardError::Invalid(message) => KError::Invalid(message),
            ForwardError::Listen { .. } => KError::Io(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listen_errors_name_the_address() {
        let error = ForwardError::Listen {
            addr: "127.0.0.1:8080".parse().unwrap(),
            source: io::Error::from(io::ErrorKind::AddrInUse),
        };
        match KError::from(error) {
            KError::Io(message) => assert!(message.contains("127.0.0.1:8080"), "{message}"),
            other => panic!("expected Io, got {other:?}"),
        }
        let invalid = KError::from(ForwardError::Invalid("port 0".into()));
        assert!(matches!(invalid, KError::Invalid(m) if m == "port 0"));
    }
}
