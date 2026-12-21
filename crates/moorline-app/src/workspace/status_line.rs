use super::{FocusApprovals, Workspace, agent_mode_button};
use crate::agent_modes::mode_label;
use crate::status::{SessionCounts, TransferTotals, format_bytes};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex};
use rust_i18n::t;

/// Height of the status line.
const LINE_HEIGHT: f32 = 26.;

/// The bottom line: sessions, transfers with progress, waiting agent requests and the agent
/// mode of the focused host (a click changes it).
pub fn render_status_line(workspace: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let waiting = workspace.feed.read(cx).pending_count();
    let focused_host = workspace
        .tabs
        .active()
        .and_then(|tab| tab.host(cx))
        .and_then(|host| workspace.directory.read(cx).host(host).cloned());
    let mode = focused_host.map(|host| {
        let label = t!("status.agent_mode", mode = mode_label(host.agent_mode)).into_owned();
        agent_mode_button("status-agent-mode", label, host.id, host.agent_mode, cx)
    });
    let theme = cx.theme();
    h_flex()
        .id("status-line")
        .h(px(LINE_HEIGHT))
        .flex_none()
        .w_full()
        .gap_4()
        .px_3()
        .text_xs()
        .bg(theme.status_bar)
        .border_t_1()
        .border_color(theme.status_bar_border)
        .text_color(theme.muted_foreground)
        .child(div().child(sessions_text(workspace.sessions)))
        .children(transfers_text(workspace.transfers).map(|text| div().child(text)))
        .child(div().flex_1())
        .when(waiting > 0, |line| {
            line.child(
                div()
                    .id("status-waiting")
                    .cursor_pointer()
                    .text_color(theme.warning)
                    .child(t!("status.waiting", count = waiting).into_owned())
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(FocusApprovals), cx)),
            )
        })
        .children(mode)
}

/// `2 connected · 1 reconnecting`: every state that has sessions, connected always.
fn sessions_text(sessions: SessionCounts) -> String {
    let mut parts = vec![t!("status.connected", count = sessions.connected).into_owned()];
    if sessions.connecting > 0 {
        parts.push(t!("status.connecting", count = sessions.connecting).into_owned());
    }
    if sessions.reconnecting > 0 {
        parts.push(t!("status.reconnecting", count = sessions.reconnecting).into_owned());
    }
    if sessions.disconnected > 0 {
        parts.push(t!("status.disconnected", count = sessions.disconnected).into_owned());
    }
    parts.join(" · ")
}

/// `2 transfers · 40% · 3 files · 1.2 MB/s` while any transfer is queued or running.
fn transfers_text(transfers: TransferTotals) -> Option<String> {
    (transfers.active > 0).then(|| {
        let percent = transfers
            .percent()
            .map_or_else(String::new, |p| format!(" · {p}%"));
        t!(
            "status.transfers",
            count = transfers.active,
            progress = percent,
            files = transfers.files_in_flight,
            speed = format_bytes(transfers.bytes_per_sec)
        )
        .into_owned()
    })
}
