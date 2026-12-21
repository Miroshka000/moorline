//! The master password, key passphrases, passwords and private keys reach no log line, event,
//! error text or `Debug` output of the vault, through create, lock, a wrong password, unlock,
//! password change, key import (also with a wrong passphrase), key generation and secret reads
//! (docs/security/audit-r2.md, "Secret leaks").

#[path = "../../moorline-agent/tests/security_support/log_capture.rs"]
mod log_capture;
mod support;

use log_capture::logged;
use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::model::IdentityKind;
use moorline_api::secret::{Secret, SecretBytes};
use moorline_testkit::env::{TestEnv, TestKey};
use support::{TestVault, secret};
use tokio::sync::broadcast::error::TryRecvError;

const MASTER: &str = "i5-master-correct-horse-staple";
const WRONG_MASTER: &str = "i5-wrong-master-tried-once";
const NEW_MASTER: &str = "i5-new-master-battery-horse";
const PASSWORD: &str = "i5-ssh-password-of-a-host";
const WRONG_PASSPHRASE: &str = "i5-not-the-key-passphrase";

/// Every event so far, as JSON.
fn drained(events: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> String {
    let mut seen = String::new();
    loop {
        match events.try_recv() {
            Ok(event) => seen.push_str(&serde_json::to_string(&event).expect("events are JSON")),
            Err(TryRecvError::Lagged(_)) => continue,
            Err(TryRecvError::Empty | TryRecvError::Closed) => return seen,
        }
    }
}

/// The base64 body of a PEM or OpenSSH private key: lines between the armour.
fn key_body(key: &str) -> Vec<String> {
    key.lines()
        .filter(|line| !line.starts_with("-----") && line.len() > 16)
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
async fn secrets_stay_out_of_logs_events_errors_and_debug() {
    logged();
    let env = TestEnv::from_env();
    let key = env
        .private_key(TestKey::Ed25519Passphrase)
        .expect("the test key");
    let passphrase = env.passphrase().expect("its passphrase");
    let tv = TestVault::new().await;
    let mut events = tv.events.subscribe();
    let parts = &tv.parts;
    let mut seen = String::new();

    parts.vault.initialize(secret(MASTER), true).await.unwrap();
    parts.vault.lock().await.unwrap();
    let wrong = parts.vault.unlock(secret(WRONG_MASTER), false).await;
    assert!(matches!(wrong, Err(KError::AuthFailed(_))), "{wrong:?}");
    seen.push_str(&format!("{wrong:?} {}", wrong.as_ref().unwrap_err()));
    parts.vault.unlock(secret(MASTER), false).await.unwrap();
    parts
        .vault
        .change_master(secret(MASTER), secret(NEW_MASTER))
        .await
        .unwrap();

    let kind = IdentityKind::StoredKey {
        public_key: env
            .public_key(TestKey::Ed25519Passphrase)
            .expect("its public key"),
        has_passphrase: true,
    };
    let refused = parts
        .identities
        .add_identity(
            "i5-wrong".into(),
            kind.clone(),
            Some(SecretBytes::new(key.clone().into_bytes())),
            Some(Secret::new(WRONG_PASSPHRASE.to_owned())),
        )
        .await;
    seen.push_str(&format!("{refused:?}"));
    if let Err(error) = &refused {
        seen.push_str(&error.to_string());
    }
    let stored = parts
        .identities
        .add_identity(
            "i5-key".into(),
            kind,
            Some(SecretBytes::new(key.clone().into_bytes())),
            Some(Secret::new(passphrase.clone())),
        )
        .await
        .unwrap();
    let password = parts
        .identities
        .add_identity(
            "i5-password".into(),
            IdentityKind::Password,
            None,
            Some(Secret::new(PASSWORD.to_owned())),
        )
        .await
        .unwrap();
    let (generated, _public) = parts
        .identities
        .generate_key("i5-new".into())
        .await
        .unwrap();
    let generated_key = parts.secrets.private_key(generated).await.unwrap();
    let generated_key = String::from_utf8_lossy(generated_key.expose()).into_owned();

    seen.push_str(&format!(
        "{:?} {:?} {:?} {:?}",
        parts.secrets.private_key(stored).await,
        parts.secrets.secret(stored).await,
        parts.secrets.secret(password).await,
        parts.identities.identities().await
    ));
    seen.push_str(
        &serde_json::to_string(&parts.identities.identities().await.unwrap())
            .expect("identities are JSON"),
    );
    seen.push_str(&drained(&mut events));
    let logs = logged();
    assert!(
        logs.contains("vault locked"),
        "the log was captured: {logs}"
    );
    seen.push_str(&logs);

    let mut secrets = vec![
        MASTER.to_owned(),
        WRONG_MASTER.to_owned(),
        NEW_MASTER.to_owned(),
        PASSWORD.to_owned(),
        WRONG_PASSPHRASE.to_owned(),
        passphrase,
    ];
    secrets.extend(key_body(&key));
    secrets.extend(key_body(&generated_key));
    assert!(secrets.len() > 8, "the keys have bodies to look for");
    for secret in &secrets {
        assert!(
            !seen.contains(secret.as_str()),
            "{secret:?} leaked into:\n{seen}"
        );
    }
}
