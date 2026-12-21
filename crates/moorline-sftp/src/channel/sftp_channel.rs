//! [`SftpChannel`]: one `sftp` subsystem channel with the server's limits and quirks applied.
//! The path requests are in `requests.rs`.

use super::activity::{Activity, ActivityStream};
use super::error::{SftpError, from_client};
use moorline_api::sftp::TRANSFER_CHUNK_BYTES;
use moorline_api::ssh::ChannelIo;
use russh_sftp::client::error::Error as ClientError;
use russh_sftp::client::rawsession::{Limits, SftpResult};
use russh_sftp::client::{Config, RawSftpSession};
use russh_sftp::extensions::{LIMITS, POSIX_RENAME};
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// Name of the subsystem every server-side SFTP channel runs.
pub(crate) const SFTP_SUBSYSTEM: &str = "sftp";
/// russh-sftp's own per-request timeout. Kept long on purpose: a deep pipeline over a thin link
/// legitimately waits minutes for its last reply; [`STALL_TIMEOUT`] catches dead channels.
pub(crate) const REQUEST_TIMEOUT_SECS: u64 = 3600;
/// A request fails when the whole channel has been silent this long.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
/// How often a waiting request looks at the channel's activity.
const STALL_CHECK: Duration = Duration::from_secs(5);
/// Bytes per request when the server does not tell its limits: every SFTP server takes 32 KiB.
const FALLBACK_CHUNK_LEN: u32 = 32 * 1024;
/// Room for a full data reply plus framing, and for long directory listings.
const MAX_PACKET_LEN: u32 = TRANSFER_CHUNK_BYTES as u32 + 64 * 1024;
/// Space a write request needs besides its data: lengths, id, offset and a handle of up to
/// 256 bytes.
const WRITE_FRAMING: u64 = 512;

/// What this server supports, learned at `init`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Features {
    pub(super) posix_rename: bool,
    /// OpenSSH's sftp-server reads the two paths of SSH_FXP_SYMLINK in the opposite order of
    /// the draft; servers announcing OpenSSH extensions are taken to be it or to follow it.
    pub(super) reversed_symlink: bool,
    pub(super) chunk_len: u32,
}

/// An initialized SFTP session over one channel. Requests may run concurrently; the server
/// answers them in order of arrival (OpenSSH) or not, both are handled.
pub(crate) struct SftpChannel {
    raw: RawSftpSession,
    activity: Arc<Activity>,
    features: Features,
}

impl SftpChannel {
    /// Runs the SFTP handshake on `io` and reads the server's limits.
    pub(crate) async fn start(io: ChannelIo) -> Result<Self, SftpError> {
        let activity = Arc::new(Activity::new());
        let stream = ActivityStream::new(io, Arc::clone(&activity));
        let config = Config {
            max_packet_len: MAX_PACKET_LEN,
            request_timeout_secs: REQUEST_TIMEOUT_SECS,
            ..Config::default()
        };
        let mut raw = RawSftpSession::new_with_config(stream, config);
        let version = guarded(&activity, raw.init())
            .await?
            .map_err(|e| from_client(e, "init", activity.is_closed()))?;
        let features = negotiate(&mut raw, &activity, &version.extensions).await?;
        Ok(Self {
            raw,
            activity,
            features,
        })
    }

    /// False once the stream has ended or the server stopped answering: reopen the channel.
    pub(crate) fn is_alive(&self) -> bool {
        !self.activity.is_closed()
    }

    /// The channel was given up because the server stopped answering: its connection is
    /// suspect too, so reopen on a new connection rather than on the same one.
    pub(crate) fn is_stalled(&self) -> bool {
        self.activity.is_stalled()
    }

    /// Bytes per read or write request on this channel.
    pub(crate) fn chunk_len(&self) -> u32 {
        self.features.chunk_len
    }

    pub(super) fn features(&self) -> Features {
        self.features
    }

    pub(super) fn activity(&self) -> &Arc<Activity> {
        &self.activity
    }

    pub(super) fn raw(&self) -> &RawSftpSession {
        &self.raw
    }

    /// Maps an error of a request about `path`.
    pub(super) fn error(&self, error: ClientError, path: &str) -> SftpError {
        from_client(error, path, self.activity.is_closed())
    }

