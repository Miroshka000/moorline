//! Drawing the forwards panel and its list.

use super::render_row::state_label;
use super::rows::{ForwardRow, describe};
use super::view::ForwardsPanel;
use crate::common::{
    confirm_row, element_id, empty_state, header, muted, render_notice, small_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme, h_flex, v_flex};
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
            .debug_selector(|| "forwards-new".into())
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
        let delete = row.saved.map(|id| {
            small_button(
                element_id("forward-delete", index),
                t!("common.delete").into_owned(),
            )
            .ghost()
            .debug_selector(move || format!("forward-delete-{index}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.confirm_delete = Some(id);
                cx.notify();
            }))
        });
        h_flex()
            .gap_1()
            .child(toggle_button(index, row, cx))
            .children(delete)
            .into_any_element()
    }
}

/// "Stop" for a running forward, "Start" otherwise.
fn toggle_button(index: usize, row: &ForwardRow, cx: &mut Context<ForwardsPanel>) -> Button {
    let button = |name: &'static str, label: &str| {
        small_button(element_id(name, index), t!(label).into_owned())
            .debug_selector(move || format!("{name}-{index}"))
    };
    match (row.is_running(), row.live.as_ref().map(|live| live.id)) {
        (true, Some(id)) => button("forward-stop", "forwards.stop")
            .on_click(cx.listener(move |this, _, _, cx| this.stop(id, cx))),
        _ => {
            let spec = row.spec.clone();
            button("forward-start", "forwards.start")
                .primary()
                .on_click(cx.listener(move |this, _, _, cx| this.start(spec.clone(), cx)))
        }
    }
}
