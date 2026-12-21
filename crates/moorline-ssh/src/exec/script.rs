//! Command lines for exec. The login shell (sh, bash, zsh, fish, tcsh…) only ever reads
//! `/bin/sh -c 'eval "$(echo <base64> | base64 -d)"'`: no quote, backslash or line break of the
//! script reaches it, and `/bin/sh` runs the script with `cd` and `export` built by
//! `moorline_api::shell`. Windows hosts get the command as it is, and nothing can be added to it.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::shell::{EnvName, RemotePath, quote_posix};
use moorline_api::{KError, KResult};
use std::fmt::Write as _;

/// Linux takes one argument of at most 128 KiB (`MAX_ARG_STRLEN`), and the login shell gets the
/// whole line as one.
const MAX_COMMAND_LINE: usize = 120 * 1024;

/// How commands are written for a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    /// A POSIX `/bin/sh`; macOS spells the decode flag of `base64` `-D`.
    Posix { macos: bool },
    /// `OpenSSH_for_Windows`: cmd or PowerShell.
    Windows,
}

/// What a command runs with.
#[derive(Default)]
pub(crate) struct Setup<'a> {
    pub cwd: Option<&'a RemotePath>,
    /// The host's `env`, exported first; ignored on Windows.
    pub host_env: &'a [(EnvName, String)],
    /// The request's `env`, exported after the host's.
    pub env: Vec<(&'a EnvName, &'a str)>,
}

/// The line to send in an SSH `exec` request.
pub(crate) fn command_line(
    platform: Platform,
    command: &str,
    setup: &Setup<'_>,
) -> KResult<String> {
    match platform {
        Platform::Windows if setup.cwd.is_some() || !setup.env.is_empty() => {
            Err(KError::Unsupported(
                "a Windows host runs commands as they are: cwd and env cannot be set".into(),
            ))
        }
        Platform::Windows => Ok(command.to_owned()),
        Platform::Posix { macos } => posix_line(&script(command, setup)?, macos),
    }
}

/// The agent a forwarding shell asked for: sshd keeps one socket per connection and puts it in
/// every later session's environment, but commands never get it (security finding I5-03).
const FORGET_FORWARDED_AGENT: &str = "unset SSH_AUTH_SOCK\n";

/// The script `/bin/sh` runs: no forwarded agent, `cd`, `export`s, then the command.
pub(crate) fn script(command: &str, setup: &Setup<'_>) -> KResult<String> {
    let mut script = String::from(FORGET_FORWARDED_AGENT);
    if let Some(cwd) = setup.cwd {
        let _infallible = writeln!(script, "cd -- {} || exit 1", quote_posix(cwd.as_str())?);
    }
    let host_env = setup
        .host_env
        .iter()
        .map(|(name, value)| (name, value.as_str()));
    for (name, value) in host_env.chain(setup.env.iter().copied()) {
        // A valid `EnvName` is a plain word: it needs no quoting.
        let _infallible = writeln!(script, "export {}={}", name.as_str(), quote_posix(value)?);
    }
    script.push_str(command);
    script.push('\n');
    Ok(script)
}

fn posix_line(script: &str, macos: bool) -> KResult<String> {
    let flag = if macos { "-D" } else { "-d" };
    let encoded = STANDARD.encode(script);
    let line = format!("/bin/sh -c 'eval \"$(echo {encoded} | base64 {flag})\"'");
    if line.len() > MAX_COMMAND_LINE {
        return Err(KError::Invalid(format!(
            "the command is too long: {} bytes after encoding, at most {MAX_COMMAND_LINE}",
            line.len()
        )));
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::corpus;

    const PREFIX: &str = "/bin/sh -c 'eval \"$(echo ";
    const SUFFIX: &str = " | base64 -d)\"'";

    /// The base64 part of `line`, which must be the fixed wrapper around it.
    fn encoded(line: &str) -> &str {
        line.strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_suffix(SUFFIX))
            .unwrap()
    }

    fn decoded(line: &str) -> String {
        String::from_utf8(STANDARD.decode(encoded(line)).unwrap()).unwrap()
    }

    #[test]
    fn the_login_shell_sees_only_base64_between_fixed_words() {
        let cwd = RemotePath::new("/tmp/a b'c").unwrap();
        let name = EnvName::new("X").unwrap();
        for value in corpus::all() {
            let setup = Setup {
                cwd: Some(&cwd),
                env: vec![(&name, value)],
                ..Setup::default()
            };
            let line = command_line(Platform::Posix { macos: false }, value, &setup).unwrap();
            let base64 = encoded(&line);
            assert!(
                base64
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)),
                "{line}"
            );
            assert!(decoded(&line).ends_with(&format!("{value}\n")));
        }
    }

    #[test]
    fn the_script_changes_directory_and_exports_before_the_command() {
        let cwd = RemotePath::new("/srv/it's here").unwrap();
        let host_env = [(EnvName::new("APP_ENV").unwrap(), "staging".to_owned())];
        let name = EnvName::new("LANG").unwrap();
        let setup = Setup {
            cwd: Some(&cwd),
            host_env: &host_env,
            env: vec![(&name, "C.UTF-8")],
        };
        let line = command_line(Platform::Posix { macos: false }, "pwd", &setup).unwrap();
        assert_eq!(
            decoded(&line),
            "unset SSH_AUTH_SOCK\ncd -- '/srv/it'\\''s here' || exit 1\nexport APP_ENV='staging'\nexport LANG='C.UTF-8'\npwd\n"
        );
        let mac = command_line(Platform::Posix { macos: true }, "pwd", &Setup::default()).unwrap();
        assert!(mac.ends_with(" | base64 -D)\"'"));
    }

    #[test]
    fn windows_hosts_take_plain_commands_only() {
        let plain = command_line(Platform::Windows, "dir", &Setup::default()).unwrap();
        assert_eq!(plain, "dir");
        let cwd = RemotePath::new("/c").unwrap();
        let with_cwd = Setup {
            cwd: Some(&cwd),
            ..Setup::default()
        };
        assert!(matches!(
            command_line(Platform::Windows, "dir", &with_cwd),
            Err(KError::Unsupported(_))
        ));
        let host_env = [(EnvName::new("A").unwrap(), "1".to_owned())];
        let host_only = Setup {
            host_env: &host_env,
            ..Setup::default()
        };
        assert_eq!(
            command_line(Platform::Windows, "dir", &host_only).unwrap(),
            "dir"
        );
    }

    #[test]
    fn oversized_commands_are_refused() {
        let huge = "x".repeat(MAX_COMMAND_LINE);
        let result = command_line(Platform::Posix { macos: false }, &huge, &Setup::default());
        assert!(matches!(result, Err(KError::Invalid(_))));
    }
}
