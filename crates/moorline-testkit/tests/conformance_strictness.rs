//! The conformance suites reject implementations that break their rules, and accept strict but
//! correct ones: each test wraps a fake with one twist.

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::ids::{IdentityId, SessionId, TransferId};
use moorline_api::model::{Identity, IdentityKind};
use moorline_api::secret::{Secret, SecretBytes};
use moorline_api::sftp::{TransferEngine, TransferProgress, TransferSpec};
use moorline_api::ssh::{ConnectOptions, SessionLease};
use moorline_api::store::{IdentityStore, SecretSource, Vault, VaultStatus};
use moorline_api::{KError, KResult};
use moorline_testkit::conformance::{self, RemoteSide, TransferFixture, VaultFixture};
use moorline_testkit::fixtures::ids::{WEB_1, WEB_2};
use moorline_testkit::ssh_keys::ed25519_key_bytes;
use moorline_testkit::{FAKE_MASTER_PASSWORD, FakeCore, FakeIdentityStore, FakeTransferEngine};
use std::sync::Arc;

/// How the wrapped identity store bends the rules.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IdentityTwist {
    /// Rejects stored keys that are not a real ed25519 pair, as a real vault may.
    ChecksKeys,
    /// Pretends to add identities while the vault is locked.
    AddsWhileLocked,
}

struct TwistedIdentities {
    inner: Arc<FakeIdentityStore>,
    vault: Arc<dyn Vault>,
    twist: IdentityTwist,
}

/// An OpenSSH private key file whose body decodes to the `openssh-key-v1` format.
fn looks_like_openssh_key(key: &[u8]) -> bool {
    let text = String::from_utf8_lossy(key);
    let body: String = text
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    STANDARD
        .decode(body)
        .is_ok_and(|bytes| bytes.starts_with(b"openssh-key-v1\0"))
}

#[async_trait]
impl IdentityStore for TwistedIdentities {
    async fn identities(&self) -> KResult<Vec<Identity>> {
        self.inner.identities().await
    }

    async fn add_identity(
        &self,
        label: String,
        kind: IdentityKind,
        private_key: Option<SecretBytes>,
        secret: Option<Secret>,
    ) -> KResult<IdentityId> {
        let locked = self.vault.status() != VaultStatus::Unlocked;
        if self.twist == IdentityTwist::AddsWhileLocked && locked {
            return Ok(IdentityId::new());
        }
        if let (IdentityKind::StoredKey { public_key, .. }, Some(key)) = (&kind, &private_key) {
            let real =
                ed25519_key_bytes(public_key).is_some() && looks_like_openssh_key(key.expose());
            if self.twist == IdentityTwist::ChecksKeys && !real {
                return Err(KError::Invalid("not an ed25519 key pair".into()));
            }
        }
        self.inner
            .add_identity(label, kind, private_key, secret)
            .await
    }

    async fn delete_identity(&self, id: IdentityId) -> KResult<()> {
        self.inner.delete_identity(id).await
    }

    async fn generate_key(&self, label: String) -> KResult<(IdentityId, String)> {
        self.inner.generate_key(label).await
    }
}

async fn identity_suite(twist: IdentityTwist) {
    let core = FakeCore::builder().build();
    let store = TwistedIdentities {
        inner: Arc::clone(&core.identities),
        vault: core.vault.clone(),
        twist,
    };
    let fixture = VaultFixture {
        vault: &*core.vault,
        master: FAKE_MASTER_PASSWORD,
    };
    let secrets: &dyn SecretSource = &*core.identities;
    conformance::identity_store(&store, secrets, &fixture).await;
}

#[tokio::test]
async fn identity_store_accepts_a_store_that_checks_keys() {
    identity_suite(IdentityTwist::ChecksKeys).await;
}

#[tokio::test]
#[should_panic(expected = "add_identity while locked")]
async fn identity_store_rejects_adding_while_locked() {
    identity_suite(IdentityTwist::AddsWhileLocked).await;
}

/// A transfer engine whose `pause` answers `Ok` and does nothing.
struct IgnoresPause(Arc<FakeTransferEngine>);

#[async_trait]
impl TransferEngine for IgnoresPause {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId> {
        self.0.start(spec).await
    }

    async fn pause(&self, id: TransferId) -> KResult<()> {
        self.0
            .status(id)
            .map(drop)
            .ok_or(KError::NotFound("transfer".into()))
    }

    async fn resume(&self, id: TransferId) -> KResult<()> {
        self.0.resume(id).await
    }

    async fn cancel(&self, id: TransferId) -> KResult<()> {
        self.0.cancel(id).await
    }

    fn status(&self, id: TransferId) -> Option<TransferProgress> {
        self.0.status(id)
    }

    fn list(&self) -> Vec<TransferProgress> {
        self.0.list()
    }
}

async fn session(core: &FakeCore, host: moorline_api::ids::HostId) -> SessionLease {
    let opts = ConnectOptions {
        reuse: true,
        timeout: None,
        initiator: None,
    };
    core.core.sessions.connect(host, opts).await.unwrap()
}

#[tokio::test]
#[should_panic(expected = "ended before it")]
async fn transfer_engine_rejects_a_pause_that_does_nothing() {
    let core = FakeCore::builder().build();
    let (a, b) = (session(&core, WEB_1).await, session(&core, WEB_2).await);
    let ids: [SessionId; 2] = [a.id, b.id];
    let fs_a = core.core.fs.fs(ids[0]).await.unwrap();
    let fs_b = core.core.fs.fs(ids[1]).await.unwrap();
    let local = tempfile::tempdir().unwrap();
    let engine = IgnoresPause(Arc::clone(&core.transfers));
    let fixture = TransferFixture {
        engine: &engine,
        events: &core.core.events,
        a: RemoteSide {
            host: WEB_1,
            fs: &*fs_a,
            dir: "/tmp",
        },
        b: RemoteSide {
            host: WEB_2,
            fs: &*fs_b,
            dir: "/tmp",
        },
        local_dir: local.path(),
    };
    conformance::transfer_engine(&fixture).await;
}

/// Allows everything at once: it ignores the person and never waits.
struct AllowsEverything;

#[async_trait]
impl moorline_api::agent::Approver for AllowsEverything {
    async fn request(
        &self,
        _req: moorline_api::agent::ApprovalRequest,
    ) -> moorline_api::agent::ApprovalDecision {
        moorline_api::agent::ApprovalDecision::AllowOnce
    }

    fn withdraw(
        &self,
        _id: moorline_api::ids::ApprovalId,
        _o: moorline_api::agent::ApprovalOutcome,
    ) {
    }
}

impl conformance::ApprovalHuman for AllowsEverything {
    fn answer_next(&self, _decision: moorline_api::agent::ApprovalDecision) {}
    fn ignore_next(&self) {}
}

#[tokio::test]
#[should_panic(expected = "approver: ")]
async fn approver_rejects_one_that_answers_by_itself() {
    conformance::approver(&AllowsEverything, Some(&AllowsEverything)).await;
}

#[tokio::test]
#[should_panic(expected = "unanswered host keys are rejected")]
async fn interaction_rejects_trusting_with_nobody_there() {
    let trusting = moorline_testkit::AutoInteraction::trusting("pw");
    conformance::interaction(&trusting, None).await;
}
