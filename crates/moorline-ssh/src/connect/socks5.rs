//! SOCKS5 `CONNECT` (RFC 1928) with optional username/password (RFC 1929).

use super::proxy::ProxyLogin;
use moorline_api::{KError, KResult};
use std::net::IpAddr;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const VERSION: u8 = 5;
const NO_AUTH: u8 = 0;
const USER_PASSWORD: u8 = 2;
const NO_METHOD: u8 = 0xff;
const CONNECT: u8 = 1;
const IPV4: u8 = 1;
const DOMAIN: u8 = 3;
const IPV6: u8 = 4;

/// Asks the proxy on `stream` to connect to `host:port`.
pub(crate) async fn connect<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    host: &str,
    port: u16,
    login: Option<&ProxyLogin>,
) -> KResult<()> {
    let method = greet(stream, login.is_some()).await?;
    if method == USER_PASSWORD {
        let login = login.ok_or_else(|| failed("the proxy wants a username"))?;
        authenticate(stream, login).await?;
    }
    stream.write_all(&request(host, port)?).await.map_err(io)?;
    read_reply(stream).await
}

async fn greet<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, login: bool) -> KResult<u8> {
    let greeting: &[u8] = if login {
        &[VERSION, 2, NO_AUTH, USER_PASSWORD]
    } else {
        &[VERSION, 1, NO_AUTH]
    };
    stream.write_all(greeting).await.map_err(io)?;
    let mut answer = [0u8; 2];
    stream.read_exact(&mut answer).await.map_err(io)?;
    match answer {
        [VERSION, NO_METHOD] => Err(failed("the proxy accepts none of our login methods")),
        [VERSION, method @ (NO_AUTH | USER_PASSWORD)] => Ok(method),
        _ => Err(failed("the proxy does not speak SOCKS5")),
    }
}

async fn authenticate<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    login: &ProxyLogin,
) -> KResult<()> {
    let user = login.user.as_bytes();
    let password = login.password.expose().as_bytes();
    let (Ok(user_len), Ok(password_len)) = (u8::try_from(user.len()), u8::try_from(password.len()))
    else {
        return Err(KError::Invalid(
            "a SOCKS5 username or password is longer than 255 bytes".into(),
        ));
    };
    let mut message = zeroize::Zeroizing::new(Vec::with_capacity(3 + user.len() + password.len()));
    message.extend_from_slice(&[1, user_len]);
    message.extend_from_slice(user);
    message.push(password_len);
    message.extend_from_slice(password);
    stream.write_all(&message).await.map_err(io)?;
    let mut answer = [0u8; 2];
    stream.read_exact(&mut answer).await.map_err(io)?;
    if answer[1] != 0 {
        return Err(KError::AuthFailed(
            "the SOCKS5 proxy rejected the username or password".into(),
        ));
    }
    Ok(())
}

fn request(host: &str, port: u16) -> KResult<Vec<u8>> {
    let mut message = vec![VERSION, CONNECT, 0];
    match host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        Ok(IpAddr::V4(ip)) => {
            message.push(IPV4);
            message.extend_from_slice(&ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            message.push(IPV6);
            message.extend_from_slice(&ip.octets());
        }
        Err(_) => {
            let len = u8::try_from(host.len())
                .map_err(|_| KError::Invalid("the host name is too long for SOCKS5".into()))?;
            message.extend_from_slice(&[DOMAIN, len]);
            message.extend_from_slice(host.as_bytes());
        }
    }
    message.extend_from_slice(&port.to_be_bytes());
    Ok(message)
}

async fn read_reply<S: AsyncRead + Unpin>(stream: &mut S) -> KResult<()> {
    let mut head = [0u8; 4];
    stream.read_exact(&mut head).await.map_err(io)?;
    if head[1] != 0 {
        return Err(failed(reply_text(head[1])));
    }
    let address_len = match head[3] {
        IPV4 => 4,
        IPV6 => 16,
        DOMAIN => usize::from(stream.read_u8().await.map_err(io)?),
        _ => return Err(failed("the proxy sent a malformed reply")),
    };
    let mut rest = vec![0u8; address_len + 2];
    stream.read_exact(&mut rest).await.map_err(io)?;
    Ok(())
}

fn reply_text(code: u8) -> &'static str {
    match code {
        1 => "the proxy failed",
        2 => "the proxy does not allow this connection",
        3 => "the proxy: network unreachable",
        4 => "the proxy: host unreachable",
        5 => "the proxy: connection refused",
        6 => "the proxy: TTL expired",
        7 => "the proxy does not support CONNECT",
        8 => "the proxy does not support this address type",
        _ => "the proxy refused the connection",
    }
}

fn failed(what: &str) -> KError {
    KError::Connection(format!("SOCKS5: {what}"))
}

fn io(error: std::io::Error) -> KError {
    KError::Connection(format!("SOCKS5 proxy: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::secret::Secret;

    /// Plays the proxy side of one exchange and returns what the client asked for.
    async fn proxy_side(mut s: tokio::io::DuplexStream, method: u8, reply: u8) -> Vec<u8> {
        let mut greeting = [0u8; 2];
        s.read_exact(&mut greeting).await.unwrap();
        let mut methods = vec![0u8; usize::from(greeting[1])];
        s.read_exact(&mut methods).await.unwrap();
        s.write_all(&[VERSION, method]).await.unwrap();
        let mut seen = Vec::new();
        if method == USER_PASSWORD {
            let mut ver_len = [0u8; 2];
            s.read_exact(&mut ver_len).await.unwrap();
            let mut user = vec![0u8; usize::from(ver_len[1])];
            s.read_exact(&mut user).await.unwrap();
            let mut pass = vec![0u8; usize::from(s.read_u8().await.unwrap())];
            s.read_exact(&mut pass).await.unwrap();
            seen.extend(user);
            seen.push(b':');
            seen.extend(pass);
            s.write_all(&[1, 0]).await.unwrap();
        }
        let mut head = [0u8; 5];
        s.read_exact(&mut head).await.unwrap();
        let mut target = vec![0u8; usize::from(head[4]) + 2];
        s.read_exact(&mut target).await.unwrap();
        seen.extend(&target[..target.len() - 2]);
        s.write_all(&[VERSION, reply, 0, IPV4, 0, 0, 0, 0, 0, 0])
            .await
            .unwrap();
        seen
    }

    #[tokio::test]
    async fn connects_by_name_with_a_login() {
        let (mut ours, theirs) = tokio::io::duplex(1024);
        let proxy = tokio::spawn(proxy_side(theirs, USER_PASSWORD, 0));
        let login = ProxyLogin {
            user: "u".into(),
            password: Secret::new("p".into()),
        };
        connect(&mut ours, "target-a", 22, Some(&login))
            .await
            .unwrap();
        assert_eq!(proxy.await.unwrap(), b"u:ptarget-a");
    }

    #[tokio::test]
    async fn refusals_and_ip_targets() {
        let (mut ours, theirs) = tokio::io::duplex(1024);
        tokio::spawn(proxy_side(theirs, NO_AUTH, 5));
        let refused = connect(&mut ours, "example.net", 22, None).await;
        assert!(matches!(refused, Err(KError::Connection(m)) if m.contains("refused")));
        assert_eq!(
            request("10.1.2.3", 22).unwrap(),
            [5, 1, 0, 1, 10, 1, 2, 3, 0, 22]
        );
        assert_eq!(request("[::1]", 22).unwrap()[3], IPV6);
    }
}
