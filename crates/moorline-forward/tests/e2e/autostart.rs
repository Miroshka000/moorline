use crate::support::*;
use moorline_api::forward::{ForwardSpec, ForwardState};
use moorline_api::ids::ForwardId;
use moorline_api::ssh::{ConnectOptions, SessionManager};
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn a_saved_forward_starts_when_its_host_connects() {
    let bed = Testbed::new().await;
    let saved = ForwardId::new();
    let auto_start = ForwardSpec {
        auto_start: true,
        ..spec(bed.target_b, local(NGINX_HOST, NGINX_PORT))
    };
    bed.save(saved, auto_start).await;
    let mut probe = bed.probe();
    let options = ConnectOptions {
        reuse: true,
        ..ConnectOptions::default()
    };
    let _terminal = bed.ssh.connect(bed.target_b, options).await.unwrap();
    probe
        .expect(
            "the saved forward listens",
            state_of(saved, |state| {
                matches!(state, ForwardState::Listening { .. })
            }),
        )
        .await;
    let page = http_get(bed.port(saved), NGINX_HOST).await;
    assert!(page.contains(NGINX_MARKER), "{page}");
}
