use super::*;
use crate::layout::{Direction, SplitAxis};
use crate::palette::PaletteScope;
use crate::sections::Section;
use gpui::{Context, Div, InteractiveElement as _, Stateful, prelude::FluentBuilder as _};
use moorline_ui_term::TerminalSource;

impl Workspace {
    /// Registers every workspace action on the root element.
    pub(super) fn bind_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let root = bind_layout_actions(root, cx);
        let root = bind_page_actions(root, cx);
        bind_command_actions(root, cx).map(|root| bind_demo(root, cx))
    }
}

/// Tabs, splits and focus.
fn bind_layout_actions(root: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    root.on_action(
        cx.listener(|this, _: &SplitRight, window, cx| this.split(SplitAxis::Right, window, cx)),
    )
    .on_action(
        cx.listener(|this, _: &SplitDown, window, cx| this.split(SplitAxis::Down, window, cx)),
    )
    .on_action(cx.listener(|this, _: &ClosePane, window, cx| this.close_pane(window, cx)))
    .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
        if let Some(index) = this.tabs.active_index() {
            this.close_tab(index, window, cx);
        }
    }))
    .on_action(cx.listener(|this, _: &NextTab, window, cx| {
        this.tabs.select_next();
        this.focus_active(window, cx);
    }))
    .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
        this.tabs.select_previous();
        this.focus_active(window, cx);
    }))
    .on_action(cx.listener(|this, action: &ActivateTab, window, cx| {
        if this.tabs.select_number(action.number) {
            this.focus_active(window, cx);
        }
    }))
    .on_action(cx.listener(|this, _: &FocusLeft, w, cx| this.move_focus(Direction::Left, w, cx)))
    .on_action(cx.listener(|this, _: &FocusRight, w, cx| this.move_focus(Direction::Right, w, cx)))
    .on_action(cx.listener(|this, _: &FocusUp, w, cx| this.move_focus(Direction::Up, w, cx)))
    .on_action(cx.listener(|this, _: &FocusDown, w, cx| this.move_focus(Direction::Down, w, cx)))
}

/// The pages of the left column, the host editor and the import.
fn bind_page_actions(root: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    root.on_action(cx.listener(|this, _: &OpenSftp, w, cx| this.open_sftp(None, w, cx)))
        .on_action(cx.listener(|this, _: &OpenKeys, w, cx| this.open_section(Section::Keys, w, cx)))
        .on_action(
            cx.listener(|this, _: &OpenForwards, w, cx| {
                this.open_section(Section::Forwards, w, cx)
            }),
        )
        .on_action(
            cx.listener(|this, _: &OpenSnippets, w, cx| {
                this.open_section(Section::Snippets, w, cx)
            }),
        )
        .on_action(cx.listener(|this, _: &OpenKnownHosts, w, cx| {
            this.open_section(Section::KnownHosts, w, cx)
        }))
        .on_action(
            cx.listener(|this, _: &OpenJournal, w, cx| this.open_section(Section::Journal, w, cx)),
        )
        .on_action(cx.listener(|this, _: &NewHost, w, cx| this.open_host_editor(None, w, cx)))
        .on_action(cx.listener(|this, _: &ImportSshConfig, w, cx| this.open_import(w, cx)))
}

/// Everything else: palette, hosts, settings, panels, the vault.
fn bind_command_actions(root: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    root.on_action(cx.listener(|this, _: &TogglePalette, window, cx| {
        this.toggle_palette(PaletteScope::Everything, window, cx);
    }))
    .on_action(cx.listener(|this, _: &QuickConnect, window, cx| {
        this.toggle_palette(PaletteScope::Hosts, window, cx);
    }))
    .on_action(cx.listener(|this, _: &NextAgentMode, w, cx| this.next_agent_mode(w, cx)))
    .on_action(cx.listener(|this, _: &OpenSettings, w, cx| this.open_settings(false, w, cx)))
    .on_action(cx.listener(|this, _: &OpenAgentSettings, w, cx| this.open_settings(true, w, cx)))
    .on_action(cx.listener(|this, _: &NewLocalTerminal, window, cx| {
        this.close_palette(window, cx);
        this.open_terminal(TerminalSource::local(), window, cx);
    }))
    .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
        this.sidebar
            .update(cx, |sidebar, cx| sidebar.toggle_collapsed(cx));
    }))
    .on_action(cx.listener(|this, _: &ToggleContextPanel, _, cx| this.toggle_context_panel(cx)))
    .on_action(cx.listener(|this, _: &FocusApprovals, w, cx| this.focus_approvals(w, cx)))
    .on_action(cx.listener(|this, _: &LockVault, window, cx| this.lock_vault(window, cx)))
    .on_action(cx.listener(|this, action: &ConnectHost, window, cx| {
        this.open_host(action.host, window, cx);
    }))
    .on_action(cx.listener(|this, action: &InsertSnippet, window, cx| {
        this.insert_snippet(action.snippet, window, cx);
    }))
}

/// Fake builds: the demo action sends two requests to the fake agent service.
#[cfg(feature = "fake")]
fn bind_demo(root: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    root.on_action(cx.listener(|_, _: &DemoAgentRequests, _, cx| demo_agent_requests(cx)))
}

#[cfg(not(feature = "fake"))]
fn bind_demo(root: Stateful<Div>, _: &mut Context<Workspace>) -> Stateful<Div> {
    root
}

/// A command with a grant on offer (with a bidi override and a newline to escape) and a
/// Dangerous one without: what the approval feed looks like with both kinds.
#[cfg(feature = "fake")]
fn demo_agent_requests(cx: &mut gpui::App) {
    use crate::services::Services;
    use moorline_api::agent::{CallContext, ExecReq};
    let exec = |host: &str, command: &str, sudo: bool| ExecReq {
        host: host.to_owned(),
        command: command.to_owned(),
        cwd: None,
        timeout_secs: 30,
        background_after_secs: 30,
        sudo,
        stdin: None,
    };
    let requests = [
        exec("web-2", "echo safe\u{202e}fdsa\nls /srv", false),
        exec("web-1", "systemctl restart nginx", true),
    ];
    let agent = Services::core(cx).agent;
    for request in requests {
        let agent = agent.clone();
        Services::spawn(cx, async move {
            let client = CallContext {
                client: "claude-code".to_owned(),
            };
            if let Err(error) = agent.exec(&client, request).await {
                tracing::info!(%error, "demo agent request ended");
            }
        });
    }
}
