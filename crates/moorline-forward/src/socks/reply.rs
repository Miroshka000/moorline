use super::{ATYP_IPV4, VERSION};
use moorline_api::KError;
use std::io;
use tokio::io::{AsyncWrite, AsyncWriteExt};

/// Reply codes this server sends (RFC 1928 §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Succeeded,
    GeneralFailure,
    HostUnreachable,
    ConnectionRefused,
    CommandNotSupported,
    AddressTypeNotSupported,
}

impl Reply {
    fn code(self) -> u8 {
        match self {
            Reply::Succeeded => 0x00,
            Reply::GeneralFailure => 0x01,
            Reply::HostUnreachable => 0x04,
            Reply::ConnectionRefused => 0x05,
            Reply::CommandNotSupported => 0x07,
            Reply::AddressTypeNotSupported => 0x08,
        }
    }

    /// How a `direct-tcpip` channel that did not open looks to the SOCKS client.
    pub(crate) fn for_error(error: &KError) -> Self {
        match error {
            KError::Timeout { .. } => Reply::HostUnreachable,
            KError::Connection(_) => Reply::ConnectionRefused,
            _ => Reply::GeneralFailure,
        }
    }
}

/// Sends `reply` with the bound address `0.0.0.0:0`: the server picks the outgoing address, and
/// clients of a CONNECT do not use it (`ssh -D` answers the same).
pub(crate) async fn send_reply<S>(stream: &mut S, reply: Reply) -> io::Result<()>
where
    S: AsyncWrite + Unpin,
{
    let message = [VERSION, reply.code(), 0x00, ATYP_IPV4, 0, 0, 0, 0, 0, 0];
    stream.write_all(&message).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn replies_carry_the_code_and_an_empty_ipv4_address() {
        let mut sent = Vec::new();
        send_reply(&mut sent, Reply::ConnectionRefused)
            .await
            .unwrap();
        assert_eq!(sent, [5, 5, 0, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn channel_errors_map_to_socks_codes() {
        assert_eq!(
            Reply::for_error(&KError::Timeout { secs: 30 }),
            Reply::HostUnreachable
        );
        assert_eq!(
            Reply::for_error(&KError::Connection("refused".into())),
            Reply::ConnectionRefused
        );
        assert_eq!(
            Reply::for_error(&KError::Disconnected),
            Reply::GeneralFailure
        );
    }
}
