//! `fake_core()` as the UI and the agent bridge use it.

use bytes::Bytes;
use moorline_api::KError;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::secret::Secret;
use moorline_api::ssh::{ConnectOptions, PtyRequest, ShellInput};
use moorline_api::store::VaultStatus;
use moorline_api::term::TermSize;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::fixtures::{Fixtures, ids};
use moorline_testkit::{Asked, AutoInteraction, FakeCore, VaultStart, fake_core};
use std::collections::BTreeMap;
use std::sync::Arc;

const SIZE: TermSize = TermSize {
    cols: 100,
    rows: 30,
    cell_width_px: 8,
    cell_height_px: 16,
};

fn pty() -> PtyRequest {
    PtyRequest {
        term: "xterm-256color".into(),
        cols: 100,
        rows: 30,
        pixel_width: 0,
        pixel_height: 0,
        env: BTreeMap::new(),
    }
}

#[tokio::test]
async fn fake_core_starts_with_the_fixture_hosts() {
    let core = fake_core();
    let hosts = core.hosts.hosts().await.unwrap();
    let mut expected: Vec<_> = Fixtures::demo()
        .hosts
        .into_iter()
        .map(|h| h.label)
        .collect();
    expected.sort();
    assert_eq!(
        hosts.iter().map(|h| h.label.clone()).collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        core.hosts.host(ids::DB_1).await.unwrap().jump_hosts,
        vec![ids::BASTION]
    );
    assert_eq!(core.vault.status(), VaultStatus::Unlocked);
    assert_eq!(core.hosts.groups().await.unwrap().len(), 3);
    assert_eq!(core.identities.identities().await.unwrap().len(), 3);
    assert_eq!(core.audit.tail(10, None).await.unwrap().len(), 3);
    assert_eq!(
        core.forwards.list().len(),
        1,
        "the auto-start forward is listening"
    );
    assert_eq!(moorline_api::agent::tool_catalog().len(), 25);
}

#[tokio::test]
async fn a_new_vault_shows_the_fixtures_after_initialize() {
    let fake = FakeCore::builder().vault(VaultStart::Uninitialized).build();
    let core = fake.core;
    assert_eq!(core.vault.status(), VaultStatus::Uninitialized);
    assert!(matches!(core.hosts.hosts().await, Err(KError::VaultLocked)));
    core.vault
        .initialize(Secret::new("new master".into()), false)
        .await
        .unwrap();
    assert_eq!(core.hosts.hosts().await.unwrap().len(), 6);
}

#[tokio::test]
async fn connecting_asks_about_an_unknown_host_key_once() {
    let interaction = Arc::new(AutoInteraction::trusting("pw"));
    let fake = FakeCore::builder().interaction(interaction.clone()).build();
    let mut probe = EventProbe::new(&fake.core.events);
    let lease = fake
        .core
        .sessions
        .connect(ids::STAGING, ConnectOptions::default())
        .await
        .unwrap();
    probe
        .expect("Connected", |e| {
            matches!(
                e,
                CoreEvent::SessionState {
                    state: SessionState::Connected,
                    ..
                }
            )
        })
        .await;
    assert!(
        matches!(interaction.asked().as_slice(), [Asked::HostKey(q)] if q.changed_from.is_none())
    );
    drop(lease);
    fake.core
        .sessions
        .connect(ids::STAGING, ConnectOptions::default())
        .await
        .unwrap();
    assert_eq!(
        interaction.asked().len(),
        1,
        "the saved key is trusted next time"
    );
}

#[tokio::test]
async fn a_rejected_host_key_fails_the_connection() {
    let refusing = Arc::new(AutoInteraction::refusing());
    let fake = FakeCore::builder().interaction(refusing).build();
    let result = fake
        .core
        .sessions
        .connect(ids::STAGING, ConnectOptions::default())
        .await;
    assert!(
        matches!(result, Err(KError::HostKeyRejected { .. })),
        "{result:?}"
    );
    assert!(fake.core.sessions.sessions().is_empty());
}

