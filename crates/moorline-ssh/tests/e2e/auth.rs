//! Logging in: keys of every kind, passwords, the system agent, key files, default keys, the
//! bastion, host key questions. Keyboard-interactive is in `local_server.rs`: the testenv's
//! OpenSSH always offers passwords as well.

use crate::common::{Rig, STEP, test_agent, test_options, trusting};
use moorline_api::KError;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::interact::{HostKeyDecision, PromptQuestion};
use moorline_api::model::IdentityKind;
use moorline_api::ssh::{ConnectOptions, SessionManager};
use moorline_api::store::{HostStore, IdentityStore};
use moorline_ssh::{SshOptions, SystemAgent};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use moorline_testkit::{Asked, AutoInteraction};
use std::sync::Arc;

fn options() -> ConnectOptions {
    ConnectOptions {
        reuse: false,
        timeout: Some(STEP),
        initiator: Some("p1-e2e".into()),
    }
}

fn prompts(asked: &[Asked]) -> Vec<&PromptQuestion> {
    asked
        .iter()
        .filter_map(|a| {
            if let Asked::Prompt(q) = a {
                Some(q)
            } else {
                None
            }
        })
        .collect()
}

async fn whoami(rig: &Rig, host: &moorline_api::model::Host) -> String {
    let lease = rig.connect(host.id).await;
    rig.run(lease.id, "whoami").await.stdout
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn stored_keys_of_every_kind_log_in_without_questions() {
    let auto = trusting();
    let rig = Rig::with(auto.clone(), test_options());
    for key in [
        TestKey::Ed25519,
        TestKey::Rsa,
        TestKey::Ed25519Passphrase,
        TestKey::Certificate,
    ] {
        let identity = rig.key(key).await;
        let host = rig.host(Server::TargetA, USER, Some(identity)).await;
        assert_eq!(whoami(&rig, &host).await, "tester\n", "{key:?}");
    }
    assert!(auto.asked().is_empty(), "{:?}", auto.asked());
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_key_passphrase_missing_from_the_vault_is_asked() {
    let passphrase = TestEnv::from_env().passphrase().unwrap();
    let auto = Arc::new(AutoInteraction::trusting(&passphrase));
    let rig = Rig::with(auto.clone(), test_options());
    let kind = IdentityKind::StoredKey {
        public_key: rig.env.public_key(TestKey::Ed25519Passphrase).unwrap(),
        has_passphrase: true,
    };
    let private = moorline_api::secret::SecretBytes::new(
        rig.env
            .private_key(TestKey::Ed25519Passphrase)
            .unwrap()
            .into_bytes(),
    );
    let identity = rig
        .fake
        .identities
        .add_identity("locked".into(), kind, Some(private), None)
        .await
        .unwrap();
    let host = rig.host(Server::TargetA, USER, Some(identity)).await;
    assert_eq!(whoami(&rig, &host).await, "tester\n");
    let asked = auto.asked();
    let questions = prompts(&asked);
    assert_eq!(questions.len(), 1, "{asked:?}");
    assert_eq!(questions[0].prompts, [("Passphrase: ".to_owned(), false)]);
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn stored_and_typed_passwords_log_in() {
    let auto = trusting();
    let rig = Rig::with(auto.clone(), test_options());
    let stored = rig.password_identity(&rig.env.password().unwrap()).await;
    let host = rig.host(Server::TargetB, USER, Some(stored)).await;
    assert_eq!(whoami(&rig, &host).await, "tester\n");
    assert!(auto.asked().is_empty());

    let typed = rig.host(Server::TargetB, USER, None).await;
    assert_eq!(whoami(&rig, &typed).await, "tester\n");
    let asked = auto.asked();
    let questions = prompts(&asked);
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].name, format!("tester@{}", rig.env.host));
    assert_eq!(questions[0].prompts, [("Password: ".to_owned(), false)]);
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn wrong_or_cancelled_passwords_fail_without_naming_the_secret() {
    let rig = Rig::with(Arc::new(AutoInteraction::refusing()), test_options());
    let wrong = "p1-not-the-password-7f3a";
    let identity = rig.password_identity(wrong).await;
    let host = rig.host(Server::TargetA, USER, Some(identity)).await;
    let failed = rig.ssh.connect(host.id, options()).await;
    match failed {
        Err(KError::AuthFailed(message)) => {
            assert!(!message.contains(wrong), "{message}");
            assert!(message.contains("cancelled"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        rig.ssh.sessions().is_empty(),
        "a failed connect leaves no session"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_bastion_carries_connections_to_both_targets() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let bastion = rig.host(Server::Bastion, USER, Some(key)).await;
    for target in [Server::TargetA, Server::TargetB] {
        let mut host = rig.env.host_behind(target, USER, bastion.id);
        host.identity = Some(key);
        let host = rig.save(host, target).await;
        let mut events = rig.events();
        let lease = rig.connect(host.id).await;
        let connecting = events
            .expect("Connecting via the bastion", |e| {
                matches!(e, CoreEvent::SessionState { session, state: SessionState::Connecting { .. }, .. } if *session == lease.id)
            })
            .await;
        assert!(
            matches!(connecting, CoreEvent::SessionState { state: SessionState::Connecting { via_jump: Some(j) }, .. } if j == bastion.id)
        );
        assert_eq!(
            rig.run(lease.id, "hostname").await.stdout.trim(),
            target.name()
        );
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_changed_host_key_names_the_old_one_and_rejecting_stops_the_connect() {
    let env = TestEnv::from_env();
    let auto = Arc::new(
        AutoInteraction::trusting(&env.password().unwrap()).with_host_key(HostKeyDecision::Reject),
    );
    let rig = Rig::with(auto.clone(), test_options());
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = env.host(Server::TargetA, USER);
    host.identity = Some(key);
    rig.fake.hosts.upsert_host(host.clone()).await.unwrap();
    // The vault remembers the bastion's key for this host: the server's key "changed".
    rig.trust(&host, Server::Bastion).await;
    let result = rig.ssh.connect(host.id, options()).await;
    assert!(
        matches!(result, Err(KError::HostKeyRejected { .. })),
        "{result:?}"
    );
    let asked = auto.asked();
    let Some(Asked::HostKey(question)) = asked.first() else {
        panic!("{asked:?}")
    };
    assert_eq!(
        question.changed_from,
        Some(env.host_key_fingerprint(Server::Bastion).unwrap())
    );
    assert_eq!(
        question.fingerprint,
        env.host_key_fingerprint(Server::TargetA).unwrap()
    );
    assert_eq!(
        question.endpoint,
        format!("{}:{}", env.host, env.port(Server::TargetA))
    );
    assert_eq!(question.initiator.as_deref(), Some("p1-e2e"));
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_new_host_key_is_saved_once_trusted() {
    let auto = trusting();
    let rig = Rig::with(auto.clone(), test_options());
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = rig.env.host(Server::TargetB, USER);
    host.identity = Some(key);
    rig.fake.hosts.upsert_host(host.clone()).await.unwrap();
    rig.connect(host.id).await;
    rig.connect(host.id).await;
    let questions = auto
        .asked()
        .into_iter()
        .filter(|a| matches!(a, Asked::HostKey(_)))
        .count();
    assert_eq!(questions, 1, "the second connect knows the key");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_system_agent_logs_in_and_can_be_pinned_to_one_key() {
    let env = TestEnv::from_env();
    let key =
        russh::keys::decode_secret_key(&env.private_key(TestKey::Ed25519).unwrap(), None).unwrap();
    let rsa =
        russh::keys::decode_secret_key(&env.private_key(TestKey::Rsa).unwrap(), None).unwrap();
    let path = test_agent::start(&[rsa, key]).await;
    let auto = trusting();
    let options = SshOptions {
        system_agent: SystemAgent::Path(path),
        ..test_options()
    };
    let rig = Rig::with(auto.clone(), options);
    let host = rig.host(Server::TargetA, USER, None).await;
    assert_eq!(whoami(&rig, &host).await, "tester\n");

    let fingerprint =
        moorline_testkit::ssh_keys::fingerprint(&env.public_key(TestKey::Ed25519).unwrap());
    let kind = IdentityKind::Agent { fingerprint };
    let pinned = rig
        .fake
        .identities
        .add_identity("agent".into(), kind, None, None)
        .await
        .unwrap();
    let host = rig.host(Server::TargetB, USER, Some(pinned)).await;
    assert_eq!(whoami(&rig, &host).await, "tester\n");
    assert!(prompts(&auto.asked()).is_empty(), "no password was needed");
}

/// Copies a test key file (and its certificate) to `dir`.
fn copy_key(env: &TestEnv, key: TestKey, dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, env.private_key(key).unwrap()).unwrap();
    std::fs::write(
        dir.join(format!("{name}.pub")),
        env.public_key(key).unwrap(),
    )
    .unwrap();
    path
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn key_files_use_their_certificate_and_default_keys_are_found() {
    let env = TestEnv::from_env();
    let dir = tempfile::tempdir().unwrap();
    // `id_cert` is not in authorized_keys: only its certificate lets it in.
    let cert_key = copy_key(&env, TestKey::Certificate, dir.path(), "p1_cert");
    std::fs::write(
        dir.path().join("p1_cert-cert.pub"),
        env.certificate().unwrap(),
    )
    .unwrap();
    copy_key(&env, TestKey::Ed25519, dir.path(), "id_ed25519");

    let auto = trusting();
    let options = SshOptions {
        default_keys_dir: Some(dir.path().to_owned()),
        ..test_options()
    };
    let rig = Rig::with(auto.clone(), options);
    let kind = IdentityKind::KeyFile {
        path: cert_key.to_string_lossy().into_owned(),
        has_passphrase: false,
    };
    let file = rig
        .fake
        .identities
        .add_identity("file".into(), kind, None, None)
        .await
        .unwrap();
    let host = rig.host(Server::TargetA, USER, Some(file)).await;
    assert_eq!(whoami(&rig, &host).await, "tester\n");

    let plain = rig.host(Server::TargetB, USER, None).await;
    assert_eq!(whoami(&rig, &plain).await, "tester\n");
    assert!(
        prompts(&auto.asked()).is_empty(),
        "the default key logged in, no password asked"
    );
}
