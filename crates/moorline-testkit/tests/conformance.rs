//! The fakes pass every conformance suite: the suites are consistent, and the fakes behave like
//! the real implementations will.

use moorline_api::ssh::{ConnectOptions, SessionLease, SessionManager};
use moorline_testkit::conformance::{
    self, ForwardFixture, RemoteSide, SessionFixture, TransferFixture, VaultFixture,
};
use moorline_testkit::fixtures::ids::{WEB_1, WEB_2};
use moorline_testkit::{
    AutoInteraction, FAKE_MASTER_PASSWORD, FakeAuditLog, FakeCore, ScriptedApprover,
};

fn vault(core: &FakeCore) -> VaultFixture<'_> {
    VaultFixture {
        vault: &*core.vault,
        master: FAKE_MASTER_PASSWORD,
    }
}

async fn session(core: &FakeCore, host: moorline_api::ids::HostId) -> SessionLease {
    core.sessions
        .connect(
            host,
            ConnectOptions {
                reuse: true,
                ..ConnectOptions::default()
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn fake_vault_conforms() {
    let core = FakeCore::builder().build();
    conformance::vault(&vault(&core), &core.core.events).await;
}

#[tokio::test]
async fn fake_host_store_conforms() {
    let core = FakeCore::builder().build();
    conformance::host_store(&*core.hosts, &vault(&core), &core.core.events).await;
}

#[tokio::test]
async fn fake_identity_store_conforms() {
    let core = FakeCore::builder().build();
    conformance::identity_store(&*core.identities, &*core.identities, &vault(&core)).await;
}

#[tokio::test]
async fn fake_known_hosts_conform() {
    let core = FakeCore::builder().build();
    conformance::known_hosts(&*core.known_hosts, &vault(&core)).await;
}

#[tokio::test]
async fn fake_audit_log_conforms() {
    let core = FakeCore::builder().build();
    // The suite wants an empty log; the core's log holds demo records.
    let log = FakeAuditLog::new(core.vault.gate().clone(), core.core.events.clone());
    conformance::audit_log(&log, &vault(&core), &core.core.events, Some(&log)).await;
}

#[tokio::test]
async fn fake_remote_fs_conforms() {
    let core = FakeCore::builder().build();
    let lease = session(&core, WEB_1).await;
    let fs = core.core.fs.fs(lease.id).await.unwrap();
    conformance::remote_fs(&*fs, "/tmp").await;
}

#[tokio::test]
async fn fake_transfer_engine_conforms() {
    let core = FakeCore::builder().build();
    let (a, b) = (session(&core, WEB_1).await, session(&core, WEB_2).await);
    let (fs_a, fs_b) = (
        core.core.fs.fs(a.id).await.unwrap(),
        core.core.fs.fs(b.id).await.unwrap(),
    );
    let local = tempfile::tempdir().unwrap();
    let fixture = TransferFixture {
        engine: &*core.transfers,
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

#[tokio::test]
async fn fake_forward_manager_conforms() {
    let core = FakeCore::builder().build();
    let fixture = ForwardFixture {
        manager: &*core.forwards,
        events: &core.core.events,
        host: WEB_1,
    };
    conformance::forward_manager(&fixture).await;
}

#[tokio::test]
async fn fake_session_manager_conforms() {
    let core = FakeCore::builder().build();
    let fixture = SessionFixture {
        manager: &*core.sessions,
        events: &core.core.events,
        host: WEB_1,
    };
    conformance::session_manager(&fixture).await;
}

#[tokio::test]
async fn scripted_approver_conforms() {
    let approver = ScriptedApprover::denying();
    conformance::approver(&approver, Some(&approver)).await;
    conformance::approver(&ScriptedApprover::denying(), None).await;
}

#[tokio::test]
async fn auto_interaction_conforms() {
    let auto = AutoInteraction::refusing();
    conformance::interaction(&auto, Some(&auto)).await;
    conformance::interaction(&AutoInteraction::refusing(), None).await;
}
