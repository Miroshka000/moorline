use moorline_api::core::Core;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::sftp::{ConflictPolicy, Endpoint, TransferSpec};
use moorline_api::{KError, KResult};
use std::path::PathBuf;

/// Uploads files dropped on a remote terminal into the shell's folder (`cwd` from OSC 7), or
/// the home folder when the shell never said (or said something that is not an absolute path).
/// Names that exist there get a new name; folders are copied whole. Returns how many transfers
/// started.
pub async fn upload_dropped(
    core: Core,
    host: HostId,
    session: SessionId,
    cwd: Option<String>,
    paths: Vec<PathBuf>,
) -> KResult<usize> {
    let dir = match cwd.filter(|dir| dir.starts_with('/')) {
        Some(dir) => dir,
        None => core.fs.fs(session).await?.home_dir().await?,
    };
    let mut started = 0;
    for path in paths {
        let spec = upload_spec(host, &dir, path).await?;
        core.transfers.start(spec).await?;
        started += 1;
    }
    Ok(started)
}

async fn upload_spec(host: HostId, dir: &str, path: PathBuf) -> KResult<TransferSpec> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| KError::Invalid(format!("{} has no usable name", path.display())))?
        .to_owned();
    let is_dir = tokio::fs::metadata(&path).await?.is_dir();
    let source = path
        .to_str()
        .ok_or_else(|| KError::Invalid(format!("{} is not valid UTF-8", path.display())))?
        .to_owned();
    Ok(TransferSpec {
        source: Endpoint::Local { path: source },
        destination: Endpoint::Remote {
            host,
            path: remote_join(dir, &name),
        },
        recursive: is_dir,
        on_conflict: ConflictPolicy::Rename,
        preserve: true,
        verify: false,
    })
}

/// `name` inside the POSIX folder `dir`.
fn remote_join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::sftp::TransferState;
    use moorline_api::ssh::ConnectOptions;
    use moorline_testkit::fake_core;
    use moorline_testkit::fixtures::ids::WEB_1;
    use std::time::Duration;

    #[test]
    fn names_join_folders_with_one_slash() {
        assert_eq!(remote_join("/srv", "a.txt"), "/srv/a.txt");
        assert_eq!(remote_join("/", "a.txt"), "/a.txt");
    }

    #[tokio::test]
    async fn a_dropped_file_lands_in_the_shell_folder_or_home() {
        let core = fake_core();
        let scratch = tempfile::tempdir().expect("a scratch folder");
        let file = scratch.path().join("notes.txt");
        std::fs::write(&file, b"dropped").expect("a file to drop");
        let lease = core
            .sessions
            .connect(WEB_1, ConnectOptions::default())
            .await
            .expect("the fake host connects");
        let into_cwd = upload_dropped(
            core.clone(),
            WEB_1,
            lease.id,
            Some("/tmp".to_owned()),
            vec![file.clone()],
        )
        .await;
        assert_eq!(into_cwd.ok(), Some(1));
        let relative = upload_dropped(
            core.clone(),
            WEB_1,
            lease.id,
            Some("relative/dir".to_owned()),
            vec![file],
        )
        .await;
        assert_eq!(
            relative.ok(),
            Some(1),
            "an unusable folder falls back to home"
        );
        for _ in 0..100 {
            let done = core
                .transfers
                .list()
                .iter()
                .all(|t| t.state == TransferState::Done);
            if done {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let fs = core.fs.fs(lease.id).await.expect("the fake fs");
        let home = fs.home_dir().await.expect("a home folder");
        assert!(fs.stat("/tmp/notes.txt").await.is_ok());
        assert!(fs.stat(&remote_join(&home, "notes.txt")).await.is_ok());
    }
}
