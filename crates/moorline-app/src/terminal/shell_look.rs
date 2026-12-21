use moorline_ui_panels::look::LineState;
use moorline_ui_term::ShellState;

/// How a terminal's shell looks on its line. A shell on this computer has no session, but it runs
/// or it ended just the same.
pub fn shell_line(state: &ShellState) -> LineState {
    match state {
        ShellState::Starting | ShellState::Reconnecting => LineState::Busy,
        ShellState::Running => LineState::Live,
        ShellState::Exited { .. } | ShellState::Failed { .. } => LineState::Down,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shells_look_live_busy_or_down() {
        assert_eq!(shell_line(&ShellState::Running), LineState::Live);
        assert_eq!(shell_line(&ShellState::Starting), LineState::Busy);
        assert_eq!(shell_line(&ShellState::Reconnecting), LineState::Busy);
        let ended = ShellState::Exited { code: Some(0) };
        assert_eq!(shell_line(&ended), LineState::Down);
        let failed = ShellState::Failed {
            message: "refused".to_owned(),
        };
        assert_eq!(shell_line(&failed), LineState::Down);
    }
}
