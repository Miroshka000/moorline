//! The bridge's side of a handover, against scripted apps: a refused `Hello` is tried again, a
//! call refused while handing over goes to the successor, and an app that just left is waited
//! for instead of starting a second headless one.

use super::*;
use crate::ipc::HANDOVER_DRAIN;
use crate::ipc::IpcEndpoint;
use crate::ipc::refusals::{HANDING_OVER, handing_over};
use crate::ipc::transport::{Listener, ServerStream, TransportError};
use moorline_api::ipc::{ClientFrame, Outcome, Response, ServerFrame};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const WAIT: Duration = Duration::from_secs(10);

/// How a scripted app answers `Hello`.
#[derive(Clone, Copy)]
enum Greeting {
    Welcome { headless: bool },
    HandingOver,
}

struct Rig {
    _dir: tempfile::TempDir,
    endpoint: IpcEndpoint,
    link: AppLink,
}

impl Rig {
    /// A bridge with a token and no `app_path`: starting an app would fail with `NotFound`.
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        AgentToken::load_or_create(dir.path()).await.unwrap();
        let endpoint = if cfg!(windows) {
            IpcEndpoint::at(format!(
                r"\\.\pipe\moorline-link-{:016x}",
                rand::random::<u64>()
            ))
        } else {
            IpcEndpoint::at(dir.path().join("agent.sock"))
        };
        let link = AppLink::new(BridgeConfig {
            config_dir: dir.path().to_owned(),
            endpoint: endpoint.clone(),
            launch_app: true,
        });
        Self {
            _dir: dir,
            endpoint,
            link,
        }
    }

    async fn call(&self) -> Answer {
        let call = self.link.call("test", "hosts_list", json!({}));
        tokio::time::timeout(WAIT, call).await.unwrap()
    }
}

/// Binds once the bridge has let go of the previous app's connection too (on Windows a pipe
/// name stays taken while any end of it is open), as the app's own bind does.
async fn bind_when_free(endpoint: &IpcEndpoint) -> Listener {
    let deadline = Instant::now() + WAIT;
    loop {
        match Listener::bind(endpoint) {
            Err(TransportError::InUse(_)) if Instant::now() < deadline => {
                tokio::time::sleep(POLL_INTERVAL).await;
            }
            bound => return bound.unwrap(),
        }
    }
}

/// Accepts one connection and lets the listener go at once, as an app that is about to leave.
async fn accept_one(mut listener: Listener) -> ServerStream {
    listener.accept().await.unwrap()
}

/// Answers `Hello` as `greeting`, then each request with the next of `outcomes`, then closes.
async fn converse(stream: ServerStream, greeting: Greeting, outcomes: Vec<Outcome>) {
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = BufReader::new(read).lines();
    let mut send = async |frame: ServerFrame| {
        let line = serde_json::to_string(&frame).unwrap();
        write
            .write_all(format!("{line}\n").as_bytes())
            .await
            .unwrap();
    };
    lines.next_line().await.unwrap().expect("Hello");
    let headless = match greeting {
        Greeting::Welcome { headless } => headless,
        Greeting::HandingOver => {
            let message = HANDING_OVER.to_owned();
            return send(ServerFrame::HelloErr { message }).await;
        }
    };
    let app_version = "scripted".to_owned();
    send(ServerFrame::HelloOk {
        app_version,
        headless,
    })
    .await;
    for outcome in outcomes {
        let line = lines.next_line().await.unwrap().expect("a request");
        let ClientFrame::Request(request) = serde_json::from_str(&line).unwrap() else {
            panic!("expected a request: {line}");
        };
        let id = request.id;
        send(ServerFrame::Response(Response { id, outcome })).await;
    }
}

#[tokio::test]
async fn a_hello_refused_while_handing_over_is_tried_again() {
    let rig = Rig::new().await;
    let mut listener = Listener::bind(&rig.endpoint).unwrap();
    let apps = tokio::spawn(async move {
        let leaving = listener.accept().await.unwrap();
        converse(leaving, Greeting::HandingOver, Vec::new()).await;
        let next = listener.accept().await.unwrap();
        let answered = vec![Outcome::Ok(json!("answered"))];
        converse(next, Greeting::Welcome { headless: false }, answered).await;
    });
    let answer = rig.call().await;
    assert_eq!(answer.outcome.unwrap(), json!("answered"));
    apps.await.unwrap();
}

#[tokio::test]
async fn a_call_refused_while_handing_over_goes_to_the_successor() {
    let rig = Rig::new().await;
    let endpoint = rig.endpoint.clone();
    let listener = Listener::bind(&endpoint).unwrap();
    let apps = tokio::spawn(async move {
        let headless = accept_one(listener).await;
        let refused = vec![Outcome::Err(handing_over())];
        converse(headless, Greeting::Welcome { headless: true }, refused).await;
        let window = accept_one(bind_when_free(&endpoint).await).await;
        let answered = vec![Outcome::Ok(json!("from the window"))];
        converse(window, Greeting::Welcome { headless: false }, answered).await;
    });
    let answer = rig.call().await;
    assert_eq!(answer.outcome.unwrap(), json!("from the window"));
    assert!(!answer.headless, "the window answered");
    apps.await.unwrap();
}

#[tokio::test]
async fn an_app_that_just_left_is_waited_for_instead_of_starting_another() {
    let rig = Rig::new().await;
    let endpoint = rig.endpoint.clone();
    let listener = Listener::bind(&endpoint).unwrap();
    let apps = tokio::spawn(async move {
        let first = accept_one(listener).await;
        let answered = vec![Outcome::Ok(json!("first"))];
        converse(first, Greeting::Welcome { headless: true }, answered).await;
        // Within RECONNECT_GRACE: the app restarts, or a window comes up.
        tokio::time::sleep(Duration::from_secs(1)).await;
        let second = accept_one(bind_when_free(&endpoint).await).await;
        let answered = vec![Outcome::Ok(json!("second"))];
        converse(second, Greeting::Welcome { headless: false }, answered).await;
    });
    assert_eq!(rig.call().await.outcome.unwrap(), json!("first"));
    let gone = rig.link.connection.lock().await.current.clone().unwrap();
    tokio::time::timeout(WAIT, gone.closed()).await.unwrap();

    let answer = rig.call().await;
    assert_eq!(
        answer.outcome.unwrap(),
        json!("second"),
        "no second headless app was started (there is no app_path to start one)"
    );
    apps.await.unwrap();
}

#[tokio::test]
async fn a_holder_that_never_answers_hello_is_not_waited_out() {
    let rig = Rig::new().await;
    let mut listener = Listener::bind(&rig.endpoint).unwrap();
    let silent = tokio::spawn(async move {
        let mut kept = Vec::new();
        while let Ok(stream) = listener.accept().await {
            kept.push(stream);
        }
    });
    let answer = tokio::time::timeout(Duration::from_secs(30), rig.link.call("t", "x", json!({})));
    let answer = answer.await.expect("given up after one Hello timeout");
    assert!(
        matches!(&answer.outcome, Err(KError::Connection(m)) if m == NOT_ANSWERING),
        "{:?}",
        answer.outcome
    );
    silent.abort();
}

#[test]
fn the_bridge_outwaits_the_drain_of_a_handover() {
    assert!(CONNECT_PATIENCE > HANDOVER_DRAIN);
}
