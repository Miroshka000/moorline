//! Proxies in front of the first hop: SOCKS5 and HTTP CONNECT (small proxies run here, logins
//! from a `Password` identity) and a ProxyCommand (`ssh -W` through the bastion).

use crate::common::{Rig, STEP};
use moorline_api::model::{Host, ProxyServer, ProxySpec};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

type Seen = Arc<Mutex<Vec<String>>>;

async fn read_string<R: AsyncRead + Unpin>(stream: &mut R) -> String {
    let len = usize::from(stream.read_u8().await.unwrap());
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes).await.unwrap();
    String::from_utf8(bytes).unwrap()
}

/// One SOCKS5 exchange with username/password; records `user:password` and the target.
async fn socks5_session(mut client: TcpStream, seen: Seen) {
    let mut greeting = [0u8; 2];
    client.read_exact(&mut greeting).await.unwrap();
    let mut methods = vec![0u8; usize::from(greeting[1])];
    client.read_exact(&mut methods).await.unwrap();
    client.write_all(&[5, 2]).await.unwrap();
    assert_eq!(client.read_u8().await.unwrap(), 1);
    let user = read_string(&mut client).await;
    let password = read_string(&mut client).await;
    client.write_all(&[1, 0]).await.unwrap();
    let mut head = [0u8; 4];
    client.read_exact(&mut head).await.unwrap();
    let address = socks5_address(&mut client, head[3]).await;
    let port = client.read_u16().await.unwrap();
    let target = format!("{address}:{port}");
    seen.lock()
        .unwrap()
        .push(format!("{user}:{password} {target}"));
    let mut server = TcpStream::connect(&target).await.unwrap();
    client
        .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
        .await
        .unwrap();
    let _closed = tokio::io::copy_bidirectional(&mut client, &mut server).await;
}

/// The target address of a SOCKS5 request with address type `kind` (IPv4, name or IPv6),
/// written as the test expects it: the testenv may be a name or any address.
async fn socks5_address(client: &mut TcpStream, kind: u8) -> String {
    match kind {
        1 => {
            let mut ip = [0u8; 4];
            client.read_exact(&mut ip).await.unwrap();
            std::net::Ipv4Addr::from(ip).to_string()
        }
        3 => read_string(client).await,
        4 => {
            let mut ip = [0u8; 16];
            client.read_exact(&mut ip).await.unwrap();
            format!("[{}]", std::net::Ipv6Addr::from(ip))
        }
        other => panic!("SOCKS5 address type {other}"),
    }
}

/// One HTTP CONNECT exchange; records the request head.
async fn http_session(mut client: TcpStream, seen: Seen) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(client.read_u8().await.unwrap());
    }
    let head = String::from_utf8(head).unwrap();
    let target = head.split_whitespace().nth(1).unwrap().to_owned();
    seen.lock().unwrap().push(head);
    let mut server = TcpStream::connect(&target).await.unwrap();
    client
        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
        .await
        .unwrap();
    let _closed = tokio::io::copy_bidirectional(&mut client, &mut server).await;
}

async fn proxy(http: bool) -> (u16, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Seen::default();
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            if http {
                tokio::spawn(http_session(client, Arc::clone(&log)));
            } else {
                tokio::spawn(socks5_session(client, Arc::clone(&log)));
            }
        }
    });
    (port, seen)
}

async fn hostname_through(rig: &Rig, host: Host) -> String {
    let host = rig.save(host, Server::TargetA).await;
    let lease = rig.connect(host.id).await;
    rig.run(lease.id, "hostname").await.stdout.trim().to_owned()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn socks5_and_http_proxies_carry_the_connection_with_their_login() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let password = rig.password_identity("p1-proxy-pass").await;
    for http in [false, true] {
        let (port, seen) = proxy(http).await;
        let server = ProxyServer {
            address: "127.0.0.1".into(),
            port,
            username: Some("p1-user".into()),
            identity: Some(password),
        };
        let mut host = rig.env.host(Server::TargetA, USER);
        host.identity = Some(key);
        host.proxy = Some(if http {
            ProxySpec::Http(server)
        } else {
            ProxySpec::Socks5(server)
        });
        assert_eq!(hostname_through(&rig, host).await, "target-a");
        let seen = seen.lock().unwrap().clone();
        let target = format!("{}:{}", rig.env.host, rig.env.port(Server::TargetA));
        if http {
            // base64("p1-user:p1-proxy-pass")
            assert!(
                seen[0].starts_with(&format!("CONNECT {target} HTTP/1.1\r\n")),
                "{seen:?}"
            );
            assert!(
                seen[0].contains("Proxy-Authorization: Basic cDEtdXNlcjpwMS1wcm94eS1wYXNz\r\n"),
                "{seen:?}"
            );
        } else {
            assert_eq!(seen, [format!("p1-user:p1-proxy-pass {target}")]);
        }
    }
}

/// A copy of a test key that only its owner may read: the `ssh` client refuses anything else.
fn private_copy(env: &TestEnv, dir: &Path) -> String {
    let path = dir.join("key");
    std::fs::write(&path, env.private_key(TestKey::Ed25519).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap();
        let status = std::process::Command::new("icacls")
            .arg(&path)
            .args(["/inheritance:r", "/grant:r", &format!("{user}:F")])
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "icacls");
    }
    path.to_string_lossy().replace('\\', "/")
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_proxy_command_carries_the_connection() {
    let rig = Rig::new();
    let env = &rig.env;
    let dir = tempfile::tempdir().unwrap();
    let key_file = private_copy(env, dir.path());
    let known = dir.path().join("known_hosts");
    let line = env.host_key(Server::Bastion).unwrap();
    let key_part: Vec<&str> = line.split_whitespace().take(2).collect();
    let entry = format!(
        "[{}]:{} {}\n",
        env.host,
        env.port(Server::Bastion),
        key_part.join(" ")
    );
    std::fs::write(&known, entry).unwrap();
    let known = known.to_string_lossy().replace('\\', "/");
    let command = format!(
        "ssh -F none -i \"{key_file}\" -p {} -o IdentitiesOnly=yes -o BatchMode=yes \
         -o StrictHostKeyChecking=yes -o UserKnownHostsFile=\"{known}\" -W %h:%p {USER}@{}",
        env.port(Server::Bastion),
        env.host
    );
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = env.host(Server::TargetA, USER);
    host.address = Server::TargetA.name().into();
    host.port = 22;
    host.identity = Some(key);
    host.proxy = Some(ProxySpec::Command { command });
    let started = tokio::time::timeout(STEP, hostname_through(&rig, host)).await;
    assert_eq!(started.unwrap(), "target-a");
}
