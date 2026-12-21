use super::{PageKind, PaneContent, Workspace};
use crate::services::Services;
use crate::side_panel::{BuiltPanel, PanelKind, panel_column};
use crate::sidebar::ColumnPage;
use gpui::{AnyElement, AppContext as _, Context, Window};
use moorline_api::ids::HostId;
use moorline_ui_panels::{DockerPanel, ForwardsPanel, LogsPanel, SftpPanel, SnippetsPanel};
use rust_i18n::t;

impl Workspace {
    /// Ctrl+Shift+R (Cmd+Shift+R): shows or hides the right panel; a hidden one is dropped.
    pub(super) fn toggle_context_panel(&mut self, cx: &mut Context<Self>) {
        self.panel.open = !self.panel.open;
        if !self.panel.open {
            self.panel.built = None;
        }
        cx.notify();
    }

    /// The host of the active terminal tab: the right panel shows its panels.
    pub(super) fn terminal_host(&self, cx: &gpui::App) -> Option<HostId> {
        self.tabs.active().and_then(|tab| tab.host(cx))
    }

    /// Before a frame: the left column highlights the page of the active tab, and the right
    /// panel is (re)built for the focused host when it is open.
    pub(super) fn sync_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = match self.focused_content() {
            Some(PaneContent::Settings(_)) => Some(ColumnPage::Settings),
            Some(PaneContent::Page(page)) => match page.kind {
                PageKind::Section(section) => Some(ColumnPage::Section(section)),
                PageKind::HostEditor(_) | PageKind::Import => None,
            },
            Some(PaneContent::Terminal(_)) | None => None,
        };
        if self.sidebar.read(cx).active() != page {
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.set_active(page, cx));
        }
        if !self.panel.open {
            return;
        }
        let Some(host) = self.terminal_host(cx) else {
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
    pub(super) fn render_context_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.panel.open {
            return None;
        }
        self.focused_content().and_then(PaneContent::terminal)?;
        let body = self
            .terminal_host(cx)
            .filter(|host| self.panel.is_built_for(*host))
            .and(self.panel.built.as_ref())
            .map(|built| built.view.clone());
        let workspace = cx.weak_entity();
        let on_pick = move |kind: PanelKind, _: &mut Window, cx: &mut gpui::App| {
            let _gone = workspace.update(cx, |this, cx| {
                this.panel.kind = kind;
                cx.notify();
            });
        };
        let empty = t!("panels.no_host").into_owned();
        Some(panel_column(self.panel.kind, body, empty, on_pick, cx))
    }
}
