//! Drawing the forwards panel: the bar or the form in its place, and the list.

use super::view::ForwardsPanel;
use crate::common::{empty_state, render_notice, render_page_notice};
use crate::look::{page_bar, soft_scroll, text_button, unfold};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled,
    Window, container_query, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, v_flex};
use rust_i18n::t;

/// From this width on a forward is one line in columns.
const ROOM_FOR_COLUMNS: Pixels = px(720.);

impl Render for ForwardsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("forwards-panel")
            .size_full()
            .bg(cx.theme().background);
        let panel = cx.entity();
        // The page is a wide tab or the narrow panel of a host: known once it is laid out.
        let body = container_query(move |size, _, cx| {
            let columns = size.width >= ROOM_FOR_COLUMNS;
            panel.update(cx, |panel, cx| panel.render_body(columns, cx))
        });
        self.wire_actions(root, cx).child(body)
    }
}

impl ForwardsPanel {
    fn render_body(&self, columns: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let bar = self.form.is_none().then(|| self.render_bar(cx));
        let form = self.form.as_ref();
        let form = form.map(|form| self.render_form(form, columns, cx).into_any_element());
        // What a form is told stands under the form.
        let (in_form, on_page) = match &self.form {
            Some(_) => (&self.notice, &None),
            None => (&None, &self.notice),
        };
        v_flex()
            .size_full()
            .child(unfold("bar", bar))
            .child(unfold("form", form))
            .child(render_notice("notice", in_form, cx))
            .when(columns && !self.rows.is_empty(), |body| {
                body.child(self.render_titles(cx))
            })
            .child(self.render_list(columns, cx))
            .child(render_page_notice(on_page, cx))
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        page_bar(cx).child(
            text_button("forwards-new", t!("forwards.new").into_owned())
                .primary()
                .debug_selector(|| "forwards-new".into())
                .tooltip(t!("forwards.new_hint").into_owned())
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx))),
        )
    }

    fn render_list(&self, columns: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            let nothing = empty_state(t!("forwards.empty").into_owned(), cx);
            return nothing.flex_1().into_any_element();
        }
        let rows: Vec<AnyElement> = (self.rows.iter().enumerate())
            .map(|(index, row)| self.render_row(index, row, columns, cx))
            .collect();
        let list = div().id("forwards-list").flex_1().min_h_0();
        soft_scroll(self.wire_list_actions(list, cx).children(rows)).into_any_element()
    }
}
