//! Drawing a file pane: toolbar, inline name field, delete question, columns, footer.

use super::columns::{Columns, DATE, MODE, size_cell};
use super::location::Location;
use super::pane::{FilePane, InlineEdit};
use crate::actions::{Cancel, Refresh};
use crate::common::{NoticeKind, confirm_row, element_id, format, muted, render_notice};
use crate::look::{
    IconName, LineState, cell, host_color, host_mark, icon_button, select_field, text_button,
    text_field, unfold,
};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Window, container_query, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

/// Height of the toolbar and of the line at the bottom.
const TOOLBAR_HEIGHT: f32 = 38.;
const FOOTER_HEIGHT: f32 = 26.;
/// Share of the toolbar the location takes, within these widths.
const LOCATION_WIDTHS: (f32, f32) = (96., 176.);
/// Width of the list of hosts: their addresses fit next to their names.
const LOCATION_MENU_WIDTH: f32 = 320.;

impl Render for FilePane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = cx.entity();
        // The columns depend on the width, which is known only once the pane is laid out.
        let files = container_query(move |size, _, cx| {
            pane.update(cx, |pane, cx| {
                let columns = Columns::for_width(size.width);
                v_flex()
                    .size_full()
                    .child(pane.render_titles(columns, cx))
                    .child(pane.render_list(columns, cx))
            })
        });
        v_flex()
            .id(element_id("file-pane", self.side))
            .size_full()
            .min_w_0()
            .on_action(
                cx.listener(|this, _: &Refresh, window, cx| {
                    this.load(this.path.clone(), window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel_inline(window, cx)))
            .child(self.render_toolbar(cx))
            .child(render_notice("hosts-notice", &self.hosts_notice, cx))
            .child(render_notice("notice", &self.notice, cx))
            .child(unfold("inline", self.render_inline(cx)))
            .child(unfold("question", self.render_confirm(cx)))
            // A pane pressed flat shows less of its list, not the list over its footer.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(files),
            )
            .child(self.render_footer(cx))
    }
}

impl FilePane {
    /// A bar under the toolbar (name field, delete question).
    fn bar(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .flex_none()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
    }

    /// The line of the host the pane shows; its shape says whether the files are here.
    fn render_mark(&self, cx: &Context<Self>) -> AnyElement {
        let host = match self.location {
            Location::Local => None,
            Location::Remote(id) => self.hosts.iter().find(|host| host.id == id),
        };
        let color = host.map_or(cx.theme().muted_foreground, |host| host_color(host, cx));
        let failed = (self.notice.as_ref()).is_some_and(|notice| notice.kind == NoticeKind::Error);
        let state = match self.fs {
            _ if self.loading => LineState::Busy,
            Some(_) => LineState::Live,
            None if failed => LineState::Down,
            None => LineState::Idle,
        };
        host_mark(color, state)
    }

