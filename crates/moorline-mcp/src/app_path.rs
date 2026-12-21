//! Files in `<config>/moorline/` that the app writes for the bridge: `app_path` (where the
//! `moorline` binary is) and the token (see [`crate::AgentToken`]).

use moorline_api::paths::{APP_DIR_NAME, APP_PATH_FILE_NAME};
use moorline_api::{KError, KResult};
use std::io;
use std::path::{Path, PathBuf};

/// The flag that starts the app without a window, serving only agents.
pub const HEADLESS_AGENT_FLAG: &str = "--headless-agent";

/// `dirs::config_dir()/moorline`, the `config_dir` of `CoreConfig`.
pub fn default_config_dir() -> KResult<PathBuf> {
    dirs::config_dir()
        .map(|dir| dir.join(APP_DIR_NAME))
        .ok_or_else(|| KError::NotFound("the user's config directory".to_owned()))
}

/// Records `binary` (normally `std::env::current_exe()`) in `<config_dir>/app_path`; the app does
/// this at every start, so the bridge can start it headless.
pub async fn write_app_path(config_dir: &Path, binary: &Path) -> KResult<()> {
    let text = binary
        .to_str()
        .ok_or_else(|| KError::Invalid("the app path is not valid UTF-8".to_owned()))?
        .to_owned();
    let dir = config_dir.to_owned();
    run_blocking(move || {
        std::fs::create_dir_all(&dir)?;
        crate::private_file::replace(&dir.join(APP_PATH_FILE_NAME), text.as_bytes())
    })
    .await
}

/// The binary recorded in `<config_dir>/app_path`: an absolute path to an existing file.
pub async fn read_app_path(config_dir: &Path) -> KResult<PathBuf> {
    let file = config_dir.join(APP_PATH_FILE_NAME);
    let text = match tokio::fs::read_to_string(&file).await {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(KError::NotFound(
                "the Moorline app: start it once so the bridge can find it".to_owned(),
            ));
        }
        Err(e) => return Err(KError::Io(format!("{}: {e}", file.display()))),
    };
    let binary = PathBuf::from(text.trim_end_matches(['\r', '\n']));
    let usable = binary.is_absolute()
        && tokio::fs::metadata(&binary)
            .await
            .is_ok_and(|m| m.is_file());
    if !usable {
        return Err(KError::NotFound(format!(
            "the Moorline app at {} (start it once to record its new place)",
            binary.display()
        )));
    }
    Ok(binary)
}

async fn run_blocking(work: impl FnOnce() -> io::Result<()> + Send + 'static) -> KResult<()> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| KError::Internal(format!("app path task: {e}")))?
        .map_err(KError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_app_records_itself_and_the_bridge_finds_it() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            read_app_path(dir.path()).await,
            Err(KError::NotFound(_))
        ));
        let exe = std::env::current_exe().unwrap();
        write_app_path(dir.path(), &exe).await.unwrap();
        assert_eq!(read_app_path(dir.path()).await.unwrap(), exe);
    }

    #[tokio::test]
    async fn relative_or_missing_binaries_are_not_used() {
        let dir = tempfile::tempdir().unwrap();
        write_app_path(dir.path(), Path::new("moorline"))
            .await
            .unwrap();
        assert!(read_app_path(dir.path()).await.is_err());
        let gone = dir.path().join("gone");
        write_app_path(dir.path(), &gone).await.unwrap();
        assert!(read_app_path(dir.path()).await.is_err());
    }
}
