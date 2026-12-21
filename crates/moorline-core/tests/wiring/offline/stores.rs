//! The vault behind the `Core` passes the conformance suites of its traits (moorline-testkit), so
//! the views in the `Core` are the real, shared vault. The tamper checks of `audit_log` need the
//! raw file; moorline-vault runs them.

use crate::support::{MASTER, Rig};
use moorline_api::core::Core;
use moorline_testkit::conformance::{self, VaultFixture};

fn fixture(core: &Core) -> VaultFixture<'_> {
    VaultFixture {
        vault: &*core.vault,
        master: MASTER,
    }
}

#[tokio::test]
async fn the_vault_conforms() {
    let (_rig, core) = Rig::unlocked().await;
    conformance::vault(&fixture(&core), &core.events).await;
}

#[tokio::test]
async fn the_host_store_conforms() {
    let (_rig, core) = Rig::unlocked().await;
    conformance::host_store(&*core.hosts, &fixture(&core), &core.events).await;
}

#[tokio::test]
async fn the_known_hosts_conform() {
    let (_rig, core) = Rig::unlocked().await;
    conformance::known_hosts(&*core.known_hosts, &fixture(&core)).await;
}

#[tokio::test]
async fn the_audit_log_conforms() {
    let (_rig, core) = Rig::unlocked().await;
    conformance::audit_log(&*core.audit, &fixture(&core), &core.events, None).await;
}
