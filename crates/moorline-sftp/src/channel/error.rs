//! Errors of the SFTP layer and how they cross into `KError`.

use moorline_api::KError;
use russh_sftp::client::error::Error as ClientError;
use russh_sftp::protocol::{Status, StatusCode};

/// What went wrong with one SFTP request. Paths are in the message; nothing secret is.
#[derive(Debug, Clone, thiserror::Error)]
pub(crate) enum SftpError {
    #[error("no such file: {0}")]
    NotFound(String),
    #[error("{0}: permission denied")]
    PermissionDenied(String),
    #[error("{path}: {message}")]
    Failed { path: String, message: String },
    #[error("{0}: not supported by this server")]
    Unsupported(String),
    /// The channel's stream ended (the connection dropped or the server closed it).
    #[error("the sftp channel closed")]
    Closed,
    /// The server sent nothing at all for this long while a request waited.
    #[error("no answer from the server for {0}s")]
    Stalled(u64),
    #[error("sftp protocol: {0}")]
    Protocol(String),
}

impl SftpError {
    pub(crate) fn failed(path: &str, message: impl Into<String>) -> Self {
        SftpError::Failed {
            path: path.to_owned(),
            message: message.into(),
        }
    }

    /// The server answered with a plain failure (it gives no reason in SFTP v3, e.g. a path that
    /// exists or a folder that is not empty).
    pub(crate) fn is_failure(&self) -> bool {
        matches!(self, SftpError::Failed { .. })
    }
}

impl From<SftpError> for KError {
    fn from(error: SftpError) -> Self {
        match error {
            SftpError::NotFound(path) => KError::NotFound(format!("no such file: {path}")),
            SftpError::Closed => KError::Disconnected,
            SftpError::Stalled(secs) => KError::Timeout { secs },
            SftpError::Unsupported(what) => {
                KError::Unsupported(format!("{what}: not supported by this server"))
            }
            other => KError::Sftp(other.to_string()),
        }
    }
}

/// Maps a russh-sftp error of a request about `path`; `closed` = the stream has ended.
pub(crate) fn from_client(error: ClientError, path: &str, closed: bool) -> SftpError {
    match error {
        ClientError::Status(status) => from_status(status, path),
        ClientError::Timeout => SftpError::Stalled(super::REQUEST_TIMEOUT_SECS),
        _ if closed => SftpError::Closed,
        // The stream failed, or the session refused the request because it already stopped.
        ClientError::IO(_) => SftpError::Closed,
        ClientError::UnexpectedBehavior(message) if is_closed_message(&message) => {
            SftpError::Closed
        }
        ClientError::Limited(message) | ClientError::UnexpectedBehavior(message) => {
            SftpError::Protocol(message)
        }
        ClientError::UnexpectedPacket => SftpError::Protocol("unexpected packet".to_owned()),
    }
}

/// russh-sftp's wording when the session has stopped or the request was dropped with it.
fn is_closed_message(message: &str) -> bool {
    ["session closed", "sender dropped", "SendError", "RecvError"]
        .iter()
        .any(|needle| message.contains(needle))
}

fn from_status(status: Status, path: &str) -> SftpError {
    match status.status_code {
        StatusCode::NoSuchFile => SftpError::NotFound(path.to_owned()),
        StatusCode::PermissionDenied => SftpError::PermissionDenied(path.to_owned()),
        StatusCode::OpUnsupported => SftpError::Unsupported(path.to_owned()),
        StatusCode::NoConnection | StatusCode::ConnectionLost => SftpError::Closed,
        StatusCode::Eof => SftpError::failed(path, "unexpected end of file"),
        code @ (StatusCode::Ok | StatusCode::Failure | StatusCode::BadMessage) => {
            let message = status.error_message.trim();
            let message = if message.is_empty() {
                code.to_string()
            } else {
                message.to_owned()
            };
            SftpError::failed(path, message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(code: StatusCode, message: &str) -> ClientError {
        ClientError::Status(Status {
            id: 1,
            status_code: code,
            error_message: message.to_owned(),
            language_tag: "en".to_owned(),
        })
    }

    #[test]
    fn status_codes_map_to_kerror_kinds() {
        let missing = from_client(status(StatusCode::NoSuchFile, ""), "/x", false);
        assert!(matches!(KError::from(missing), KError::NotFound(m) if m.contains("/x")));
        let denied = from_client(status(StatusCode::PermissionDenied, ""), "/x", false);
        assert!(matches!(KError::from(denied), KError::Sftp(m) if m.contains("permission denied")));
        let failure = from_client(status(StatusCode::Failure, "Failure"), "/x", false);
        assert!(failure.is_failure());
        let unsupported = from_client(status(StatusCode::OpUnsupported, ""), "/x", false);
        assert!(matches!(KError::from(unsupported), KError::Unsupported(_)));
    }

    #[test]
    fn a_dead_stream_is_a_disconnect() {
        let io = from_client(ClientError::IO("broken pipe".into()), "/x", false);
        assert!(matches!(KError::from(io), KError::Disconnected));
        let dropped = ClientError::UnexpectedBehavior("sender dropped".into());
        assert!(matches!(
            from_client(dropped, "/x", false),
            SftpError::Closed
        ));
        let any = ClientError::UnexpectedPacket;
        assert!(matches!(from_client(any, "/x", true), SftpError::Closed));
        let stalled = from_client(ClientError::Timeout, "/x", false);
        assert!(matches!(KError::from(stalled), KError::Timeout { .. }));
    }
}
