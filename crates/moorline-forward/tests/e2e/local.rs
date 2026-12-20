use crate::support::*;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT};
use tokio::task::JoinSet;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn a_local_forward_serves_the_nginx_page() {
    let bed = Testbed::new().await;
    let (id, port) = bed.open(bed.target_a, local(NGINX_HOST, NGINX_PORT)).await;
    let page = http_get(port, NGINX_HOST).await;
    assert!(page.contains(NGINX_MARKER), "{page}");
    let info = bed.info(id).unwrap();
    assert!(
        info.bytes_out > 0 && info.bytes_in > info.bytes_out,
        "{info:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn parallel_connections_share_one_forward() {
    let bed = Testbed::new().await;
    let (id, port) = bed.open(bed.target_b, local(NGINX_HOST, NGINX_PORT)).await;
    let mut loads = JoinSet::new();
    for _ in 0..8 {
        loads.spawn(http_get(port, NGINX_HOST));
    }
    while let Some(page) = loads.join_next().await {
        assert!(page.unwrap().contains(NGINX_MARKER));
    }
    eventually("every connection is closed", || {
        bed.info(id)
            .is_some_and(|info| info.active_connections == 0)
    })
    .await;
}
