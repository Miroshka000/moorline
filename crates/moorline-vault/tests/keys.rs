//! Private keys through `add_identity` and `generate_key`: OpenSSH kept as given, PEM (PKCS#1,
//! PKCS#8, SEC1; plain, PKCS#8-encrypted or under traditional `DEK-Info` encryption) and PPK
//! converted to OpenSSH, certificates checked against their key, every identity kind with only
//! its own material.

mod support;

use moorline_api::KError;
use moorline_api::ids::IdentityId;
use moorline_api::model::IdentityKind;
use moorline_api::secret::SecretBytes;
use moorline_testkit::env::{TestEnv, TestKey};
use russh::keys::ssh_key::PrivateKey;
use std::path::Path;
use support::ppk::ppk_v3;
use support::{TestVault, secret};

const OPENSSH_HEADER: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
/// Passphrase of every encrypted key in `tests/fixtures/keys/`.
const FIXTURE_PASSPHRASE: &str = "p4-fixture-pass";

fn fixture(name: &str) -> String {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keys");
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// `type base64` of a public key line, without the comment.
fn key_part(line: &str) -> String {
    line.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

fn stored_kind() -> IdentityKind {
    IdentityKind::StoredKey {
        public_key: String::new(),
        has_passphrase: false,
    }
}

async fn import(
    tv: &TestVault,
    text: &str,
    passphrase: Option<&str>,
) -> Result<IdentityId, KError> {
    let key = Some(SecretBytes::new(text.as_bytes().to_vec()));
    tv.parts
        .identities
        .add_identity("key".into(), stored_kind(), key, passphrase.map(secret))
        .await
}

async fn kind_of(tv: &TestVault, id: IdentityId) -> IdentityKind {
    let all = tv.parts.identities.identities().await.unwrap();
    all.into_iter().find(|i| i.id == id).unwrap().kind
}

async fn stored_text(tv: &TestVault, id: IdentityId) -> String {
    let key = tv.parts.secrets.private_key(id).await.unwrap();
    String::from_utf8(key.expose().to_vec()).unwrap()
}

fn decoded(text: &str, passphrase: Option<&str>) -> PrivateKey {
    russh::keys::decode_secret_key(text, passphrase).unwrap()
}

/// `id` holds an unencrypted OpenSSH key whose public half is `public_line`, and no secret.
async fn assert_converted(tv: &TestVault, id: IdentityId, public_line: &str) {
    let text = stored_text(tv, id).await;
    assert!(text.starts_with(OPENSSH_HEADER), "{text}");
    let key = PrivateKey::from_openssh(&text).unwrap();
    assert!(!key.is_encrypted());
    assert_eq!(
        key_part(&key.public_key().to_openssh().unwrap()),
        key_part(public_line)
    );
    let IdentityKind::StoredKey {
        public_key,
        has_passphrase,
    } = kind_of(tv, id).await
    else {
        panic!("a stored key");
    };
    assert_eq!(key_part(&public_key), key_part(public_line));
    assert!(!has_passphrase);
    assert!(tv.parts.secrets.secret(id).await.unwrap().is_none());
}

fn assert_invalid(result: Result<IdentityId, KError>, what: &str) {
    assert!(
        matches!(result, Err(KError::Invalid(_))),
        "{what}: {result:?}"
    );
}

#[tokio::test]
async fn openssh_keys_are_kept_byte_for_byte() {
    let (tv, env) = (TestVault::unlocked().await, TestEnv::from_env());
    for key in [TestKey::Ed25519, TestKey::Rsa] {
        let text = env.private_key(key).unwrap();
        let id = import(&tv, &text, None).await.unwrap();
        assert_eq!(stored_text(&tv, id).await, text);
        let expected = IdentityKind::StoredKey {
            public_key: env.public_key(key).unwrap().trim().to_owned(),
            has_passphrase: false,
        };
        assert_eq!(kind_of(&tv, id).await, expected, "{key:?}");
    }
}

#[tokio::test]
async fn an_encrypted_openssh_key_stays_encrypted_with_its_passphrase() {
    let (tv, env) = (TestVault::unlocked().await, TestEnv::from_env());
    let text = env.private_key(TestKey::Ed25519Passphrase).unwrap();
    let passphrase = env.passphrase().unwrap();
    let with = import(&tv, &text, Some(&passphrase)).await.unwrap();
    assert_eq!(stored_text(&tv, with).await, text);
    let kept = tv.parts.secrets.secret(with).await.unwrap().unwrap();
    assert_eq!(kept.expose(), passphrase);
    let IdentityKind::StoredKey { has_passphrase, .. } = kind_of(&tv, with).await else {
        panic!("a stored key");
    };
    assert!(has_passphrase);

    let without = import(&tv, &text, None).await.unwrap();
    assert!(tv.parts.secrets.secret(without).await.unwrap().is_none());
    assert_invalid(
        import(&tv, &text, Some("wrong")).await,
        "a wrong passphrase",
    );
}

/// The message of an `Invalid` result.
fn invalid_message(result: Result<IdentityId, KError>, what: &str) -> String {
    match result {
        Err(KError::Invalid(message)) => message,
        other => panic!("{what}: expected Invalid, got {other:?}"),
    }
}

#[tokio::test]
async fn pem_keys_become_openssh() {
    let tv = TestVault::unlocked().await;
    for name in ["rsa_pkcs1.pem", "ecdsa_sec1.pem"] {
        let id = import(&tv, &fixture(name), None).await.unwrap();
        assert_converted(&tv, id, &fixture(&format!("{name}.pub"))).await;
    }
}

/// Traditional `DEK-Info` encryption from `ssh-keygen -m PEM` (AES-128-CBC) and `openssl ec`/
/// `openssl rsa -traditional` (the rest), each with the public key of its plain fixture.
#[tokio::test]
async fn encrypted_traditional_pem_keys_become_openssh() {
    let tv = TestVault::unlocked().await;
    for (name, cipher, public) in [
        (
            "rsa_pkcs1_aes128.pem",
            "AES-128-CBC",
            "rsa_pkcs1_aes128.pem.pub",
        ),
        ("rsa_pkcs1_des3.pem", "DES-EDE3-CBC", "rsa_pkcs1.pem.pub"),
        ("ecdsa_sec1_aes128.pem", "AES-128-CBC", "ecdsa_sec1.pem.pub"),
        ("ecdsa_sec1_aes192.pem", "AES-192-CBC", "ecdsa_sec1.pem.pub"),
        ("ecdsa_sec1_aes256.pem", "AES-256-CBC", "ecdsa_sec1.pem.pub"),
        ("ecdsa_sec1_des3.pem", "DES-EDE3-CBC", "ecdsa_sec1.pem.pub"),
        ("ecdsa_sec1_des.pem", "DES-CBC", "ecdsa_sec1.pem.pub"),
    ] {
        let encrypted = fixture(name);
        assert!(
            encrypted.contains(&format!("DEK-Info: {cipher},")),
            "{name}"
        );
        let missing = invalid_message(import(&tv, &encrypted, None).await, name);
        assert!(
            missing.contains("passphrase is needed"),
            "{name}: {missing}"
        );
        let wrong = invalid_message(import(&tv, &encrypted, Some("wrong")).await, name);
        assert!(wrong.contains("does not open"), "{name}: {wrong}");
        let id = import(&tv, &encrypted, Some(FIXTURE_PASSPHRASE))
            .await
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_converted(&tv, id, &fixture(public)).await;
    }
}

#[tokio::test]
async fn a_key_that_decrypts_to_an_unsupported_type_says_so() {
    let tv = TestVault::unlocked().await;
    let dsa = fixture("dsa_aes128.pem");
    let message = invalid_message(
        import(&tv, &dsa, Some(FIXTURE_PASSPHRASE)).await,
        "an encrypted DSA key",
    );
    assert!(message.contains("DSA PRIVATE KEY"), "{message}");
    assert!(!message.contains("does not open"), "{message}");
}

#[tokio::test]
async fn pkcs8_keys_become_openssh() {
    let (tv, env) = (TestVault::unlocked().await, TestEnv::from_env());
    for key in [TestKey::Ed25519, TestKey::Rsa] {
        let original = decoded(&env.private_key(key).unwrap(), None);
        let public = env.public_key(key).unwrap();
        let mut plain = Vec::new();
        russh::keys::encode_pkcs8_pem(&original, &mut plain).unwrap();
        let plain = String::from_utf8(plain).unwrap();
        let id = import(&tv, &plain, Some("not needed")).await.unwrap();
        assert_converted(&tv, id, &public).await;

        let mut sealed = Vec::new();
        russh::keys::encode_pkcs8_pem_encrypted(&original, b"p4-pkcs8", 1000, &mut sealed).unwrap();
        let sealed = String::from_utf8(sealed).unwrap();
        assert_invalid(import(&tv, &sealed, None).await, "no passphrase");
        let id = import(&tv, &sealed, Some("p4-pkcs8")).await.unwrap();
        assert_converted(&tv, id, &public).await;
    }
}

#[tokio::test]
async fn ppk_keys_become_openssh() {
    let (tv, env) = (TestVault::unlocked().await, TestEnv::from_env());
    for key in [TestKey::Ed25519, TestKey::Rsa] {
        let original = decoded(&env.private_key(key).unwrap(), None);
        let public = env.public_key(key).unwrap();
        let plain = ppk_v3(&original, "p4-ppk", None);
        let id = import(&tv, &plain, None).await.unwrap();
        assert_converted(&tv, id, &public).await;

        let sealed = ppk_v3(&original, "p4-ppk", Some("p4-ppk-pass"));
        assert_invalid(import(&tv, &sealed, None).await, "no passphrase");
        assert_invalid(
            import(&tv, &sealed, Some("wrong")).await,
            "a wrong passphrase",
        );
        let id = import(&tv, &sealed, Some("p4-ppk-pass")).await.unwrap();
        assert_converted(&tv, id, &public).await;
    }
}

fn certificate(public_key: &str, certificate: &str) -> IdentityKind {
    IdentityKind::Certificate {
        public_key: public_key.to_owned(),
        certificate: certificate.to_owned(),
    }
}

/// Adds a certificate identity of `certificate_text` for the testenv key `key`.
async fn add_certificate(
    tv: &TestVault,
    env: &TestEnv,
    certificate_text: &str,
    key: TestKey,
) -> Result<IdentityId, KError> {
    let private_key = SecretBytes::new(env.private_key(key).unwrap().into_bytes());
    let kind = certificate("", certificate_text);
    let identities = &tv.parts.identities;
    identities
        .add_identity("cert".into(), kind, Some(private_key), None)
        .await
}

#[tokio::test]
async fn a_certificate_is_kept_with_its_key() {
    let (tv, env) = (TestVault::unlocked().await, TestEnv::from_env());
    let cert = env.certificate().unwrap();
    let id = add_certificate(&tv, &env, &cert, TestKey::Certificate)
        .await
        .unwrap();
    let public_key = env.public_key(TestKey::Certificate).unwrap();
    let expected = certificate(public_key.trim(), cert.trim());
    assert_eq!(kind_of(&tv, id).await, expected);
    let stored = stored_text(&tv, id).await;
    assert_eq!(stored, env.private_key(TestKey::Certificate).unwrap());
}

#[tokio::test]
async fn a_certificate_of_another_key_or_a_broken_one_is_refused() {
    let (tv, env) = (TestVault::unlocked().await, TestEnv::from_env());
    let cert = env.certificate().unwrap();
    let other_key = add_certificate(&tv, &env, &cert, TestKey::Ed25519).await;
    assert_invalid(other_key, "a certificate of another key");
    let broken = "ssh-ed25519-cert-v01@openssh.com AAAA";
    let garbage = add_certificate(&tv, &env, broken, TestKey::Certificate).await;
    assert_invalid(garbage, "a broken certificate");
}

#[tokio::test]
async fn a_kind_refuses_material_it_does_not_take() {
    let tv = TestVault::unlocked().await;
    let key = || Some(SecretBytes::new(b"key".to_vec()));
    let agent = IdentityKind::Agent { fingerprint: None };
    let key_file = IdentityKind::KeyFile {
        path: "/home/u/.ssh/id_work".into(),
        has_passphrase: true,
    };
    for (kind, private_key, secret_value) in [
        (IdentityKind::Password, key(), Some("pw")),
        (IdentityKind::Password, None, None),
        (agent.clone(), None, Some("pw")),
        (agent, key(), None),
        (key_file, key(), None),
    ] {
        let secret_value = secret_value.map(secret);
        let identities = &tv.parts.identities;
        let added = identities
            .add_identity("x".into(), kind.clone(), private_key, secret_value)
            .await;
        assert_invalid(added, &format!("{kind:?}"));
    }
}

#[tokio::test]
async fn key_file_and_agent_identities_keep_only_their_secret() {
    let tv = TestVault::unlocked().await;
    let (identities, secrets) = (&tv.parts.identities, &tv.parts.secrets);
    let key_file = IdentityKind::KeyFile {
        path: "/home/u/.ssh/id_work".into(),
        has_passphrase: true,
    };
    let file = identities
        .add_identity("file".into(), key_file, None, Some(secret("file pass")))
        .await
        .unwrap();
    let kept = secrets.secret(file).await.unwrap().unwrap();
    assert_eq!(kept.expose(), "file pass");
    let missing = secrets.private_key(file).await;
    assert!(matches!(missing, Err(KError::NotFound(_))));
    let agent = IdentityKind::Agent { fingerprint: None };
    let agent = identities
        .add_identity("agent".into(), agent, None, None)
        .await
        .unwrap();
    assert!(secrets.secret(agent).await.unwrap().is_none());
}

#[tokio::test]
async fn generated_keys_are_ed25519_with_the_label_as_comment() {
    let tv = TestVault::unlocked().await;
    let (id, public) = tv
        .parts
        .identities
        .generate_key("deploy@laptop".into())
        .await
        .unwrap();
    assert!(public.starts_with("ssh-ed25519 "), "{public}");
    assert!(public.ends_with(" deploy@laptop"), "{public}");
    let text = stored_text(&tv, id).await;
    let key = decoded(&text, None);
    assert_eq!(key.public_key().to_openssh().unwrap(), public);
    let (_, other) = tv
        .parts
        .identities
        .generate_key("deploy@laptop".into())
        .await
        .unwrap();
    assert_ne!(key_part(&public), key_part(&other));
}
