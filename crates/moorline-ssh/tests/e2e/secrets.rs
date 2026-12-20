//! Secrets (passwords, passphrases, private keys) stay out of every log line of this test
//! binary (TRACE, russh's own logs included), out of errors and out of `Debug` output.

use crate::common::{Rig, logs, test_options};
use moorline_api::KError;
use moorline_api::model::IdentityKind;
use moorline_api::secret::SecretBytes;
use moorline_api::ssh::{ConnectOptions, SessionManager};
use moorline_api::store::IdentityStore;
use moorline_ssh::{SshDeps, SshOptions};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use moorline_testkit::fixtures::Fixtures;
use moorline_testkit::{AutoInteraction, FakeCore};
use std::sync::Arc;

/// Every secret of the testenv, with the body lines of the private keys.
fn secrets(env: &TestEnv) -> Vec<String> {
    let mut all = vec![env.password().unwrap(), env.passphrase().unwrap()];
    for key in [TestKey::Ed25519, TestKey::Ed25519Passphrase, TestKey::Rsa] {
        let text = env.private_key(key).unwrap();
        all.extend(
            text.lines()
                .filter(|l| !l.starts_with("-----") && l.len() >= 20)
                .map(str::to_owned),
        );
    }
    all
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn secrets_stay_out_of_logs_errors_and_debug_output() {
    let env = TestEnv::from_env();
    let rig = Rig::new();
    // A stored password, a passphrase from the vault, a typed password.
    let password = rig.password_identity(&env.password().unwrap()).await;
    let passphrase_key = rig.key(TestKey::Ed25519Passphrase).await;
    for identity in [Some(password), Some(passphrase_key), None] {
        let host = rig.host(Server::TargetA, USER, identity).await;
        let lease = rig.connect(host.id).await;
        assert_eq!(rig.run(lease.id, "whoami").await.stdout, "tester\n");
    }
    // A failed login names no secret.
    let refusing = Rig::with(Arc::new(AutoInteraction::refusing()), test_options());
    let wrong = refusing
        .password_identity(&format!("{}-p1", env.password().unwrap()))
        .await;
    let host = refusing.host(Server::TargetA, USER, Some(wrong)).await;
    let failed = refusing
        .ssh
        .connect(host.id, ConnectOptions::default())
        .await;
    let Err(error @ KError::AuthFailed(_)) = failed else {
        panic!("{failed:?}")
    };

    let deps = deps_debug(&env).await;
    let debug = format!(
        "{:?} {:?} {deps} {error:?} {error}",
        rig.ssh,
        rig.ssh.sessions()
    );
    let logs = logs::text();
    assert!(
        logs.contains("moorline_ssh") || logs.contains("russh"),
        "the capture works"
    );
    for secret in secrets(&env) {
        assert!(!logs.contains(&secret), "a secret is in the logs");
        assert!(
            !debug.contains(&secret),
            "a secret is in Debug output or an error"
        );
    }
}

/// `Debug` of the dependencies, built around a vault that holds a private key.
async fn deps_debug(env: &TestEnv) -> String {
    let fake = FakeCore::builder().fixtures(Fixtures::empty()).build();
    let deps = SshDeps {
        hosts: fake.hosts.clone(),
        identities: fake.identities.clone(),
        secrets: fake.identities.clone(),
        known_hosts: fake.known_hosts.clone(),
        interaction: Arc::clone(&fake.interaction),
        events: fake.core.events.clone(),
        options: SshOptions::default(),
    };
    let key = SecretBytes::new(env.private_key(TestKey::Ed25519).unwrap().into_bytes());
    let kind = IdentityKind::StoredKey {
        public_key: env.public_key(TestKey::Ed25519).unwrap(),
        has_passphrase: false,
    };
    fake.identities
        .add_identity("k".into(), kind, Some(key), None)
        .await
        .unwrap();
    format!("{deps:?}")
}
