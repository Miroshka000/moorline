use super::harness::*;
use chrono::{TimeDelta, Utc};
use moorline_api::KError;
use moorline_api::agent::DEFAULT_FORWARD_TTL_MINUTES;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardKind, ForwardManager, ForwardState};
use moorline_api::ids::ForwardId;
use moorline_api::ssh::SessionManager;
use moorline_testkit::fixtures::ids::WEB_1;

fn stopped(id: ForwardId) -> impl Fn(&CoreEvent) -> bool {
    move |event| {
        matches!(event, CoreEvent::ForwardState { forward, state: ForwardState::Stopped }
            if *forward == id)
    }
}

#[tokio::test]
async fn local_forwards_relay_through_the_session_and_count() {
    let harness = Harness::new();
    let (id, port) = harness.open(local("db.internal", 5432)).await;
    let mut client = connect(port).await;
    roundtrip(&mut client, b"ping").await;
    let info = harness.info(id).unwrap();
    assert_eq!(info.active_connections, 1);
    assert_eq!((info.bytes_out, info.bytes_in), (4, 4));
    assert_eq!(
        harness.sessions.opened(),
        [("db.internal".to_owned(), 5432)]
    );
    drop(client);
    eventually("the closed connection is no longer counted", || {
        harness
            .info(id)
            .is_some_and(|info| info.active_connections == 0)
    })
    .await;
}

#[tokio::test]
async fn ipv6_targets_reach_the_server_without_brackets() {
    let harness = Harness::new();
    let (_, port) = harness.open(local("[::1]", 22)).await;
    roundtrip(&mut connect(port).await, b"x").await;
    assert_eq!(harness.sessions.opened(), [("::1".to_owned(), 22)]);
}

#[tokio::test]
async fn closing_a_forward_cuts_its_connections_and_frees_the_port() {
    let harness = Harness::new();
    let (id, port) = harness.open(local("db", 5432)).await;
    let mut client = connect(port).await;
    roundtrip(&mut client, b"before").await;
    let mut probe = harness.probe();
    harness.manager.close(id).await.unwrap();
    expect_closed(&mut client).await;
    expect_refused(port).await;
    assert!(harness.info(id).is_none());
    probe.expect("Stopped after close", stopped(id)).await;
    let again = harness.manager.close(id).await;
    assert!(matches!(again, Err(KError::NotFound(_))), "{again:?}");
}

#[tokio::test]
async fn a_forward_closes_itself_at_expires_at_and_cuts_its_connections() {
    let harness = Harness::new();
    let mut probe = harness.probe();
    let mut short = spec(WEB_1, local("db", 5432));
    short.expires_at = Some(Utc::now() + TimeDelta::seconds(2));
    let id = harness.manager.open(short).await.unwrap();
    let port = harness.port(id);
    let mut client = connect(port).await;
    roundtrip(&mut client, b"x").await;
    probe.expect("Stopped at expires_at", stopped(id)).await;
    assert!(harness.info(id).is_none());
    expect_closed(&mut client).await;
    expect_refused(port).await;
}

#[tokio::test]
async fn a_taken_port_fails_open_and_leaves_nothing_behind() {
    let harness = Harness::new();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let mut probe = harness.probe();
    let kind = ForwardKind::Local {
        bind_addr: "127.0.0.1".into(),
        bind_port: port,
        target_host: "db".into(),
        target_port: 5432,
    };
    let error = harness.manager.open(spec(WEB_1, kind)).await.unwrap_err();
    assert!(
        matches!(&error, KError::Io(message) if message.contains(&port.to_string())),
        "{error:?}"
    );
    assert!(harness.manager.list().is_empty());
    let states: Vec<ForwardState> = probe
        .drain()
        .into_iter()
        .filter_map(|event| match event {
            CoreEvent::ForwardState { state, .. } => Some(state),
            _ => None,
        })
        .collect();
    assert_eq!(states, [ForwardState::Starting, ForwardState::Stopped]);
    assert!(
        harness.core.sessions.sessions().is_empty(),
        "no connection for a port that is taken"
    );
}

#[tokio::test]
async fn agent_forwards_always_expire() {
    let harness = Harness::new();
    let mut agents = spec(WEB_1, local("db", 5432));
    agents.created_by = Some("claude-code".into());
    let before = Utc::now();
    let id = harness.manager.open(agents).await.unwrap();
    let info = harness.info(id).unwrap();
    let expires_at = info.spec.expires_at.expect("an agent's forward expires");
    let ttl = TimeDelta::minutes(i64::from(DEFAULT_FORWARD_TTL_MINUTES));
    assert!(expires_at >= before + ttl && expires_at <= Utc::now() + ttl);
    assert_eq!(info.spec.created_by.as_deref(), Some("claude-code"));
}

#[tokio::test]
async fn a_locked_vault_refuses_open() {
    let harness = Harness::new();
    harness.core.core.vault.lock().await.unwrap();
    let error = harness
        .manager
        .open(spec(WEB_1, local("db", 5432)))
        .await
        .unwrap_err();
    assert!(matches!(error, KError::VaultLocked), "{error:?}");
}

#[tokio::test]
async fn forwards_fail_when_their_session_ends_and_can_still_be_closed() {
    let harness = Harness::new();
    let (local_id, local_port) = harness.open(local("db", 5432)).await;
    let (remote_id, _) = harness.open(remote(9)).await;
    let mut client = connect(local_port).await;
    roundtrip(&mut client, b"x").await;
    let session = harness.session_of(WEB_1);
    harness.core.sessions.disconnect(session).await.unwrap();
    for id in [local_id, remote_id] {
        eventually("the forward fails with its session", || {
            matches!(
                harness.info(id).map(|info| info.state),
                Some(ForwardState::Failed { error }) if error.contains("session ended")
            )
        })
        .await;
    }
    expect_closed(&mut client).await;
    expect_refused(local_port).await;
    harness.manager.close(local_id).await.unwrap();
    assert!(harness.info(local_id).is_none());
}

#[tokio::test]
async fn invalid_specs_are_refused_before_anything_starts() {
    let harness = Harness::new();
    let mut probe = harness.probe();
    for kind in [local("db", 0), local("", 5432), local("db host", 22)] {
        let error = harness.manager.open(spec(WEB_1, kind)).await.unwrap_err();
        assert!(matches!(error, KError::Invalid(_)), "{error:?}");
    }
    assert!(probe.drain().is_empty(), "no events for refused specs");
}
