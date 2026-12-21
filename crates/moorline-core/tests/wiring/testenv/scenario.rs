//! The round-2 scenario of PLAN.md (I1): unlock → connect → exec → sftp → forward, through
//! nothing but the `Core` that `moorline_core::open_with` builds, the way the window uses it.

use super::{path_text, session_is};
use crate::support::forwards::{bound_port, local};
use crate::support::net::http_get;
use crate::support::servers::{add_host, add_key, connect, request, run, testenv, wait_done};
use crate::support::{MASTER, Rig, secret, unique};
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::core::Core;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::forward::ForwardState;
use moorline_api::ids::TransferId;
use moorline_api::model::Host;
use moorline_api::sftp::{ConflictPolicy, Endpoint, TransferSpec, TransferState};
use moorline_api::shell::{EnvName, quote_posix};
use moorline_api::ssh::{ConnectOptions, SessionLease};
use moorline_api::store::VaultStatus;
use moorline_testkit::Asked;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT, Server, TestEnv};
use sha2::{Digest, Sha256};
use std::path::Path;

/// Bytes sent up and back: many pipelined requests, below the size that is split into segments.
const PAYLOAD_BYTES: usize = 3 * 1024 * 1024;

#[tokio::test]
#[ignore = "needs testenv"]
async fn unlock_connect_exec_sftp_forward() {
    let env = testenv().await;
    let rig = Rig::new();
    let host = first_run(&rig, &env).await;
    let core = unlock(&rig, &host).await;
    let mut probe = EventProbe::new(&core.events);
    let lease = connect_checking_the_host_key(&rig, &core, &env, &host, &mut probe).await;
    exec(&core, &lease).await;
    sftp(&core, &lease, &host, &mut probe).await;
    forward(&core, &host, &mut probe).await;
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

/// The first connection asks about target-a's real host key once and saves it in the vault; the
/// stored key logs in without a prompt.
async fn connect_checking_the_host_key(
    rig: &Rig,
    core: &Core,
    env: &TestEnv,
    host: &Host,
    probe: &mut EventProbe,
) -> SessionLease {
    let lease = connect(core, host.id).await;
    probe
        .expect("Connected", |e| {
            session_is(e, lease.id, |s| *s == SessionState::Connected)
        })
        .await;
    let asked = rig.interaction.asked();
    let [Asked::HostKey(question)] = asked.as_slice() else {
        panic!("one host key question and no prompt: {asked:?}");
    };
    let fingerprint = env.host_key_fingerprint(Server::TargetA).unwrap();
    assert_eq!(question.fingerprint, fingerprint);
    assert_eq!(question.changed_from, None);
    let endpoint = format!("{}:{}", host.address, host.port);
    let known = core.known_hosts.lookup(Some(host.id), &endpoint).await;
    assert!(
        known.unwrap().iter().any(|k| k.fingerprint == fingerprint),
        "the key is saved in the vault"
    );
    let info = core
        .sessions
        .sessions()
        .into_iter()
        .find(|s| s.id == lease.id);
    let info = info.expect("the session is listed");
    assert_eq!((info.host, info.state), (host.id, SessionState::Connected));
    lease
}

/// stdout, stderr and the exit code; a value with quotes and `$` reaches the command unchanged.
async fn exec(core: &Core, lease: &SessionLease) {
    let word = "it's \"quoted\" $HOME";
    let command = "printf '%s|%s' \"$(id -un)\" \"$I1_WORD\"; echo oops >&2; exit 3";
    let mut req = request(command);
    req.env
        .insert(EnvName::new("I1_WORD").unwrap(), word.into());
    let output = core.sessions.exec(lease.id, req).await.unwrap();
    assert_eq!(output.stdout, format!("tester|{word}"));
    assert_eq!(output.stderr, "oops\n");
    assert_eq!(output.exit_code, Some(3));
}

/// SFTP on the shared session, then the transfer engine on connections of its own.
async fn sftp(core: &Core, lease: &SessionLease, host: &Host, probe: &mut EventProbe) {
    let fs = core.fs.fs(lease.id).await.unwrap();
    let dir = format!("/tmp/{}", unique("scenario"));
    fs.mkdir(&dir, false).await.unwrap();
    let note = format!("{dir}/note.txt");
    let text = Bytes::from_static(b"written by i1");
    fs.write_file(&note, text.clone(), Some(0o600), None)
        .await
        .unwrap();
    assert_eq!(fs.read_range(&note, 0, 1024).await.unwrap(), text);
    let mode = fs.stat(&note).await.unwrap().mode;
    assert_eq!(mode.map(|m| m & 0o777), Some(0o600));
    let local = tempfile::tempdir().unwrap();
    round_trip(core, lease, host, &dir, local.path(), probe).await;
    fs.remove(&dir, true).await.unwrap();
    let gone = fs.stat(&dir).await;
    assert!(matches!(gone, Err(KError::NotFound(_))), "{gone:?}");
}

/// A file goes up with `verify`, matches on the server and comes back unchanged.
async fn round_trip(
    core: &Core,
    lease: &SessionLease,
    host: &Host,
    dir: &str,
    local: &Path,
    probe: &mut EventProbe,
) {
    let payload: Vec<u8> = (0..PAYLOAD_BYTES).map(|i| (i % 251) as u8).collect();
    let digest = hex::encode(Sha256::digest(&payload));
    let source = local.join("up.bin");
    std::fs::write(&source, &payload).unwrap();
    let remote = Endpoint::Remote {
        host: host.id,
        path: format!("{dir}/up.bin"),
    };
    let up = start(
        core,
        Endpoint::Local {
            path: path_text(&source),
        },
        remote.clone(),
    )
    .await;
    let done = wait_done(core, up).await;
    assert_eq!(
        (done.files_done, done.bytes_done),
        (1, PAYLOAD_BYTES as u64)
    );
    probe
        .expect(
            "Transfer done",
            |e| matches!(e, CoreEvent::Transfer(p) if p.id == up && p.state == TransferState::Done),
        )
        .await;
    let sum = format!(
        "sha256sum {}",
        quote_posix(&format!("{dir}/up.bin")).unwrap()
    );
    assert!(run(core, lease, &sum).await.stdout.starts_with(&digest));

    let back = local.join("down.bin");
    let down = start(
        core,
        remote,
        Endpoint::Local {
            path: path_text(&back),
        },
    )
    .await;
    wait_done(core, down).await;
    assert_eq!(
        hex::encode(Sha256::digest(std::fs::read(&back).unwrap())),
        digest
    );
}

async fn start(core: &Core, source: Endpoint, destination: Endpoint) -> TransferId {
    let spec = TransferSpec {
        source,
        destination,
        recursive: false,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: true,
    };
    core.transfers.start(spec).await.unwrap()
}

/// `-L` to nginx inside the testenv network: the page comes through, the counters move, and
/// closing the forward frees the port.
async fn forward(core: &Core, host: &Host, probe: &mut EventProbe) {
    let spec = local(host.id, NGINX_HOST, NGINX_PORT);
    let id = core.forwards.open(spec).await.unwrap();
    let port = bound_port(core, id);
    probe
        .expect("Listening", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Listening { .. } } if *forward == id)
        })
        .await;
    let page = http_get(port).await;
    assert!(page.contains(NGINX_MARKER), "{page}");
    let info = core.forwards.list().into_iter().find(|f| f.id == id);
    let info = info.expect("listed");
    assert!(info.bytes_in > 0 && info.bytes_out > 0, "{info:?}");

    core.forwards.close(id).await.unwrap();
    probe
        .expect("Stopped", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Stopped } if *forward == id)
        })
        .await;
    assert!(core.forwards.list().is_empty());
    let refused = tokio::net::TcpStream::connect(("127.0.0.1", port)).await;
    assert!(refused.is_err(), "nothing listens after close");
}
