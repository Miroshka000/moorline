//! Connect and exec: the host key question, the stored key, the output of a command.

use super::super::session_is;
use crate::support::Rig;
use crate::support::servers::{connect, request};
use moorline_api::core::Core;
use moorline_api::event::SessionState;
use moorline_api::model::Host;
use moorline_api::shell::EnvName;
use moorline_api::ssh::SessionLease;
use moorline_testkit::Asked;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{Server, TestEnv};

/// The first connection asks about target-a's real host key once and saves it in the vault; the
/// stored key logs in without a prompt.
pub(super) async fn connect_checking_the_host_key(
    rig: &Rig,
    core: &Core,
    env: &TestEnv,
    host: &Host,
    probe: &mut EventProbe,
) -> SessionLease {
    let lease = connect(core, host.id).await;
    probe
        .expect("Connected", |e| {
            session_is(e, lease.id, |s| *s == SessionState::Connected)
        })
        .await;
    let asked = rig.interaction.asked();
    let [Asked::HostKey(question)] = asked.as_slice() else {
        panic!("one host key question and no prompt: {asked:?}");
    };
    let fingerprint = env.host_key_fingerprint(Server::TargetA).unwrap();
    assert_eq!(question.fingerprint, fingerprint);
    assert_eq!(question.changed_from, None);
    let endpoint = format!("{}:{}", host.address, host.port);
    let known = core.known_hosts.lookup(Some(host.id), &endpoint).await;
    assert!(
        known.unwrap().iter().any(|k| k.fingerprint == fingerprint),
        "the key is saved in the vault"
    );
    let info = core
        .sessions
        .sessions()
        .into_iter()
        .find(|s| s.id == lease.id);
    let info = info.expect("the session is listed");
    assert_eq!((info.host, info.state), (host.id, SessionState::Connected));
    lease
}

/// stdout, stderr and the exit code; a value with quotes and `$` reaches the command unchanged.
pub(super) async fn exec(core: &Core, lease: &SessionLease) {
    let word = "it's \"quoted\" $HOME";
    let command = "printf '%s|%s' \"$(id -un)\" \"$I1_WORD\"; echo oops >&2; exit 3";
    let mut req = request(command);
    req.env
        .insert(EnvName::new("I1_WORD").unwrap(), word.into());
    let output = core.sessions.exec(lease.id, req).await.unwrap();
    assert_eq!(output.stdout, format!("tester|{word}"));
    assert_eq!(output.stderr, "oops\n");
    assert_eq!(output.exit_code, Some(3));
}
