use super::harness::*;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardManager, ForwardState};
use moorline_testkit::fixtures::ids::WEB_1;
use std::time::{Duration, Instant};

#[tokio::test]
async fn remote_forwards_connect_server_side_clients_to_the_target() {
    let harness = Harness::new();
    let echo = echo_server().await;
    let (id, bound) = harness.open(remote(echo)).await;
    let session = harness.session_of(WEB_1);
    let mut far = harness
        .core
        .sessions
        .connect_remote_forward(session, "127.0.0.1", bound)
        .await
        .unwrap();
    roundtrip(&mut far, b"from the server").await;
    let info = harness.info(id).unwrap();
    assert_eq!((info.bytes_in, info.bytes_out), (15, 15));
    assert_eq!(info.active_connections, 1);
}

#[tokio::test]
async fn closing_a_remote_forward_cancels_it_on_the_server_and_cuts_connections() {
    let harness = Harness::new();
    let echo = echo_server().await;
    let (id, bound) = harness.open(remote(echo)).await;
    let session = harness.session_of(WEB_1);
    let sessions = &harness.core.sessions;
    let mut far = sessions
        .connect_remote_forward(session, "127.0.0.1", bound)
        .await
        .unwrap();
    roundtrip(&mut far, b"x").await;
    harness.manager.close(id).await.unwrap();
    assert_eq!(
        harness.sessions.cancelled(),
        [("127.0.0.1".to_owned(), bound)],
        "the forward was cancelled on the server"
    );
    expect_closed(&mut far).await;
    let later = sessions
        .connect_remote_forward(session, "127.0.0.1", bound)
        .await;
    assert!(later.is_err(), "the server no longer listens");
}

#[tokio::test]
async fn closing_cuts_remote_connections_before_the_server_answers_the_cancel() {
    let harness = Harness::new();
    let echo = echo_server().await;
    let (id, bound) = harness.open(remote(echo)).await;
    let session = harness.session_of(WEB_1);
    let mut far = harness
        .core
        .sessions
        .connect_remote_forward(session, "127.0.0.1", bound)
        .await
        .unwrap();
    roundtrip(&mut far, b"x").await;
    harness.sessions.delay_cancels(Duration::from_secs(3));
    let started = Instant::now();
    let (closed, cut_after) = tokio::join!(harness.manager.close(id), async {
        expect_closed(&mut far).await;
        started.elapsed()
    });
    closed.unwrap();
    assert!(
        cut_after < Duration::from_secs(1),
        "the connection was cut only after {cut_after:?}"
    );
}

#[tokio::test]
async fn a_remote_forward_is_requested_again_after_a_reconnect() {
    let harness = Harness::new();
    let echo = echo_server().await;
    let (id, bound) = harness.open(remote(echo)).await;
    let session = harness.session_of(WEB_1);
    let mut probe = harness.probe();
    harness.core.sessions.drop_connection(session).unwrap();
    probe
        .expect("Starting while the server lost the listener", |event| {
            matches!(event, CoreEvent::ForwardState { forward, state: ForwardState::Starting }
                if *forward == id)
        })
        .await;
    probe
        .expect("Listening again on the same port", |event| {
            matches!(event, CoreEvent::ForwardState {
                forward,
                state: ForwardState::Listening { bound_port },
            } if *forward == id && *bound_port == bound)
        })
        .await;
    let mut far = harness
        .core
        .sessions
        .connect_remote_forward(session, "127.0.0.1", bound)
        .await
        .unwrap();
    roundtrip(&mut far, b"after the reconnect").await;
}

#[tokio::test]
async fn a_local_forward_keeps_listening_across_a_reconnect() {
    let harness = Harness::new();
    let (id, port) = harness.open(local("db", 5432)).await;
    let mut before = connect(port).await;
    roundtrip(&mut before, b"x").await;
    harness
        .core
        .sessions
        .drop_connection(harness.session_of(WEB_1))
        .unwrap();
    // Channels of the old connection are gone, and so is the connection through one.
    expect_closed(&mut before).await;
    let mut after = connect(port).await;
    roundtrip(&mut after, b"y").await;
    assert_eq!(harness.port(id), port);
    assert!(harness.manager.list().len() == 1);
}
