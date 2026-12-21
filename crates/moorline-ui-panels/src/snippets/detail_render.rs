//! Drawing the selected snippet: its variables, the filled-in command and what to do with it.

use super::view::{SnippetsPanel, fill_error_text};
use crate::common::{confirm_row, empty_state, field, muted, small_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::ids::SnippetId;
use rust_i18n::t;

impl SnippetsPanel {
    pub(super) fn render_detail(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(snippet) = self.selected().cloned() else {
            let add = small_button("snippets-empty-new", t!("snippets.new").into_owned())
                .primary()
                .on_click(cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)));
            return empty_state(
                t!("snippets.empty").into_owned(),
                Some(add.into_any_element()),
                cx,
            )
            .into_any_element();
        };
        let variables: Vec<Div> = (self.variables.iter())
            .map(|(name, input)| field(name.clone(), Input::new(input).small(), None, cx))
            .collect();
        v_flex()
            .id("snippet-detail")
            .size_full()
            .overflow_y_scroll()
            .gap_3()
            .p_3()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(snippet.name.clone()),
            )
            .when(!snippet.description.is_empty(), |this| {
                this.child(muted(snippet.description.clone(), cx))
            })
            .when(!snippet.tags.is_empty(), |this| {
                this.child(muted(snippet.tags.join(", "), cx).text_xs())
            })
            .children(variables)
            .child(self.render_preview(cx))
            .child(self.render_detail_actions(snippet.id, cx))
            .into_any_element()
    }

    /// The command as it will be pasted, or what is still missing.
    fn render_preview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = match self.filled(cx) {
            Some(Ok(text)) => text,
            Some(Err(error)) => fill_error_text(&error),
            None => String::new(),
        };
        div()
            .p_2()
            .rounded(cx.theme().radius)
            .bg(cx.theme().muted)
            .text_sm()
            .font_family(cx.theme().mono_font_family.clone())
            .child(preview)
    }

    fn render_detail_actions(&self, id: SnippetId, cx: &mut Context<Self>) -> AnyElement {
        if self.confirm_delete == Some(id) {
            return confirm_row(
                "snippet-delete",
                t!("snippets.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(move |this, _, window, cx| this.delete(id, window, cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                }),
            )
            .into_any_element();
        }
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                small_button("snippet-paste", t!("snippets.paste").into_owned())
                    .primary()
                    .tooltip(t!("snippets.paste_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(false, cx))),
            )
            .children(self.can_run().then(|| {
                small_button("snippet-run", t!("snippets.run").into_owned())
                    .tooltip(t!("snippets.run_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(true, cx)))
            }))
            .children(self.render_manage_buttons(id, cx))
            .into_any_element()
    }

    /// Edit, pin (for a host) and delete: quieter than paste and run.
    fn render_manage_buttons(&self, id: SnippetId, cx: &mut Context<Self>) -> Vec<Button> {
        let quiet = |name: &str, label: String| small_button(name.to_owned(), label).ghost();
        let mut buttons = vec![
            quiet("snippet-edit", t!("snippets.edit").into_owned()).on_click(
                cx.listener(move |this, _, window, cx| this.open_editor(Some(id), window, cx)),
            ),
        ];
        if self.host.is_some() {
            let pin = if self.is_pinned(id) {
                t!("snippets.unpin")
            } else {
                t!("snippets.pin")
            };
            buttons.push(
                quiet("snippet-pin", pin.into_owned()).on_click(
                    cx.listener(move |this, _, window, cx| this.toggle_pin(id, window, cx)),
                ),
            );
        }
        buttons.push(
            quiet("snippet-delete", t!("common.delete").into_owned()).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.confirm_delete = Some(id);
                    cx.notify();
                },
            )),
        );
        buttons
    }
}
