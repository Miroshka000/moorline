//! A host's address and user reach the local shell of a `ProxyCommand` only as data
//! (docs/security/findings.md, I5-04): `%h` and `%r` must not let shell syntax in a saved or
//! imported host run on this machine. OpenSSH 9.6 refuses such names for the same reason
//! (CVE-2023-51385). No testenv needed: the command runs before any server is reached.

use moorline_api::KError;
use moorline_api::model::ProxySpec;
use moorline_api::ssh::{ConnectOptions, SessionManager};
use moorline_api::store::HostStore;
use moorline_ssh::{SshDeps, SshOptions, SshSessionManager, SystemAgent};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::{Fixtures, new_host};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the connect may take and the marker may take to appear.
const STEP: Duration = Duration::from_secs(10);

/// An address that, pasted into the shell line, also creates `marker`.
#[cfg(unix)]
fn injected_address(marker: &Path) -> String {
    format!("127.0.0.1$(touch '{}')", marker.display())
}

#[cfg(windows)]
fn injected_address(marker: &Path) -> String {
    format!("127.0.0.1&echo i5>\"{}\"", marker.display())
}

fn manager(fake: &FakeCore) -> SshSessionManager {
    SshSessionManager::new(SshDeps {
        hosts: fake.hosts.clone(),
        identities: fake.identities.clone(),
        secrets: fake.identities.clone(),
        known_hosts: fake.known_hosts.clone(),
        interaction: Arc::clone(&fake.interaction),
        events: fake.core.events.clone(),
        options: SshOptions {
            system_agent: SystemAgent::Off,
            default_keys_dir: None,
            ..SshOptions::default()
        },
    })
}

#[tokio::test]
async fn a_host_address_never_runs_in_the_proxy_command_shell() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let marker = dir.path().join("i5-proxy-command-ran");
    let fake = FakeCore::builder().fixtures(Fixtures::empty()).build();
    let mut host = new_host("i5-proxy", &injected_address(&marker));
    host.proxy = Some(ProxySpec::Command {
        command: "echo %h".to_owned(),
    });
    fake.hosts.upsert_host(host.clone()).await.expect("saved");
    let ssh = manager(&fake);
    let opts = ConnectOptions {
        reuse: false,
        timeout: Some(STEP),
        initiator: None,
    };
    let connected = tokio::time::timeout(STEP, ssh.connect(host.id, opts)).await;
    assert!(
        matches!(connected, Ok(Err(KError::Invalid(_)))),
        "the address is refused before anything runs"
    );
    let ran = wait_for(&marker).await;
    assert!(
        !ran,
        "I5-04: the address ran as a command on this machine ({})",
        host.address
    );
}

/// Whether `marker` shows up within [`STEP`] (the shell may still be finishing).
async fn wait_for(marker: &Path) -> bool {
    let started = Instant::now();
    while started.elapsed() < STEP {
        if marker.exists() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}
