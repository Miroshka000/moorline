//! The bar between the tabs and a terminal: where the shell runs, what agents may do there, and
//! the panels of the host, one click away.

use super::{Workspace, agent_mode_button};
use crate::agent_modes::mode_label;
use crate::side_panel::PanelKind;
use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_api::model::Host;
use moorline_ui_panels::look::{CopyText, SwitchNames, host_address, mono_text};
use moorline_ui_panels::ssh_command;
use moorline_ui_term::{ShellState, TerminalView};
use rust_i18n::t;

/// Height of the bar.
const BAR_HEIGHT: f32 = 34.;
/// From this width of the window on the bar tells how the host is reached and what runs there.
const ROOM_FOR_FACTS: Pixels = px(960.);

/// The bar of the active terminal tab; pages have none.
pub(super) fn render_host_bar(
    workspace: &Workspace,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    let terminal = workspace.focused_content()?.terminal()?.clone();
    let host = workspace
        .terminal_host(cx)
        .and_then(|id| workspace.directory.read(cx).host(id).cloned());
    let state = state_text(terminal.read(cx));
    let bar = h_flex()
        .h(px(BAR_HEIGHT))
        .flex_none()
        .w_full()
        .pl_3()
        .gap_4()
        .text_xs()
        .border_b_1()
        .border_color(cx.theme().border);
    let quiet = cx.theme().muted_foreground;
    let Some(host) = host else {
        return Some(
            bar.child(t!("host_bar.local").into_owned())
                .children(state.map(|text| div().text_color(quiet).child(text)))
                .into_any_element(),
        );
    };
    // In a narrow window the names of the panels need the room more.
    let facts = match window.viewport_size().width >= ROOM_FOR_FACTS {
        true => facts(&host, workspace, cx),
        false => String::new(),
    };
    let bar = bar
        .child(address(&host, workspace, cx))
        .child(match state {
            Some(text) => div().flex_none().child(text),
            None => div().min_w_0().truncate().text_color(quiet).child(facts),
        })
        .child(agent_mode_button(
            "host-agent-mode",
            t!(
                "host_bar.agent",
                mode = mode_label(host.agent_mode).to_lowercase()
            )
            .into_owned(),
            host.id,
            host.agent_mode,
            cx,
        ))
        .child(div().flex_1())
        .child(panel_switch(workspace, cx));
    Some(bar.into_any_element())
}

/// `deploy@10.0.1.11:2222`; a click copies the `ssh` command that goes there.
fn address(host: &Host, workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let address = host_address(host);
    match ssh_command(host, workspace.directory.read(cx).hosts()) {
        Some(command) => {
            let tip = t!("host_bar.copy", command = command).into_owned();
            let said = t!("host_bar.copied").into_owned();
            CopyText::new("host-address", address, command, tip, said).into_any_element()
        }
        None => mono_text(address, cx).flex_none().into_any_element(),
    }
}

/// `via bastion · Debian GNU/Linux 13`: how the host is reached and what runs there.
fn facts(host: &Host, workspace: &Workspace, cx: &Context<Workspace>) -> String {
    let directory = workspace.directory.read(cx);
    let jumps: Vec<&str> = host
        .jump_hosts
        .iter()
        .filter_map(|id| directory.host(*id))
        .map(|jump| jump.label.as_str())
        .collect();
    let via =
        (!jumps.is_empty()).then(|| t!("host_bar.via", hosts = jumps.join(" → ")).into_owned());
    let os = directory
        .session(host.id)
        .and_then(|session| session.remote_os.clone());
    via.into_iter().chain(os).collect::<Vec<_>>().join(" · ")
}

/// What the shell is busy with; nothing while it runs or once it ended (the terminal says that).
fn state_text(terminal: &TerminalView) -> Option<String> {
    match terminal.state() {
        ShellState::Starting => Some(t!("host_bar.connecting").into_owned()),
        ShellState::Reconnecting => Some(t!("host_bar.reconnecting").into_owned()),
        ShellState::Running | ShellState::Exited { .. } | ShellState::Failed { .. } => None,
    }
}

/// SFTP, ports, Docker, logs and snippets of the host: a click opens the panel on that page,
/// a click on the open one closes it. Tests find each as `panel-<key>`.
fn panel_switch(workspace: &Workspace, cx: &mut Context<Workspace>) -> Div {
    let open = workspace.panel.open.then_some(workspace.panel.kind);
    let names = PanelKind::ALL
        .into_iter()
        .fold(SwitchNames::new(cx), |names, kind| {
            let key = kind.key();
            let pick = cx.listener(move |this, _, _, cx| this.pick_panel(kind, cx));
            names.name(key, kind.title(), open == Some(kind), cx, move |name| {
                name.debug_selector(move || format!("panel-{key}"))
                    .on_click(pick)
            })
        });
    names.finish().pr_0p5()
}
