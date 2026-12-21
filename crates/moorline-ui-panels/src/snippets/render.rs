//! Drawing the snippets panel: with room for it, the list on the left and the selected snippet or
//! the editor on the right; in the narrow panel of a host the selected snippet opens in its place
//! in the list.

use super::view::SnippetsPanel;
use crate::common::{element_id, empty_state, render_page_notice};
use crate::look::{
    IconName, Touch, mono_text, page_bar, row_line, row_note, soft_scroll, table_row, table_sheet,
    text_button, text_field, unfold,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, StatefulInteractiveElement, Styled, Window, container_query, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, Icon, Sizable as _, h_flex, v_flex};
use moorline_api::model::Snippet;
use rust_i18n::t;

/// From this width on the list and the snippet stand side by side.
const ROOM_FOR_BOTH: Pixels = px(620.);
const LIST_WIDTH: f32 = 300.;
const SEARCH_WIDTH: f32 = 300.;

impl Render for SnippetsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("snippets-panel")
            .size_full()
            .bg(cx.theme().background);
        let panel = cx.entity();
        let body = container_query(move |size, _, cx| {
            let both = size.width >= ROOM_FOR_BOTH;
            panel.update(cx, |panel, cx| panel.render_body(both, cx))
        });
        self.wire_actions(root, cx)
            .child(self.render_bar(cx))
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(render_page_notice(&self.notice, cx))
    }
}

impl SnippetsPanel {
    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let add = text_button("snippets-new", t!("snippets.new").into_owned())
            .primary()
            .tooltip(t!("snippets.new_hint").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)));
        let glass = Icon::new(IconName::Search)
            .small()
            .text_color(cx.theme().muted_foreground);
        let search = text_field(&self.search).prefix(glass).cleanable(true);
        page_bar(cx).child(add).child(
            div()
                .flex_1()
                .min_w_0()
                .max_w(px(SEARCH_WIDTH))
                .child(search),
        )
    }

    fn render_body(&self, both: bool, cx: &mut Context<Self>) -> AnyElement {
        if !both {
            return match &self.editor {
                Some(editor) => self.render_editor(editor, cx).into_any_element(),
                None => self.render_list(true, cx).into_any_element(),
            };
        }
        let right = match &self.editor {
            Some(editor) => self.render_editor(editor, cx).into_any_element(),
            None => self.render_detail(cx),
        };
        let list = div()
            .w(px(LIST_WIDTH))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(self.render_list(false, cx));
        h_flex()
            .size_full()
            .items_start()
            .child(list)
            .child(div().flex_1().min_w_0().h_full().child(right))
            .into_any_element()
    }

    /// The rows; with `opens` the selected one holds the whole snippet.
    fn render_list(&self, opens: bool, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = (self.visible.iter().enumerate())
            .filter_map(|(cursor, index)| {
                let snippet = self.snippets.get(*index)?;
                Some(self.render_row(cursor, snippet, opens, cx))
            })
            .collect();
        let empty = rows.is_empty();
        let list = div().id("snippets-list").size_full();
        let list = self
            .wire_list_actions(list, cx)
            .when(empty, |list| {
                let text = if self.snippets.is_empty() {
                    t!("snippets.empty")
                } else {
                    t!("snippets.nothing_found")
                };
                list.child(empty_state(text.into_owned(), cx))
            })
            .children(rows);
        soft_scroll(list).into_any_element()
    }

    fn render_row(
        &self,
        cursor: usize,
        snippet: &Snippet,
        opens: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.cursor == Some(cursor);
        let id = element_id("snippet-row", cursor);
        let title = self.row_title(snippet, cx);
        if opens && selected {
            let whole = row_note().child(self.render_selected(snippet, cx));
            // Clicks inside belong to the fields and buttons.
            return table_sheet(id, cx)
                .child(title)
                .child(unfold("whole", Some(whole)))
                .into_any_element();
        }
        let first_line = snippet.body.lines().next().unwrap_or_default().to_owned();
        let command = mono_text(first_line, cx).text_color(cx.theme().muted_foreground);
        table_row(id, selected, &Touch::default(), cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.list_focus, cx);
                this.select(cursor, window, cx);
            }))
            .child(title)
            .child(row_note().child(command))
            .child(unfold("whole", None::<Div>))
            .into_any_element()
    }

    /// The name, and a pin for a snippet pinned to the panel's host.
    fn row_title(&self, snippet: &Snippet, cx: &Context<Self>) -> Div {
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(snippet.name.clone());
        let pin = Icon::new(IconName::Pin)
            .xsmall()
            .text_color(cx.theme().muted_foreground);
        row_line()
            .child(name)
            .when(self.is_pinned(snippet.id), |line| line.child(pin))
    }
}
