//! Built-in list of remote paths where a change runs code or decides who can log in, matched
//! like deny rules: without case, `\` as `/`, `.` and `..` resolved.

/// A Write to one of these counts as Exec, so `AutoEdits` asks before it as before a command.
/// Folders that may be missing also match themselves (`*/.ssh*`), so a folder prepared
/// elsewhere cannot be renamed into place.
pub const REMOTE_CODE_PATHS: &[&str] = &[
    // Privileges and logins.
    "/etc/sudoers*",
    "/etc/passwd",
    "/etc/shadow",
    "/etc/group",
    "/etc/gshadow",
    "/etc/pam.d*",
    "/etc/security/*",
    "/etc/ssh/*",
    "*/.ssh*",
    // Started on a schedule, at boot or at login.
    "/etc/cron*",
    "/var/spool/cron*",
    "/etc/anacrontab",
    "/etc/systemd/*",
    "/lib/systemd/*",
    "/usr/lib/systemd/*",
    "*/.config/systemd*",
    "/etc/init.d/*",
    "/etc/rc*",
    "/etc/xdg/autostart/*",
    "*/.config/autostart*",
    "/Library/LaunchDaemons/*",
    "*/Library/LaunchAgents*",
    "/etc/udev/*",
    "/etc/modprobe.d/*",
    "/etc/logrotate*",
    "/etc/update-motd.d/*",
    "/etc/apt/apt.conf*",
    "/etc/docker/*",
    "/boot/*",
    // Loaded into every program or shell.
    "/etc/ld.so.preload",
    "/etc/ld.so.conf*",
    "/etc/environment",
    "/etc/profile*",
    "/etc/bash.bashrc",
    "/etc/bashrc",
    "/etc/zsh/*",
    "*/.bashrc",
    "*/.bash_profile",
    "*/.bash_login",
    "*/.profile",
    "*/.zshrc",
    "*/.zshenv",
    "*/.zprofile",
    "*/.config/fish*",
    // Programs on PATH and git hooks.
    "/bin/*",
    "/sbin/*",
    "/usr/bin/*",
    "/usr/sbin/*",
    "/usr/local/bin/*",
    "/usr/local/sbin/*",
    "*/.local/bin*",
    "*/.git/hooks*",
    "*/.git/config",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::RuleSubject;

    fn is_code_path(path: &str) -> bool {
        let subject = RuleSubject::path(path);
        REMOTE_CODE_PATHS.iter().any(|p| subject.matches_loosely(p))
    }

    #[test]
    fn code_paths_cover_privileges_schedules_profiles_and_path() {
        for path in [
            "/etc/sudoers.d/90-agent",
            "/etc/cron.d/backup",
            "/var/spool/cron/crontabs/root",
            "/etc/systemd/system/app.service",
            "/root/.ssh/authorized_keys",
            "/home/u/.ssh",
            "/home/u/.config/systemd/user/x.service",
            "/home/u/.bashrc",
            "/etc/ld.so.preload",
            "/usr/local/bin/app",
            "/srv/repo/.git/hooks/post-merge",
            "/etc/Cron.d/x",
            "/etc/cron.d/../cron.d/x",
        ] {
            assert!(is_code_path(path), "{path}");
        }
    }

    #[test]
    fn ordinary_deploy_targets_are_not_code_paths() {
        for path in [
            "/srv/app/index.html",
            "/var/www/site/app.php",
            "/etc/nginx/sites-enabled/app.conf",
            "/home/u/project/src/main.rs",
            "/opt/app/config.yaml",
        ] {
            assert!(!is_code_path(path), "{path}");
        }
    }
}
