use crate::support::*;
use chrono::{TimeDelta, Utc};
use moorline_api::forward::{ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ssh::SessionManager;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The server's own sshd: a connection to it stays open, waiting for our banner, until cut.
const SERVER_SSHD: (&str, u16) = ("127.0.0.1", 22);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn closing_a_local_forward_cuts_its_connections() {
    let bed = Testbed::new().await;
    let (id, port) = bed
        .open(bed.target_a, local(SERVER_SSHD.0, SERVER_SSHD.1))
        .await;
    let session = bed.keep_shared_session(bed.target_a).await;
    let mut client = connect(port).await;
    assert!(first_line(&mut client).await.starts_with("SSH-2.0-"));
    bed.manager.close(id).await.unwrap();
    expect_closed(&mut client).await;
    bed.assert_session_up(&session);
    expect_refused(port).await;
    assert!(bed.info(id).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn closing_a_socks_forward_cuts_its_connections() {
    let bed = Testbed::new().await;
    let (id, port) = bed.open(bed.target_b, dynamic()).await;
    let session = bed.keep_shared_session(bed.target_b).await;
    let mut client = connect(port).await;
    client
        .write_all(&[5, 1, 0, 5, 1, 0, 1, 127, 0, 0, 1, 0, 22])
        .await
        .unwrap();
    let mut replies = [0u8; 12];
    client.read_exact(&mut replies).await.unwrap();
    assert_eq!(
        replies[..4],
        [5, 0, 5, 0],
        "method chosen, CONNECT succeeded"
    );
    assert!(first_line(&mut client).await.starts_with("SSH-2.0-"));
    bed.manager.close(id).await.unwrap();
    expect_closed(&mut client).await;
    bed.assert_session_up(&session);
    expect_refused(port).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn closing_a_remote_forward_cuts_its_connections_and_the_server_stops_listening() {
    let bed = Testbed::new().await;
    let echo = echo_server().await;
    let (id, bound) = bed.open(bed.target_a, remote(echo)).await;
    let session = bed.keep_shared_session(bed.target_a).await;
    let client = bed.second_session(bed.target_a).await;
    let mut channel = bed
        .ssh
        .open_direct_tcpip(client.id, "127.0.0.1".into(), bound)
        .await
        .unwrap();
    roundtrip(&mut channel, b"open").await;
    bed.manager.close(id).await.unwrap();
    expect_closed(&mut channel).await;
    bed.assert_session_up(&session);
    let again = bed
        .ssh
        .open_direct_tcpip(client.id, "127.0.0.1".into(), bound)
        .await;
    assert!(again.is_err(), "the server no longer listens on {bound}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn a_forward_with_expires_at_closes_itself() {
    let bed = Testbed::new().await;
    let mut probe = bed.probe();
    let short = ForwardSpec {
        expires_at: Some(Utc::now() + TimeDelta::seconds(3)),
        ..spec(bed.target_b, local(SERVER_SSHD.0, SERVER_SSHD.1))
    };
    let id = bed.manager.open(short).await.unwrap();
    let port = bed.port(id);
    let mut client = connect(port).await;
    assert!(first_line(&mut client).await.starts_with("SSH-2.0-"));
    probe
        .expect(
            "Stopped at expires_at",
            state_of(id, |state| *state == ForwardState::Stopped),
        )
        .await;
    assert!(bed.info(id).is_none());
    expect_closed(&mut client).await;
    expect_refused(port).await;
}
