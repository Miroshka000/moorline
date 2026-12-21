use super::builder::{Builder, Local};
use super::import::SshConfigImport;
use super::match_lines::match_warnings;
use crate::error::{CResult, ConfigError};
use moorline_api::KResult;
use moorline_api::store::{ImportPreview, SshConfigImporter};
use ssh2_config::{ParseRule, SshConfig};
use std::path::{Path, PathBuf};

/// Reads an OpenSSH client config (`~/.ssh/config`) as `ssh` resolves it: first value wins,
/// `Host *` defaults, `Include` (relative to `~/.ssh`, also inside a `Host` block). One host per
/// alias with `HostName`, `User`, `Port`, `ProxyJump`, `ProxyCommand`, `ForwardAgent`,
/// `ServerAliveInterval` and `SetEnv`; inline `ProxyJump` hops become hosts of their own. Of
/// `ProxyJump` and `ProxyCommand` a host gets the one `ssh` reads first. A `Match` block counts
/// through its host and user conditions only (nothing is run: `exec` and the like count as
/// false), and is reported. Saves nothing.
#[derive(Debug, Clone, Default)]
pub struct OpenSshConfigImporter {
    home_dir: Option<PathBuf>,
    local_user: Option<String>,
}

impl OpenSshConfigImporter {
    /// Resolves against the user's home folder and OS login, like `ssh`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves `~`, `%d` and relative `Include` paths against `home` instead of the user's home.
    pub fn with_home_dir(mut self, home: impl Into<PathBuf>) -> Self {
        self.home_dir = Some(home.into());
        self
    }

    /// Login for `%u` and for hosts without `User` (default: the current OS user, as in `ssh`).
    pub fn with_local_user(mut self, user: impl Into<String>) -> Self {
        self.local_user = Some(user.into());
        self
    }

    /// Everything `path` yields, including what [`ImportPreview`] has no place for yet.
    pub fn import(&self, path: &Path) -> KResult<SshConfigImport> {
        Ok(self.read(path)?)
    }

    fn read(&self, path: &Path) -> CResult<SshConfigImport> {
        let text = std::fs::read_to_string(path).map_err(|e| ConfigError::file(path, &e))?;
        let home = self.home_dir.clone().or_else(dirs::home_dir);
        let mut parser = SshConfig::default();
        if let Some(home) = &home {
            parser = parser.home_dir(home);
        }
        let config = parser
            .parse(&mut text.as_bytes(), ParseRule::ALLOW_UNKNOWN_FIELDS)
            .map_err(|e| ConfigError::Invalid(format!("{}: {e}", path.display())))?;
        let local = Local {
            home: home.map(|h| h.display().to_string()).unwrap_or_default(),
            user: self
                .local_user
                .clone()
                .or_else(os_login)
                .unwrap_or_default(),
        };
        Ok(build(&config, &text, &local))
    }
}

impl SshConfigImporter for OpenSshConfigImporter {
    fn preview(&self, path: &Path) -> KResult<ImportPreview> {
        Ok(self.import(path)?.into_preview())
    }
}

/// The login `ssh` uses when a host has no `User`.
fn os_login() -> Option<String> {
    ["USER", "USERNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|user| !user.is_empty()))
}

/// Hosts of every literal alias.
fn build(config: &SshConfig, text: &str, local: &Local) -> SshConfigImport {
    let aliases = aliases(config);
    let mut builder = Builder::new(config, text, local, &aliases);
    for alias in &aliases {
        builder.add_alias(alias);
    }
    let mut import = builder.finish();
    let rules = config.get_hosts();
    let match_blocks = rules.iter().filter(|rule| rule.criteria.is_some()).count();
    let mut warnings = match_warnings(text, match_blocks);
    warnings.append(&mut import.preview.warnings);
    import.preview.warnings = warnings;
    import
}

/// Names in `Host` lines that are not patterns, in the order they first appear.
fn aliases(config: &SshConfig) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for clause in config.get_hosts().iter().flat_map(|rule| &rule.pattern) {
        let literal = !clause.negated && !clause.pattern.contains(['*', '?']);
        if literal && !found.contains(&clause.pattern) {
            found.push(clause.pattern.clone());
        }
    }
    found
}
