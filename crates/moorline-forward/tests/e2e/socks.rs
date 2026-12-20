use crate::support::*;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn curl_through_the_socks_forward_gets_the_nginx_page() {
    let bed = Testbed::new().await;
    let (_, port) = bed.open(bed.target_a, dynamic()).await;
    let output = Command::new("curl")
        .args(["-sS", "--max-time", "20", "--socks5-hostname"])
        .arg(format!("127.0.0.1:{port}"))
        .arg(format!("http://{NGINX_HOST}/"))
        .output()
        .await
        .expect("curl runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "curl: {stderr}");
    let page = String::from_utf8_lossy(&output.stdout);
    assert!(page.contains(NGINX_MARKER), "{page}");
}

/// SOCKS5 CONNECT to `address` (`ATYP`, address, port); returns the reply code.
async fn socks_connect(stream: &mut TcpStream, address: &[u8]) -> u8 {
    stream.write_all(&[5, 1, 0]).await.unwrap();
    let mut choice = [0u8; 2];
    stream.read_exact(&mut choice).await.unwrap();
    assert_eq!(choice, [5, 0]);
    let mut request = vec![5, 1, 0];
    request.extend_from_slice(address);
    stream.write_all(&request).await.unwrap();
    let mut reply = [0u8; 10];
    stream.read_exact(&mut reply).await.unwrap();
    reply[1]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn socks_reaches_ipv4_and_ipv6_addresses_as_the_server_sees_them() {
    let bed = Testbed::new().await;
    let (_, port) = bed.open(bed.target_b, dynamic()).await;
    let ipv6_loopback = [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 22];
    // The server's own sshd, over its IPv4 and IPv6 loopback.
    for address in [&[1, 127, 0, 0, 1, 0, 22][..], &ipv6_loopback] {
        let mut client = connect(port).await;
        assert_eq!(socks_connect(&mut client, address).await, 0, "{address:?}");
        let banner = first_line(&mut client).await;
        assert!(banner.starts_with("SSH-2.0-OpenSSH"), "{banner}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn socks_reports_targets_the_server_cannot_reach() {
    let bed = Testbed::new().await;
    let (_, port) = bed.open(bed.target_a, dynamic()).await;
    let mut client = connect(port).await;
    // Nothing listens on port 1 of the server's loopback.
    let code = socks_connect(&mut client, &[1, 127, 0, 0, 1, 0, 1]).await;
    assert_ne!(code, 0, "the channel cannot open");
    expect_closed(&mut client).await;
}
