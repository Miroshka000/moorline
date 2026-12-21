//! The testenv's key and servers, saved through the core the way the user would.

use super::STEP;
use chrono::Utc;
use moorline_api::core::Core;
use moorline_api::ids::{HostId, IdentityId, TransferId};
use moorline_api::model::{Host, IdentityKind, KnownHost};
use moorline_api::secret::SecretBytes;
use moorline_api::sftp::{TransferProgress, TransferState};
use moorline_api::ssh::{ConnectOptions, ExecOutput, ExecRequest, SessionLease};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::collections::BTreeMap;
use tokio::time::{Duration, Instant};

/// How long a transfer of a few MiB may take on a busy machine.
const TRANSFER_TIME: Duration = Duration::from_secs(120);

/// The testenv, once every server answers.
pub async fn testenv() -> TestEnv {
    let env = TestEnv::from_env();
    env.wait_ready(STEP).await.expect("the testenv answers");
    env
}

/// A vault identity holding the testenv's ed25519 key.
pub async fn add_key(core: &Core, env: &TestEnv) -> IdentityId {
    let key = TestKey::Ed25519;
    let kind = IdentityKind::StoredKey {
        public_key: env.public_key(key).expect("public key"),
        has_passphrase: false,
    };
    let private = SecretBytes::new(env.private_key(key).expect("private key").into_bytes());
    core.identities
        .add_identity("i1 testenv key".into(), kind, Some(private), None)
        .await
        .expect("save the key")
}

/// `server` saved as a host that logs in as `tester` with `key` (agent mode `Ask`).
pub async fn add_host(core: &Core, env: &TestEnv, server: Server, key: IdentityId) -> Host {
    let mut host = env.host(server, USER);
    host.identity = Some(key);
    core.hosts
        .upsert_host(host.clone())
        .await
        .expect("save the host");
    host
}

/// `server` saved behind `jump`, reached by its name inside the testenv network.
pub async fn add_host_behind(
    core: &Core,
    env: &TestEnv,
    server: Server,
    key: IdentityId,
    jump: HostId,
) -> Host {
    let mut host = env.host_behind(server, USER, jump);
    host.identity = Some(key);
    core.hosts
        .upsert_host(host.clone())
        .await
        .expect("save the host");
    host
}

/// `server`'s host key, trusted for `host` as if the user had confirmed it in the window.
pub async fn trust(core: &Core, env: &TestEnv, host: &Host, server: Server) {
    let entry = KnownHost {
        host: Some(host.id),
        endpoint: format!("{}:{}", host.address, host.port),
        key_type: "ssh-ed25519".into(),
        fingerprint: env.host_key_fingerprint(server).expect("fingerprint"),
        public_key: env.host_key(server).expect("host key"),
        first_seen: Utc::now(),
    };
    core.known_hosts.save(entry).await.expect("trust the key");
}

/// A session to `host`, shared like the window's.
pub async fn connect(core: &Core, host: HostId) -> SessionLease {
    let opts = ConnectOptions {
        reuse: true,
        timeout: Some(STEP),
        initiator: None,
    };
    core.sessions.connect(host, opts).await.expect("connect")
}

pub fn request(command: &str) -> ExecRequest {
    ExecRequest {
        command: command.to_owned(),
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        timeout_secs: Some(STEP.as_secs()),
        pty: false,
        max_output_bytes: None,
    }
}

/// Runs `command` on the session and expects exit code 0.
pub async fn run(core: &Core, lease: &SessionLease, command: &str) -> ExecOutput {
    let output = core
        .sessions
        .exec(lease.id, request(command))
        .await
        .expect("exec");
    assert_eq!(output.exit_code, Some(0), "{command}: {output:?}");
    output
}

/// Waits until transfer `id` is done; panics when it fails or takes too long.
pub async fn wait_done(core: &Core, id: TransferId) -> TransferProgress {
    let deadline = Instant::now() + TRANSFER_TIME;
    loop {
        if let Some(progress) = core.transfers.status(id) {
            match &progress.state {
                TransferState::Done => return progress,
                TransferState::Failed { error } => panic!("transfer {id} failed: {error}"),
                TransferState::Cancelled => panic!("transfer {id} was cancelled"),
                TransferState::Queued | TransferState::Running | TransferState::Paused => {}
            }
        }
        assert!(
            Instant::now() < deadline,
            "transfer {id} did not end in time"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
