//! Drawing the known hosts page: the search and one row per trusted key.

use super::view::{KnownHostsPanel, Place};
use crate::common::{HostLines, confirm_row, element_id, empty_state, render_page_notice};
use crate::look::{
    Column, IconName, SoftButton, Touch, cell, end_cell, icon_button, mono_text, page_bar,
    quiet_text, row_end, row_line, row_note, soft_scroll, table_row, table_titles, text_field,
    unfold,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, container_query, div, px,
};
use gpui_component::{ActiveTheme, Icon, Sizable as _, h_flex, v_flex};
use moorline_api::model::KnownHost;
use rust_i18n::t;

/// From this width on a key is one line in columns, its whole fingerprint in it.
const ROOM_FOR_COLUMNS: Pixels = px(860.);
const SEARCH_WIDTH: f32 = 300.;

const ADDRESS: Column = Column::Share(1.);
const HOST: Column = Column::Fixed(150.);
const KEY_TYPE: Column = Column::Fixed(150.);
/// `SHA256:` and 43 characters.
const FINGERPRINT: Column = Column::Fixed(372.);
const BUTTONS: u8 = 1;

impl Render for KnownHostsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("known-hosts")
            .size_full()
            .bg(cx.theme().background);
        let panel = cx.entity();
        let list = container_query(move |size, _, cx| {
            let columns = size.width >= ROOM_FOR_COLUMNS;
            panel.update(cx, |panel, cx| panel.render_list(columns, cx))
        });
        self.actions(root, cx)
            .child(self.render_search(cx))
            .child(div().flex_1().min_h_0().w_full().child(list))
            .child(render_page_notice(&self.notice, cx))
    }
}

impl KnownHostsPanel {
    fn render_search(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let glass = Icon::new(IconName::Search)
            .small()
            .text_color(cx.theme().muted_foreground);
        page_bar(cx).child(
            div()
                .w_full()
                .max_w(px(SEARCH_WIDTH))
                .child(text_field(&self.search).prefix(glass).cleanable(true)),
        )
    }

    fn render_list(&self, columns: bool, cx: &mut Context<Self>) -> AnyElement {
        let visible = self.visible(cx);
        if visible.is_empty() {
            let text = match (self.loaded, self.entries.is_empty()) {
                (false, _) => t!("known_hosts.loading"),
                (true, true) => t!("known_hosts.empty"),
                (true, false) => t!("known_hosts.nothing_found"),
            };
            return empty_state(text.into_owned(), cx).into_any_element();
        }
        let lines = HostLines::now(&self.core);
        let rows: Vec<AnyElement> = visible
            .into_iter()
            .map(|index| self.render_row(index, &self.entries[index], columns, &lines, cx))
            .collect();
        let list = div().id("known-hosts-list").flex_1().min_h_0();
        let list = self.list_actions(list, cx).children(rows);
        v_flex()
            .size_full()
            .when(columns, |body| body.child(column_titles(cx)))
            .child(soft_scroll(list))
            .into_any_element()
    }

    fn render_row(
        &self,
        index: usize,
        entry: &KnownHost,
        columns: bool,
        lines: &HostLines,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.cursor == Some(index);
        let address = mono_text(entry.endpoint.clone(), cx);
        let host = match self.saved_host(entry) {
            Some(host) => lines.name(host, cx),
            None => quiet_text(t!("known_hosts.no_host").into_owned(), cx),
        };
        let key_type =
            mono_text(entry.key_type.clone(), cx).text_color(cx.theme().muted_foreground);
        let fingerprint = mono_text(entry.fingerprint.clone(), cx);
        let forget = self.forget_button(index, cx);
        let touch = Touch::default();
        let end = end_cell(BUTTONS).child(row_end(&touch, selected, None, vec![forget]));
        let row = table_row(element_id("known-host", index), selected, &touch, cx).on_click(
            cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }),
        );
        let row = if columns {
            row.child(
                row_line()
                    .child(cell(ADDRESS).child(address))
                    .child(cell(HOST).child(host))
                    .child(cell(KEY_TYPE).child(key_type))
                    .child(cell(FINGERPRINT).child(fingerprint))
                    .child(end),
            )
        } else {
            let proof = h_flex()
                .gap_3()
                .flex_wrap()
                .child(key_type)
                .child(fingerprint);
            row.child(
                row_line()
                    .child(cell(ADDRESS).child(address))
                    .child(host)
                    .child(end),
            )
            .child(row_note().child(proof))
        };
        row.child(unfold("question", self.render_question(index, entry, cx)))
            .into_any_element()
    }

    fn forget_button(&self, index: usize, cx: &mut Context<Self>) -> SoftButton {
        icon_button(
            element_id("known-host-forget", index),
            IconName::Trash,
            t!("common.delete").into_owned(),
        )
        .debug_selector(move || format!("known-host-forget-{index}"))
        .on_click(cx.listener(move |this, _, _, cx| this.ask_forget(index, cx)))
    }

    /// "Forget the keys of <address>?" under the row that asked.
    fn render_question(
        &self,
        index: usize,
        entry: &KnownHost,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let place = Place::of(entry);
        if self.confirm_forget.as_ref() != Some(&place) || !self.is_first_of(index, &place) {
            return None;
        }
        let question = t!("known_hosts.confirm_forget", endpoint = entry.endpoint).into_owned();
        Some(row_note().child(confirm_row(
            "known-host-forget-confirm",
            question,
            t!("common.delete").into_owned(),
            cx.listener(move |this, _, _, cx| this.forget(place.clone(), cx)),
            cx.listener(|this, _, _, cx| {
                this.confirm_forget = None;
                cx.notify();
            }),
        )))
    }

    /// Whether `index` is the first row of `place` (a place with several key types asks once).
    fn is_first_of(&self, index: usize, place: &Place) -> bool {
        self.entries
            .iter()
            .position(|entry| Place::of(entry) == *place)
            == Some(index)
    }
}

/// The titles above the rows.
fn column_titles(cx: &Context<KnownHostsPanel>) -> impl IntoElement + use<> {
    let title = |key: &str| SharedString::from(t!(key).into_owned());
    table_titles(
        [
            (ADDRESS, title("known_hosts.address")),
            (HOST, title("known_hosts.host")),
            (KEY_TYPE, title("known_hosts.key_type")),
            (FINGERPRINT, title("known_hosts.fingerprint")),
            (Column::actions(BUTTONS), SharedString::default()),
        ],
        cx,
    )
}
