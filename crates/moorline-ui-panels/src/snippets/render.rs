//! Drawing the snippets panel: the list on the left, the selected snippet or the editor on the
//! right.

use super::view::{SnippetEditor, SnippetsPanel, fill_error_text};
use crate::common::{empty_state, field, header, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, Textarea};
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::model::Snippet;
use rust_i18n::t;

const LIST_WIDTH: f32 = 260.;

impl Render for SnippetsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            None => self.render_detail(window, cx),
        };
        self.wire_actions(root, cx)
            .child(
                header(title, cx).child(
                    Button::new("snippets-new")
                        .small()
                        .primary()
                        .label(t!("snippets.new").into_owned())
                        .tooltip(t!("snippets.new_hint").into_owned())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)),
                        ),
                ),
            )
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
        let rows: Vec<AnyElement> = self
            .visible
            .iter()
            .enumerate()
            .filter_map(|(cursor, index)| {
                self.snippets
                    .get(*index)
                    .map(|s| self.render_row(cursor, s, cx))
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
        let pinned = self.is_pinned(snippet.id);
        let subtitle = if snippet.description.is_empty() {
            snippet.body.clone()
        } else {
            snippet.description.clone()
        };
        v_flex()
            .id(SharedString::from(format!("snippet-row-{cursor}")))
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
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(snippet.name.clone()),
                    )
                    .when(pinned, |this| {
                        this.child(muted(t!("snippets.pinned").into_owned(), cx).text_xs())
                    }),
            )
            .child(muted(subtitle, cx).text_xs().truncate())
            .into_any_element()
    }

    fn render_detail(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(snippet) = self.selected().cloned() else {
            let add = Button::new("snippets-empty-new")
                .small()
                .primary()
                .label(t!("snippets.new").into_owned())
                .on_click(cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)));
            return empty_state(
                t!("snippets.empty").into_owned(),
                Some(add.into_any_element()),
                cx,
            )
            .into_any_element();
        };
        let preview = match self.filled(cx) {
            Some(Ok(text)) => text,
            Some(Err(error)) => fill_error_text(&error),
            None => String::new(),
        };
        let id = snippet.id;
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
            .children(
                self.variables
                    .iter()
                    .map(|(name, input)| field(name.clone(), Input::new(input).small(), None, cx)),
            )
            .child(
                div()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().muted)
                    .text_sm()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(preview),
            )
            .child(self.render_detail_actions(id, cx))
            .into_any_element()
    }

    fn render_detail_actions(
        &self,
        id: moorline_api::ids::SnippetId,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pinned = self.is_pinned(id);
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("snippet-paste")
                    .small()
                    .primary()
                    .label(t!("snippets.paste").into_owned())
                    .tooltip(t!("snippets.paste_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(false, cx))),
            )
            .child(
                Button::new("snippet-run")
                    .small()
                    .label(t!("snippets.run").into_owned())
                    .tooltip(t!("snippets.run_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(true, cx))),
            )
            .child(
                Button::new("snippet-edit")
                    .small()
                    .ghost()
                    .label(t!("snippets.edit").into_owned())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_editor(Some(id), window, cx)
                    })),
            )
            .when(self.host.is_some(), |this| {
                let label = if pinned {
                    t!("snippets.unpin")
                } else {
                    t!("snippets.pin")
                };
                this.child(
                    Button::new("snippet-pin")
                        .small()
                        .ghost()
                        .label(label.into_owned())
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.toggle_pin(id, window, cx)),
                        ),
                )
            })
            .map(|this| {
                if self.confirm_delete {
                    this.child(muted(t!("snippets.confirm_delete").into_owned(), cx))
                        .child(
                            Button::new("snippet-delete-yes")
                                .small()
                                .danger()
                                .label(t!("common.delete").into_owned())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.delete_selected(window, cx)
                                })),
                        )
                        .child(
                            Button::new("snippet-delete-no")
                                .small()
                                .ghost()
                                .label(t!("common.cancel").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_delete = false;
                                    cx.notify();
                                })),
                        )
                } else {
                    this.child(
                        Button::new("snippet-delete")
                            .small()
                            .ghost()
                            .label(t!("common.delete").into_owned())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_delete = true;
                                cx.notify();
                            })),
                    )
                }
            })
    }

    fn render_editor(&self, editor: &SnippetEditor, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("snippet-editor")
            .size_full()
            .overflow_y_scroll()
            .gap_3()
            .p_3()
            .child(field(
                t!("snippets.name").into_owned(),
                Input::new(&editor.name).small(),
                None,
                cx,
            ))
            .child(field(
                t!("snippets.body").into_owned(),
                Textarea::new(&editor.body),
                None,
                cx,
            ))
            .child(muted(t!("snippets.body_hint").into_owned(), cx).text_xs())
            .child(field(
                t!("snippets.description").into_owned(),
                Input::new(&editor.description).small(),
                None,
                cx,
            ))
            .child(field(
                t!("snippets.tags").into_owned(),
                Input::new(&editor.tags).small(),
                None,
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("snippet-save")
                            .small()
                            .primary()
                            .label(t!("common.save").into_owned())
                            .tooltip(t!("common.save_hint").into_owned())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_editor(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("snippet-cancel")
                            .small()
                            .ghost()
                            .label(t!("common.cancel").into_owned())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_editor(window, cx)),
                            ),
                    ),
            )
    }
}
