use crate::support::Testbed;
use moorline_testkit::conformance::{self, ForwardFixture};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs testenv"]
async fn the_forward_manager_conforms_over_real_ssh() {
    let bed = Testbed::new().await;
    let fixture = ForwardFixture {
        manager: &bed.manager,
        events: &bed.events,
        host: bed.target_a,
    };
    conformance::forward_manager(&fixture).await;
}
