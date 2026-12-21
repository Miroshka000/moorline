//! Drawing the known hosts page: a header, the column titles and one row per key.

use super::view::{KnownHostsPanel, Place};
use crate::common::{
    confirm_row, element_id, empty_state, header, muted, render_notice, small_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::model::KnownHost;
use rust_i18n::t;

/// Widths of the fixed columns: host, key type and the forget button.
const HOST_WIDTH: f32 = 160.;
const TYPE_WIDTH: f32 = 150.;
const ACTION_WIDTH: f32 = 90.;

impl Render for KnownHostsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("known-hosts")
            .size_full()
            .bg(cx.theme().background);
        self.actions(root, cx)
            .child(self.render_header(cx))
            .children(render_notice(&self.notice, cx))
            .child(self.render_body(cx))
    }
}

impl KnownHostsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        header(t!("known_hosts.title").into_owned(), cx).child(
            small_button(
                "known-hosts-refresh",
                t!("known_hosts.refresh").into_owned(),
            )
            .ghost()
            .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
        )
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.entries.is_empty() {
            let text = if self.loaded {
                t!("known_hosts.empty")
            } else {
                t!("known_hosts.loading")
            };
            return empty_state(text.into_owned(), None, cx).into_any_element();
        }
        let rows: Vec<AnyElement> = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| self.render_row(index, entry, cx))
            .collect();
        let list = div()
            .id("known-hosts-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(column_titles(cx))
            .child(self.list_actions(list, cx).children(rows))
            .into_any_element()
    }

    fn render_row(&self, index: usize, entry: &KnownHost, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(index);
        let host = self
            .host_label(entry)
            .map_or_else(|| t!("known_hosts.no_host").into_owned(), str::to_owned);
        let line = row_frame()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(entry.endpoint.clone()),
            )
            .child(fixed(HOST_WIDTH).child(muted(host, cx).truncate()))
            .child(fixed(TYPE_WIDTH).child(muted(entry.key_type.clone(), cx).truncate()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(entry.fingerprint.clone()),
            )
            .child(fixed(ACTION_WIDTH).child(self.forget_button(index, cx)));
        v_flex()
            .id(element_id("known-host", index))
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(selected, |this| this.bg(cx.theme().list_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }))
            .child(line)
            .children(self.render_question(index, entry, cx))
            .into_any_element()
    }

    fn forget_button(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement {
        small_button(
            element_id("known-host-forget", index),
            t!("common.delete").into_owned(),
        )
        .ghost()
        .debug_selector(move || format!("known-host-forget-{index}"))
        .on_click(cx.listener(move |this, _, _, cx| this.ask_forget(index, cx)))
    }

    /// "Forget the keys of <address>?" under the row that asked.
    fn render_question(
        &self,
        index: usize,
        entry: &KnownHost,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let place = Place::of(entry);
        if self.confirm_forget.as_ref() != Some(&place) || !self.is_first_of(index, &place) {
            return None;
        }
        let question = t!("known_hosts.confirm_forget", endpoint = entry.endpoint).into_owned();
        let row = confirm_row(
            "known-host-forget-confirm",
            question,
            t!("common.delete").into_owned(),
            cx.listener(move |this, _, _, cx| this.forget(place.clone(), cx)),
            cx.listener(|this, _, _, cx| {
                this.confirm_forget = None;
                cx.notify();
            }),
        );
        Some(div().px_3().pb_2().child(row).into_any_element())
    }
}

/// The titles above the rows.
fn column_titles(cx: &Context<KnownHostsPanel>) -> impl IntoElement {
    let title = |key: &str| muted(t!(key).into_owned(), cx).text_xs();
    row_frame()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(div().flex_1().min_w_0().child(title("known_hosts.address")))
        .child(fixed(HOST_WIDTH).child(title("known_hosts.host")))
        .child(fixed(TYPE_WIDTH).child(title("known_hosts.key_type")))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(title("known_hosts.fingerprint")),
        )
        .child(fixed(ACTION_WIDTH))
}

fn row_frame() -> Div {
    h_flex().w_full().gap_3().px_3().py_2().items_center()
}

fn fixed(width: f32) -> Div {
    div().w(px(width)).flex_none().min_w_0()
}

impl KnownHostsPanel {
    /// Whether `index` is the first row of `place` (a place with several key types asks once).
    fn is_first_of(&self, index: usize, place: &Place) -> bool {
        self.entries
            .iter()
            .position(|entry| Place::of(entry) == *place)
            == Some(index)
    }
}
