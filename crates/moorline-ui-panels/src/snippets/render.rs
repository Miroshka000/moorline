//! Drawing the snippets panel: the list on the left, the selected snippet or the editor on the
//! right.

use super::view::{SnippetEditor, SnippetsPanel, fill_error_text};
use crate::common::{
    confirm_row, element_id, empty_state, field, header, muted, render_notice, small_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, Textarea};
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::ids::SnippetId;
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

    fn render_detail(&self, cx: &mut Context<Self>) -> AnyElement {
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
        let pin_label = if self.is_pinned(id) {
            t!("snippets.unpin")
        } else {
            t!("snippets.pin")
        };
        let quiet = |button: Button| button.ghost();
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                small_button("snippet-paste", t!("snippets.paste").into_owned())
                    .primary()
                    .tooltip(t!("snippets.paste_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(false, cx))),
            )
            .child(
                small_button("snippet-run", t!("snippets.run").into_owned())
                    .tooltip(t!("snippets.run_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(true, cx))),
            )
            .child(
                quiet(small_button(
                    "snippet-edit",
                    t!("snippets.edit").into_owned(),
                ))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open_editor(Some(id), window, cx)),
                ),
            )
            .when(self.host.is_some(), |this| {
                this.child(
                    quiet(small_button("snippet-pin", pin_label.into_owned())).on_click(
                        cx.listener(move |this, _, window, cx| this.toggle_pin(id, window, cx)),
                    ),
                )
            })
            .child(
                quiet(small_button(
                    "snippet-delete",
                    t!("common.delete").into_owned(),
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_delete = Some(id);
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn render_editor(&self, editor: &SnippetEditor, cx: &mut Context<Self>) -> impl IntoElement {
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
