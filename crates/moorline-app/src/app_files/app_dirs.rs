use moorline_api::paths::APP_DIR_NAME;
use std::io;
use std::path::PathBuf;

/// Where Moorline keeps its files: `<config_dir>/moorline` (settings, token, app path, profiles)
/// and `<data_dir>/moorline` (the vault); and where the user keeps their keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    /// `~/.ssh`, only read: the keys page offers to take its keys over. `None` offers nothing.
    pub ssh_dir: Option<PathBuf>,
}

impl AppDirs {
    /// The per-user folders of this OS.
    pub fn of_this_user() -> io::Result<Self> {
        let missing = || io::Error::new(io::ErrorKind::NotFound, "no per-user folders on this OS");
        Ok(Self {
            config_dir: dirs::config_dir().ok_or_else(missing)?.join(APP_DIR_NAME),
            data_dir: dirs::data_dir().ok_or_else(missing)?.join(APP_DIR_NAME),
            ssh_dir: dirs::home_dir().map(|home| home.join(".ssh")),
        })
    }

    /// Creates Moorline's folders; on Unix the config folder (it holds the bridge token) is 0700.
    pub fn create(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.config_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let owner_only = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&self.config_dir, owner_only)?;
        }
        Ok(())
    }
}
