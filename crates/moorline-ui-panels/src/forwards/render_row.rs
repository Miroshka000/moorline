//! A forward in the list: its name, its two ends with the rope between them, how it is doing,
//! start or stop and delete.

use super::ends::{Ends, line_state};
use super::row_text::{failure, name, state_word};
use super::rows::ForwardRow;
use super::view::ForwardsPanel;
use crate::common::{confirm_row, element_id, format};
use crate::look::{
    Column, IconName, Rope, SoftButton, Touch, cell, end_cell, host_color, icon_button, mono_text,
    quiet_text, row_end, row_line, row_note, table_row, table_titles, unfold,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement as _, Styled, div,
};
use gpui_component::{ActiveTheme, h_flex};
use rust_i18n::t;
use std::time::Instant;

const NAME: Column = Column::Share(1.);
const HERE: Column = Column::End(150.);
const ROPE: Column = Column::Fixed(72.);
const THERE: Column = Column::Share(1.3);
const STATE: Column = Column::Share(2.);
/// Delete, and start or stop.
const BUTTONS: u8 = 2;

impl ForwardsPanel {
    pub(super) fn render_titles(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = |key: &str| SharedString::from(t!(key).into_owned());
        table_titles(
            [
                (NAME, title("forwards.label")),
                (HERE, title("forwards.here")),
                (ROPE, SharedString::default()),
                (THERE, title("forwards.there")),
                (STATE, title("forwards.state")),
                (Column::actions(BUTTONS), SharedString::default()),
            ],
            cx,
        )
    }

    /// One line in columns, or, in a narrow panel, the name over the ends.
    pub(super) fn render_row(
        &self,
        index: usize,
        row: &ForwardRow,
        columns: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.cursor == Some(index);
        let line = if columns {
            self.in_columns(row, cx)
        } else {
            self.name_and_state(row, cx)
        };
        let touch = Touch::default();
        let line = line.child(self.render_buttons(index, row, &touch, cx));
        table_row(element_id("forward-row", index), selected, &touch, cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }))
            .child(line)
            .when(!columns, |this| this.child(self.ends_below(row, cx)))
            .child(unfold("failure", failure(row, cx)))
            .child(unfold("question", self.render_question(index, row, cx)))
            .into_any_element()
    }

    fn in_columns(&self, row: &ForwardRow, cx: &Context<Self>) -> Div {
        let ends = Ends::of(row);
        let state = h_flex()
            .gap_2()
            .child(state_word(row, cx))
            .child(quiet_text(self.details(row).join(" · "), cx));
        row_line()
            .child(cell(NAME).child(name(row, cx)))
            .child(cell(HERE).child(mono_text(ends.here.clone(), cx)))
            .child(cell(ROPE).child(self.rope(row, &ends, cx)))
            .child(cell(THERE).child(self.server_end(row, &ends, cx)))
            .child(cell(STATE).child(state))
    }

    fn name_and_state(&self, row: &ForwardRow, cx: &Context<Self>) -> Div {
        row_line()
            .child(div().flex_1().min_w_0().truncate().child(name(row, cx)))
            .child(div().flex_none().child(state_word(row, cx)))
    }

    /// The ends and the details under the name.
    fn ends_below(&self, row: &ForwardRow, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ends = Ends::of(row);
        let details = self.details(row).join(" · ");
        row_note()
            .child(
                h_flex()
                    .gap_3()
                    .child(mono_text(ends.here.clone(), cx).flex_none())
                    .child(cell(ROPE).child(self.rope(row, &ends, cx)))
                    .child(self.server_end(row, &ends, cx)),
            )
            .when(!details.is_empty(), |note| {
                note.child(quiet_text(details, cx).mt_1())
            })
    }

    fn rope(&self, row: &ForwardRow, ends: &Ends, cx: &Context<Self>) -> Rope {
        let host = self.hosts.iter().find(|host| host.id == row.host());
        let color = host.map_or(cx.theme().muted_foreground, |host| host_color(host, cx));
        let data =
            (row.live.as_ref()).is_some_and(|live| self.traffic.runs(live.id, Instant::now()));
        Rope::new(color, line_state(row), ends.towards).carries_data(data)
    }

    /// The host (unless the panel is that host's own) and the address on its side.
    fn server_end(&self, row: &ForwardRow, ends: &Ends, cx: &Context<Self>) -> Div {
        let address = match &ends.there {
            Some(address) => mono_text(address.clone(), cx),
            None => quiet_text(t!("forwards.anywhere").into_owned(), cx),
        };
        h_flex()
            .min_w_0()
            .gap_2()
            .when(self.host.is_none(), |end| {
                end.child(div().flex_none().child(self.host_label(row.host())))
            })
            .child(address)
    }

    /// Traffic, who opened it, until when, and whether it starts with the host.
    fn details(&self, row: &ForwardRow) -> Vec<String> {
        let mut details = Vec::new();
        if let Some(live) = &row.live
            && (live.active_connections > 0 || live.bytes_in > 0 || live.bytes_out > 0)
        {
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

    /// Start or stop, and delete for saved forwards.
    fn render_buttons(
        &self,
        index: usize,
        row: &ForwardRow,
        touch: &Touch,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.cursor == Some(index);
        let delete = row.saved.map(|id| {
            icon_button(
                element_id("forward-delete", index),
                IconName::Trash,
                t!("common.delete").into_owned(),
            )
            .debug_selector(move || format!("forward-delete-{index}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.confirm_delete = Some(id);
                cx.notify();
            }))
        });
        end_cell(BUTTONS)
            .child(row_end(touch, selected, None, delete.into_iter().collect()))
            .child(toggle_button(index, row, cx))
    }

    fn render_question(
        &self,
        index: usize,
        row: &ForwardRow,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let asked = row.saved.is_some() && self.confirm_delete == row.saved;
        let deleting = row.clone();
        asked.then(|| {
            row_note().child(confirm_row(
                &format!("forward-delete-{index}"),
                t!("forwards.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(move |this, _, _, cx| this.delete(&deleting, cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                }),
            ))
        })
    }
}

/// "Stop" for a running forward, "Start" otherwise.
fn toggle_button(index: usize, row: &ForwardRow, cx: &mut Context<ForwardsPanel>) -> SoftButton {
    let button = |name: &'static str, icon: IconName, tip: &str| {
        icon_button(element_id(name, index), icon, t!(tip).into_owned())
            .debug_selector(move || format!("{name}-{index}"))
    };
    match (row.is_running(), row.live.as_ref().map(|live| live.id)) {
        (true, Some(id)) => button("forward-stop", IconName::Square, "forwards.stop")
            .on_click(cx.listener(move |this, _, _, cx| this.stop(id, cx))),
        _ => {
            let row = row.clone();
            button("forward-start", IconName::Play, "forwards.start")
                .on_click(cx.listener(move |this, _, _, cx| this.start(&row, cx)))
        }
    }
}
