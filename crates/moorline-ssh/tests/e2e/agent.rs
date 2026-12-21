//! Agent forwarding: a program on target-a logs in to target-b with the key Moorline holds;
//! each signature asks `confirm_agent_signature`, and a refusal stops the second login.

use crate::common::{Rig, STEP, test_agent, test_options};
use bytes::Bytes;
use moorline_api::agent::{AgentMode, AgentSettings};
use moorline_api::interact::{AgentSignDecision, AgentSignQuestion};
use moorline_api::model::Host;
use moorline_api::ssh::{PtyRequest, SessionManager, ShellHandle, ShellInput};
use moorline_api::store::HostStore;
use moorline_ssh::{SshOptions, SystemAgent};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use moorline_testkit::{Asked, AutoInteraction};
use std::collections::BTreeMap;
use std::sync::Arc;

/// From target-a's shell to target-b, through the forwarded agent only.
const HOP: &str = "ssh -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=15 tester@target-b hostname; echo p1-exit-$?";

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

/// Runs [`HOP`] in `shell`; the lines it printed and its exit code.
async fn hop(shell: &mut ShellHandle) -> (Vec<String>, u32) {
    shell
        .input
        .send(ShellInput::Data(Bytes::from(format!("{HOP}\n"))))
        .await
        .unwrap();
    let mut seen = String::new();
    let code = tokio::time::timeout(STEP * 2, async {
        while let Some(chunk) = shell.output.recv().await {
            seen.push_str(&String::from_utf8_lossy(&chunk));
            let code = seen.split("p1-exit-").skip(1).find_map(|rest| {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                (!digits.is_empty() && rest.len() > digits.len())
                    .then(|| digits.parse().ok())
                    .flatten()
            });
            if let Some(code) = code {
                return code;
            }
        }
        panic!("the shell ended: {seen:?}");
    });
    let code = code
        .await
        .unwrap_or_else(|_| panic!("no exit code in {seen:?}"));
    (seen.lines().map(|l| l.trim().to_owned()).collect(), code)
}

async fn forwarding_rig(
    decision: AgentSignDecision,
    mode: AgentMode,
) -> (Rig, Arc<AutoInteraction>, Host) {
    let env = TestEnv::from_env();
    let auto =
        Arc::new(AutoInteraction::trusting(&env.password().unwrap()).with_signature(decision));
    let rig = Rig::with(auto.clone(), test_options());
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = env.host(Server::TargetA, USER);
    host.identity = Some(key);
    host.agent_forwarding = true;
    host.agent_mode = mode;
    let host = rig.save(host, Server::TargetA).await;
    (rig, auto, host)
}

fn signature_questions(auto: &AutoInteraction) -> Vec<AgentSignQuestion> {
    auto.asked()
        .into_iter()
        .filter_map(|a| {
            if let Asked::AgentSignature(q) = a {
                Some(q)
            } else {
                None
            }
        })
        .collect()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn an_allowed_signature_logs_in_to_the_next_host() {
    let (rig, auto, host) = forwarding_rig(AgentSignDecision::Allow, AgentMode::Ask).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let (lines, code) = hop(&mut shell).await;
    assert_eq!(code, 0, "{lines:?}");
    assert!(lines.iter().any(|l| l == "target-b"), "{lines:?}");
    let questions = signature_questions(&auto);
    assert_eq!(questions.len(), 1, "{questions:?}");
    let question = &questions[0];
    let env = TestEnv::from_env();
    let key = moorline_testkit::ssh_keys::fingerprint(&env.public_key(TestKey::Ed25519).unwrap());
    assert_eq!(question.forwarding_host, host.id);
    assert_eq!(Some(question.key_fingerprint.clone()), key);
    assert_eq!(
        question.destination,
        Some(env.host_key_fingerprint(Server::TargetB).unwrap())
    );
    assert!(question.agent_can_exec);
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_refused_signature_stops_the_next_login() {
    let (rig, auto, host) = forwarding_rig(AgentSignDecision::Deny, AgentMode::Ask).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let (lines, code) = hop(&mut shell).await;
    assert_eq!(code, 255, "{lines:?}");
    assert!(!lines.iter().any(|l| l == "target-b"), "{lines:?}");
    assert_eq!(signature_questions(&auto).len(), 1);
}

/// Only where agents cannot run commands: elsewhere the grant would also sign for them (I5-03).
#[tokio::test]
#[ignore = "needs testenv"]
async fn allow_for_minutes_covers_the_next_signatures() {
    let (rig, auto, host) = forwarding_rig(
        AgentSignDecision::AllowFor { minutes: 10 },
        AgentMode::ReadOnly,
    )
    .await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    for _ in 0..2 {
        let (lines, code) = hop(&mut shell).await;
        assert_eq!(code, 0, "{lines:?}");
    }
    assert_eq!(
        signature_questions(&auto).len(),
        1,
        "the grant answered the second time"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn read_only_hosts_sign_without_asking_when_the_user_allows_it() {
    let (rig, auto, host) = forwarding_rig(AgentSignDecision::Deny, AgentMode::ReadOnly).await;
    let relaxed = AgentSettings {
        confirm_all_agent_signatures: false,
        ..AgentSettings::default()
    };
    rig.fake.hosts.set_agent_settings(relaxed).await.unwrap();
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let (lines, code) = hop(&mut shell).await;
    assert_eq!(code, 0, "{lines:?}");
    assert!(signature_questions(&auto).is_empty());
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn system_agent_keys_are_passed_through_after_the_question() {
    let env = TestEnv::from_env();
    let private = env.private_key(TestKey::Ed25519).unwrap();
    let key = russh::keys::decode_secret_key(&private, None).unwrap();
    let agent = test_agent::start(&[key]).await;
    let auto = Arc::new(
        AutoInteraction::trusting(&env.password().unwrap())
            .with_signature(AgentSignDecision::Allow),
    );
    let options = SshOptions {
        system_agent: SystemAgent::Path(agent),
        ..test_options()
    };
    let rig = Rig::with(auto.clone(), options);
    // The vault holds no key: the host logs in with its password, and every signature for
    // the next hop comes from the system agent.
    let password = rig.password_identity(&env.password().unwrap()).await;
    let mut host = env.host(Server::TargetA, USER);
    host.identity = Some(password);
    host.agent_forwarding = true;
    let host = rig.save(host, Server::TargetA).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let (lines, code) = hop(&mut shell).await;
    assert_eq!(code, 0, "{lines:?}");
    let questions = signature_questions(&auto);
    let public = env.public_key(TestKey::Ed25519).unwrap();
    let fingerprint = moorline_testkit::ssh_keys::fingerprint(&public);
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert_eq!(Some(questions[0].key_fingerprint.clone()), fingerprint);
}
