use crate::support::*;
use moorline_api::ssh::SessionManager;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn a_remote_forward_reaches_a_local_echo_server() {
    let bed = Testbed::new().await;
    let echo = echo_server().await;
    let (id, bound) = bed.open(bed.target_a, remote(echo)).await;
    // A client on the server: another connection dials the forwarded port there.
    let client = bed.second_session(bed.target_a).await;
    let mut channel = bed
        .ssh
        .open_direct_tcpip(client.id, "127.0.0.1".into(), bound)
        .await
        .unwrap();
    roundtrip(&mut channel, b"through -R and back").await;
    let info = bed.info(id).unwrap();
    assert_eq!((info.bytes_in, info.bytes_out), (19, 19), "{info:?}");
    assert_eq!(info.active_connections, 1);
}
