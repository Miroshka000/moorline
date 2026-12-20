use super::*;
use crate::agent_modes::{next_mode, request_host_mode};
use crate::confirm::show_error;
use crate::layout::{Direction, PaneId, SplitAxis};
use crate::palette::{CommandPalette, PaletteScope};
use crate::services::Services;
use crate::settings_ui::SettingsView;
use crate::terminal::{TerminalPane, TerminalTarget};
use gpui::{
    AppContext as _, Context, Div, Focusable as _, InteractiveElement as _, Stateful, Window,
    prelude::FluentBuilder as _,
};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{HostId, SnippetId};
use rust_i18n::t;

impl Workspace {
    /// Registers every workspace action on the root element.
    pub(super) fn bind_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.on_action(cx.listener(|this, _: &TogglePalette, window, cx| {
            this.toggle_palette(PaletteScope::Everything, window, cx);
        }))
        .on_action(cx.listener(|this, _: &QuickConnect, window, cx| {
            this.toggle_palette(PaletteScope::Hosts, window, cx);
        }))
        .on_action(
            cx.listener(|this, _: &SplitRight, window, cx| {
                this.split(SplitAxis::Right, window, cx)
            }),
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
        .on_action(cx.listener(|this, _: &FocusLeft, window, cx| {
            this.move_focus(Direction::Left, window, cx)
        }))
        .on_action(cx.listener(|this, _: &FocusRight, window, cx| {
            this.move_focus(Direction::Right, window, cx)
        }))
        .on_action(
            cx.listener(|this, _: &FocusUp, window, cx| this.move_focus(Direction::Up, window, cx)),
        )
        .on_action(cx.listener(|this, _: &FocusDown, window, cx| {
            this.move_focus(Direction::Down, window, cx)
        }))
        .on_action(
            cx.listener(|this, _: &NextAgentMode, window, cx| this.next_agent_mode(window, cx)),
        )
        .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)))
        .on_action(cx.listener(|this, _: &NewLocalTerminal, window, cx| {
            this.close_palette(window, cx);
            this.open_terminal(
                TerminalTarget::Local,
                t!("tabs.local").into_owned(),
                window,
                cx,
            );
        }))
        .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
            this.sidebar
                .update(cx, |sidebar, cx| sidebar.toggle_collapsed(cx));
        }))
        .on_action(cx.listener(|this, _: &ToggleContextPanel, _, cx| {
            this.panel = match this.panel {
                Some(_) => None,
                None => Some(crate::side_panel::PanelKind::Sftp),
            };
            cx.notify();
        }))
        .on_action(cx.listener(|this, _: &FocusApprovals, window, cx| {
            this.close_palette(window, cx);
            let feed = this.feed.clone();
            let focused = feed.update(cx, |feed, cx| feed.focus_first(window, cx));
            if !focused {
                this.focus_active(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &LockVault, window, cx| this.lock_vault(window, cx)))
        .on_action(cx.listener(|this, action: &ConnectHost, window, cx| {
            this.open_host(action.host, window, cx);
        }))
        .on_action(cx.listener(|this, action: &InsertSnippet, window, cx| {
            this.insert_snippet(action.snippet, window, cx);
        }))
        .map(|root| bind_demo(root, cx))
    }

    /// Opens a terminal to a saved host in a new tab (all tabs of a host share its session).
    pub fn open_host(&mut self, host: HostId, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let title = self
            .directory
            .read(cx)
            .host(host)
            .map_or_else(String::new, |h| h.label.clone());
        self.open_terminal(TerminalTarget::Host(host), title, window, cx);
    }

    fn open_terminal(
        &mut self,
        target: TerminalTarget,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = cx.new(|cx| TerminalPane::new(target, title, window, cx));
        self.open_tab(PaneContent::Terminal(pane), window, cx);
    }

    fn open_tab(&mut self, content: PaneContent, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.next_pane_id();
        self.watch_pane(pane, &content, cx);
        self.next_id += 1;
        self.tabs
            .open(WorkspaceTab::new(self.next_id, pane, content));
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Settings open in a tab of their own; a second request selects it.
    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        if let Some(index) = self.tabs.position(WorkspaceTab::is_settings) {
            self.tabs.select(index);
            self.focus_active(window, cx);
            cx.notify();
            return;
        }
        let directory = self.directory.clone();
        let settings = cx.new(|cx| SettingsView::new(directory, window, cx));
        self.open_tab(PaneContent::Settings(settings), window, cx);
    }

    /// A new terminal to the same place next to the focused one (up to 4×4).
    pub fn split(&mut self, axis: SplitAxis, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.active() else {
            return;
        };
        let Some(PaneContent::Terminal(focused)) = tab.focused() else {
            return;
        };
        if !tab.grid.can_split(axis) {
            return;
        }
        let (target, title) = {
            let focused = focused.read(cx);
            (focused.target().clone(), focused.title().to_owned())
        };
        let pane_id = self.next_pane_id();
        let pane = cx.new(|cx| TerminalPane::new(target, title, window, cx));
        let content = PaneContent::Terminal(pane);
        self.watch_pane(pane_id, &content, cx);
        if let Some(tab) = self.tabs.active_mut()
            && tab.grid.split(axis, pane_id)
        {
            tab.panes.insert(pane_id, content);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn close_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tabs.active_index() else {
            return;
        };
        let Some(tab) = self.tabs.active_mut() else {
            return;
        };
        let pane = tab.grid.focused();
        tab.grid.remove(pane);
        tab.panes.remove(&pane);
        self.pane_subscriptions.remove(&pane);
        if tab.grid.is_empty() {
            self.close_tab(index, window, cx);
            return;
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Dropping the panes closes their shells; a session idles out after its last lease.
        if let Some(tab) = self.tabs.close(index) {
            for pane in tab.grid.panes() {
                self.pane_subscriptions.remove(&pane);
            }
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn focus_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.active_mut()
            && tab.grid.focus(pane)
        {
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    fn move_focus(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.active_mut()
            && tab.grid.move_focus(direction)
        {
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    /// Puts keyboard focus into the active tab's focused pane (or the workspace when empty).
    /// The palette closes: focus leaves it for the pane.
    pub fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        let handle = self
            .tabs
            .active()
            .and_then(|tab| tab.focused())
            .map(|content| content.focus_handle(cx))
            .unwrap_or_else(|| self.focus.clone());
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Ctrl/Cmd+Shift+A: the next mode for the focused host; "no questions" asks first.
    pub fn next_agent_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let Some(host) = self.tabs.active().and_then(|tab| tab.host(cx)) else {
            return;
        };
        let Some(current) = self.directory.read(cx).host(host).map(|h| h.agent_mode) else {
            return;
        };
        self.set_mode(host, next_mode(current), window, cx);
    }

    pub fn set_mode(
        &mut self,
        host: HostId,
        mode: AgentMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(stored) = self.directory.read(cx).host(host).cloned() else {
            return;
        };
        request_host_mode(&stored, mode, window, cx);
    }

    pub fn toggle_palette(
        &mut self,
        scope: PaletteScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = self
            .palette
            .as_ref()
            .is_some_and(|palette| palette.read(cx).scope() == scope);
        if same {
            self.close_palette(window, cx);
        } else {
            self.open_palette(scope, window, cx);
        }
    }

    pub fn open_palette(
        &mut self,
        scope: PaletteScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let directory = self.directory.clone();
        let palette = cx.new(|cx| CommandPalette::new(directory, scope, window, cx));
        self.watch_palette(&palette, window, cx);
        window.focus(&palette.focus_handle(cx), cx);
        self.palette = Some(palette);
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            self.focus_active(window, cx);
        }
    }

    fn insert_snippet(&mut self, snippet: SnippetId, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let Some(body) = self
            .directory
            .read(cx)
            .snippet(snippet)
            .map(|s| s.body.clone())
        else {
            return;
        };
        let pane = self
            .tabs
            .active()
            .and_then(|tab| tab.focused())
            .and_then(|content| content.terminal().cloned());
        match pane {
            Some(pane) => pane.read(cx).paste(&body),
            None => show_error(t!("workspace.snippet_needs_terminal").into_owned(), cx),
        }
    }

    fn lock_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let core = Services::core(cx);
        let locked = Services::call(cx, async move { core.vault.lock().await });
        cx.spawn(async move |_, cx| {
            if let Err(error) = locked.await {
                cx.update(|cx| show_error(error.to_string(), cx));
            }
        })
        .detach();
    }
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
