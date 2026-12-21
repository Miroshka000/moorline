//! Drawing the inline snippet editor.

use super::view::{SnippetEditor, SnippetsPanel};
use crate::common::{field, muted, small_button};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::{Input, Textarea};
use gpui_component::{Sizable as _, h_flex, v_flex};
use rust_i18n::t;

impl SnippetsPanel {
    pub(super) fn render_editor(
        &self,
        editor: &SnippetEditor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let input = |caption: &str, state, cx: &mut Context<Self>| {
            field(
                t!(caption).into_owned(),
                Input::new(state).small(),
                None,
                cx,
            )
        };
        let name = input("snippets.name", &editor.name, cx);
        let description = input("snippets.description", &editor.description, cx);
        let tags = input("snippets.tags", &editor.tags, cx);
        let body = field(
            t!("snippets.body").into_owned(),
            Textarea::new(&editor.body),
            None,
            cx,
        );
        v_flex()
            .id("snippet-editor")
            .size_full()
            .overflow_y_scroll()
            .gap_3()
            .p_3()
            .child(name)
            .child(body)
            .child(muted(t!("snippets.body_hint").into_owned(), cx).text_xs())
            .child(description)
            .child(tags)
            .child(self.render_editor_buttons(cx))
    }

    fn render_editor_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                small_button("snippet-save", t!("common.save").into_owned())
                    .primary()
                    .tooltip(t!("common.save_hint").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.save_editor(window, cx))),
            )
            .child(
                small_button("snippet-cancel", t!("common.cancel").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_editor(window, cx))),
            )
    }
}
