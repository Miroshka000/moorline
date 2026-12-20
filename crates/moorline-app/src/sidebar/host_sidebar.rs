use super::{HostFilter, all_tags, host_sections, tag_menu};
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::workspace::OpenSettings;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::DropdownMenu as _;
use gpui_component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId};
use rust_i18n::t;
use std::collections::BTreeSet;

/// Width of the host column, open and collapsed to icons.
const OPEN_WIDTH: f32 = 248.;
const COLLAPSED_WIDTH: f32 = 48.;

/// What the user asked for in the host column.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarEvent {
    /// Open a terminal to the host.
    Connect(HostId),
    /// Change the host's agent mode ("no questions" asks first).
    SetMode(HostId, AgentMode),
}

/// The host column: search, a tag filter, groups that fold, and a collapsed form that shows only
/// a colored initial per host. Settings are one click away at the bottom.
pub struct HostSidebar {
    pub(super) directory: Entity<HostDirectory>,
    search: Entity<InputState>,
    pub(super) tag: Option<String>,
    pub(super) collapsed: bool,
    /// Groups folded by the user; folding one hides its subgroups too.
    pub(super) folded: BTreeSet<Option<GroupId>>,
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
            _subscriptions: subscriptions,
        }
    }

    /// Ctrl/Cmd+Shift+E: open, or folded to colored initials.
    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        self.collapsed = !self.collapsed;
        cx.notify();
    }

    fn filter(&self, cx: &App) -> HostFilter {
        HostFilter {
            query: self.search.read(cx).value().to_string(),
            tag: self.tag.clone(),
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let collapse = Button::new("sidebar-collapse")
            .icon(if self.collapsed {
                IconName::PanelLeftOpen
            } else {
                IconName::PanelLeftClose
            })
            .ghost()
            .small()
            .tooltip(t!("sidebar.toggle").into_owned())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_collapsed(cx)));
        if self.collapsed {
            return h_flex().justify_center().py_2().child(collapse);
        }
        h_flex()
            .gap_1()
            .p_2()
            .child(
                div()
                    .flex_1()
                    .child(Input::new(&self.search).small().cleanable(true)),
            )
            .child(self.render_tag_menu(cx))
            .child(collapse)
    }

    fn render_tag_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tags = all_tags(self.directory.read(cx).hosts());
        let current = self.tag.clone();
        let sidebar = cx.weak_entity();
        let label = current
            .clone()
            .unwrap_or_else(|| t!("sidebar.all_tags").into_owned());
        Button::new("sidebar-tags")
            .label(label)
            .ghost()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| tag_menu(menu, &tags, current.as_deref(), &sidebar))
    }

    fn render_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let filter = self.filter(cx);
        let directory = self.directory.read(cx);
        let sections = host_sections(directory.hosts(), directory.groups(), &filter);
        if sections.is_empty() {
            let text = if directory.hosts().is_empty() {
                t!("sidebar.no_hosts")
            } else {
                t!("sidebar.nothing_found")
            };
            let empty = div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text.into_owned());
            return vec![empty.into_any_element()];
        }
        let filtering = !filter.is_empty();
        sections
            .into_iter()
            .filter_map(|section| self.render_section(section, filtering, cx))
            .collect()
    }

    /// The settings button at the bottom of the column.
    fn render_footer(&self) -> impl IntoElement {
        let settings = Button::new("sidebar-settings")
            .debug_selector(|| "sidebar-settings".to_owned())
            .icon(IconName::Settings)
            .ghost()
            .small()
            .tooltip(t!("sidebar.settings").into_owned())
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx));
        let settings = if self.collapsed {
            settings
        } else {
            settings.label(t!("sidebar.settings").into_owned())
        };
        h_flex().p_2().child(settings)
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
        v_flex()
            .id("host-sidebar")
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .id("host-sidebar-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb_2()
                    .children(self.render_sections(cx)),
            )
            .child(self.render_footer())
    }
}