    /// Where the pane looks, the folder (Enter goes there) and what can be done, as icons: the
    /// path gets the room.
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.side;
        let mono = cx.theme().mono_font_family.clone();
        self.bar(cx)
            .h(px(TOOLBAR_HEIGHT))
            .py_0()
            .pr_1()
            .gap_1()
            .child(self.render_mark(cx))
            .child(
                div()
                    .id(element_id(side, "location"))
                    .debug_selector(move || format!("{side}-location"))
                    .w_1_3()
                    .min_w(px(LOCATION_WIDTHS.0))
                    .max_w(px(LOCATION_WIDTHS.1))
                    .flex_none()
                    .child(
                        select_field(&self.location_select)
                            .appearance(false)
                            .menu_width(px(LOCATION_MENU_WIDTH)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(move || format!("{side}-path"))
                    .child(
                        text_field(&self.path_input)
                            .appearance(false)
                            .font_family(mono)
                            .text_xs(),
                    ),
            )
            .child(self.render_tools(cx))
    }

    /// Up, reload, new folder and hidden files.
    fn render_tools(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let side = self.side;
        let tool = |name: &str, icon: IconName, tip: std::borrow::Cow<'static, str>| {
            icon_button(element_id(side, name), icon, tip.into_owned())
        };
        let (hidden, tip) = if self.show_hidden {
            (IconName::Eye, t!("sftp.hide_hidden"))
        } else {
            (IconName::EyeOff, t!("sftp.show_hidden"))
        };
        h_flex()
            .flex_none()
            .child(
                tool("up", IconName::ArrowUp, t!("sftp.up_hint"))
                    .on_click(cx.listener(|this, _, window, cx| this.go_up(window, cx))),
            )
            .child(
                tool("refresh", IconName::RefreshCw, t!("sftp.refresh")).on_click(
                    cx.listener(|this, _, window, cx| this.load(this.path.clone(), window, cx)),
                ),
            )
            .child(
                tool("mkdir", IconName::FolderPlus, t!("sftp.new_folder_hint")).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.start_inline(InlineEdit::NewFolder, window, cx)
                    }),
                ),
            )
            .child(
                tool("hidden", hidden, tip)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_hidden(cx))),
            )
    }

    /// The name field of "new folder" and "rename".
    fn render_inline(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let caption = match self.inline.as_ref()? {
            InlineEdit::NewFolder => t!("sftp.new_folder_name").into_owned(),
            InlineEdit::Rename { from } => t!("sftp.rename_to", name = from).into_owned(),
        };
        let side = self.side;
        let ok = text_button(element_id(side, "inline-ok"), t!("common.ok").into_owned())
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.commit_inline(window, cx)));
        let cancel = text_button(
            element_id(side, "inline-cancel"),
            t!("common.cancel").into_owned(),
        )
        .ghost()
        .on_click(cx.listener(|this, _, window, cx| this.cancel_inline(window, cx)));
        Some(
            self.bar(cx)
                .child(muted(caption, cx).flex_none())
                .child(div().flex_1().child(text_field(&self.name_input)))
                .child(ok)
                .child(cancel),
        )
    }

    fn render_confirm(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let question = match self.confirm_delete.as_ref()?.as_slice() {
            [one] => t!("sftp.confirm_delete_one", name = one.name).into_owned(),
            many => t!("sftp.confirm_delete_many", count = many.len()).into_owned(),
        };
        let row = confirm_row(
            &format!("{}-delete", self.side),
            question,
            t!("common.delete").into_owned(),
            cx.listener(|this, _, window, cx| this.delete_confirmed(window, cx)),
            cx.listener(|this, _, window, cx| this.cancel_inline(window, cx)),
        );
        Some(
            row.flex_none()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border),
        )
    }

    fn render_titles(&self, columns: Columns, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .w_full()
            .px_3()
            .py_1()
            .gap_3()
            .text_xs()
            .text_color(theme.muted_foreground)
            .border_b_1()
            .border_color(theme.border)
            .children(columns.cells(
                div().child(t!("sftp.name").into_owned()),
                size_cell().child(t!("sftp.size").into_owned()),
                cell(DATE).child(t!("sftp.modified").into_owned()),
                cell(MODE).child(t!("sftp.mode").into_owned()),
            ))
    }

    /// How many files there are, and what is selected.
    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selection.targets();
        let text = if self.loading {
            t!("sftp.loading").into_owned()
        } else if selected.is_empty() {
            t!("sftp.footer", count = self.visible.len()).into_owned()
        } else {
            let size = (selected.iter())
                .filter_map(|index| self.entry(*index))
                .map(|entry| entry.size)
                .sum();
            t!(
                "sftp.footer_selected",
                count = selected.len(),
                total = self.visible.len(),
                size = format::bytes(size)
            )
            .into_owned()
        };
        h_flex()
            .flex_none()
            .h(px(FOOTER_HEIGHT))
            .px_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(muted(text, cx).text_xs())
    }
}
