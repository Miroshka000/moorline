use super::harness::*;
use super::recording::RecordingSessions;
use moorline_api::forward::ForwardManager;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Greets the SOCKS5 server without authentication and asks to CONNECT `address` (`ATYP`, the
/// address, the port); returns the reply code.
async fn socks_connect(stream: &mut TcpStream, address: &[u8]) -> u8 {
    stream.write_all(&[5, 1, 0]).await.unwrap();
    let mut choice = [0u8; 2];
    stream.read_exact(&mut choice).await.unwrap();
    assert_eq!(choice, [5, 0], "no authentication chosen");
    let mut request = vec![5, 1, 0];
    request.extend_from_slice(address);
    stream.write_all(&request).await.unwrap();
    let mut reply = [0u8; 10];
    stream.read_exact(&mut reply).await.unwrap();
    assert_eq!(reply[0], 5);
    reply[1]
}

fn domain(name: &str, port: u16) -> Vec<u8> {
    let mut address = vec![3, u8::try_from(name.len()).unwrap()];
    address.extend_from_slice(name.as_bytes());
    address.extend_from_slice(&port.to_be_bytes());
    address
}

#[tokio::test]
async fn socks_connects_ipv4_ipv6_and_domain_targets() {
    let harness = Harness::new();
    let (id, port) = harness.open(dynamic()).await;
    let ipv6 = [
        4, 0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 80,
    ];
    let cases: [(Vec<u8>, &str, u16); 3] = [
        (vec![1, 10, 0, 0, 7, 0x15, 0x38], "10.0.0.7", 5432),
        (ipv6.to_vec(), "2001:db8::1", 80),
        (domain("example.org", 443), "example.org", 443),
    ];
    for (address, _, _) in &cases {
        let mut client = connect(port).await;
        assert_eq!(socks_connect(&mut client, address).await, 0, "succeeded");
        roundtrip(&mut client, b"through socks").await;
    }
    let expected: Vec<(String, u16)> = cases
        .iter()
        .map(|(_, host, port)| ((*host).to_owned(), *port))
        .collect();
    assert_eq!(harness.sessions.opened(), expected);
    let info = harness.info(id).unwrap();
    assert_eq!(
        (info.bytes_out, info.bytes_in),
        (39, 39),
        "handshakes are not counted"
    );
}

#[tokio::test]
async fn socks_reports_a_target_the_server_cannot_reach() {
    let harness = Harness::new();
    let (_, port) = harness.open(dynamic()).await;
    let mut client = connect(port).await;
    let address = domain(RecordingSessions::REFUSED_HOST, 80);
    assert_eq!(
        socks_connect(&mut client, &address).await,
        5,
        "connection refused"
    );
    expect_closed(&mut client).await;
}

#[tokio::test]
async fn closing_a_socks_forward_cuts_its_connections() {
    let harness = Harness::new();
    let (id, port) = harness.open(dynamic()).await;
    let mut client = connect(port).await;
    assert_eq!(
        socks_connect(&mut client, &[1, 127, 0, 0, 1, 0, 22]).await,
        0
    );
    roundtrip(&mut client, b"x").await;
    harness.manager.close(id).await.unwrap();
    expect_closed(&mut client).await;
    expect_refused(port).await;
}
