//! A host named on a page: its line and its label.

use crate::look::{LineState, best_sessions, host_color, host_mark};
use gpui::{App, Div, ParentElement as _, Styled as _, div};
use gpui_component::h_flex;
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use moorline_api::ssh::SessionInfo;
use std::collections::HashMap;

/// How the lines of hosts look right now. Read anew for every drawing (a cheap read); a page that
/// draws them redraws on `SessionState` events.
pub struct HostLines(HashMap<HostId, SessionInfo>);

impl HostLines {
    /// The lines as the sessions are now.
    pub fn now(core: &Core) -> Self {
        Self(best_sessions(core.sessions.sessions()))
    }

    fn of(&self, host: HostId) -> LineState {
        self.0
            .get(&host)
            .map_or(LineState::Idle, |session| LineState::from(&session.state))
    }

    /// The line of `host` and its name.
    pub fn name(&self, host: &Host, cx: &App) -> Div {
        h_flex()
            .min_w_0()
            .gap_2()
            .child(host_mark(host_color(host, cx), self.of(host.id)))
            .child(div().min_w_0().truncate().child(host.label.clone()))
    }
}
