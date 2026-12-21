//! The forward step: `-L` to nginx inside the testenv network.

use crate::support::forwards::{bound_port, local};
use crate::support::net::http_get;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardState;
use moorline_api::model::Host;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT};

/// The page comes through, the counters move, and closing the forward frees the port.
pub(super) async fn local_to_nginx(core: &Core, host: &Host, probe: &mut EventProbe) {
    let id = core
        .forwards
        .open(local(host.id, NGINX_HOST, NGINX_PORT))
        .await
        .unwrap();
    let port = bound_port(core, id);
    probe
        .expect("Listening", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Listening { .. } } if *forward == id)
        })
        .await;
    let page = http_get(port).await;
    assert!(page.contains(NGINX_MARKER), "{page}");
    let info = core.forwards.list().into_iter().find(|f| f.id == id);
    let info = info.expect("listed");
    assert!(info.bytes_in > 0 && info.bytes_out > 0, "{info:?}");

    core.forwards.close(id).await.unwrap();
    probe
        .expect("Stopped", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Stopped } if *forward == id)
        })
        .await;
    assert!(core.forwards.list().is_empty());
    let refused = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
    assert!(refused.is_err(), "nothing listens after close");
}
