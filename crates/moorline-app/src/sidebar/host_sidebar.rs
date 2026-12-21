use super::ColumnPage;
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::sections::Section;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId};
use rust_i18n::t;
use std::collections::BTreeSet;

/// Width of the column, open and folded to icons.
const OPEN_WIDTH: f32 = 248.;
const COLLAPSED_WIDTH: f32 = 52.;

/// What the user asked for in the left column.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarEvent {
    /// Open a terminal to the host.
    Connect(HostId),
    /// Change the host's agent mode ("no questions" asks first).
    SetMode(HostId, AgentMode),
    /// Open (or switch to) a page of the column.
    OpenSection(Section),
    /// A new host in the host editor.
    NewHost,
    /// The host editor of a saved host.
    EditHost(HostId),
    /// The `~/.ssh/config` import.
    ImportConfig,
    /// The SFTP page with this host on the right.
    OpenSftp(HostId),
}

/// The left column, as in Termius: the pages on top (SFTP, keys, forwards, snippets, known
/// hosts, journal), the hosts below them (a "+" for a new host or an import, search with a tag
/// filter, groups that fold), Settings at the bottom. Folded, it shows the pages as icons and
/// the hosts as colored initials.
pub struct HostSidebar {
    pub(super) directory: Entity<HostDirectory>,
    pub(super) search: Entity<InputState>,
    pub(super) tag: Option<String>,
    pub(super) collapsed: bool,
    /// Groups folded by the user; folding one hides its subgroups too.
    pub(super) folded: BTreeSet<Option<GroupId>>,
    /// The page of the active tab, highlighted.
    pub(super) active: Option<ColumnPage>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SidebarEvent> for HostSidebar {}

impl HostSidebar {
    /// The column over `directory`, open.
    pub fn new(
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("sidebar.search").into_owned()));
        let subscriptions = vec![
            cx.subscribe(&directory, |_, _, _: &DirectoryChanged, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            directory,
            search,
            tag: None,
            collapsed: false,
            folded: BTreeSet::new(),
            active: None,
            _subscriptions: subscriptions,
        }
    }

    /// Ctrl+Shift+E (Cmd+Shift+E): open, or folded to icons and colored initials.
    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        cx.notify();
    }

    /// Whether the column is folded to icons.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The page the column highlights.
    pub fn active(&self) -> Option<ColumnPage> {
        self.active
    }

    /// Highlights the page of the active tab (`None`: a terminal or an editor).
    pub fn set_active(&mut self, page: Option<ColumnPage>, cx: &mut Context<Self>) {
        self.active = page;
        cx.notify();
    }
}

impl Render for HostSidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let width = if self.collapsed {
            COLLAPSED_WIDTH
        } else {
            OPEN_WIDTH
        };
        let (background, foreground, border) = (
            theme.sidebar,
            theme.sidebar_foreground,
            theme.sidebar_border,
        );
        v_flex()
            .id("host-sidebar")
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(background)
            .text_color(foreground)
            .border_r_1()
            .border_color(border)
            .child(self.render_sections(cx))
            .child(div().h(px(1.)).mx_2().bg(border))
            .child(self.render_hosts_header(cx))
            .children(self.render_search(cx))
            .child(
                v_flex()
                    .id("host-sidebar-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb_2()
                    .children(self.render_host_tree(cx)),
            )
            .child(self.render_footer(cx))
    }
}
