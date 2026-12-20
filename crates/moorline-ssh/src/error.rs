//! Turning russh errors into `KError` at the crate boundary. Messages carry no secrets: russh
//! errors name states and algorithms, never credentials.

use moorline_api::KError;

/// An error of an established session or one of its channels.
pub(crate) fn session_error(error: russh::Error) -> KError {
    match error {
        russh::Error::Disconnect
        | russh::Error::HUP
        | russh::Error::SendError
        | russh::Error::RecvError
        | russh::Error::KeepaliveTimeout
        | russh::Error::InactivityTimeout
        | russh::Error::ConnectionTimeout => KError::Disconnected,
        russh::Error::ChannelOpenFailure(reason) => {
            KError::Remote(format!("the server refused the channel: {reason:?}"))
        }
        russh::Error::RequestDenied => KError::Remote("the server refused the request".into()),
        russh::Error::IO(error) => KError::Io(error.to_string()),
        other => KError::Connection(other.to_string()),
    }
}

/// An error while a connection is being set up.
pub(crate) fn connect_error(error: russh::Error) -> KError {
    match error {
        russh::Error::IO(error) => KError::Connection(error.to_string()),
        russh::Error::Disconnect | russh::Error::HUP | russh::Error::SendError => {
            KError::Connection("the server closed the connection".into())
        }
        other => KError::Connection(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_sessions_read_as_disconnected() {
        for error in [
            russh::Error::Disconnect,
            russh::Error::KeepaliveTimeout,
            russh::Error::InactivityTimeout,
            russh::Error::SendError,
        ] {
            assert!(matches!(session_error(error), KError::Disconnected));
        }
        assert!(matches!(
            session_error(russh::Error::RequestDenied),
            KError::Remote(_)
        ));
        assert!(matches!(
            connect_error(russh::Error::HUP),
            KError::Connection(_)
        ));
    }
}
