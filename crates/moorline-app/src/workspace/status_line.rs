use super::{FocusApprovals, Workspace};
use crate::agent_modes::{MODES, mode_label};
use crate::status::format_bytes;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};
use rust_i18n::t;

/// Height of the status line.
const LINE_HEIGHT: f32 = 26.;

/// The bottom line: sessions, transfers with progress, waiting agent requests and the agent
/// mode of the focused host (a click changes it).
pub fn render_status_line(workspace: &Workspace, cx: &mut Context<Workspace>) -> impl IntoElement {
    let sessions = workspace.sessions;
    let transfers = workspace.transfers;
    let waiting = workspace.feed.read(cx).pending().len();
    let focused_host = workspace
        .tabs
        .active()
        .and_then(|tab| tab.host(cx))
        .and_then(|host| workspace.directory.read(cx).host(host).cloned());
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let mut left = vec![t!("status.connected", count = sessions.connected).into_owned()];
    if sessions.connecting > 0 {
        left.push(t!("status.connecting", count = sessions.connecting).into_owned());
    }
    if sessions.reconnecting > 0 {
        left.push(t!("status.reconnecting", count = sessions.reconnecting).into_owned());
    }
    let transfer_text = (transfers.active > 0).then(|| {
        let percent = transfers
            .percent()
            .map_or_else(String::new, |p| format!(" · {p}%"));
        t!(
            "status.transfers",
            count = transfers.active,
            progress = percent,
            speed = format_bytes(transfers.bytes_per_sec)
        )
        .into_owned()
    });
    let mode_menu = focused_host.map(|host| {
        let workspace = cx.weak_entity();
        let current = host.agent_mode;
        let id = host.id;
        Button::new("status-agent-mode")
            .label(t!("status.agent_mode", mode = mode_label(current)).into_owned())
            .ghost()
            .xsmall()
            .dropdown_menu(move |menu, _, _| {
                MODES.iter().fold(menu, |menu, mode| {
                    let workspace = workspace.clone();
                    let mode = *mode;
                    menu.item(
                        PopupMenuItem::new(mode_label(mode))
                            .checked(mode == current)
                            .on_click(move |_, window, cx| {
                                let _gone = workspace.update(cx, |this, cx| {
                                    this.set_mode(id, mode, window, cx);
                                });
                            }),
                    )
                })
            })
    });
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
        .text_color(muted)
        .child(div().child(left.join(" · ")))
        .children(transfer_text.map(|text| div().child(text)))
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
        .children(mode_menu)
}
