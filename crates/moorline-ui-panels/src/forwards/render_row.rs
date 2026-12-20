//! The text of a forward's row: where it goes, its traffic and owner, and its state.

use super::rows::{ForwardRow, describe};
use super::view::ForwardsPanel;
use crate::common::format;
use gpui::{Context, IntoElement, ParentElement, Styled, div};
use gpui_component::ActiveTheme;
use moorline_api::forward::ForwardState;
use rust_i18n::t;

impl ForwardsPanel {
    /// Host, route, traffic, who opened it, until when, auto start.
    pub(super) fn details(&self, row: &ForwardRow) -> Vec<String> {
        let mut details = vec![self.host_label(row.host())];
        if row.spec.label.is_some() {
            details.push(describe(&row.spec.kind));
        }
        if let Some(live) = &row.live {
            details.push(t!("forwards.connections", count = live.active_connections).into_owned());
            details.push(format!(
                "↓ {} ↑ {}",
                format::bytes(live.bytes_in),
                format::bytes(live.bytes_out)
            ));
        }
        if let Some(client) = &row.spec.created_by {
            details.push(t!("forwards.by_agent", client = client).into_owned());
        }
        if let Some(expires) = row.spec.expires_at {
            details.push(t!("forwards.until", time = format::date(expires)).into_owned());
        }
        if row.spec.auto_start {
            details.push(t!("forwards.auto").into_owned());
        }
        details
    }
}

/// The state as one short word in its color: running green, failed red, the rest muted.
pub(super) fn state_label(row: &ForwardRow, cx: &Context<ForwardsPanel>) -> impl IntoElement {
    let theme = cx.theme();
    let (text, color) = match row.live.as_ref().map(|live| &live.state) {
        Some(ForwardState::Listening { bound_port }) => (
            t!("forwards.listening", port = bound_port).into_owned(),
            theme.success,
        ),
        Some(ForwardState::Starting) => {
            (t!("forwards.starting").into_owned(), theme.muted_foreground)
        }
        Some(ForwardState::Failed { error }) => (
            t!("forwards.failed", error = error).into_owned(),
            theme.danger,
        ),
        Some(ForwardState::Stopped) | None => {
            (t!("forwards.stopped").into_owned(), theme.muted_foreground)
        }
    };
    div().flex_none().text_sm().text_color(color).child(text)
}
