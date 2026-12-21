//! Drawing the inline snippet editor.

use super::view::{SnippetEditor, SnippetsPanel};
use crate::common::{field, muted};
use crate::look::{text_button, text_field};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::Textarea;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

/// The form does not grow wider than this.
const EDITOR_WIDTH: f32 = 640.;

impl SnippetsPanel {
    pub(super) fn render_editor(
        &self,
        editor: &SnippetEditor,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let input = |caption: &str, state, cx: &mut Context<Self>| {
            field(t!(caption).into_owned(), text_field(state), None, cx)
        };
        let name = input("snippets.name", &editor.name, cx);
        let description = input("snippets.description", &editor.description, cx);
        let tags = input("snippets.tags", &editor.tags, cx);
        let body = field(
            t!("snippets.body").into_owned(),
            Textarea::new(&editor.body).font_family(cx.theme().mono_font_family.clone()),
            None,
            cx,
        );
        let form = v_flex()
            .w_full()
            .max_w(px(EDITOR_WIDTH))
            .gap_3()
            .p_4()
            .child(name)
            .child(body)
            .child(muted(t!("snippets.body_hint").into_owned(), cx).text_xs())
            .child(description)
            .child(tags)
            .child(self.render_editor_buttons(cx));
        div()
            .id("snippet-editor")
            .size_full()
            .overflow_y_scroll()
            .child(form)
    }

    fn render_editor_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                text_button("snippet-save", t!("common.save").into_owned())
                    .primary()
                    .tooltip(t!("common.save_hint").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.save_editor(window, cx))),
            )
            .child(
                text_button("snippet-cancel", t!("common.cancel").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_editor(window, cx))),
            )
    }
}
