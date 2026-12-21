use crate::support::*;
use moorline_api::forward::ForwardState;
use moorline_api::ssh::SessionManager;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn forwards_come_back_after_a_reconnect() {
    let bed = Testbed::new().await;
    let echo = echo_server().await;
    let (remote_id, _) = bed.open(bed.target_b, remote(echo)).await;
    let (_, local_port) = bed.open(bed.target_b, local(NGINX_HOST, NGINX_PORT)).await;
    let session = bed.shared_session(bed.target_b);
    let mut probe = bed.probe();
    bed.ssh.drop_connection(session).await.unwrap();
    probe
        .expect(
            "the remote forward listens again",
            state_of(remote_id, |state| {
                matches!(state, ForwardState::Listening { .. })
            }),
        )
        .await;
    // The server may still hold the old port for the dead connection: then -R took another.
    let bound = bed.port(remote_id);
    let client = bed.second_session(bed.target_b).await;
    let mut channel = bed
        .ssh
        .open_direct_tcpip(client.id, "127.0.0.1".into(), bound)
        .await
        .unwrap();
    roundtrip(&mut channel, b"after the reconnect").await;
    // -L kept its port and works on the new connection.
    assert!(
        http_get(local_port, NGINX_HOST)
            .await
            .contains(NGINX_MARKER)
    );
}
