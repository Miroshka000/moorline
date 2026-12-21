//! Reading a log on the host: the journal by `journalctl`, files over SFTP.

use super::log_source::{LogSource, TAIL_BYTES, tail_lines};
use moorline_api::core::Core;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::shell::RemotePath;
use moorline_api::ssh::{ConnectOptions, ExecRequest, SessionLease};
use moorline_api::{KError, KResult};
use std::collections::BTreeMap;
use std::time::Duration;

/// A journal read may take this long before it is cut off.
const READ_TIMEOUT_SECS: u64 = 30;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Output kept from `journalctl`.
const MAX_OUTPUT_BYTES: usize = 512 * 1024;

/// Reads the tail of `source` on the kept session, or on a new one (sharing the host's live
/// session) when the kept one has ended or ends during the read.
pub(super) async fn read_log(
    core: Core,
    host: HostId,
    lease: Option<SessionLease>,
    source: LogSource,
) -> KResult<(SessionLease, String)> {
    let lease = match lease.filter(|lease| is_live(&core, lease.id)) {
        Some(lease) => lease,
        None => connect(&core, host).await?,
    };
    match read_source(&core, &lease, &source).await {
        Err(KError::Disconnected) => {
            let lease = connect(&core, host).await?;
            let text = read_source(&core, &lease, &source).await?;
            Ok((lease, text))
        }
        text => Ok((lease, text?)),
    }
}

/// Whether `session` is still listed and not over.
fn is_live(core: &Core, session: SessionId) -> bool {
    core.sessions
        .sessions()
        .iter()
        .any(|info| info.id == session && !matches!(info.state, SessionState::Disconnected { .. }))
}

async fn connect(core: &Core, host: HostId) -> KResult<SessionLease> {
    let options = ConnectOptions {
        reuse: true,
        timeout: Some(CONNECT_TIMEOUT),
        initiator: None,
    };
    core.sessions.connect(host, options).await
}

async fn read_source(core: &Core, lease: &SessionLease, source: &LogSource) -> KResult<String> {
    match (source, source.command()) {
        (LogSource::File(path), _) => read_file_tail(core, lease, path).await,
        (_, Some(command)) => read_journal(core, lease, command?).await,
        (_, None) => Ok(String::new()),
    }
}

async fn read_journal(core: &Core, lease: &SessionLease, command: String) -> KResult<String> {
    let request = ExecRequest {
        command,
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        timeout_secs: Some(READ_TIMEOUT_SECS),
        pty: false,
        max_output_bytes: Some(MAX_OUTPUT_BYTES),
    };
    let output = core.sessions.exec(lease.id, request).await?;
    if output.exit_code == Some(0) {
        return Ok(output.stdout.trim_end().to_owned());
    }
    let detail = if output.stderr.trim().is_empty() {
        format!("exit {:?}", output.exit_code)
    } else {
        output.stderr.trim().to_owned()
    };
    Err(KError::Remote(detail))
}

async fn read_file_tail(core: &Core, lease: &SessionLease, path: &RemotePath) -> KResult<String> {
    let fs = core.fs.fs(lease.id).await?;
    let size = fs.stat(path.as_str()).await?.size;
    let offset = size.saturating_sub(TAIL_BYTES);
    let bytes = fs.read_range(path.as_str(), offset, size - offset).await?;
    Ok(tail_lines(&bytes, offset))
}
