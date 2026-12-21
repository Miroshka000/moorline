//! e2e of `SftpFs` against OpenSSH (target-a of the docker testenv, `internal-sftp`): the
//! `remote_fs` conformance suite and a recursive remove next to a symlink that points outward.
//! Everything lives in `/tmp/r3-sftp-*` folders that the tests remove.
//!
//!   docker compose -f testenv/docker-compose.yml up -d --build --wait
//!   MOORLINE_TESTENV_PROJECT=<project> cargo test -p moorline-sftp -- --ignored

mod support;

use bytes::Bytes;
use moorline_api::KError;
use moorline_api::settings::Settings;
use moorline_api::sftp::FileKind;
use support::env_world::EnvWorld;

#[tokio::test]
#[ignore = "needs testenv"]
async fn remote_fs_conformance_on_openssh() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_lease, fs) = world.fs(world.a).await;
    let scratch = world.scratch(fs.as_ref(), "conformance").await;
    moorline_testkit::conformance::remote_fs(fs.as_ref(), &scratch).await;
    fs.remove(&scratch, true).await.unwrap();
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn recursive_remove_never_follows_a_link_outward() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_lease, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "remove").await;
    let (outside, tree) = (format!("{root}/outside"), format!("{root}/tree"));
    fs.mkdir(&format!("{outside}/inner"), true).await.unwrap();
    let keep = format!("{outside}/inner/keep.txt");
    fs.write_file(&keep, Bytes::from_static(b"keep"), None, None)
        .await
        .unwrap();
    fs.mkdir(&format!("{tree}/sub/deeper"), true).await.unwrap();
    for name in ["a.txt", "sub/b.txt", "sub/deeper/c.txt"] {
        let path = format!("{tree}/{name}");
        fs.write_file(&path, Bytes::from_static(b"x"), None, None)
            .await
            .unwrap();
    }
    fs.symlink(&outside, &format!("{tree}/abs-link"))
        .await
        .unwrap();
    fs.symlink("../../outside", &format!("{tree}/sub/rel-link"))
        .await
        .unwrap();
    fs.symlink(&outside, &format!("{root}/link-to-outside"))
        .await
        .unwrap();

    fs.remove(&tree, true).await.unwrap();
    let gone = fs.stat(&tree).await;
    assert!(matches!(gone, Err(KError::NotFound(_))), "{gone:?}");
    // A trailing slash on a link to a folder removes the link, not the folder's content.
    fs.remove(&format!("{root}/link-to-outside/"), true)
        .await
        .unwrap();
    let kept = fs.read_range(&keep, 0, 100).await.unwrap();
    assert_eq!(kept.as_ref(), b"keep", "the link target is untouched");
    assert_eq!(fs.stat(&outside).await.unwrap().kind, FileKind::Dir);
    fs.remove(&root, true).await.unwrap();
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn openssh_quirks_are_handled() {
    let world = EnvWorld::new(Settings::default()).await;
    let (_lease, fs) = world.fs(world.a).await;
    let root = world.scratch(fs.as_ref(), "quirks").await;
    let file = format!("{root}/f.txt");
    // umask 022 would make 0o666 into 0o644: the mode must come out exact.
    fs.write_file(&file, Bytes::from_static(b"x"), Some(0o666), None)
        .await
        .unwrap();
    assert_eq!(fs.stat(&file).await.unwrap().mode, Some(0o666));
    // posix-rename replaces the target.
    let other = format!("{root}/g.txt");
    fs.write_file(&other, Bytes::from_static(b"y"), None, None)
        .await
        .unwrap();
    fs.rename(&file, &other).await.unwrap();
    assert_eq!(fs.read_range(&other, 0, 10).await.unwrap().as_ref(), b"x");
    // A missing path does not canonicalize.
    let missing = fs.canonicalize(&format!("{root}/nope")).await;
    assert!(matches!(missing, Err(KError::NotFound(_))), "{missing:?}");
    let home = fs.home_dir().await.unwrap();
    assert_eq!(home, "/home/tester");
    let listed = fs.list(&root).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].owner.as_deref(), Some("tester"));
    fs.remove(&root, true).await.unwrap();
}
