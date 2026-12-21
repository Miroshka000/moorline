use super::{PaneContent, TabMotion, TabRow, WorkspaceTab};
use crate::approvals::{ApprovalFeed, FeedReleasedFocus};
use crate::brand::Harbor;
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::layout::{PaneId, TabList};
use crate::palette::{CommandPalette, PaletteDismissed};
use crate::services::{EventHub, HubEvent, Services};
use crate::side_panel::ContextPanel;
use crate::sidebar::{HostSidebar, SidebarEvent};
use crate::status::{SessionCounts, TransferTotals, count_sessions, transfer_totals};
use gpui::{
    AppContext as _, Context, Entity, EntityId, FocusHandle, Focusable, Subscription, WeakEntity,
    Window,
};
use moorline_api::event::{CoreEvent, SessionState};
use moorline_ui_panels::look::Leaving;
use moorline_ui_term::TerminalView;
use std::collections::HashMap;
use std::time::Instant;

/// The window after unlock: the strip with the connect plate and the tabs, the left column (pages
/// and hosts), split panes under the bar of their host, the right panel, the approval feed and
/// the status line. Shortcuts from ARCHITECTURE §7 work anywhere inside it.
pub struct Workspace {
    pub(super) directory: Entity<HostDirectory>,
    pub(super) sidebar: Entity<HostSidebar>,
    pub(super) feed: Entity<ApprovalFeed>,
    pub(super) tabs: TabList<WorkspaceTab>,
    pub(super) palette: Option<Entity<CommandPalette>>,
    /// The palette that was just closed, while it fades.
    pub(super) leaving_palette: Option<Leaving<Entity<CommandPalette>>>,
    /// The hosts to connect to, shown in place of a page while no tab is open.
    pub(super) start: Option<Entity<CommandPalette>>,
    /// The right panel: shown or hidden, its page and the panel built for the focused host.
    pub(super) panel: ContextPanel,
    pub(super) next_id: u64,
    pub(super) focus: FocusHandle,
    pub(super) sessions: SessionCounts,
    pub(super) transfers: TransferTotals,
    /// The terminal that had the keyboard last: snippets from a page tab go there.
    pub(super) last_terminal: Option<WeakEntity<TerminalView>>,
    /// When the shell of each terminal came up: its line is drawn from then on.
    pub(super) moored: HashMap<EntityId, Instant>,
    /// Where the strip of tabs is and what room it has.
    pub(super) row: TabRow,
    /// What moves when the open tab changes.
    pub(super) motion: TabMotion,
    /// How the small boat on the connect plate moves.
    pub(super) boat: Harbor,
    _subscriptions: Vec<Subscription>,
    /// One per pane (terminal and page events), dropped with the pane.
    pub(super) pane_subscriptions: HashMap<PaneId, Subscription>,
    _palette_subscription: Option<Subscription>,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Workspace {
    /// The workspace over `directory` with `feed` above the status line.
    pub fn new(
        directory: Entity<HostDirectory>,
        feed: Entity<ApprovalFeed>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sidebar = cx.new(|cx| HostSidebar::new(directory.clone(), window, cx));
        let subscriptions = Self::listen(&sidebar, &directory, &feed, window, cx);
        let mut workspace = Self {
            directory,
            sidebar,
            feed,
            tabs: TabList::default(),
            palette: None,
            leaving_palette: None,
            start: None,
            panel: ContextPanel::default(),
            next_id: 0,
            focus: cx.focus_handle(),
            sessions: SessionCounts::default(),
            transfers: TransferTotals::default(),
            last_terminal: None,
            moored: HashMap::new(),
            row: TabRow::default(),
            motion: TabMotion::default(),
            boat: Harbor::default(),
            _subscriptions: subscriptions,
            pane_subscriptions: HashMap::new(),
            _palette_subscription: None,
        };
        workspace.refresh_counts(cx);
        workspace
    }

    /// The column's requests, directory changes, the feed and the core bus.
    fn listen(
        sidebar: &Entity<HostSidebar>,
        directory: &Entity<HostDirectory>,
        feed: &Entity<ApprovalFeed>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let hub = Services::global(cx).events.clone();
        vec![
            cx.subscribe_in(sidebar, window, Self::on_sidebar),
            cx.subscribe(directory, |_, _, _: &DirectoryChanged, cx| cx.notify()),
            cx.observe(feed, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                feed,
                window,
                |this, _, _: &FeedReleasedFocus, window, cx| {
                    this.focus_active(window, cx);
                },
            ),
            cx.subscribe(&hub, |this, _: Entity<EventHub>, event: &HubEvent, cx| {
                this.on_core_event(event, cx);
            }),
        ]
    }

    /// The open tabs.
    pub fn tabs(&self) -> &TabList<WorkspaceTab> {
        &self.tabs
    }

    /// The palette, while it is open.
    pub fn palette(&self) -> Option<&Entity<CommandPalette>> {
        self.palette.as_ref()
    }

    /// The approval feed.
    pub fn feed(&self) -> &Entity<ApprovalFeed> {
        &self.feed
    }

    /// Hosts, groups and snippets of the vault.
    pub fn directory(&self) -> &Entity<HostDirectory> {
        &self.directory
    }

    /// The left column.
    pub fn sidebar(&self) -> &Entity<HostSidebar> {
        &self.sidebar
    }

    /// The right panel.
    pub fn context_panel(&self) -> &ContextPanel {
        &self.panel
    }

    /// What the focused pane of the active tab shows.
    pub fn focused_content(&self) -> Option<&PaneContent> {
        self.tabs.active().and_then(WorkspaceTab::focused)
    }

    pub(super) fn next_pane_id(&mut self) -> PaneId {
        self.next_id += 1;
        PaneId(self.next_id)
    }

    fn on_sidebar(
        &mut self,
        _: &Entity<HostSidebar>,
        event: &SidebarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SidebarEvent::Connect(host) => self.open_host(*host, window, cx),
            SidebarEvent::SetMode(host, mode) => self.set_mode(*host, *mode, window, cx),
            SidebarEvent::OpenSection(section) => self.open_section(*section, window, cx),
            SidebarEvent::NewHost => self.open_host_editor(None, window, cx),
            SidebarEvent::EditHost(host) => self.open_host_editor(Some(*host), window, cx),
            SidebarEvent::ImportConfig => self.open_import(window, cx),
            SidebarEvent::OpenSftp(host) => self.open_sftp(Some(*host), window, cx),
        }
    }

    pub(super) fn watch_palette(
        &mut self,
        palette: &Entity<CommandPalette>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.subscribe_in(
            palette,
            window,
            |this, _, _: &PaletteDismissed, window, cx| {
                this.close_palette(window, cx);
            },
        );
        self._palette_subscription = Some(subscription);
    }

    fn on_core_event(&mut self, event: &HubEvent, cx: &mut Context<Self>) {
        if let HubEvent::Core(CoreEvent::SessionState {
            state: SessionState::Connected,
            ..
        }) = event
        {
            self.rock_boat(cx);
        }
        match event {
            HubEvent::Core(CoreEvent::SessionState { .. } | CoreEvent::Transfer(_))
            | HubEvent::Resync => {
                self.refresh_counts(cx);
                cx.notify();
            }
            HubEvent::Core(_) => {}
        }
    }

    fn refresh_counts(&mut self, cx: &mut Context<Self>) {
        let core = &Services::global(cx).core;
        self.sessions = count_sessions(&core.sessions.sessions());
        self.transfers = transfer_totals(&core.transfers.list());
    }
}
