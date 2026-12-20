use super::{PaneContent, WORKSPACE_CONTEXT, WorkspaceTab, render_status_line, render_tab_strip};
use crate::approvals::{ApprovalFeed, FeedReleasedFocus};
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::layout::{PaneId, TabList};
use crate::palette::{CommandPalette, PaletteDismissed};
use crate::services::{EventHub, HubEvent, Services};
use crate::side_panel::{PanelKind, context_panel};
use crate::sidebar::{HostSidebar, SidebarEvent};
use crate::status::{SessionCounts, TransferTotals, count_sessions, transfer_totals};
use crate::terminal::PaneChanged;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, Styled, Subscription, Window, deferred, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_api::event::CoreEvent;
use rust_i18n::t;
use std::collections::HashMap;

/// Distance of the palette from the top of the window.
const PALETTE_TOP: f32 = 64.;

/// The window after unlock: host column, tabs with split panes, the right panel, the approval
/// feed and the status line. Shortcuts from ARCHITECTURE §7 work anywhere inside it.
pub struct Workspace {
    pub(super) directory: Entity<HostDirectory>,
    pub(super) sidebar: Entity<HostSidebar>,
    pub(super) feed: Entity<ApprovalFeed>,
    pub(super) tabs: TabList<WorkspaceTab>,
    pub(super) palette: Option<Entity<CommandPalette>>,
    pub(super) panel: Option<PanelKind>,
    pub(super) next_id: u64,
    pub(super) focus: FocusHandle,
    pub(super) sessions: SessionCounts,
    pub(super) transfers: TransferTotals,
    _subscriptions: Vec<Subscription>,
    /// One per terminal pane, dropped with the pane.
    pub(super) pane_subscriptions: HashMap<PaneId, Subscription>,
    _palette_subscription: Option<Subscription>,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Workspace {
    pub fn new(
        directory: Entity<HostDirectory>,
        feed: Entity<ApprovalFeed>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sidebar = cx.new(|cx| HostSidebar::new(directory.clone(), window, cx));
        let hub = Services::global(cx).events.clone();
        let subscriptions = vec![
            cx.subscribe_in(&sidebar, window, Self::on_sidebar),
            cx.subscribe(&directory, |_, _, _: &DirectoryChanged, cx| cx.notify()),
            cx.observe(&feed, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &feed,
                window,
                |this, _, _: &FeedReleasedFocus, window, cx| {
                    this.focus_active(window, cx);
                },
            ),
            cx.subscribe(&hub, |this, _: Entity<EventHub>, event: &HubEvent, cx| {
                this.on_core_event(event, cx);
            }),
        ];
        let mut workspace = Self {
            directory,
            sidebar,
            feed,
            tabs: TabList::default(),
            palette: None,
            panel: None,
            next_id: 0,
            focus: cx.focus_handle(),
            sessions: SessionCounts::default(),
            transfers: TransferTotals::default(),
            _subscriptions: subscriptions,
            pane_subscriptions: HashMap::new(),
            _palette_subscription: None,
        };
        workspace.refresh_counts(cx);
        workspace
    }

    pub fn tabs(&self) -> &TabList<WorkspaceTab> {
        &self.tabs
    }

    pub fn palette(&self) -> Option<&Entity<CommandPalette>> {
        self.palette.as_ref()
    }

    pub fn feed(&self) -> &Entity<ApprovalFeed> {
        &self.feed
    }

    pub fn directory(&self) -> &Entity<HostDirectory> {
        &self.directory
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
        }
    }

    pub(super) fn watch_pane(
        &mut self,
        pane_id: PaneId,
        content: &PaneContent,
        cx: &mut Context<Self>,
    ) {
        if let PaneContent::Terminal(pane) = content {
            let subscription = cx.subscribe(pane, |_, _, _: &PaneChanged, cx| cx.notify());
            self.pane_subscriptions.insert(pane_id, subscription);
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

    fn render_panes(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = self.tabs.active() else {
            return self.render_empty(cx);
        };
        let ring = cx.theme().ring;
        let border = cx.theme().border;
        let focused = tab.grid.focused();
        let several = tab.grid.len() > 1;
        let columns = tab.grid.columns().iter().map(|column| {
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .gap_px()
                .children(column.iter().filter_map(|pane| {
                    let content = tab.panes.get(pane)?;
                    let pane_id = *pane;
                    Some(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .border_1()
                            .border_color(if several && pane_id == focused {
                                ring
                            } else {
                                border
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.focus_pane(pane_id, window, cx)
                                }),
                            )
                            .child(content.view()),
                    )
                }))
        });
        h_flex()
            .flex_1()
            .min_h_0()
            .size_full()
            .gap_px()
            .children(columns)
            .into_any_element()
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(theme.muted_foreground)
            .child(t!("workspace.empty").into_owned())
            .child(
                gpui_component::button::Button::new("workspace-quick-connect")
                    .label(t!("workspace.quick_connect").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_palette(crate::palette::PaletteScope::Hosts, window, cx);
                    })),
            )
            .into_any_element()
    }

    fn render_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let kind = self.panel?;
        let host_label = self
            .tabs
            .active()
            .and_then(|tab| tab.host(cx))
            .and_then(|host| self.directory.read(cx).host(host).map(|h| h.label.clone()));
        let workspace = cx.weak_entity();
        let on_pick = move |kind: PanelKind, _: &mut Window, cx: &mut gpui::App| {
            let _gone = workspace.update(cx, |this, cx| {
                this.panel = Some(kind);
                cx.notify();
            });
        };
        Some(context_panel(kind, host_label, on_pick, cx).into_any_element())
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, foreground) = (theme.background, theme.foreground);
        let palette = self.palette.clone();
        let center = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(render_tab_strip(self, cx))
            .child(self.render_panes(cx));
        let main = h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.sidebar.clone())
            .child(center)
            .children(self.render_panel(cx));
        let actions = self.bind_actions(
            v_flex()
                .id("workspace")
                .key_context(WORKSPACE_CONTEXT)
                .track_focus(&self.focus)
                .size_full()
                .bg(background)
                .text_color(foreground),
            cx,
        );
        actions
            .child(main)
            .child(self.feed.clone())
            .child(render_status_line(self, cx))
            .when_some(palette, |root, palette| {
                root.child(
                    deferred(
                        div()
                            .absolute()
                            .top(px(PALETTE_TOP))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(palette),
                    )
                    .with_priority(1),
                )
            })
    }
}
