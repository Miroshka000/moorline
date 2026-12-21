use gpui::{App, Hsla};
use gpui_component::ActiveTheme as _;
use moorline_ui_term::{ShellState, TerminalSource};

/// How a session looks on the tab strip, in the host column and in the status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    Live,
    /// Connecting, starting or reconnecting.
    Busy,
    Down,
    /// Not a session: settings, a page, a local shell that runs.
    None,
}

impl Liveness {
    /// The color of the state dot.
    pub fn color(self, cx: &App) -> Hsla {
        let theme = cx.theme();
        match self {
            Self::Live => theme.success,
            Self::Busy => theme.warning,
            Self::Down => theme.danger,
            Self::None => theme.muted_foreground,
        }
    }
}

/// A terminal's shell as one of the four looks. A local shell that runs is not a session.
pub fn liveness(state: &ShellState, source: &TerminalSource) -> Liveness {
    match state {
        ShellState::Starting | ShellState::Reconnecting => Liveness::Busy,
        ShellState::Exited { .. } | ShellState::Failed { .. } => Liveness::Down,
        ShellState::Running => match source {
            TerminalSource::Host(_) => Liveness::Live,
            TerminalSource::Local { .. } => Liveness::None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::HostId;

    #[test]
    fn shells_look_live_busy_or_down() {
        let host = TerminalSource::Host(HostId::new());
        let local = TerminalSource::local();
        assert_eq!(liveness(&ShellState::Running, &host), Liveness::Live);
        assert_eq!(liveness(&ShellState::Reconnecting, &host), Liveness::Busy);
        assert_eq!(liveness(&ShellState::Starting, &local), Liveness::Busy);
        assert_eq!(
            liveness(&ShellState::Running, &local),
            Liveness::None,
            "a local shell has no session"
        );
        let ended = ShellState::Exited { code: Some(0) };
        assert_eq!(liveness(&ended, &host), Liveness::Down);
        let failed = ShellState::Failed {
            message: "refused".to_owned(),
        };
        assert_eq!(liveness(&failed, &local), Liveness::Down);
    }
}
