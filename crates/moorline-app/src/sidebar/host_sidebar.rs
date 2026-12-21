use super::{ColumnFold, ColumnPage, PLATE_INSET};
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::sections::Section;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, Styled, Subscription, Window, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId};
use moorline_ui_panels::look::{Berth, soft_scroll};
use rust_i18n::t;
use std::collections::BTreeSet;

/// Width of the column, open and folded to icons.
pub const OPEN_WIDTH: Pixels = px(248.);
pub const FOLDED_WIDTH: Pixels = px(52.);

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
/// hosts, journal), the hosts below them (search with a tag filter, a "+" for a new host or an
/// import, groups that fold), Settings at the bottom. Folded, it shows the pages as icons and
/// the hosts as short names. The host of the active terminal looks like a piece of its page.
pub struct HostSidebar {
    pub(super) directory: Entity<HostDirectory>,
    pub(super) search: Entity<InputState>,
    pub(super) tag: Option<String>,
    fold: ColumnFold,
    /// Groups folded by the user; folding one hides its subgroups too.
    pub(super) folded: BTreeSet<Option<GroupId>>,
    /// The page of the active tab, highlighted.
    pub(super) active: Option<ColumnPage>,
    /// The host of the active terminal tab, highlighted.
    pub(super) active_host: Option<HostId>,
    /// Where the highlighted one stands in this frame.
    pub(super) berth: Berth,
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
        let search = cx.new(|cx| InputState::new(window, cx));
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
            fold: ColumnFold::default(),
            folded: BTreeSet::new(),
            active: None,
            active_host: None,
            berth: Berth::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Ctrl+Shift+E (Cmd+Shift+E): open, or folded to icons and short names.
    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.fold.toggle();
        cx.notify();
    }

    /// Whether the column is folded to icons.
    pub fn is_collapsed(&self) -> bool {
        self.fold.is_folded()
    }

    /// How wide the column is now.
    pub fn width(&self) -> Pixels {
        if self.is_collapsed() {
            FOLDED_WIDTH
        } else {
            OPEN_WIDTH
        }
    }

    /// Tells the column whether the window is short of room (see [`ColumnFold`]).
    pub fn set_narrow(&mut self, narrow: bool, cx: &mut Context<Self>) {
        if self.fold.set_narrow(narrow) {
            cx.notify();
        }
    }

    /// The page the column highlights.
    pub fn active(&self) -> Option<ColumnPage> {
        self.active
    }

    /// Highlights what the active tab shows: a page, or the host of a terminal (neither for an
    /// editor or a local shell).
    pub fn set_active(
        &mut self,
        page: Option<ColumnPage>,
        host: Option<HostId>,
        cx: &mut Context<Self>,
    ) {
        if (self.active, self.active_host) != (page, host) {
            (self.active, self.active_host) = (page, host);
            cx.notify();
        }
    }

    /// The search says what it is for in the current language.
    fn name_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = t!("sidebar.search");
        self.search.update(cx, |search, cx| {
            if search.presentation().placeholder().as_ref() != name.as_ref() {
                search.set_placeholder(name.into_owned(), window, cx);
            }
        });
    }
}

impl Render for HostSidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.name_search(window, cx);
        self.berth = Berth::default();
        let theme = cx.theme();
        // Under everything in the column: it glides from page to page and from host to host.
        let plate = self
            .berth
            .glider("here", theme.background)
            .round(theme.radius)
            .inset(PLATE_INSET);
        // As wide as it will be: while the column glides open or shut, its container cuts it.
        v_flex()
            .id("host-sidebar")
            .relative()
            .w(self.width())
            .h_full()
            .text_color(cx.theme().sidebar_foreground)
            .child(plate)
            .child(self.render_sections(cx))
            .child(self.render_search(cx))
            .child(soft_scroll(
                v_flex()
                    .id("host-sidebar-list")
                    .flex_1()
                    .min_h_0()
                    .pb_2()
                    .children(self.render_host_tree(cx)),
            ))
            .child(self.render_footer(cx))
    }
}
