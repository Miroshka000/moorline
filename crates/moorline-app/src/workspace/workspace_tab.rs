use crate::hosts::{HostDirectory, host_color};
use crate::layout::{PaneGrid, PaneId};
use crate::settings_ui::SettingsView;
use crate::terminal::{PaneState, TerminalPane, TerminalTarget};
use gpui::{AnyView, App, Entity, FocusHandle, Focusable as _, Hsla};
use gpui_component::ActiveTheme as _;
use moorline_api::agent::AgentMode;
use moorline_api::event::SessionState;
use moorline_api::ids::HostId;
use rust_i18n::t;
use std::collections::HashMap;

/// What a pane shows.
#[derive(Clone)]
pub enum PaneContent {
    Terminal(Entity<TerminalPane>),
    Settings(Entity<SettingsView>),
}

impl PaneContent {
    /// The pane's view, to draw it.
    pub fn view(&self) -> AnyView {
        match self {
            Self::Terminal(pane) => pane.clone().into(),
            Self::Settings(settings) => settings.clone().into(),
        }
    }

    /// Where the keyboard goes when the pane is focused.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Terminal(pane) => pane.focus_handle(cx),
            Self::Settings(settings) => settings.focus_handle(cx),
        }
    }

    /// The terminal, when the pane shows one.
    pub fn terminal(&self) -> Option<&Entity<TerminalPane>> {
        match self {
            Self::Terminal(pane) => Some(pane),
            Self::Settings(_) => None,
        }
    }
}

/// One tab: a grid of panes.
pub struct WorkspaceTab {
    /// Where the panes are and which one has focus.
    pub grid: PaneGrid,
    /// What each pane of the grid shows.
    pub panes: HashMap<PaneId, PaneContent>,
}

impl WorkspaceTab {
    /// A tab with one pane.
    pub fn new(pane: PaneId, content: PaneContent) -> Self {
        Self {
            grid: PaneGrid::new(pane),
            panes: HashMap::from([(pane, content)]),
        }
    }

    /// What the focused pane shows.
    pub fn focused(&self) -> Option<&PaneContent> {
        self.panes.get(&self.grid.focused())
    }

    /// The settings tab (its only pane shows the settings).
    pub fn is_settings(&self) -> bool {
        matches!(self.focused(), Some(PaneContent::Settings(_)))
    }

    /// The host of the focused pane, if it is a terminal on a saved host.
    pub fn host(&self, cx: &App) -> Option<HostId> {
        match self.focused()?.terminal()?.read(cx).target() {
            TerminalTarget::Host(host) => Some(*host),
            TerminalTarget::Local => None,
        }
    }
}

/// How the session of a tab looks on the tab strip and in the status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    Live,
    Busy,
    Down,
    /// Not a session: settings, a local shell.
    None,
}

/// What the tab strip shows for a tab.
pub struct TabInfo {
    pub title: String,
    pub color: Option<Hsla>,
    pub liveness: Liveness,
    pub host: Option<HostId>,
    pub mode: Option<AgentMode>,
}

impl TabInfo {
    /// What the strip shows for `tab`.
    pub fn of(tab: &WorkspaceTab, directory: &HostDirectory, cx: &App) -> Self {
        let Some(PaneContent::Terminal(pane)) = tab.focused() else {
            return Self {
                title: t!("tabs.settings").into_owned(),
                color: None,
                liveness: Liveness::None,
                host: None,
                mode: None,
            };
        };
        let pane = pane.read(cx);
        let liveness = liveness(pane.state(), pane.session_state());
        match pane.target() {
            TerminalTarget::Local => Self {
                title: t!("tabs.local").into_owned(),
                color: None,
                liveness,
                host: None,
                mode: None,
            },
            TerminalTarget::Host(id) => {
                let host = directory.host(*id);
                Self {
                    title: host.map_or_else(|| pane.title().to_owned(), |h| h.label.clone()),
                    color: host.map(|h| host_color(h, cx)),
                    liveness,
                    host: Some(*id),
                    mode: host.map(|h| h.agent_mode),
                }
            }
        }
    }

    /// The color of the session dot.
    pub fn liveness_color(&self, cx: &App) -> Hsla {
        let theme = cx.theme();
        match self.liveness {
            Liveness::Live => theme.success,
            Liveness::Busy => theme.warning,
            Liveness::Down => theme.danger,
            Liveness::None => theme.muted_foreground,
        }
    }
}

/// A pane's state as one of four looks: a reconnect or a fresh connect is "busy".
pub fn liveness(state: &PaneState, session: Option<&SessionState>) -> Liveness {
    match (state, session) {
        (PaneState::Opening, _) => Liveness::Busy,
        (PaneState::Failed(_) | PaneState::Ended(_), _) => Liveness::Down,
        (PaneState::Live, None) => Liveness::None,
        (PaneState::Live, Some(SessionState::Connected)) => Liveness::Live,
        (PaneState::Live, Some(SessionState::Disconnected { .. })) => Liveness::Down,
        (PaneState::Live, Some(_)) => Liveness::Busy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnecting_sessions_look_busy_and_dropped_ones_down() {
        let live = PaneState::Live;
        assert_eq!(
            liveness(&live, Some(&SessionState::Connected)),
            Liveness::Live
        );
        assert_eq!(
            liveness(&live, Some(&SessionState::Reconnecting { attempt: 1 })),
            Liveness::Busy
        );
        assert_eq!(
            liveness(&live, Some(&SessionState::Disconnected { reason: None })),
            Liveness::Down
        );
        assert_eq!(
            liveness(&live, None),
            Liveness::None,
            "a local shell has no session"
        );
        assert_eq!(liveness(&PaneState::Opening, None), Liveness::Busy);
        assert_eq!(liveness(&PaneState::Ended(Some(0)), None), Liveness::Down);
    }
}
