//! moorline-config: `settings.toml` ([`SettingsFile`], a `SettingsStore`) and the import of
//! `~/.ssh/config` ([`OpenSshConfigImporter`], an `SshConfigImporter`).
//!
//! - `settings.toml` holds only look, fonts, language and transfer parallelism; agent permissions
//!   live in the vault. A hand-edited file with a bad value keeps the rest of its values.
//! - The importer reads the config with `ssh2-config` as `ssh` resolves it (first value wins,
//!   `Host *` defaults, `Include`, `ProxyJump` or `ProxyCommand` by which comes first), one `Host`
//!   per alias, inline `ProxyJump` hops as hosts of their own. `Match` blocks count through their
//!   host and user conditions only, and each is reported.

mod error;
mod settings;
mod ssh_config;

pub use settings::*;
pub use ssh_config::*;
