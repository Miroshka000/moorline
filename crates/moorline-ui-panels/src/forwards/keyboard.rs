//! The forwards panel's keys: Ctrl+N, Ctrl+S, Escape, Ctrl+R, and the list's arrows, Enter
//! (start or stop) and Delete.

use super::view::ForwardsPanel;
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, Save, SelectNext, SelectPrevious,
};
use crate::common::step_cursor;
use gpui::{Context, Div, InteractiveElement as _, Stateful};

impl ForwardsPanel {
    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewItem, window, cx| this.open_form(window, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.submit(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_form(window, cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.reload(cx)))
    }

    pub(super) fn wire_list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.toggle_selected(cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.confirm_delete = this
                    .cursor
                    .and_then(|i| this.rows.get(i))
                    .and_then(|row| row.saved);
                cx.notify();
            }))
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.cursor = step_cursor(self.cursor, delta, self.rows.len());
        self.confirm_delete = None;
        cx.notify();
    }

    /// Enter on a row: start it if stopped, stop it if running.
    fn toggle_selected(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.cursor.and_then(|i| self.rows.get(i)).cloned() else {
            return;
        };
        match (&row.live, row.is_running()) {
            (Some(live), true) => self.stop(live.id, cx),
            _ => self.start(row.spec, cx),
        }
    }
}