#[tokio::test]
async fn shells_run_canned_commands_and_die_with_their_connection() {
    let fake = FakeCore::builder().build();
    let lease = fake
        .core
        .sessions
        .connect(ids::WEB_1, ConnectOptions::default())
        .await
        .unwrap();
    let mut shell = fake
        .core
        .sessions
        .open_shell(lease.id, pty())
        .await
        .unwrap();
    shell
        .input
        .send(ShellInput::Data(Bytes::from_static(b"uptime\r")))
        .await
        .unwrap();
    let mut seen = String::new();
    while !seen.contains("load average") {
        seen.push_str(&String::from_utf8_lossy(
            &shell.output.recv().await.unwrap(),
        ));
    }
    fake.sessions.drop_connection(lease.id).unwrap();
    assert_eq!(
        shell.exit.await.unwrap(),
        None,
        "a dropped connection ends the shell without a status"
    );
    let info = fake.core.sessions.sessions();
    assert_eq!(
        info[0].id, lease.id,
        "the session survives under the same id"
    );
}

#[tokio::test]
async fn terminals_and_local_shells_work_without_servers() {
    let core = fake_core();
    let terminal = core.terminals.create(SIZE, 1000);
    assert!(terminal.visible_lines().len() > 5);
    assert!(terminal.images().len() == 1);
    let profile = core
        .tui_profiles
        .active_profile(Some("nano notes.txt"), "", true)
        .unwrap();
    assert_eq!(
        core.tui_profiles
            .encode_button(&*terminal, &profile.buttons[0])
            .unwrap(),
        b"\x0f"
    );

    let mut shell = core.local_shells.spawn(pty(), None, None).await.unwrap();
    assert!(shell.session.is_none());
    shell
        .input
        .send(ShellInput::Data(Bytes::from_static(b"echo hi\r")))
        .await
        .unwrap();
    let mut seen = String::new();
    while !seen.contains("hi\r\n") {
        seen.push_str(&String::from_utf8_lossy(
            &shell.output.recv().await.unwrap(),
        ));
    }
    shell.input.send(ShellInput::Eof).await.unwrap();
    assert_eq!(shell.exit.await.unwrap(), Some(0));
}

#[tokio::test]
async fn remote_files_and_transfers_between_fake_hosts() {
    let fake = FakeCore::builder().build();
    let lease = fake
        .core
        .sessions
        .connect(ids::WEB_1, ConnectOptions::default())
        .await
        .unwrap();
    let fs = fake.core.fs.fs(lease.id).await.unwrap();
    let listing = fs.list("/srv/current").await.unwrap();
    assert_eq!(listing[0].name, "VERSION", "listing follows the symlink");
    let version = fs.read_range("/srv/current/VERSION", 0, 100).await.unwrap();
    assert_eq!(version.as_ref(), b"1.4.2\n");
    assert_eq!(fs.home_dir().await.unwrap(), "/home/deploy");
    let spec = moorline_api::sftp::TransferSpec {
        source: moorline_api::sftp::Endpoint::Remote {
            host: ids::WEB_1,
            path: "/srv/www".into(),
        },
        destination: moorline_api::sftp::Endpoint::Remote {
            host: ids::STAGING,
            path: "/tmp/www".into(),
        },
        recursive: true,
        on_conflict: moorline_api::sftp::ConflictPolicy::Fail,
        preserve: true,
        verify: true,
    };
    let mut probe = EventProbe::new(&fake.core.events);
    let id = fake.core.transfers.start(spec).await.unwrap();
    probe
        .expect("Done", |e| matches!(e, CoreEvent::Transfer(p) if p.id == id && p.state == moorline_api::sftp::TransferState::Done))
        .await;
    assert!(
        fake.fs_world
            .read_file(ids::STAGING, "/tmp/www/index.html")
            .is_some()
    );
}
