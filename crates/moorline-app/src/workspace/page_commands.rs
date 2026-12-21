use super::{Page, PageKind, PaneContent, Workspace, WorkspaceTab};
use crate::sections::{JournalView, Section};
use crate::services::Services;
use gpui::{AppContext as _, Context, EntityId, Window};
use moorline_api::ids::HostId;
use moorline_ui_panels::{
    ForwardsPanel, HostEditor, ImportWizard, KeyManager, KnownHostsPanel, Location, SftpPanel,
    SnippetsPanel,
};

impl Workspace {
    /// A page of the left column: switches to its tab, or opens one.
    pub fn open_section(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        if section == Section::Sftp {
            return self.open_sftp(None, window, cx);
        }
        self.close_palette(window, cx);
        if self.select_page(PageKind::Section(section), window, cx) {
            return;
        }
        let page = self.build_section(section, None, window, cx);
        self.open_tab(PaneContent::Page(page), window, cx);
    }

    /// The SFTP page with this computer on the left and `host` on the right (the host of the
    /// last terminal when `None`). An open SFTP page is selected; an explicit `host` (the host
    /// menu's "SFTP") is put on its right, a click on the page keeps what the user chose there.
    pub fn open_sftp(&mut self, host: Option<HostId>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        let kind = PageKind::Section(Section::Sftp);
        if self.select_page(kind, window, cx) {
            let panel = self
                .page_of(kind)
                .and_then(|page| page.downcast::<SftpPanel>());
            if let (Some(panel), Some(host)) = (panel, host) {
                let right = panel.read(cx).panes().1;
                right.update(cx, |pane, cx| {
                    pane.set_location(Location::Remote(host), window, cx);
                });
            }
            return;
        }
        let page = self.build_section(Section::Sftp, host, window, cx);
        self.open_tab(PaneContent::Page(page), window, cx);
    }

    /// The host editor of `host` (a new host for `None`) on its own tab.
    pub fn open_host_editor(
        &mut self,
        host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_palette(window, cx);
        let kind = PageKind::HostEditor(host);
        if self.select_page(kind, window, cx) {
            return;
        }
        let core = Services::core(cx);
        let editor = cx.new(|cx| HostEditor::new(core, host, window, cx));
        self.open_tab(PaneContent::Page(Page::new(kind, editor)), window, cx);
    }

    /// The `~/.ssh/config` import on its own tab.
    pub fn open_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        if self.select_page(PageKind::Import, window, cx) {
            return;
        }
        let core = Services::core(cx);
        let wizard = cx.new(|cx| ImportWizard::new(core, window, cx));
        self.open_tab(
            PaneContent::Page(Page::new(PageKind::Import, wizard)),
            window,
            cx,
        );
    }

    /// The host of the active terminal tab, else of the last terminal that had the keyboard.
    pub fn context_host(&self, cx: &gpui::App) -> Option<HostId> {
        self.tabs.active().and_then(|tab| tab.host(cx)).or_else(|| {
            let terminal = self.last_terminal.as_ref()?.upgrade()?;
            match terminal.read(cx).source() {
                moorline_ui_term::TerminalSource::Host(host) => Some(*host),
                moorline_ui_term::TerminalSource::Local { .. } => None,
            }
        })
    }

    /// Selects the tab of `kind`; `false` when none is open.
    fn select_page(&mut self, kind: PageKind, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.tabs.position(|tab| tab.page_kind() == Some(kind)) else {
            return false;
        };
        self.tabs.select(index);
        self.focus_active(window, cx);
        true
    }

    fn page_of(&self, kind: PageKind) -> Option<&Page> {
        self.tabs
            .iter()
            .filter_map(WorkspaceTab::focused)
            .filter_map(PaneContent::page)
            .find(|page| page.kind == kind)
    }

    /// Closes the tab whose page is `view` (an editor that saved, a wizard that is done).
    pub(super) fn close_page_view(
        &mut self,
        view: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = self.tabs.position(|tab| {
            tab.panes
                .values()
                .filter_map(PaneContent::page)
                .any(|page| page.view.entity_id() == view)
        });
        if let Some(index) = index {
            self.close_tab(index, window, cx);
        }
    }

    /// The view of `section`; `sftp_host` goes on the SFTP page's right (the host of the last
    /// terminal when `None`).
    fn build_section(
        &mut self,
        section: Section,
        sftp_host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Page {
        let core = Services::core(cx);
        let kind = PageKind::Section(section);
        match section {
            Section::Sftp => {
                let host = sftp_host.or_else(|| self.context_host(cx));
                Page::new(
                    kind,
                    cx.new(|cx| SftpPanel::new(core, None, host, window, cx)),
                )
            }
            Section::Keys => {
                let services = Services::global(cx);
                let (ssh_dir, passwords) =
                    (services.dirs.ssh_dir.clone(), services.passwords.clone());
                Page::new(
                    kind,
                    cx.new(|cx| KeyManager::new(core, ssh_dir, passwords, window, cx)),
                )
            }
            Section::Forwards => Page::new(
                kind,
                cx.new(|cx| ForwardsPanel::new(core, None, window, cx)),
            ),
            Section::Snippets => Page::new(
                kind,
                cx.new(|cx| SnippetsPanel::new(core, None, window, cx)),
            ),
            Section::KnownHosts => {
                Page::new(kind, cx.new(|cx| KnownHostsPanel::new(core, window, cx)))
            }
            Section::Journal => {
                let directory = self.directory.clone();
                Page::new(kind, cx.new(|cx| JournalView::new(directory, cx)))
            }
        }
    }
}
