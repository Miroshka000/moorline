//! Data through `-R` and `-D` on the real sessions (`-L` is in the scenario): `tcpip-forward`
//! channels coming back from the server and `direct-tcpip` to a name the server resolves; and a
//! forward saved in the vault that starts when its host comes online.

use crate::support::Rig;
use crate::support::forwards::{bound_port, dynamic, local, remote};
use crate::support::net::{TextServer, http_get, socks_http_get};
use crate::support::servers::{add_host, add_key, connect, request, testenv, trust};
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardState;
use moorline_api::ids::ForwardId;
use moorline_api::shell::quote_posix;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT, Server};

const REPLY: &str = "i1-remote-forward-reply";

/// `curl` on the server, fetching `http://127.0.0.1:<port>/`.
fn curl(port: u16) -> String {
    let url = quote_posix(&format!("http://127.0.0.1:{port}/")).expect("a plain URL");
    format!("curl -s --max-time 10 {url}")
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_remote_forward_reaches_a_server_on_this_machine() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let key = add_key(&core, &env).await;
    let host = add_host(&core, &env, Server::TargetA, key).await;
    trust(&core, &env, &host, Server::TargetA).await;
    let local = TextServer::start(REPLY).await;
    let id = core
        .forwards
        .open(remote(host.id, local.port))
        .await
        .unwrap();
    let port = bound_port(&core, id);

    let lease = connect(&core, host.id).await;
    let fetched = core.sessions.exec(lease.id, request(&curl(port))).await;
    let fetched = fetched.unwrap();
    assert_eq!(
        (fetched.exit_code, fetched.stdout.as_str()),
        (Some(0), REPLY),
        "{fetched:?}"
    );

    core.forwards.close(id).await.unwrap();
    let after = core.sessions.exec(lease.id, request(&curl(port))).await;
    let after = after.unwrap();
    assert_ne!(
        after.exit_code,
        Some(0),
        "nothing listens after close: {after:?}"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_socks_forward_reaches_nginx_by_its_name() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let key = add_key(&core, &env).await;
    let host = add_host(&core, &env, Server::TargetB, key).await;
    trust(&core, &env, &host, Server::TargetB).await;
    let id = core.forwards.open(dynamic(host.id)).await.unwrap();
    let page = socks_http_get(bound_port(&core, id), NGINX_HOST).await;
    assert!(page.contains(NGINX_MARKER), "{page}");
    core.forwards.close(id).await.unwrap();
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_saved_forward_starts_when_its_host_comes_online() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let key = add_key(&core, &env).await;
    let host = add_host(&core, &env, Server::TargetA, key).await;
    trust(&core, &env, &host, Server::TargetA).await;
    let saved = ForwardId::new();
    let mut spec = local(host.id, NGINX_HOST, NGINX_PORT);
    spec.auto_start = true;
    core.hosts.upsert_forward(saved, spec).await.unwrap();

    let mut probe = EventProbe::new(&core.events);
    let _online = connect(&core, host.id).await;
    probe
        .expect("the saved forward listens", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Listening { .. } } if *forward == saved)
        })
        .await;
    let page = http_get(bound_port(&core, saved)).await;
    assert!(page.contains(NGINX_MARKER), "{page}");
    core.forwards.close(saved).await.unwrap();
}
