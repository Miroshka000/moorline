//! Plain TCP on this machine: fetching a page through a forward, a tiny server for `-R`, a port
//! nothing listens on.

use super::STEP;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// The page behind `127.0.0.1:port`, read until the server closes.
pub async fn http_get(port: u16) -> String {
    let fetch = async {
        let stream = TcpStream::connect(("127.0.0.1", port)).await?;
        get_page(stream).await
    };
    tokio::time::timeout(STEP, fetch)
        .await
        .expect("the page comes in time")
        .expect("the page")
}

/// The page of `target:80` fetched through the SOCKS5 server on `127.0.0.1:socks_port`; the name
/// is resolved on the far side, like `curl --socks5-hostname`.
pub async fn socks_http_get(socks_port: u16, target: &str) -> String {
    let fetch = async {
        let mut stream = TcpStream::connect(("127.0.0.1", socks_port)).await?;
        socks_connect(&mut stream, target, 80).await?;
        get_page(stream).await
    };
    tokio::time::timeout(STEP, fetch)
        .await
        .expect("the page comes in time")
        .expect("the page through SOCKS")
}

async fn get_page(mut stream: TcpStream) -> std::io::Result<String> {
    stream
        .write_all(b"GET / HTTP/1.0\r\nHost: nginx\r\n\r\n")
        .await?;
    let mut page = Vec::new();
    stream.read_to_end(&mut page).await?;
    Ok(String::from_utf8_lossy(&page).into_owned())
}

/// SOCKS5 without authentication, then CONNECT to a domain name (RFC 1928).
async fn socks_connect(stream: &mut TcpStream, host: &str, port: u16) -> std::io::Result<()> {
    stream.write_all(&[5, 1, 0]).await?;
    let mut choice = [0u8; 2];
    stream.read_exact(&mut choice).await?;
    assert_eq!(choice, [5, 0], "the SOCKS server takes no authentication");
    let name_len = u8::try_from(host.len()).expect("a short name");
    let mut connect = vec![5, 1, 0, 3, name_len];
    connect.extend_from_slice(host.as_bytes());
    connect.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&connect).await?;
    let mut head = [0u8; 4];
    stream.read_exact(&mut head).await?;
    assert_eq!(head[..2], [5, 0], "CONNECT succeeded: {head:?}");
    let address_len = match head[3] {
        1 => 4,
        4 => 16,
        _ => usize::from(stream.read_u8().await?),
    };
    let mut bound = vec![0u8; address_len + 2];
    stream.read_exact(&mut bound).await?;
    Ok(())
}

/// An HTTP server on `127.0.0.1` that answers every request with `body`; stops when dropped.
pub struct TextServer {
    pub port: u16,
    task: JoinHandle<()>,
}

impl TextServer {
    pub async fn start(body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("address").port();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, body));
            }
        });
        Self { port, task }
    }
}

impl Drop for TextServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn answer(mut stream: TcpStream, body: &'static str) {
    let mut request = [0u8; 1024];
    // Whatever the request says, the answer is the same.
    let _request_len = stream.read(&mut request).await;
    let reply = format!(
        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let _peer_may_be_gone = stream.write_all(reply.as_bytes()).await;
}

/// A port on this machine that nothing listens on (bound, then released).
pub fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("address").port()
}
