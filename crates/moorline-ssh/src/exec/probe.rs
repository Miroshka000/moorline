//! What kind of host a connection reached. The SSH banner tells Windows and usually the
//! distribution; the first command on a POSIX host also runs `uname -s` (macOS spells the
//! decode flag of `base64` `-D`) and reads `/etc/os-release`. Nothing runs at connect time:
//! on an account with a forced command every exec would run that command.

use super::output::collect;
use super::script::Platform;
use crate::channels::await_reply;
use crate::client::SshHandle;
use std::time::Duration;

/// A probe that takes longer than this is given up; the host counts as plain POSIX.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_OUTPUT_CAP: usize = 16 * 1024;
/// Plain words and `;`: every login shell (sh, bash, zsh, fish, tcsh) reads them alike.
const PROBE: &str = "uname -s; cat /etc/os-release";
const WINDOWS_BANNER: &str = "OpenSSH_for_Windows";

/// Learned on the first command of a connection.
#[derive(Debug, Clone)]
pub(crate) struct Probe {
    pub platform: Platform,
    pub remote_os: Option<String>,
}

/// Whether the server's banner names Microsoft's OpenSSH port.
pub(crate) fn is_windows(server_version: &str) -> bool {
    server_version.contains(WINDOWS_BANNER)
}

/// The OS a banner names: `Windows`, or the vendor word of `OpenSSH_10.0p2 Debian-7`.
pub(crate) fn os_from_banner(server_version: &str) -> Option<String> {
    if is_windows(server_version) {
        return Some("Windows".to_owned());
    }
    let vendor = server_version.split_whitespace().nth(1)?;
    let name = vendor.split(['-', '_']).next()?;
    (name.len() > 1 && name.chars().all(|c| c.is_ascii_alphabetic())).then(|| name.to_owned())
}

pub(crate) async fn probe(handle: &SshHandle, server_version: &str) -> Probe {
    if is_windows(server_version) {
        return Probe {
            platform: Platform::Windows,
            remote_os: os_from_banner(server_version),
        };
    }
    let output = run(handle).await.unwrap_or_default();
    let kernel = output.lines().map(str::trim).find(|l| !l.is_empty());
    let pretty = output.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
    let pretty = pretty
        .map(|p| p.trim().trim_matches('"').to_owned())
        .filter(|p| !p.is_empty());
    Probe {
        platform: Platform::Posix {
            macos: kernel == Some("Darwin"),
        },
        remote_os: pretty.or_else(|| kernel.map(str::to_owned)),
    }
}

/// The probe's stdout, whatever its exit code (`cat` fails where there is no os-release).
async fn run(handle: &SshHandle) -> Option<String> {
    let run = async {
        let mut channel = handle.channel_open_session().await.ok()?;
        channel.exec(true, PROBE).await.ok()?;
        let mut early = Vec::new();
        if !await_reply(&mut channel, &mut early).await.ok()? {
            return None;
        }
        let finished = collect(&mut channel, early, PROBE_OUTPUT_CAP).await;
        Some(finished.stdout.finish().0)
    };
    tokio::time::timeout(PROBE_TIMEOUT, run)
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banners_name_windows_and_distributions() {
        assert_eq!(
            os_from_banner("SSH-2.0-OpenSSH_for_Windows_9.5").as_deref(),
            Some("Windows")
        );
        assert_eq!(
            os_from_banner("SSH-2.0-OpenSSH_10.0p2 Debian-7").as_deref(),
            Some("Debian")
        );
        assert_eq!(
            os_from_banner("SSH-2.0-OpenSSH_8.9p1 Ubuntu-3ubuntu0.10").as_deref(),
            Some("Ubuntu")
        );
        assert_eq!(os_from_banner("SSH-2.0-OpenSSH_9.8"), None);
        assert_eq!(os_from_banner("SSH-2.0-dropbear_2022.83"), None);
        assert_eq!(os_from_banner("SSH-2.0-x 1-2"), None);
    }
}
