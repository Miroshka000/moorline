//! Drawing the forwards panel and its list.

use super::rows::{ForwardRow, describe};
use super::view::ForwardsPanel;
use crate::common::{
    confirm_row, element_id, empty_state, format, header, muted, render_notice, small_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::forward::ForwardState;
use rust_i18n::t;

impl Render for ForwardsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("forwards-panel")
            .size_full()
            .bg(cx.theme().background);
        let title = match self.host {
            Some(host) => t!("forwards.title_host", host = self.host_label(host)).into_owned(),
            None => t!("forwards.title").into_owned(),
        };
        let add = small_button("forwards-new", t!("forwards.new").into_owned())
            .primary()
            .tooltip(t!("forwards.new_hint").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)));
        self.wire_actions(root, cx)
            .child(header(title, cx).child(add))
            .children(render_notice(&self.notice, cx))
            .children(self.render_form(cx))
            .child(self.render_list(cx))
    }
}

impl ForwardsPanel {
    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            let add = small_button("forwards-empty-new", t!("forwards.new").into_owned())
                .primary()
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)));
            return empty_state(
                t!("forwards.empty").into_owned(),
                Some(add.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        let rows: Vec<AnyElement> = (self.rows.iter().enumerate())
            .map(|(index, row)| self.render_row(index, row, cx))
            .collect();
        let list = div().id("forwards-list").flex_1().overflow_y_scroll();
        self.wire_list_actions(list, cx)
            .children(rows)
            .into_any_element()
    }

    fn render_row(&self, index: usize, row: &ForwardRow, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(index);
        let title = (row.spec.label.clone()).unwrap_or_else(|| describe(&row.spec.kind));
        h_flex()
            .id(element_id("forward-row", index))
            .w_full()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(selected, |this| this.bg(cx.theme().list_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        muted(self.details(row).join(" · "), cx)
                            .text_xs()
                            .truncate(),
                    ),
            )
            .child(state_label(row, cx))
            .child(self.render_row_actions(index, row, cx))
            .into_any_element()
    }

    /// Host, route, traffic, who opened it, until when, auto start.
    fn details(&self, row: &ForwardRow) -> Vec<String> {
        let mut details = vec![self.host_label(row.host())];
        if row.spec.label.is_some() {
            details.push(describe(&row.spec.kind));
        }
        if let Some(live) = &row.live {
            details.push(t!("forwards.connections", count = live.active_connections).into_owned());
            details.push(format!(
                "↓ {} ↑ {}",
                format::bytes(live.bytes_in),
                format::bytes(live.bytes_out)
            ));
        }
        if let Some(client) = &row.spec.created_by {
            details.push(t!("forwards.by_agent", client = client).into_owned());
        }
        if let Some(expires) = row.spec.expires_at {
            details.push(t!("forwards.until", time = format::date(expires)).into_owned());
        }
        if row.spec.auto_start {
            details.push(t!("forwards.auto").into_owned());
        }
        details
    }

    /// Start or stop, and delete (after a question) for saved forwards.
    fn render_row_actions(
        &self,
        index: usize,
        row: &ForwardRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if row.saved.is_some() && self.confirm_delete == row.saved {
            let deleting = row.clone();
            return confirm_row(
                &format!("forward-delete-{index}"),
                t!("forwards.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(move |this, _, _, cx| this.delete(&deleting, cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                }),
            )
            .into_any_element();
        }
        let toggle = match (row.is_running(), row.live.as_ref().map(|live| live.id)) {
            (true, Some(id)) => small_button(
                element_id("forward-stop", index),
                t!("forwards.stop").into_owned(),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.stop(id, cx))),
            _ => {
                let spec = row.spec.clone();
                small_button(
                    element_id("forward-start", index),
                    t!("forwards.start").into_owned(),
                )
                .primary()
                .on_click(cx.listener(move |this, _, _, cx| this.start(spec.clone(), cx)))
            }
        };
        h_flex()
            .gap_1()
            .child(toggle)
            .when_some(row.saved, |this, id| {
                this.child(
                    small_button(
                        element_id("forward-delete", index),
                        t!("common.delete").into_owned(),
                    )
                    .ghost()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.confirm_delete = Some(id);
                        cx.notify();
                    })),
                )
            })
            .into_any_element()
    }
}

/// The state as one short word in its color: running green, failed red, the rest muted.
fn state_label(row: &ForwardRow, cx: &Context<ForwardsPanel>) -> impl IntoElement {
    let theme = cx.theme();
    let (text, color) = match row.live.as_ref().map(|live| &live.state) {
        Some(ForwardState::Listening { bound_port }) => (
            t!("forwards.listening", port = bound_port).into_owned(),
            theme.success,
        ),
        Some(ForwardState::Starting) => {
            (t!("forwards.starting").into_owned(), theme.muted_foreground)
        }
        Some(ForwardState::Failed { error }) => (
            t!("forwards.failed", error = error).into_owned(),
            theme.danger,
        ),
        Some(ForwardState::Stopped) | None => {
            (t!("forwards.stopped").into_owned(), theme.muted_foreground)
        }
    };
    div().flex_none().text_sm().text_color(color).child(text)
}
