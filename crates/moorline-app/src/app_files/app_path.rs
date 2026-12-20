use super::write_private;
use moorline_api::paths::APP_PATH_FILE_NAME;
use std::io;
use std::path::{Path, PathBuf};

/// Writes this binary's path to `<config_dir>/app_path`, where the bridge finds it to start
/// `moorline --headless-agent`. Owner-only: whoever can change it chooses what the bridge runs.
pub fn record_app_path(config_dir: &Path) -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    write_app_path(config_dir, &exe)?;
    Ok(exe)
}

fn write_app_path(config_dir: &Path, exe: &Path) -> io::Result<()> {
    write_private(&config_dir.join(APP_PATH_FILE_NAME), &path_bytes(exe))
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_written_as_is() {
        let Some(dir) = tempfile::tempdir().ok() else {
            return;
        };
        let exe = dir.path().join("bin").join("moorline");
        assert!(write_app_path(dir.path(), &exe).is_ok());
        let written = std::fs::read(dir.path().join(APP_PATH_FILE_NAME)).ok();
        assert_eq!(written, Some(path_bytes(&exe)));
    }
}
