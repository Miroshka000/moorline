//! The pages of the left column: the sections on top, Settings and the fold button at the
//! bottom. The page of the active tab is highlighted; folded, the column shows them as icons.

use super::{HostSidebar, SidebarEvent};
use crate::sections::Section;
use crate::workspace::OpenSettings;
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;
use rust_i18n::t;

/// Height of a page row.
const ROW_HEIGHT: f32 = 30.;

/// A page the left column can highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnPage {
    Section(Section),
    Settings,
}

impl HostSidebar {
    /// The section rows (or icons, folded).
    pub(super) fn render_sections(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = Section::ALL
            .iter()
            .map(|section| {
                let section = *section;
                let active = self.active == Some(ColumnPage::Section(section));
                self.page_row(
                    format!("section-{}", section.key()),
                    section.icon(),
                    section.title(),
                    active,
                    cx,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(SidebarEvent::OpenSection(section));
                }))
                .into_any_element()
            })
            .collect();
        v_flex().py_1().gap_px().children(rows)
    }

    /// Settings at the bottom of the column.
    pub(super) fn render_settings_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active == Some(ColumnPage::Settings);
        self.page_row(
            "sidebar-settings".to_owned(),
            IconName::Settings,
            t!("sidebar.settings").into_owned(),
            active,
            cx,
        )
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx))
        .into_any_element()
    }

    /// One page: its icon and title (only the icon, with a tooltip, when folded); tests find it
    /// as `id`.
    fn page_row(
        &self,
        id: String,
        icon: IconName,
        title: String,
        active: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        let selector = id.clone();
        let row = h_flex()
            .id(SharedString::from(id))
            .debug_selector(move || selector.clone())
            .h(px(ROW_HEIGHT))
            .mx_1()
            .px_2()
            .gap_2()
            .rounded(theme.radius)
            .cursor_pointer()
            .text_sm()
            .hover(|style| style.bg(theme.sidebar_accent))
            .when(active, |row| {
                row.bg(theme.sidebar_accent)
                    .text_color(theme.sidebar_accent_foreground)
            })
            .child(Icon::new(icon).size_4().flex_none());
        if self.collapsed {
            let tip = title.clone();
            return row
                .justify_center()
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
        }
        row.child(div().flex_1().min_w_0().truncate().child(title))
    }

    /// Settings and the fold button.
    pub(super) fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let fold = Button::new("sidebar-collapse")
            .debug_selector(|| "sidebar-collapse".to_owned())
            .icon(if self.collapsed {
                IconName::PanelLeftOpen
            } else {
                IconName::PanelLeftClose
            })
            .ghost()
            .small()
            .tooltip(t!("sidebar.toggle").into_owned())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_collapsed(cx)));
        let footer = v_flex()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().sidebar_border);
        if self.collapsed {
            return footer
                .gap_1()
                .child(self.render_settings_row(cx))
                .child(h_flex().justify_center().child(fold));
        }
        footer.child(
            h_flex()
                .pr_1()
                .child(div().flex_1().min_w_0().child(self.render_settings_row(cx)))
                .child(fold),
        )
    }
}
