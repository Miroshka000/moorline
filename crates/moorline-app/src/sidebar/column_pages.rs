//! The pages of the left column: the sections on top, Settings and the fold button at the
//! bottom. The page of the active tab looks like a piece of that page; folded, the column shows
//! the pages as icons.

use super::{HostSidebar, SidebarEvent, column_row};
use crate::sections::Section;
use crate::workspace::OpenSettings;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px, relative,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit_assets::IconName;
use moorline_ui_panels::look::{Touch, blend, icon_button, inked};
use rust_i18n::t;

/// Height of a page row.
const ROW_HEIGHT: f32 = 28.;
/// Pages stand in two columns, this many in the first one, which takes this share of the width.
const FIRST_COLUMN: (usize, f32) = (3, 0.42);
/// Height of the line at the bottom.
const FOOTER_HEIGHT: f32 = 36.;

/// A page the left column can highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnPage {
    Section(Section),
    Settings,
}

impl HostSidebar {
    /// The sections: names in two columns, or icons one below another when folded.
    pub(super) fn render_sections(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows: Vec<AnyElement> = Section::ALL
            .iter()
            .map(|section| self.section_row(*section, cx))
            .collect();
        let border = cx.theme().sidebar_border;
        let frame = div().flex_none().py_2().border_b_1().border_color(border);
        if self.is_collapsed() {
            return frame.children(rows);
        }
        let second = rows.split_off(FIRST_COLUMN.0);
        frame.child(
            h_flex()
                .items_start()
                .child(v_flex().w(relative(FIRST_COLUMN.1)).children(rows))
                .child(v_flex().flex_1().min_w_0().children(second)),
        )
    }

    fn section_row(&self, section: Section, cx: &mut Context<Self>) -> AnyElement {
        self.page_row(
            format!("section-{}", section.key()),
            section.icon(),
            section.title(),
            self.active == Some(ColumnPage::Section(section)),
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(SidebarEvent::OpenSection(section));
        }))
        .into_any_element()
    }

    /// One page: its name, or its icon with a tooltip when folded. Tests find it as `id`.
    fn page_row(
        &self,
        id: String,
        icon: IconName,
        title: String,
        active: bool,
        cx: &App,
    ) -> Stateful<Div> {
        let (selector, touch) = (id.clone(), Touch::default());
        let here = active.then_some(&self.berth);
        let row = column_row(SharedString::from(id), here, &touch, cx)
            .debug_selector(move || selector.clone())
            .h(px(ROW_HEIGHT));
        if self.is_collapsed() {
            let (quiet, ink) = (cx.theme().muted_foreground, cx.theme().foreground);
            let icon = touch.follow("icon", active, move |share| {
                Icon::new(icon)
                    .size_4()
                    .text_color(blend(quiet, ink, share))
            });
            return row
                .justify_center()
                .child(icon)
                .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx));
        }
        row.pl_3()
            .pr_1()
            .child(inked(&touch, "name", active, title, cx))
    }

    /// Settings and the fold button.
    pub(super) fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let folded = self.is_collapsed();
        let icon = if folded {
            IconName::PanelLeftOpen
        } else {
            IconName::PanelLeftClose
        };
        let fold = icon_button("sidebar-collapse", icon, t!("sidebar.toggle").into_owned())
            .debug_selector(|| "sidebar-collapse".to_owned())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_collapsed(cx)));
        let settings = self
            .page_row(
                "sidebar-settings".to_owned(),
                IconName::Settings,
                t!("sidebar.settings").into_owned(),
                self.active == Some(ColumnPage::Settings),
                cx,
            )
            .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx));
        let footer = div()
            .flex_none()
            .border_t_1()
            .border_color(cx.theme().sidebar_border);
        if folded {
            let fold = h_flex().justify_center().py_1().child(fold);
            return footer.child(settings.h(px(FOOTER_HEIGHT))).child(fold);
        }
        footer.child(
            h_flex()
                .h(px(FOOTER_HEIGHT))
                .pr_2()
                .gap_2()
                .child(settings.flex_1().h_full())
                .child(fold),
        )
    }
}
