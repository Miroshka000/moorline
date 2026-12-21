//! Drawing a file pane: toolbar, inline name field, delete question, columns, footer.

use super::pane::{FilePane, InlineEdit};
use super::pane_rows::{DATE_WIDTH, MODE_WIDTH, SIZE_WIDTH};
use crate::actions::{Cancel, Refresh};
use crate::common::{confirm_row, element_id, muted, render_notice, small_button};
use gpui::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::Input;
use gpui_component::select::Select;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

/// Width of the location dropdown.
const LOCATION_WIDTH: f32 = 190.;

impl Render for FilePane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .children(render_notice(&self.hosts_notice, cx))
            .children(render_notice(&self.notice, cx))
            .children(self.render_inline(cx))
            .children(self.render_confirm(cx))
            .child(self.render_columns(cx))
            .child(self.render_list(cx))
            .child(self.render_footer(cx))
    }
}

impl FilePane {
    /// A bar under the toolbar (name field, delete question).
    fn bar(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.side;
        let up = small_button(element_id(side, "up"), t!("sftp.up").into_owned())
            .ghost()
            .tooltip(t!("sftp.up_hint").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.go_up(window, cx)));
        let refresh = small_button(element_id(side, "refresh"), t!("sftp.refresh").into_owned())
            .ghost()
            .on_click(cx.listener(|this, _, window, cx| this.load(this.path.clone(), window, cx)));
        let mkdir = small_button(
            element_id(side, "mkdir"),
            t!("sftp.new_folder").into_owned(),
        )
        .ghost()
        .tooltip(t!("sftp.new_folder_hint").into_owned())
        .on_click(
            cx.listener(|this, _, window, cx| this.start_inline(InlineEdit::NewFolder, window, cx)),
        );
        self.bar(cx)
            .gap_1()
            .child(
                div()
                    .id(element_id(side, "location"))
                    .debug_selector(move || format!("{side}-location"))
                    .w(px(LOCATION_WIDTH))
                    .flex_none()
                    .child(Select::new(&self.location_select).small()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(move || format!("{side}-path"))
                    .child(Input::new(&self.path_input).small()),
            )
            .child(up)
            .child(refresh)
            .child(mkdir)
    }

    /// The name field of "new folder" and "rename".
    fn render_inline(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let caption = match self.inline.as_ref()? {
            InlineEdit::NewFolder => t!("sftp.new_folder_name").into_owned(),
            InlineEdit::Rename { from } => t!("sftp.rename_to", name = from).into_owned(),
        };
        let side = self.side;
        let ok = small_button(element_id(side, "inline-ok"), t!("common.ok").into_owned())
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.commit_inline(window, cx)));
        let cancel = small_button(
            element_id(side, "inline-cancel"),
            t!("common.cancel").into_owned(),
        )
        .ghost()
        .on_click(cx.listener(|this, _, window, cx| this.cancel_inline(window, cx)));
        Some(
            self.bar(cx)
                .child(muted(caption, cx).flex_none())
                .child(div().flex_1().child(Input::new(&self.name_input).small()))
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
            row.px_2()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().border),
        )
    }

    fn render_columns(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().child(t!("sftp.name").into_owned()))
            .child(
                div()
                    .w(SIZE_WIDTH)
                    .text_right()
                    .child(t!("sftp.size").into_owned()),
            )
            .child(div().w(DATE_WIDTH).child(t!("sftp.modified").into_owned()))
            .child(div().w(MODE_WIDTH).child(t!("sftp.mode").into_owned()))
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let text = if self.loading {
            t!("sftp.loading").into_owned()
        } else {
            let selected = self.selection.targets().len();
            t!(
                "sftp.footer",
                count = self.visible.len(),
                selected = selected
            )
            .into_owned()
        };
        h_flex()
            .px_2()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(muted(text, cx).text_xs())
    }
}
