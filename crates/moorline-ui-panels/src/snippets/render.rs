//! Drawing the snippets panel: the list on the left, the selected snippet or the editor on the
//! right.

use super::view::SnippetsPanel;
use crate::common::{element_id, header, muted, render_notice, small_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::model::Snippet;
use rust_i18n::t;

const LIST_WIDTH: f32 = 260.;

impl Render for SnippetsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("snippets-panel")
            .size_full()
            .bg(cx.theme().background);
        let title = match &self.host {
            Some(host) => t!("snippets.title_host", host = host.label).into_owned(),
            None => t!("snippets.title").into_owned(),
        };
        let detail = match &self.editor {
            Some(editor) => self.render_editor(editor, cx).into_any_element(),
            None => self.render_detail(cx),
        };
        let add = small_button("snippets-new", t!("snippets.new").into_owned())
            .primary()
            .tooltip(t!("snippets.new_hint").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)));
        self.wire_actions(root, cx)
            .child(header(title, cx).child(add))
            .children(render_notice(&self.notice, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(self.render_list(cx))
                    .child(div().flex_1().min_w_0().h_full().child(detail)),
            )
    }
}

impl SnippetsPanel {
    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = (self.visible.iter().enumerate())
            .filter_map(|(cursor, index)| {
                let snippet = self.snippets.get(*index)?;
                Some(self.render_row(cursor, snippet, cx))
            })
            .collect();
        let list = div()
            .id("snippets-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        v_flex()
            .w(px(LIST_WIDTH))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(div().p_2().child(Input::new(&self.search).small()))
            .child(self.wire_list_actions(list, cx).children(rows))
    }

    fn render_row(&self, cursor: usize, snippet: &Snippet, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(cursor);
        let subtitle = if snippet.description.is_empty() {
            snippet.body.clone()
        } else {
            snippet.description.clone()
        };
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(snippet.name.clone());
        v_flex()
            .id(element_id("snippet-row", cursor))
            .px_3()
            .py_2()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(selected, |this| this.bg(cx.theme().list_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.list_focus, cx);
                this.select(cursor, window, cx);
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(name)
                    .when(self.is_pinned(snippet.id), |this| {
                        this.child(muted(t!("snippets.pinned").into_owned(), cx).text_xs())
                    }),
            )
            .child(muted(subtitle, cx).text_xs().truncate())
            .into_any_element()
    }
}
