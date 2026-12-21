//! HTTP `CONNECT` proxies (RFC 9110 §9.3.6) with optional Basic auth.

use super::proxy::ProxyLogin;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::{KError, KResult};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

/// The longest response head we read before giving up.
const MAX_HEAD_BYTES: usize = 16 * 1024;

/// Asks the proxy on `stream` to connect to `host:port`. Reads the answer byte by byte, so
/// nothing that follows it (the SSH banner) is consumed.
pub(crate) async fn connect<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    host: &str,
    port: u16,
    login: Option<&ProxyLogin>,
) -> KResult<()> {
    if host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(KError::Invalid(format!("host name {host:?} is not valid")));
    }
    let request = request(host, port, login);
    stream.write_all(request.as_bytes()).await.map_err(io)?;
    let head = read_head(stream).await?;
    check_status(&head)
}

fn request(host: &str, port: u16, login: Option<&ProxyLogin>) -> Zeroizing<String> {
    let authority = super::tcp::endpoint(host, port);
    let mut request = Zeroizing::new(format!(
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n"
    ));
    if let Some(login) = login {
        let pair = Zeroizing::new(format!("{}:{}", login.user, login.password.expose()));
        let token = Zeroizing::new(STANDARD.encode(pair.as_bytes()));
        request.push_str("Proxy-Authorization: Basic ");
        request.push_str(&token);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    request
}

async fn read_head<S: AsyncRead + Unpin>(stream: &mut S) -> KResult<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MAX_HEAD_BYTES {
            return Err(failed("the proxy answer is too long"));
        }
        head.push(stream.read_u8().await.map_err(io)?);
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

fn check_status(head: &str) -> KResult<()> {
    let status_line = head.lines().next().unwrap_or_default();
    let mut words = status_line.split_whitespace();
    let (Some(version), Some(code)) = (words.next(), words.next()) else {
        return Err(failed("the proxy sent no status line"));
    };
    if !version.starts_with("HTTP/1.") {
        return Err(failed("the proxy does not speak HTTP/1"));
    }
    match code {
        "200" => Ok(()),
        "407" => Err(KError::AuthFailed(
            "the HTTP proxy wants another username or password".into(),
        )),
        _ => Err(failed(&format!("the proxy answered {status_line}"))),
    }
}

fn failed(what: &str) -> KError {
    KError::Connection(format!("HTTP proxy: {what}"))
}

fn io(error: std::io::Error) -> KError {
    KError::Connection(format!("HTTP proxy: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::secret::Secret;

    async fn proxy_answers(answer: &'static str) -> (KResult<()>, String, Vec<u8>) {
        let (mut ours, mut theirs) = tokio::io::duplex(4096);
        let proxy = tokio::spawn(async move {
            let head = read_head(&mut theirs).await.unwrap();
            theirs.write_all(answer.as_bytes()).await.unwrap();
            head
        });
        let login = ProxyLogin {
            user: "u".into(),
            password: Secret::new("p".into()),
        };
        let result = connect(&mut ours, "target-a", 22, Some(&login)).await;
        let head = proxy.await.unwrap();
        let mut rest = Vec::new();
        if result.is_ok() {
            let mut buf = [0u8; 8];
            let n = ours.read(&mut buf).await.unwrap();
            rest.extend_from_slice(&buf[..n]);
        }
        (result, head, rest)
    }

    #[tokio::test]
    async fn a_200_answer_leaves_the_stream_to_ssh() {
        let answer = "HTTP/1.1 200 Connection established\r\n\r\nSSH-2.0-";
        let (result, head, rest) = proxy_answers(answer).await;
        result.unwrap();
        assert!(head.starts_with("CONNECT target-a:22 HTTP/1.1\r\nHost: target-a:22\r\n"));
        // base64("u:p")
        assert!(head.contains("Proxy-Authorization: Basic dTpw\r\n"));
        assert_eq!(rest, b"SSH-2.0-");
    }

    #[tokio::test]
    async fn refusals_name_the_status() {
        let (result, _, _) =
            proxy_answers("HTTP/1.1 407 Proxy Authentication Required\r\n\r\n").await;
        assert!(matches!(result, Err(KError::AuthFailed(_))));
        let (result, _, _) = proxy_answers("HTTP/1.0 403 Forbidden\r\n\r\n").await;
        assert!(matches!(result, Err(KError::Connection(m)) if m.contains("403")));
    }

    #[tokio::test]
    async fn header_injection_is_refused() {
        let (mut ours, _theirs) = tokio::io::duplex(64);
        let bad = connect(&mut ours, "a\r\nX: y", 22, None).await;
        assert!(matches!(bad, Err(KError::Invalid(_))));
    }
}
