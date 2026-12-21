//! `identity_store`: identities and the secret material behind them (`SecretSource`).
//! Rules: a stored key needs its private key and a password identity its password (`Invalid`
//! otherwise); secrets come back byte for byte; an identity without a secret answers `Ok(None)`,
//! one without a private key `NotFound`; `generate_key` makes an ed25519 key whose public half
//! is listed; a key pair taken from the vault can be stored again as a `StoredKey`; deleted
//! identities take their secrets with them; every call, `add_identity` too, is `VaultLocked`
//! while the vault is locked.

use super::{VaultFixture, expect_locked, ok, unique};
use crate::ssh_keys::ed25519_key_bytes;
use moorline_api::KError;
use moorline_api::ids::IdentityId;
use moorline_api::model::IdentityKind;
use moorline_api::secret::{Secret, SecretBytes};
use moorline_api::store::{IdentityStore, SecretSource};

const SUITE: &str = "identity_store";
const PRIVATE_KEY_HEADER: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
const PASSWORD: &str = "s3cr3t 'pw'";

/// Runs the `identity_store` suite. `store` and `secrets` must be views of the same vault.
pub async fn identity_store(
    store: &dyn IdentityStore,
    secrets: &dyn SecretSource,
    fx: &VaultFixture<'_>,
) {
    let label = unique("conformance-identity");
    let (generated, pair) = generated_key(store, secrets, &label).await;
    let ids = [
        password(store, secrets, &label).await,
        stored_key(store, secrets, &label, pair).await,
        generated,
    ];
    incomplete_material(store, &label).await;
    order(store).await;
    deletes(store, secrets, ids).await;
    locked(store, secrets, fx).await;
}

async fn password(
    store: &dyn IdentityStore,
    secrets: &dyn SecretSource,
    label: &str,
) -> IdentityId {
    let secret = Some(Secret::new(PASSWORD.into()));
    let added = store
        .add_identity(
            format!("{label}-password"),
            IdentityKind::Password,
            None,
            secret,
        )
        .await;
    let id = ok(added, "identity_store: add a password");
    let stored = ok(secrets.secret(id).await, "identity_store: secret");
    let stored = stored.as_ref().map(Secret::expose);
    assert_eq!(stored, Some(PASSWORD), "{SUITE}: the password comes back");
    let key = secrets.private_key(id).await;
    expect_err!(
        key,
        KError::NotFound(_),
        "{SUITE}: private_key of a password"
    );
    id
}

/// A real key pair: an implementation may check what it stores, so the suite never hands it a
/// made-up key.
struct KeyPair {
    public_key: String,
    private_key: Vec<u8>,
}

/// Stores the pair `generate_key` made as a key brought from outside.
async fn stored_key(
    store: &dyn IdentityStore,
    secrets: &dyn SecretSource,
    label: &str,
    pair: KeyPair,
) -> IdentityId {
    let kind = IdentityKind::StoredKey {
        public_key: pair.public_key,
        has_passphrase: false,
    };
    let key = Some(SecretBytes::new(pair.private_key.clone()));
    let added = store
        .add_identity(format!("{label}-key"), kind, key, None)
        .await;
    let id = ok(added, "identity_store: add a stored key");
    let private = ok(secrets.private_key(id).await, "identity_store: private_key");
    assert_eq!(
        private.expose(),
        pair.private_key.as_slice(),
        "{SUITE}: the private key comes back"
    );
    let secret = ok(secrets.secret(id).await, "identity_store: secret");
    assert!(
        secret.is_none(),
        "{SUITE}: a key without a passphrase has no secret"
    );
    id
}

async fn generated_key(
    store: &dyn IdentityStore,
    secrets: &dyn SecretSource,
    label: &str,
) -> (IdentityId, KeyPair) {
    let generated = store.generate_key(format!("{label}-generated")).await;
    let (id, public_key) = ok(generated, "identity_store: generate_key");
    let ed25519 = ed25519_key_bytes(&public_key).is_some();
    assert!(
        ed25519,
        "{SUITE}: generate_key returns an ssh-ed25519 key: {public_key}"
    );
    let listed = ok(store.identities().await, "identity_store: identities");
    let kind = listed.iter().find(|i| i.id == id).map(|i| i.kind.clone());
    let as_stored_key = matches!(
        &kind,
        Some(IdentityKind::StoredKey { public_key: listed, has_passphrase: false }) if *listed == public_key
    );
    assert!(
        as_stored_key,
        "{SUITE}: the generated key is listed as a stored key: {kind:?}"
    );
    let private = ok(secrets.private_key(id).await, "identity_store: private_key");
    let text = String::from_utf8_lossy(private.expose()).into_owned();
    let openssh = text.starts_with(PRIVATE_KEY_HEADER);
    assert!(
        openssh,
        "{SUITE}: a generated key is an OpenSSH private key"
    );
    let pair = KeyPair {
        public_key,
        private_key: private.expose().to_vec(),
    };
    (id, pair)
}

async fn incomplete_material(store: &dyn IdentityStore, label: &str) {
    let no_password = store
        .add_identity(label.to_owned(), IdentityKind::Password, None, None)
        .await;
    expect_err!(
        no_password,
        KError::Invalid(_),
        "{SUITE}: a password identity without the password"
    );
    let keyless = IdentityKind::StoredKey {
        public_key: String::new(),
        has_passphrase: false,
    };
    let no_key = store
        .add_identity(label.to_owned(), keyless, None, None)
        .await;
    expect_err!(
        no_key,
        KError::Invalid(_),
        "{SUITE}: a stored key without the key"
    );
}

async fn order(store: &dyn IdentityStore) {
    let all = ok(store.identities().await, "identity_store: identities");
    let key = |i: &moorline_api::model::Identity| (i.label.to_lowercase(), i.id);
    let sorted = all.windows(2).all(|w| key(&w[0]) <= key(&w[1]));
    assert!(
        sorted,
        "{SUITE}: identities() is sorted by label without case, then id"
    );
}

async fn deletes(store: &dyn IdentityStore, secrets: &dyn SecretSource, ids: [IdentityId; 3]) {
    for id in ids {
        ok(
            store.delete_identity(id).await,
            "identity_store: delete_identity",
        );
        let secret = secrets.secret(id).await;
        expect_err!(
            secret,
            KError::NotFound(_),
            "{SUITE}: secret of a deleted identity"
        );
        let again = store.delete_identity(id).await;
        expect_err!(again, KError::NotFound(_), "{SUITE}: delete_identity twice");
    }
}

async fn locked(store: &dyn IdentityStore, secrets: &dyn SecretSource, fx: &VaultFixture<'_>) {
    fx.lock(SUITE).await;
    let id = IdentityId::new();
    expect_locked(store.identities().await, "identity_store: identities()");
    let password = Some(Secret::new(PASSWORD.into()));
    let added = store
        .add_identity("x".into(), IdentityKind::Password, None, password)
        .await;
    expect_locked(added, "identity_store: add_identity");
    expect_locked(
        store.generate_key("x".into()).await,
        "identity_store: generate_key",
    );
    expect_locked(
        store.delete_identity(id).await,
        "identity_store: delete_identity",
    );
    expect_locked(secrets.secret(id).await, "identity_store: secret");
    expect_locked(secrets.private_key(id).await, "identity_store: private_key");
    fx.unlock(SUITE).await;
}
