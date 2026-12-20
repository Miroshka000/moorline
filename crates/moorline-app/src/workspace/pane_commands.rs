use super::{PaneContent, Workspace, WorkspaceTab};
use crate::layout::{Direction, PaneId, SplitAxis};
use crate::terminal::{TerminalPane, TerminalTarget};
use gpui::{AppContext as _, Context, Window};
use moorline_api::ids::HostId;

impl Workspace {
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

    /// Opens a terminal to `target` in a new tab.
    pub(super) fn open_terminal(
        &mut self,
        target: TerminalTarget,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = cx.new(|cx| TerminalPane::new(target, title, window, cx));
        self.open_tab(PaneContent::Terminal(pane), window, cx);
    }

    /// Opens `content` in a new tab after the active one and focuses it.
    pub(super) fn open_tab(
        &mut self,
        content: PaneContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.next_pane_id();
        self.watch_pane(pane, &content, cx);
        self.tabs.open(WorkspaceTab::new(pane, content));
        self.focus_active(window, cx);
        cx.notify();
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

    /// Closes the focused pane; the tab closes with its last pane.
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

    /// Closes the tab at `index` with all its panes.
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

    /// A click in another pane of the tab: it becomes the focused one. A click inside the pane
    /// that already is keeps the keyboard where the click put it (a field of the settings).
    pub(super) fn focus_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.active_mut() else {
            return;
        };
        if tab.grid.focused() != pane && tab.grid.focus(pane) {
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    /// Alt+arrows: the neighbouring pane.
    pub(super) fn move_focus(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
}
