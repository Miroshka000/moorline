use super::{PageKind, PaneContent, Workspace};
use crate::services::Services;
use crate::side_panel::{
    BuiltPanel, PANEL_WIDTHS, PanelEdge, PanelKind, TERMINAL_MIN, fitting_width, leaving_panel,
    panel_column,
};
use crate::sidebar::{ColumnPage, OPEN_WIDTH};
use gpui::{AnyElement, AppContext as _, Context, DragMoveEvent, Pixels, Window};
use moorline_api::ids::HostId;
use moorline_ui_panels::{DockerPanel, ForwardsPanel, LogsPanel, SftpPanel, SnippetsPanel};
use rust_i18n::t;

impl Workspace {
    /// Ctrl+Shift+R (Cmd+Shift+R): shows or hides the right panel; a hidden one is dropped.
    pub(super) fn toggle_context_panel(&mut self, cx: &mut Context<Self>) {
        self.panel.toggle(cx.background_executor().now());
        cx.notify();
    }

    /// A name on the host bar: its panel opens, the open one closes.
    pub(super) fn pick_panel(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        self.panel.pick(kind, cx.background_executor().now());
        cx.notify();
    }

    /// The panel's edge follows the pointer.
    pub(super) fn drag_panel_edge(
        &mut self,
        moved: &DragMoveEvent<PanelEdge>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let width = moved.bounds.right() - moved.event.position.x;
        let width = fitting_width(width, moved.bounds.size.width);
        if self.panel.width != width {
            self.panel.width = width;
            cx.notify();
        }
    }

    /// The host of the active terminal tab: the right panel shows its panels.
    pub(super) fn terminal_host(&self, cx: &gpui::App) -> Option<HostId> {
        self.tabs.active().and_then(|tab| tab.host(cx))
    }

    /// Whether the right panel is on screen: it belongs to terminal tabs.
    fn shows_panel(&self) -> bool {
        let terminal = self.focused_content().and_then(PaneContent::terminal);
        self.panel.open && terminal.is_some()
    }

    /// Before a frame: the left column highlights what the active tab shows and gives way to the
    /// panel in a narrow window, and the right panel is (re)built for the focused host when it
    /// is open.
    pub(super) fn sync_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = match self.focused_content() {
            Some(PaneContent::Settings(_)) => Some(ColumnPage::Settings),
            Some(PaneContent::Page(page)) => match page.kind {
                PageKind::Section(section) => Some(ColumnPage::Section(section)),
                PageKind::HostEditor(_) | PageKind::Import => None,
            },
            Some(PaneContent::Terminal(_)) | None => None,
        };
        let host = self.terminal_host(cx);
        let needed = OPEN_WIDTH + TERMINAL_MIN + PANEL_WIDTHS.0;
        let narrow = self.shows_panel() && window.viewport_size().width < needed;
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.set_active(page, host, cx);
            sidebar.set_narrow(narrow, cx);
        });
        let Some(host) = host.filter(|_| self.panel.open) else {
            return;
        };
        if !self.panel.is_built_for(host) {
            let built = self.build_panel(host, self.panel.kind, window, cx);
            self.panel.built = Some(built);
        }
    }

    fn build_panel(
        &mut self,
        host: HostId,
        kind: PanelKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BuiltPanel {
        let core = Services::core(cx);
        let built = |view: gpui::AnyView| BuiltPanel {
            host,
            kind,
            view,
            sftp: None,
            _subscription: None,
        };
        match kind {
            PanelKind::Sftp => {
                let sftp =
                    cx.new(|cx| SftpPanel::new(core, None, Some(host), window, cx).stacked());
                self.open_terminal_folder(&sftp, host, window, cx);
                BuiltPanel {
                    sftp: Some(sftp.clone()),
                    ..built(sftp.into())
                }
            }
            PanelKind::Ports => built(
                cx.new(|cx| ForwardsPanel::new(core, Some(host), window, cx))
                    .into(),
            ),
            PanelKind::Docker => {
                built(cx.new(|cx| DockerPanel::new(core, host, window, cx)).into())
            }
            PanelKind::Logs => built(cx.new(|cx| LogsPanel::new(core, host, window, cx)).into()),
            PanelKind::Snippets => self.build_snippets(core, host, window, cx),
        }
    }

    /// The host's snippets; what they paste goes to the terminal that has the keyboard.
    fn build_snippets(
        &mut self,
        core: moorline_api::core::Core,
        host: HostId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BuiltPanel {
        let panel = cx.new(|cx| SnippetsPanel::new(core, Some(host), window, cx));
        let subscription = cx.subscribe_in(&panel, window, |this, _, event, window, cx| {
            let moorline_ui_panels::SnippetsEvent::Paste { text, run } = event;
            this.paste_snippet(text, *run, window, cx);
        });
        BuiltPanel {
            host,
            kind: PanelKind::Snippets,
            view: panel.into(),
            sftp: None,
            _subscription: Some(subscription),
        }
    }

    /// A new SFTP panel opens where the focused terminal is (OSC 7), when it said.
    fn open_terminal_folder(
        &self,
        sftp: &gpui::Entity<SftpPanel>,
        host: HostId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = self
            .focused_content()
            .and_then(PaneContent::terminal)
            .and_then(|terminal| terminal.read(cx).working_directory().map(str::to_owned));
        if let Some(folder) = folder {
            sftp.update(cx, |sftp, cx| {
                sftp.follow_remote_folder(host, &folder, window, cx)
            });
        }
    }

    /// The right column of a terminal tab, when it is open; pages and settings have none.
    pub(super) fn render_context_panel(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let room = window.viewport_size().width - self.sidebar.read(cx).width();
        let width = fitting_width(self.panel.width, room);
        if !self.shows_panel() {
            return self.render_leaving_panel(width, window, cx);
        }
        let body = self
            .terminal_host(cx)
            .filter(|host| self.panel.is_built_for(*host))
            .and(self.panel.built.as_ref())
            .map(|built| built.view.clone());
        Some(panel_column(
            width,
            self.panel.openings,
            body,
            t!("panels.no_host").into_owned(),
            cx,
        ))
    }

    /// The panel that was just closed slides out; then it is dropped.
    fn render_leaving_panel(
        &mut self,
        width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.panel.leaving.as_ref()?;
        let shown = shown.shown(cx.background_executor().now());
        if shown <= 0. || cx.reduce_motion() || self.terminal_host(cx).is_none() {
            self.panel.leaving = None;
            return None;
        }
        window.request_animation_frame();
        let view = self.panel.leaving.as_ref()?.what.clone();
        Some(leaving_panel(view, width, shown, cx))
    }
}
