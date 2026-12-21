use super::harness::*;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardKind, ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::ssh::{ConnectOptions, SessionManager};
use moorline_api::store::HostStore;
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids::{WEB_1, WEB_2};
use std::time::Duration;

fn saved(host: HostId, auto_start: bool) -> ForwardSpec {
    ForwardSpec {
        auto_start,
        ..spec(host, local("db", 5432))
    }
}

fn reuse() -> ConnectOptions {
    ConnectOptions {
        reuse: true,
        ..ConnectOptions::default()
    }
}

fn listening(id: ForwardId) -> impl Fn(&CoreEvent) -> bool {
    move |event| {
        matches!(event, CoreEvent::ForwardState { forward, state: ForwardState::Listening { .. } }
            if *forward == id)
    }
}

fn is_listening(harness: &Harness, id: ForwardId) -> bool {
    matches!(
        harness.info(id).map(|info| info.state),
        Some(ForwardState::Listening { .. })
    )
}

#[tokio::test]
async fn saved_forwards_start_when_their_host_comes_online() {
    let harness = Harness::new();
    let (auto, manual, elsewhere) = (ForwardId::new(), ForwardId::new(), ForwardId::new());
    let hosts = &harness.core.hosts;
    hosts
        .upsert_forward(auto, saved(WEB_2, true))
        .await
        .unwrap();
    hosts
        .upsert_forward(manual, saved(WEB_2, false))
        .await
        .unwrap();
    hosts
        .upsert_forward(elsewhere, saved(WEB_1, true))
        .await
        .unwrap();
    let mut probe = harness.probe();
    let _lease = harness.core.sessions.connect(WEB_2, reuse()).await.unwrap();
    probe
        .expect("the saved forward listens", listening(auto))
        .await;
    let listed: Vec<ForwardId> = harness.manager.list().iter().map(|info| info.id).collect();
    assert_eq!(listed, [auto], "only the auto-start forward of this host");
    let info = harness.info(auto).unwrap();
    assert_eq!(info.spec.kind, saved(WEB_2, true).kind);
    roundtrip(&mut connect(harness.port(auto)).await, b"x").await;
}

#[tokio::test]
async fn a_closed_saved_forward_stays_closed_until_its_host_comes_online_again() {
    let harness = Harness::new();
    let auto = ForwardId::new();
    let hosts = &harness.core.hosts;
    hosts
        .upsert_forward(auto, saved(WEB_2, true))
        .await
        .unwrap();
    let sessions = &harness.core.sessions;
    let mut probe = harness.probe();
    let first = sessions.connect(WEB_2, reuse()).await.unwrap();
    probe.expect("autostart", listening(auto)).await;
    harness.manager.close(auto).await.unwrap();
    // A second session to the host (transfers open their own) and a reconnect: still closed.
    let second = sessions
        .connect(WEB_2, ConnectOptions::default())
        .await
        .unwrap();
    sessions.drop_connection(first.id).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(harness.info(auto).is_none(), "the closed forward came back");
    for lease in [first, second] {
        sessions.disconnect(lease.id).await.unwrap();
    }
    let _again = sessions.connect(WEB_2, reuse()).await.unwrap();
    probe
        .expect("autostart once the host was offline", listening(auto))
        .await;
}

#[tokio::test]
async fn a_saved_forward_that_failed_starts_again_next_time() {
    let harness = Harness::new();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let auto = ForwardId::new();
    let fixed_port = ForwardSpec {
        kind: ForwardKind::Local {
            bind_addr: "127.0.0.1".into(),
            bind_port: port,
            target_host: "db".into(),
            target_port: 5432,
        },
        ..saved(WEB_2, true)
    };
    harness
        .core
        .hosts
        .upsert_forward(auto, fixed_port)
        .await
        .unwrap();
    let sessions = &harness.core.sessions;
    let lease = sessions.connect(WEB_2, reuse()).await.unwrap();
    eventually("the saved forward failed on a taken port", || {
        matches!(
            harness.info(auto).map(|info| info.state),
            Some(ForwardState::Failed { error }) if error.contains(&port.to_string())
        )
    })
    .await;
    drop(taken);
    sessions.disconnect(lease.id).await.unwrap();
    let _again = sessions.connect(WEB_2, reuse()).await.unwrap();
    eventually("the saved forward listens", || is_listening(&harness, auto)).await;
    assert_eq!(harness.port(auto), port);
}

#[tokio::test]
async fn hosts_online_before_the_manager_starts_get_their_saved_forwards() {
    let core = FakeCore::builder().build();
    let auto = ForwardId::new();
    core.hosts
        .upsert_forward(auto, saved(WEB_2, true))
        .await
        .unwrap();
    let _lease = core.sessions.connect(WEB_2, reuse()).await.unwrap();
    let harness = Harness::on(core);
    eventually("the saved forward listens", || is_listening(&harness, auto)).await;
}

#[tokio::test]
async fn dropping_the_manager_closes_every_listener() {
    let harness = Harness::new();
    let (_, port) = harness.open(local("db", 5432)).await;
    let Harness {
        core: _core,
        manager,
        ..
    } = harness;
    drop(manager);
    expect_refused(port).await;
}

#[tokio::test]
async fn saved_forwards_refused_before_starting_are_listed_as_failed() {
    let harness = Harness::new();
    let (expired, broken) = (ForwardId::new(), ForwardId::new());
    let past = ForwardSpec {
        expires_at: Some(chrono::Utc::now() - chrono::TimeDelta::minutes(1)),
        ..saved(WEB_2, true)
    };
    let bad_target = ForwardSpec {
        kind: local("db host", 5432),
        ..saved(WEB_2, true)
    };
    let hosts = &harness.core.hosts;
    hosts.upsert_forward(expired, past).await.unwrap();
    hosts.upsert_forward(broken, bad_target).await.unwrap();
    let _lease = harness.core.sessions.connect(WEB_2, reuse()).await.unwrap();
    for (id, reason) in [(expired, "expires_at"), (broken, "db host")] {
        eventually("the refused saved forward is listed as failed", || {
            matches!(
                harness.info(id).map(|info| info.state),
                Some(ForwardState::Failed { error }) if error.contains(reason)
            )
        })
        .await;
    }
}

#[tokio::test]
async fn an_open_with_an_invalid_spec_lists_nothing() {
    let harness = Harness::new();
    let error = harness
        .manager
        .open(spec(WEB_1, local("db host", 5432)))
        .await
        .unwrap_err();
    assert!(matches!(error, moorline_api::KError::Invalid(_)), "{error}");
    assert!(harness.manager.list().is_empty());
}
