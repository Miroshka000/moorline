//! Built-in lists of local paths, matched without case against canonical paths with `/`
//! separators, like local deny rules.

/// Moorline's own secrets: agents can never read or write them. A second line of defence behind
/// `LocalPathKind::Moorline`, which `moorline-agent` sets from the real folders.
pub const MOORLINE_SECRET_PATHS: &[&str] = &["*/moorline/vault.sqlite*", "*/moorline/agent.token"];

/// Paths that always ask, whatever the mode and the rules say. Users add their own in
/// `AgentSettings::sensitive_paths`.
pub const BUILTIN_SENSITIVE_PATHS: &[&str] = &[
    "*/.ssh/*",
    "*/.aws/*",
    "*/.azure/*",
    "*/.kube/*",
    "*/.gnupg/*",
    "*/.docker/config.json",
    "*/.config/gcloud/*",
    "*/.claude/*",
    "*/.claude.json",
    "*/claude_desktop_config.json",
    "*/.bashrc",
    "*/.bash_profile",
    "*/.zshrc",
    "*/.profile",
    "*/config.fish",
    "*/*powershell/*profile.ps1",
    "*/Start Menu/Programs/Startup/*",
    "*/.config/autostart/*",
    "*/LaunchAgents/*",
    "*/.config/systemd/*",
    "*/.git/hooks/*",
    "*/.git/config",
    "*/.env",
    "*/.env.*",
    "*/.netrc",
    "*/.git-credentials",
    "*/.npmrc",
    "*/.pypirc",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::RuleSubject;
    use crate::paths::{APP_DIR_NAME, TOKEN_FILE_NAME, VAULT_FILE_NAME};

    fn any_matches(patterns: &[&str], path: &str) -> bool {
        let subject = RuleSubject::path(path);
        patterns.iter().any(|p| subject.matches_loosely(p))
    }

    #[test]
    fn secret_patterns_follow_the_file_names() {
        let secrets = MOORLINE_SECRET_PATHS.join(" ");
        for name in [APP_DIR_NAME, VAULT_FILE_NAME, TOKEN_FILE_NAME] {
            assert!(secrets.contains(name), "{name}");
        }
        for path in [
            "C:/Users/me/AppData/Roaming/Moorline/agent.token",
            "/home/me/.local/share/moorline/vault.sqlite",
            "/home/me/.local/share/moorline/vault.sqlite-wal",
        ] {
            assert!(any_matches(MOORLINE_SECRET_PATHS, path), "{path}");
        }
    }

    #[test]
    fn sensitive_list_covers_keys_shell_profiles_and_autostart() {
        for path in [
            "C:/Users/me/.ssh/id_ed25519",
            "/home/me/.SSH/config",
            "C:/Users/me/Documents/PowerShell/Microsoft.PowerShell_profile.ps1",
            "C:/Users/me/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup/x.lnk",
            "C:/Users/me/AppData/Roaming/Claude/claude_desktop_config.json",
            "/srv/app/.env",
            "/home/me/.bashrc",
        ] {
            assert!(any_matches(BUILTIN_SENSITIVE_PATHS, path), "{path}");
        }
        for path in ["C:/Users/me/report.txt", "E:/Projects/moorline/src/main.rs"] {
            assert!(!any_matches(BUILTIN_SENSITIVE_PATHS, path), "{path}");
        }
    }
}
