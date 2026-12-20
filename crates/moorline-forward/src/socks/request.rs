use super::{ATYP_DOMAIN, ATYP_IPV4, ATYP_IPV6, Reply, VERSION, send_reply};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const NO_AUTHENTICATION: u8 = 0x00;
const NO_ACCEPTABLE_METHOD: u8 = 0xFF;
const CONNECT: u8 = 0x01;

/// Where a SOCKS client wants to go: a host as the server should resolve it, and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SocksRequest {
    pub(crate) host: String,
    pub(crate) port: u16,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum SocksError {
    #[error("io: {0}")]
    Io(#[from] io::Error),
    #[error("SOCKS version {0} is not supported")]
    Version(u8),
    #[error("the client offers no method without authentication")]
    NoAcceptableMethod,
    #[error("SOCKS command {0} is not supported")]
    Command(u8),
    #[error("SOCKS address type {0} is not supported")]
    AddressType(u8),
    #[error("the requested domain name is not valid")]
    Domain,
}

/// Runs the handshake up to the CONNECT request. A request this server cannot serve has been
/// answered with an error reply by the time this returns `Err`; a CONNECT is answered by the
/// caller once the channel is open (or not).
pub(crate) async fn accept<S>(stream: &mut S) -> Result<SocksRequest, SocksError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    negotiate(stream).await?;
    read_request(stream).await
}

async fn negotiate<S>(stream: &mut S) -> Result<(), SocksError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let [version, count] = read_array(stream).await?;
    if version != VERSION {
        return Err(SocksError::Version(version));
    }
    let mut methods = vec![0; usize::from(count)];
    stream.read_exact(&mut methods).await?;
    if !methods.contains(&NO_AUTHENTICATION) {
        stream.write_all(&[VERSION, NO_ACCEPTABLE_METHOD]).await?;
        return Err(SocksError::NoAcceptableMethod);
    }
    stream.write_all(&[VERSION, NO_AUTHENTICATION]).await?;
    Ok(())
}

async fn read_request<S>(stream: &mut S) -> Result<SocksRequest, SocksError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let [version, command, _reserved, address_type] = read_array(stream).await?;
    if version != VERSION {
        return Err(SocksError::Version(version));
    }
    if command != CONNECT {
        send_reply(stream, Reply::CommandNotSupported).await?;
        return Err(SocksError::Command(command));
    }
    let host = match address_type {
        ATYP_IPV4 => Ipv4Addr::from(read_array::<4, _>(stream).await?).to_string(),
        ATYP_IPV6 => Ipv6Addr::from(read_array::<16, _>(stream).await?).to_string(),
        ATYP_DOMAIN => match read_domain(stream).await {
            Err(SocksError::Domain) => {
                send_reply(stream, Reply::GeneralFailure).await?;
                return Err(SocksError::Domain);
            }
            other => other?,
        },
        other => {
            send_reply(stream, Reply::AddressTypeNotSupported).await?;
            return Err(SocksError::AddressType(other));
        }
    };
    let port = u16::from_be_bytes(read_array(stream).await?);
    Ok(SocksRequest { host, port })
}

/// A length-prefixed name, sent to the server as text: it must be printable UTF-8.
async fn read_domain<S>(stream: &mut S) -> Result<String, SocksError>
where
    S: AsyncRead + Unpin,
{
    let [length] = read_array(stream).await?;
    let mut name = vec![0; usize::from(length)];
    stream.read_exact(&mut name).await?;
    let name = String::from_utf8(name).map_err(|_| SocksError::Domain)?;
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(SocksError::Domain);
    }
    Ok(name)
}

async fn read_array<const N: usize, S>(stream: &mut S) -> io::Result<[u8; N]>
where
    S: AsyncRead + Unpin,
{
    let mut bytes = [0; N];
    stream.read_exact(&mut bytes).await?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::DuplexStream;

    /// Runs `accept` against a client that sends `sent`; returns the result and what the
    /// server answered.
    async fn handshake(sent: &[u8]) -> (Result<SocksRequest, SocksError>, Vec<u8>) {
        let (mut server, mut client): (DuplexStream, DuplexStream) = tokio::io::duplex(1024);
        client.write_all(sent).await.unwrap();
        let result = accept(&mut server).await;
        drop(server);
        let mut answered = Vec::new();
        client.read_to_end(&mut answered).await.unwrap();
        (result, answered)
    }

    const GREETING: [u8; 3] = [5, 1, 0];
    const CHOSEN: [u8; 2] = [5, 0];

    fn connect(address: &[u8]) -> Vec<u8> {
        let mut message = GREETING.to_vec();
        message.extend_from_slice(&[5, CONNECT, 0]);
        message.extend_from_slice(address);
        message
    }

    #[tokio::test]
    async fn connect_requests_name_their_target() {
        let cases: [(&[u8], &str, u16); 3] = [
            (&[1, 127, 0, 0, 1, 0, 22], "127.0.0.1", 22),
            (
                &[
                    4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0x1f, 0x90,
                ],
                "::1",
                8080,
            ),
            (&[3, 5, b'n', b'g', b'i', b'n', b'x', 0, 80], "nginx", 80),
        ];
        for (address, host, port) in cases {
            let (result, answered) = handshake(&connect(address)).await;
            let request = result.unwrap();
            assert_eq!((request.host.as_str(), request.port), (host, port));
            assert_eq!(
                answered, CHOSEN,
                "only the method choice is sent before CONNECT"
            );
        }
    }

    #[tokio::test]
    async fn clients_that_need_authentication_are_refused() {
        let (result, answered) = handshake(&[5, 1, 2]).await;
        assert!(matches!(result, Err(SocksError::NoAcceptableMethod)));
        assert_eq!(answered, [5, NO_ACCEPTABLE_METHOD]);
    }

    #[tokio::test]
    async fn other_versions_are_refused_without_a_reply() {
        let (result, answered) = handshake(&[4, 1, 0, 80, 127, 0, 0, 1, 0]).await;
        assert!(matches!(result, Err(SocksError::Version(4))));
        assert!(answered.is_empty());
    }

    #[tokio::test]
    async fn bind_and_udp_get_command_not_supported() {
        let mut message = GREETING.to_vec();
        message.extend_from_slice(&[5, 2, 0, 1, 127, 0, 0, 1, 0, 80]);
        let (result, answered) = handshake(&message).await;
        assert!(matches!(result, Err(SocksError::Command(2))));
        assert_eq!(answered, [5, 0, 5, 7, 0, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[tokio::test]
    async fn unknown_address_types_and_bad_names_are_answered() {
        let (result, answered) = handshake(&connect(&[9, 1, 2])).await;
        assert!(matches!(result, Err(SocksError::AddressType(9))));
        assert_eq!(answered[2..4], [5, 8]);
        for name in [&b""[..], b"a b", b"\xff\xfe", b"ok\n"] {
            let mut address = vec![3, u8::try_from(name.len()).unwrap()];
            address.extend_from_slice(name);
            address.extend_from_slice(&[0, 80]);
            let (result, answered) = handshake(&connect(&address)).await;
            assert!(matches!(result, Err(SocksError::Domain)), "{name:?}");
            assert_eq!(answered[2..4], [5, 1], "{name:?}");
        }
    }
}
