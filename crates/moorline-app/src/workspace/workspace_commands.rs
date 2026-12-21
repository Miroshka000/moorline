use super::{PaneContent, Workspace, WorkspaceTab};
use crate::agent_modes::{next_mode, request_host_mode};
use crate::confirm::show_error;
use crate::palette::{CommandPalette, PaletteScope};
use crate::services::Services;
use crate::settings_ui::SettingsView;
use gpui::{AppContext as _, Context, Focusable as _, Window};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{HostId, SnippetId};
use moorline_ui_panels::look::Leaving;

impl Workspace {
    /// Settings open in a tab of their own; a second request selects it. `agents` scrolls to the
    /// agent rules.
    pub fn open_settings(&mut self, agents: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let open = self.tabs.position(WorkspaceTab::is_settings);
        let settings = match open {
            Some(index) => {
                self.tabs.select(index);
                self.focus_active(window, cx);
                cx.notify();
                self.tabs.active().and_then(|tab| tab.focused()).cloned()
            }
            None => {
                let directory = self.directory.clone();
                let settings = cx.new(|cx| SettingsView::new(directory, window, cx));
                self.open_tab(PaneContent::Settings(settings.clone()), window, cx);
                Some(PaneContent::Settings(settings))
            }
        };
        if agents && let Some(PaneContent::Settings(settings)) = settings {
            settings.update(cx, |settings, cx| settings.reveal_rules(cx));
        }
    }

    /// Ctrl+Shift+A (Cmd+Shift+A): the next mode for the focused host; "no questions" asks
    /// first.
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

    /// The user picked `mode` for `host`; "no questions" asks first.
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

    /// The palette (Ctrl+Shift+K) and quick connect (Ctrl+Shift+T): opens the palette, or closes
    /// it when it shows `scope`.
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

    /// Shows the palette over the workspace with the keyboard in its search.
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
        self.leaving_palette = None;
        cx.notify();
    }

    /// Hides the palette; the keyboard goes back to the focused pane.
    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(palette) = self.palette.take() {
            let now = cx.background_executor().now();
            self.leaving_palette = (!cx.reduce_motion()).then(|| Leaving::new(palette, now));
            self.focus_active(window, cx);
        }
    }

    /// Ctrl+Shift+Y (Cmd+Shift+Y): the oldest waiting request, or back to the pane when there is
    /// none.
    pub(super) fn focus_approvals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let feed = self.feed.clone();
        let focused = feed.update(cx, |feed, cx| feed.focus_first(window, cx));
        if !focused {
            self.focus_active(window, cx);
        }
    }

    /// Types a snippet into the focused terminal (without Enter).
    pub(super) fn insert_snippet(
        &mut self,
        snippet: SnippetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_palette(window, cx);
        let body = self
            .directory
            .read(cx)
            .snippet(snippet)
            .map(|s| s.body.clone());
        if let Some(body) = body {
            self.paste_snippet(&body, false, window, cx);
        }
    }

    /// Ctrl+Shift+L (Cmd+Shift+L): locks the vault; the shell shows the unlock screen.
    pub(super) fn lock_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
