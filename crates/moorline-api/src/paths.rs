//! Names of Moorline's files and folders inside the per-user data and config directories.
//! The vault, the bridge, the app and the agent's local-path checks all use these.

/// Folder inside `dirs::data_dir()` and `dirs::config_dir()`.
pub const APP_DIR_NAME: &str = "moorline";
/// Encrypted vault in `<data_dir>/moorline/`.
pub const VAULT_FILE_NAME: &str = "vault.sqlite";
/// UI preferences in `<config_dir>/moorline/`.
pub const SETTINGS_FILE_NAME: &str = "settings.toml";
/// Bridge token in `<config_dir>/moorline/` (0600 / user-only ACL).
pub const TOKEN_FILE_NAME: &str = "agent.token";
/// Absolute path of the `moorline` binary, written by the app at every start, in `<config_dir>/moorline/`.
pub const APP_PATH_FILE_NAME: &str = "app_path";
/// User TUI profiles in `<config_dir>/moorline/`.
pub const PROFILES_DIR_NAME: &str = "profiles";
