//! Keyboard-interactive against an in-process russh server that offers nothing else, and an
//! exec timeout against one that never answers `exec`. The
//! testenv's OpenSSH cannot show it alone: it always offers passwords too, and after a failed
//! password pam_unix makes `pam_setcred` fail even when keyboard-interactive then succeeds.
//! Needs no testenv, only the committed host key.

use crate::common::{Rig, STEP, request, test_options};
use moorline_api::KError;
use moorline_api::model::Host;
use moorline_api::ssh::{ExecRequest, SessionLease, SessionManager};
use moorline_api::store::HostStore;
use moorline_testkit::env::{TestEnv, USER};
use moorline_testkit::fixtures::new_host;
use moorline_testkit::{Asked, AutoInteraction};
use russh::server::{Auth, Handler, Msg, Response, Session};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use std::borrow::Cow;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;

const ANSWER: &str = "p1-kbd-answer";

/// Asks for a password, then for a code; both must be [`ANSWER`]. Answers `exec` unless
/// `silent`.
struct TwoRounds {
    round: usize,
    silent: bool,
}

fn partial(instructions: &'static str, prompt: &'static str, echo: bool) -> Auth {
    Auth::Partial {
        name: Cow::Borrowed("p1"),
        instructions: Cow::Borrowed(instructions),
        prompts: Cow::Owned(vec![(Cow::Borrowed(prompt), echo)]),
    }
}

impl Handler for TwoRounds {
    type Error = russh::Error;

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _user: &str,
        _submethods: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let answer_ok = response
            .and_then(|mut answers| answers.next())
            .is_some_and(|answer| answer.as_ref() == ANSWER.as_bytes());
        self.round += 1;
        Ok(match self.round {
            1 => partial("round 1", "Password: ", false),
            2 if answer_ok => partial("round 2", "Code: ", true),
            3 if answer_ok => Auth::Accept,
            _ => Auth::reject(),
        })
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        _data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.silent {
            return Ok(());
        }
        session.channel_success(channel)?;
        session.data(channel, bytes::Bytes::from_static(b"p1-kbd\n"))?;
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)
    }
}

/// Serves [`TwoRounds`] on a local port.
async fn serve(silent: bool) -> u16 {
    let env = TestEnv::from_env();
    let host_key =
        std::fs::read_to_string(env.dir().join("keys/hostkeys/bastion/ssh_host_ed25519_key"))
            .unwrap();
    let config = Arc::new(russh::server::Config {
        methods: MethodSet::from(&[MethodKind::KeyboardInteractive][..]),
        keys: vec![russh::keys::decode_secret_key(&host_key, None).unwrap()],
        auth_rejection_time: std::time::Duration::from_millis(10),
        ..russh::server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let _session = russh::server::run_stream(
                Arc::clone(&config),
                stream,
                TwoRounds { round: 0, silent },
            )
            .await;
        }
    });
    port
}

/// A rig logged in to a [`serve`]d server.
async fn logged_in(silent: bool) -> (Rig, Arc<AutoInteraction>, SessionLease) {
    let port = serve(silent).await;
    let auto = Arc::new(AutoInteraction::trusting(ANSWER));
    let rig = Rig::with(auto.clone(), test_options());
    let mut host: Host = new_host("local", "127.0.0.1");
    host.port = port;
    host.username = USER.into();
    rig.fake.hosts.upsert_host(host.clone()).await.unwrap();
    let lease = rig.connect(host.id).await;
    (rig, auto, lease)
}

#[tokio::test]
async fn an_exec_timeout_covers_a_server_that_never_starts_the_command() {
    let (rig, _auto, lease) = logged_in(true).await;
    let quick = ExecRequest {
        timeout_secs: Some(2),
        ..request("anything")
    };
    let started = Instant::now();
    let outcome = tokio::time::timeout(STEP, rig.ssh.exec(lease.id, quick))
        .await
        .expect("the exec returns");
    assert!(
        matches!(outcome, Err(KError::Timeout { secs: 2 })),
        "{outcome:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn keyboard_interactive_relays_every_round_to_the_user() {
    let (rig, auto, lease) = logged_in(false).await;
    let out = rig.ssh.exec(lease.id, request("anything")).await.unwrap();
    assert_eq!(out.stdout, "p1-kbd\n");
    let rounds: Vec<(String, Vec<(String, bool)>)> = auto
        .asked()
        .into_iter()
        .filter_map(|a| {
            if let Asked::Prompt(q) = a {
                Some((q.instructions, q.prompts))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        rounds,
        [
            ("round 1".to_owned(), vec![("Password: ".to_owned(), false)]),
            ("round 2".to_owned(), vec![("Code: ".to_owned(), true)]),
        ]
    );
}
