//! Starting the shell behind a view: a local shell, or a shell on the host's shared session.
//! Runs on the tokio runtime (the backends need one).

use crate::view::TerminalSource;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{ConnectOptions, PtyRequest, SessionLease, SessionManager, ShellHandle};
use moorline_api::term::TermSize;
use std::collections::BTreeMap;

/// `TERM` the remote sees.
const TERM: &str = "xterm-256color";

/// A started shell and the session lease that keeps a remote one alive.
pub(crate) struct OpenedShell {
    pub handle: ShellHandle,
    pub lease: Option<SessionLease>,
}

/// The pty request for a grid of `size`.
pub(crate) fn pty_request(size: TermSize) -> PtyRequest {
    PtyRequest {
        term: TERM.to_owned(),
        cols: size.cols,
        rows: size.rows,
        pixel_width: size.cols.saturating_mul(size.cell_width_px),
        pixel_height: size.rows.saturating_mul(size.cell_height_px),
        env: BTreeMap::from([("COLORTERM".to_owned(), "truecolor".to_owned())]),
    }
}

/// Starts the shell of `source`. A remote shell reuses `lease` while its session is up and
/// connects (sharing the host's session with other tabs) otherwise.
pub(crate) async fn open_shell(
    core: Core,
    source: TerminalSource,
    lease: Option<SessionLease>,
    pty: PtyRequest,
) -> KResult<OpenedShell> {
    match source {
        TerminalSource::Local { program, cwd } => Ok(OpenedShell {
            handle: core.local_shells.spawn(pty, program, cwd).await?,
            lease: None,
        }),
        TerminalSource::Host(host) => {
            let lease = live_lease(core.sessions.as_ref(), host, lease).await?;
            let handle = core.sessions.open_shell(lease.id, pty).await?;
            Ok(OpenedShell {
                handle,
                lease: Some(lease),
            })
        }
    }
}

async fn live_lease(
    sessions: &dyn SessionManager,
    host: HostId,
    lease: Option<SessionLease>,
) -> KResult<SessionLease> {
    match lease {
        Some(lease) if session_state(sessions, lease.id) == Some(SessionState::Connected) => {
            Ok(lease)
        }
        _ => {
            let options = ConnectOptions {
                reuse: true,
                ..ConnectOptions::default()
            };
            sessions.connect(host, options).await
        }
    }
}

/// Current state of `session`, if the manager still knows it.
pub(crate) fn session_state(
    sessions: &dyn SessionManager,
    session: SessionId,
) -> Option<SessionState> {
    sessions
        .sessions()
        .into_iter()
        .find(|info| info.id == session)
        .map(|info| info.state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fake_core;
    use moorline_testkit::fixtures::ids::WEB_1;

    fn size() -> TermSize {
        TermSize {
            cols: 100,
            rows: 30,
            cell_width_px: 8,
            cell_height_px: 16,
        }
    }

    #[test]
    fn pty_request_carries_the_grid() {
        let pty = pty_request(size());
        assert_eq!(
            (pty.cols, pty.rows, pty.pixel_width, pty.pixel_height),
            (100, 30, 800, 480)
        );
        assert_eq!(pty.term, TERM);
    }

    #[tokio::test]
    async fn remote_shells_share_a_live_lease_and_local_ones_have_none() {
        let core = fake_core();
        let remote = open_shell(core.clone(), WEB_1.into(), None, pty_request(size()))
            .await
            .unwrap();
        let lease = remote.lease.clone().unwrap();
        assert_eq!(remote.handle.session, Some(lease.id));
        let again = open_shell(
            core.clone(),
            WEB_1.into(),
            Some(lease.clone()),
            pty_request(size()),
        )
        .await
        .unwrap();
        assert_eq!(again.lease.unwrap().id, lease.id);

        let local = open_shell(core, TerminalSource::local(), None, pty_request(size()))
            .await
            .unwrap();
        assert!(local.lease.is_none());
        assert_eq!(local.handle.session, None);
    }
}