    /// Waits for `request` (about `path`) unless the channel stalls or closes.
    pub(super) async fn call<T>(
        &self,
        path: &str,
        request: impl Future<Output = SftpResult<T>>,
    ) -> Result<T, SftpError> {
        guarded(&self.activity, request)
            .await?
            .map_err(|e| self.error(e, path))
    }
}

/// The features `extensions` announce; applies the server's limits to `raw`.
async fn negotiate(
    raw: &mut RawSftpSession,
    activity: &Activity,
    extensions: &HashMap<String, String>,
) -> Result<Features, SftpError> {
    let has = |name: &str| extensions.get(name).is_some_and(|v| v == "1");
    let mut chunk_len = FALLBACK_CHUNK_LEN;
    if has(LIMITS) {
        let limits = guarded(activity, raw.limits())
            .await?
            .map_err(|e| from_client(e, "limits", activity.is_closed()))?;
        let limits = Limits::from(limits);
        chunk_len = chunk_len_for(&limits);
        raw.set_limits(limits);
    }
    Ok(Features {
        posix_rename: has(POSIX_RENAME),
        reversed_symlink: extensions.keys().any(|name| name.ends_with("@openssh.com")),
        chunk_len,
    })
}

/// Waits for `request` while the channel is alive and not silent for [`STALL_TIMEOUT`]. A stall
/// gives the channel up ([`Activity::abandon`]): later requests on it fail at once.
pub(super) async fn guarded<T>(
    activity: &Activity,
    request: impl Future<Output = T>,
) -> Result<T, SftpError> {
    if activity.is_closed() {
        return Err(SftpError::Closed);
    }
    let started = Instant::now();
    let mut request = std::pin::pin!(request);
    loop {
        match tokio::time::timeout(STALL_CHECK, request.as_mut()).await {
            Ok(value) => return Ok(value),
            Err(_) if activity.is_closed() => return Err(SftpError::Closed),
            Err(_) => {
                let silent = activity.silent_since(started);
                if silent >= STALL_TIMEOUT {
                    activity.abandon();
                    return Err(SftpError::Stalled(silent.as_secs()));
                }
            }
        }
    }
}

/// The largest request both directions and the packet limit allow, at most
/// `TRANSFER_CHUNK_BYTES`; limits of zero mean "not told".
fn chunk_len_for(limits: &Limits) -> u32 {
    let mut len = TRANSFER_CHUNK_BYTES as u64;
    for limit in [limits.read_len, limits.write_len].into_iter().flatten() {
        len = len.min(limit);
    }
    if let Some(packet) = limits.packet_len {
        len = len.min(packet.saturating_sub(WRITE_FRAMING));
    }
    match u32::try_from(len) {
        Ok(0) | Err(_) => FALLBACK_CHUNK_LEN,
        Ok(len) => len,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits(packet: u64, read: Option<u64>, write: Option<u64>) -> Limits {
        Limits {
            packet_len: Some(packet),
            read_len: read,
            write_len: write,
            open_handles: None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_stall_gives_the_channel_up_so_nothing_waits_on_it_again() {
        let activity = Activity::new();
        let stalled = guarded(&activity, std::future::pending::<()>()).await;
        assert!(matches!(stalled, Err(SftpError::Stalled(_))), "{stalled:?}");
        assert!(activity.is_closed() && activity.is_stalled());
        let started = Instant::now();
        let next = guarded(&activity, std::future::pending::<()>()).await;
        assert!(matches!(next, Err(SftpError::Closed)), "{next:?}");
        assert_eq!(started.elapsed(), Duration::ZERO, "fails at once");
    }

    #[test]
    fn requests_fit_the_server_limits() {
        let openssh = limits(256 * 1024, Some(261_120), Some(261_120));
        assert_eq!(chunk_len_for(&openssh), 261_120);
        let generous = limits(4 << 20, Some(4 << 20), Some(4 << 20));
        assert_eq!(chunk_len_for(&generous), TRANSFER_CHUNK_BYTES as u32);
        assert_eq!(chunk_len_for(&limits(1024, Some(400), None)), 400);
        assert_eq!(
            chunk_len_for(&limits(64 * 1024, None, None)),
            64 * 1024 - 512
        );
        assert_eq!(chunk_len_for(&limits(100, None, None)), FALLBACK_CHUNK_LEN);
    }
}
