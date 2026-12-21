//! The round-2 scenario of PLAN.md (I1): unlock → connect → exec → sftp → forward, through
//! nothing but the `Core` that `moorline_core::open_with` builds, the way the window uses it.

mod files;
mod forward;
mod session;

use super::session_is;
use crate::support::servers::{add_host, add_key, testenv};
use crate::support::{MASTER, Rig, secret};
use moorline_api::KError;
use moorline_api::core::Core;
use moorline_api::event::SessionState;
use moorline_api::model::Host;
use moorline_api::ssh::ConnectOptions;
use moorline_api::store::VaultStatus;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{Server, TestEnv};

#[tokio::test]
#[ignore = "needs testenv"]
async fn unlock_connect_exec_sftp_forward() {
    let env = testenv().await;
    let rig = Rig::new();
    let host = first_run(&rig, &env).await;
    let core = unlock(&rig, &host).await;
    let mut probe = EventProbe::new(&core.events);
    let lease = session::connect_checking_the_host_key(&rig, &core, &env, &host, &mut probe).await;
    session::exec(&core, &lease).await;
    files::sftp(&core, &lease, &host, &mut probe).await;
    forward::local_to_nginx(&core, &host, &mut probe).await;
    let asked = rig.interaction.asked().len();
    assert_eq!(
        asked, 1,
        "the transfers' own connections found the saved host key"
    );
    core.sessions.disconnect(lease.id).await.unwrap();
    probe
        .expect("Disconnected", |e| {
            session_is(e, lease.id, |s| {
                matches!(s, SessionState::Disconnected { .. })
            })
        })
        .await;
}

/// The first run: a new vault, remembered on this device, holding the testenv key and target-a.
async fn first_run(rig: &Rig, env: &TestEnv) -> Host {
    let core = rig.open().await;
    assert_eq!(core.vault.status(), VaultStatus::Uninitialized);
    core.vault.initialize(secret(MASTER), true).await.unwrap();
    let key = add_key(&core, env).await;
    let host = add_host(&core, env, Server::TargetA, key).await;
    core.vault.lock().await.unwrap();
    host
}

/// The next run opens the vault with the key remembered on this device. Locked, nothing reaches
/// the server; the master password opens it again.
async fn unlock(rig: &Rig, host: &Host) -> Core {
    let core = rig.open().await;
    assert_eq!(
        core.vault.status(),
        VaultStatus::Unlocked,
        "from the keyring"
    );
    core.vault.lock().await.unwrap();
    let locked = core
        .sessions
        .connect(host.id, ConnectOptions::default())
        .await;
    assert!(matches!(locked, Err(KError::VaultLocked)), "{locked:?}");
    core.vault.unlock(secret(MASTER), true).await.unwrap();
    core
}
