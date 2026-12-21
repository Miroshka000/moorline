//! The conformance suites of the remote traits (moorline-testkit), run on the `Core`: SFTP, the
//! transfer engine and forwards over the real `moorline-ssh` sessions, which their own crates
//! could not use in round 1.

use crate::support::servers::{add_host, add_key, connect, testenv, trust};
use crate::support::{Rig, unique};
use moorline_api::core::Core;
use moorline_api::model::Host;
use moorline_api::sftp::RemoteFs;
use moorline_testkit::conformance::{
    self, ForwardFixture, RemoteSide, SessionFixture, TransferFixture,
};
use moorline_testkit::env::{Server, TestEnv};
use std::sync::Arc;

/// A vault with the testenv key and `server`, whose host key the user already trusted.
async fn trusted_host(core: &Core, env: &TestEnv, server: Server) -> Host {
    let key = add_key(core, env).await;
    let host = add_host(core, env, server, key).await;
    trust(core, env, &host, server).await;
    host
}

/// A fresh `/tmp/i1-<what>-…` folder on the session's server.
async fn scratch(fs: &dyn RemoteFs, what: &str) -> String {
    let dir = format!("/tmp/{}", unique(what));
    fs.mkdir(&dir, false).await.expect("scratch folder");
    dir
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_session_manager_suite_passes() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let host = trusted_host(&core, &env, Server::TargetA).await;
    let fixture = SessionFixture {
        manager: &*core.sessions,
        events: &core.events,
        host: host.id,
    };
    conformance::session_manager(&fixture).await;
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_remote_fs_suite_passes() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let host = trusted_host(&core, &env, Server::TargetA).await;
    let lease = connect(&core, host.id).await;
    let fs = core.fs.fs(lease.id).await.unwrap();
    let dir = scratch(&*fs, "remote-fs").await;
    conformance::remote_fs(&*fs, &dir).await;
    fs.remove(&dir, true).await.unwrap();
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_transfer_engine_suite_passes() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let a = trusted_host(&core, &env, Server::TargetA).await;
    let b = trusted_host(&core, &env, Server::TargetB).await;
    let (lease_a, lease_b) = (connect(&core, a.id).await, connect(&core, b.id).await);
    let fs_a: Arc<dyn RemoteFs> = core.fs.fs(lease_a.id).await.unwrap();
    let fs_b: Arc<dyn RemoteFs> = core.fs.fs(lease_b.id).await.unwrap();
    let (dir_a, dir_b) = (
        scratch(&*fs_a, "transfers").await,
        scratch(&*fs_b, "transfers").await,
    );
    let local = tempfile::tempdir().unwrap();
    let fixture = TransferFixture {
        engine: &*core.transfers,
        events: &core.events,
        a: RemoteSide {
            host: a.id,
            fs: &*fs_a,
            dir: &dir_a,
        },
        b: RemoteSide {
            host: b.id,
            fs: &*fs_b,
            dir: &dir_b,
        },
        local_dir: local.path(),
    };
    conformance::transfer_engine(&fixture).await;
    fs_a.remove(&dir_a, true).await.unwrap();
    fs_b.remove(&dir_b, true).await.unwrap();
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_forward_manager_suite_passes() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let host = trusted_host(&core, &env, Server::TargetA).await;
    let fixture = ForwardFixture {
        manager: &*core.forwards,
        events: &core.events,
        host: host.id,
    };
    conformance::forward_manager(&fixture).await;
}
