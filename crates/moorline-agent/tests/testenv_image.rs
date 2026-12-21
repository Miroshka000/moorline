//! e2e on the testenv: an image goes from `target-a` to `target-b` as `docker save | docker load`
//! through this machine. The image gets an `i3-` tag first and is removed from both hosts after.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored

mod support;

use moorline_api::agent::ToolName;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::env::DOCKER_IMAGE;
use serde_json::{Value, json};
use std::time::Duration;
use support::{E2e, TARGET_A, TARGET_B};

async fn has_image(e2e: &E2e, host: &str, repository: &str, tag: &str) -> bool {
    let images = e2e
        .call(ToolName::DockerImages, json!({"host": host}))
        .await
        .unwrap();
    images
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["repository"] == repository && i["tag"] == tag)
}

async fn image_action(e2e: &E2e, host: &str, action: Value) -> Value {
    let done = e2e
        .call(
            ToolName::DockerImageAction,
            json!({"host": host, "action": action}),
        )
        .await
        .unwrap();
    assert_eq!(
        (done["type"].as_str(), done["exit_code"].as_i64()),
        (Some("done"), Some(0)),
        "{done}"
    );
    done
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn an_image_moves_from_target_a_to_target_b() {
    let e2e = E2e::start(ScriptedApprover::allowing()).await;
    let tag = uuid::Uuid::new_v4().simple().to_string()[..12].to_owned();
    let image = format!("i3-busybox:{tag}");
    image_action(
        &e2e,
        TARGET_A,
        json!({"action": "tag", "source": DOCKER_IMAGE, "target": image}),
    )
    .await;

    let req = json!({"from": TARGET_A, "to": TARGET_B, "image": image});
    let job = e2e.call(ToolName::DockerImageTransfer, req).await.unwrap();
    let done = e2e.wait_job(&job, Duration::from_secs(180)).await;
    assert_eq!(done["result"]["exit_code"], 0, "{done}");
    assert!(
        done["stdout"]
            .as_str()
            .unwrap()
            .contains(&format!("Loaded image: {image}")),
        "{done}"
    );
    assert!(has_image(&e2e, TARGET_B, "i3-busybox", &tag).await);

    for host in [TARGET_B, TARGET_A] {
        image_action(&e2e, host, json!({"action": "remove", "image": image})).await;
        assert!(!has_image(&e2e, host, "i3-busybox", &tag).await, "{host}");
    }
    let asked = e2e.approver.requests();
    assert_eq!(asked.len(), 2, "removing an image is Dangerous: {asked:?}");
}
