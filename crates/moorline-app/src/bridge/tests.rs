//! Two windows on one machine: the second serves agents once the first closes (APP-1).

use super::*;
use moorline_testkit::FakeCore;
use std::time::Instant;
use tokio::task::JoinHandle;

const LIMIT: Duration = Duration::from_secs(20);

fn private_endpoint(dir: &tempfile::TempDir) -> IpcEndpoint {
    if cfg!(windows) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        IpcEndpoint::at(format!(
            r"\\.\pipe\moorline-app-unit-{}-{nanos}",
            std::process::id()
        ))
    } else {
        IpcEndpoint::at(dir.path().join("agent.sock"))
    }
}

fn open_window(
    endpoint: &IpcEndpoint,
    agent: &Arc<dyn AgentService>,
    config_dir: &Path,
) -> (BridgeControl, JoinHandle<()>) {
    let control = BridgeControl::default();
    let task = tokio::spawn(serve_gui_at(
        endpoint.clone(),
        agent.clone(),
        config_dir.to_path_buf(),
        control.clone(),
    ));
    (control, task)
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < LIMIT, "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_second_window_serves_agents_once_the_first_closes() {
    let dir = tempfile::tempdir().expect("a scratch folder");
    let endpoint = private_endpoint(&dir);
    let agent = FakeCore::builder().build().core.agent.clone();
    let (first, first_task) = open_window(&endpoint, &agent, dir.path());
    until("the first window serves agents", || first.is_serving()).await;

    let (second, second_task) = open_window(&endpoint, &agent, dir.path());
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!second.is_serving(), "one window serves at a time");
    assert!(
        !second_task.is_finished(),
        "the second window keeps waiting"
    );

    first.shutdown();
    first_task.await.expect("the first bridge stops");
    until("the second window takes the bridge over", || {
        second.is_serving()
    })
    .await;
    second.shutdown();
    tokio::time::timeout(LIMIT, second_task)
        .await
        .expect("the second bridge stops")
        .expect("without a panic");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_window_that_closes_stops_waiting() {
    let dir = tempfile::tempdir().expect("a scratch folder");
    let endpoint = private_endpoint(&dir);
    let agent = FakeCore::builder().build().core.agent.clone();
    let (first, _first_task) = open_window(&endpoint, &agent, dir.path());
    until("the first window serves agents", || first.is_serving()).await;
    let (second, second_task) = open_window(&endpoint, &agent, dir.path());
    tokio::time::sleep(Duration::from_millis(300)).await;
    second.shutdown();
    tokio::time::timeout(LIMIT, second_task)
        .await
        .expect("the waiting window gives up its turn")
        .expect("without a panic");
    assert!(!second.is_serving());
    first.shutdown();
}
