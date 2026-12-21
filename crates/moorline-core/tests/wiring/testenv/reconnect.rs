//! A dropped connection (cut by a local relay, so other tests' sessions stay up) comes back under
//! the same session id, and SFTP and forwards follow it through the one bus.

use super::session_is;
use crate::support::forwards::{bound_port, local};
use crate::support::net::http_get;
use crate::support::relay::Relay;
use crate::support::servers::{add_key, connect, run, testenv};
use crate::support::{Rig, unique};
use bytes::Bytes;
use moorline_api::event::SessionState;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT, Server, USER};

#[tokio::test]
#[ignore = "needs testenv"]
async fn sftp_and_forwards_follow_a_reconnect() {
    let env = testenv().await;
    let relay = Relay::start(&env.host, env.port(Server::TargetA)).await;
    let (_rig, core) = Rig::unlocked().await;
    let mut host = env.host(Server::TargetA, USER);
    host.port = relay.port;
    host.identity = Some(add_key(&core, &env).await);
    core.hosts.upsert_host(host.clone()).await.unwrap();

    let lease = connect(&core, host.id).await;
    let fs = core.fs.fs(lease.id).await.unwrap();
    let dir = format!("/tmp/{}", unique("reconnect"));
    fs.mkdir(&dir, false).await.unwrap();
    let forward = core
        .forwards
        .open(local(host.id, NGINX_HOST, NGINX_PORT))
        .await
        .unwrap();
    let port = bound_port(&core, forward);
    assert!(http_get(port).await.contains(NGINX_MARKER));

    let mut probe = EventProbe::new(&core.events);
    relay.cut();
    probe
        .expect("Reconnecting", |e| {
            session_is(e, lease.id, |s| {
                matches!(s, SessionState::Reconnecting { .. })
            })
        })
        .await;
    probe
        .expect("Connected again", |e| {
            session_is(e, lease.id, |s| *s == SessionState::Connected)
        })
        .await;

    let fs = core.fs.fs(lease.id).await.expect("a new SFTP channel");
    let after = format!("{dir}/after.txt");
    fs.write_file(&after, Bytes::from_static(b"after"), None, None)
        .await
        .unwrap();
    assert!(
        http_get(port).await.contains(NGINX_MARKER),
        "the forward kept listening"
    );
    run(&core, &lease, "true").await;
    fs.remove(&dir, true).await.unwrap();
    core.forwards.close(forward).await.unwrap();
}
