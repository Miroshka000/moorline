//! Agent forwarding on the testenv (docs/security/audit-r2.md, "Agent forwarding"):
//!
//! - only a shell of a host with `agent_forwarding` gets the forwarded agent; `exec` channels
//!   (what AI agents run) never do, before or while such a shell is open;
//! - a program on the server that finds the shell's agent socket (same user) still needs the
//!   user's answer for every signature: refused, its login to the next host fails;
//! - a host without `agent_forwarding` gets no agent in its shells either.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ssh --test security_agent_forwarding -- --ignored

// Shared with the e2e tests of the crate, which use other parts of it.
#[allow(dead_code)]
#[path = "e2e/common/mod.rs"]
mod common;

use bytes::Bytes;
use common::{Rig, STEP, test_options};
use moorline_api::agent::AgentMode;
use moorline_api::interact::AgentSignDecision;
use moorline_api::model::Host;
use moorline_api::ssh::{PtyRequest, SessionManager, ShellHandle, ShellInput};
use moorline_api::store::HostStore;
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use moorline_testkit::{Asked, AutoInteraction};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What `echo` prints when the variable is unset.
const NO_AGENT: &str = "none";
const PROBE: &str = "echo i5-agent=${SSH_AUTH_SOCK:-none}";

fn pty() -> PtyRequest {
    PtyRequest {
        term: "dumb".into(),
        cols: 200,
        rows: 50,
        pixel_width: 0,
        pixel_height: 0,
        env: BTreeMap::new(),
    }
}

/// A rig whose user answers every signature question with `decision`, and `target-a` saved
/// with the test key and `agent_forwarding` as given.
async fn rig(decision: AgentSignDecision, forwarding: bool) -> (Rig, Arc<AutoInteraction>, Host) {
    let env = TestEnv::from_env();
    let auto = Arc::new(
        AutoInteraction::trusting(&env.password().expect("the test password"))
            .with_signature(decision),
    );
    let rig = Rig::with(auto.clone(), test_options());
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = env.host(Server::TargetA, USER);
    host.identity = Some(key);
    host.agent_forwarding = forwarding;
    let host = rig.save(host, Server::TargetA).await;
    (rig, auto, host)
}

/// The value `PROBE` prints in `shell` (the typed line is echoed too: it still holds `${`).
async fn shell_agent(shell: &mut ShellHandle) -> String {
    let line = Bytes::from(format!("{PROBE}\n"));
    shell
        .input
        .send(ShellInput::Data(line))
        .await
        .expect("the shell takes input");
    let mut seen = String::new();
    let found = tokio::time::timeout(STEP, async {
        while let Some(chunk) = shell.output.recv().await {
            seen.push_str(&String::from_utf8_lossy(&chunk));
            let value = seen
                .lines()
                .filter_map(|line| line.trim().strip_prefix("i5-agent="))
                .find(|value| !value.contains("${"));
            if let Some(value) = value {
                return value.trim().to_owned();
            }
        }
        panic!("the shell ended: {seen:?}");
    });
    found
        .await
        .unwrap_or_else(|_| panic!("no probe answer in {seen:?}"))
}

fn signatures(auto: &AutoInteraction) -> usize {
    auto.asked()
        .iter()
        .filter(|asked| matches!(asked, Asked::AgentSignature(_)))
        .count()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn exec_channels_do_not_carry_the_agent_before_a_shell_asks_for_it() {
    let (rig, _auto, host) = rig(AgentSignDecision::Deny, true).await;
    let lease = rig.connect(host.id).await;
    let before = rig.run(lease.id, PROBE).await;
    assert_eq!(before.stdout.trim(), format!("i5-agent={NO_AGENT}"));
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let socket = shell_agent(&mut shell).await;
    assert_ne!(
        socket, NO_AGENT,
        "the shell of a forwarding host has the agent"
    );
}

/// OpenSSH's sshd keeps one agent socket per connection: once a shell asked for forwarding,
/// every later session of that connection gets `SSH_AUTH_SOCK`. Commands unset it first.
#[tokio::test]
#[ignore = "needs testenv"]
async fn exec_channels_never_carry_the_forwarded_agent() {
    let (rig, _auto, host) = rig(AgentSignDecision::Deny, true).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    assert_ne!(shell_agent(&mut shell).await, NO_AGENT);
    let during = rig.run(lease.id, PROBE).await;
    assert_eq!(
        during.stdout.trim(),
        format!("i5-agent={NO_AGENT}"),
        "I5-03: an exec next to a forwarding shell gets the agent"
    );
}

/// An "allow for N minutes" answer is kept per host and key, so it would also let through what
/// any other program on that host (an agent's `exec`) signs in the meantime: where agents may
/// run commands, every signature asks.
#[tokio::test]
#[ignore = "needs testenv"]
async fn a_timed_grant_does_not_sign_for_other_programs_without_a_question() {
    let (rig, auto, mut host) = rig(AgentSignDecision::AllowFor { minutes: 10 }, true).await;
    host.agent_mode = AgentMode::AutoEdits;
    rig.fake.hosts.upsert_host(host.clone()).await.unwrap();
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let socket = shell_agent(&mut shell).await;
    let hop = |socket: &str| {
        format!(
            "SSH_AUTH_SOCK='{socket}' ssh -o BatchMode=yes -o StrictHostKeyChecking=yes \
             -o ConnectTimeout=15 tester@target-b hostname; echo i5-exit-$?"
        )
    };
    // The user's own hop, answered "for 10 minutes"; then a program the agent runs.
    let first = rig.run(lease.id, &hop(&socket)).await;
    assert!(first.stdout.contains("i5-exit-0"), "{first:?}");
    let second = rig.run(lease.id, &hop(&socket)).await;
    assert!(second.stdout.contains("i5-exit-0"), "{second:?}");
    assert_eq!(
        signatures(&auto),
        2,
        "I5-03: the second program signed without a question"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn another_program_reaches_the_shells_agent_only_through_the_question() {
    let (rig, auto, host) = rig(AgentSignDecision::Deny, true).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let socket = shell_agent(&mut shell).await;
    assert!(socket.starts_with('/'), "{socket}");
    // An `exec` (what an AI agent runs) borrows the shell's socket to log in to target-b.
    let hop = format!(
        "SSH_AUTH_SOCK='{socket}' ssh -o BatchMode=yes -o StrictHostKeyChecking=yes \
         -o ConnectTimeout=15 tester@target-b hostname; echo i5-exit-$?"
    );
    let output = rig.run(lease.id, &hop).await;
    assert!(
        output.stdout.contains("i5-exit-255") && !output.stdout.contains("target-b\n"),
        "{output:?}"
    );
    assert_eq!(signatures(&auto), 1, "the user was asked once and said no");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_host_without_agent_forwarding_never_gets_the_agent() {
    let (rig, auto, host) = rig(AgentSignDecision::Allow, false).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    assert_eq!(shell_agent(&mut shell).await, NO_AGENT);
    assert_eq!(signatures(&auto), 0);
}
