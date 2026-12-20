//! A remote shell across reconnects of its SSH session: the view shows the session state and
//! opens a new shell once the session is back (the old channel died with the connection).

use super::{ShellState, TerminalView};
use crate::shell::session_state;
use gpui::{Context, Window};
use moorline_api::event::SessionState;
use rust_i18n::t;
use std::time::{Duration, Instant};

/// Shortest time between two automatic reopens (a shell that dies at once must not loop).
const AUTO_REOPEN_INTERVAL: Duration = Duration::from_secs(5);

impl TerminalView {
    /// A session state event for this terminal's session.
    pub(super) fn session_changed(
        &mut self,
        state: SessionState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match state {
            SessionState::Connected => {
                let waiting = matches!(
                    self.state,
                    ShellState::Reconnecting | ShellState::Exited { code: None }
                );
                if self.shell.saw_reconnect && waiting {
                    self.reopen_after_reconnect(window, cx);
                }
            }
            SessionState::Disconnected { .. } => {
                if self.state == ShellState::Reconnecting {
                    self.set_state(ShellState::Exited { code: None }, cx);
                }
            }
            SessionState::Reconnecting { .. }
            | SessionState::Connecting { .. }
            | SessionState::Authenticating => {
                self.shell.saw_reconnect = true;
                if self.state.is_running() {
                    self.set_state(ShellState::Reconnecting, cx);
                }
            }
        }
    }

    pub(super) fn reopen_after_reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        if self
            .shell
            .last_auto_reopen
            .is_some_and(|last| now.duration_since(last) < AUTO_REOPEN_INTERVAL)
        {
            self.set_state(ShellState::Exited { code: None }, cx);
            return;
        }
        self.shell.last_auto_reopen = Some(now);
        let note = format!("\r\n\x1b[2m{}\x1b[0m\r\n", t!("note.reconnected"));
        self.model.advance(note.as_bytes());
        self.start_shell(window, cx);
    }

    pub(super) fn current_session_state(&self) -> Option<SessionState> {
        let session = self.session()?;
        session_state(self.core.sessions.as_ref(), session)
    }
}
