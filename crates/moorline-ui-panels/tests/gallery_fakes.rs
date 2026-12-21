//! The fake docker answers the gallery seeds match what the docker panel sends.

#[path = "support/fake_docker.rs"]
mod fake_docker;

use moorline_api::ssh::{ConnectOptions, ExecRequest};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::{Fixtures, ids};
use moorline_ui_panels::docker::{command, parse};

fn request(command: String) -> ExecRequest {
    ExecRequest {
        command,
        cwd: None,
        env: Default::default(),
        stdin: None,
        timeout_secs: Some(5),
        pty: false,
        max_output_bytes: None,
    }
}

#[tokio::test]
async fn the_fake_docker_hosts_answer_the_panels_commands() {
    let fake = FakeCore::builder().build();
    assert_eq!(
        fake_docker::seed(&fake, &Fixtures::demo().hosts).unwrap(),
        2
    );
    let options = ConnectOptions {
        reuse: true,
        ..ConnectOptions::default()
    };
    let lease = fake
        .core
        .sessions
        .connect(ids::WEB_1, options.clone())
        .await
        .unwrap();
    let listed = fake
        .core
        .sessions
        .exec(lease.id, request(command::list_containers().unwrap()))
        .await
        .unwrap();
    assert_eq!(parse::containers(&listed.stdout).unwrap().len(), 3);
    let images = fake
        .core
        .sessions
        .exec(lease.id, request(command::list_images().unwrap()))
        .await
        .unwrap();
    assert_eq!(parse::images(&images.stdout).unwrap().len(), 2);
    let db = fake
        .core
        .sessions
        .connect(ids::DB_1, options)
        .await
        .unwrap();
    let missing = fake
        .core
        .sessions
        .exec(db.id, request(command::list_containers().unwrap()))
        .await
        .unwrap();
    assert_eq!(
        missing.exit_code,
        Some(127),
        "a host without docker says `not found`"
    );
}
