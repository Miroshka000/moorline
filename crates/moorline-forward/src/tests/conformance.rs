use super::harness::Harness;
use moorline_testkit::conformance::{self, ForwardFixture};
use moorline_testkit::fixtures::ids::WEB_1;

#[tokio::test]
async fn the_forward_manager_conforms_on_fake_sessions() {
    let harness = Harness::new();
    let fixture = ForwardFixture {
        manager: &harness.manager,
        events: &harness.core.core.events,
        host: WEB_1,
    };
    conformance::forward_manager(&fixture).await;
}
