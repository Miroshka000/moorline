//! The known hosts' keys: Ctrl+R and Escape on the panel; arrows and Delete in the list.

use super::view::KnownHostsPanel;
use crate::actions::{Cancel, Delete, LIST, PANEL, Refresh, SelectNext, SelectPrevious};
use crate::common::step_cursor;
use gpui::{Context, Div, InteractiveElement as _, Stateful};

impl KnownHostsPanel {
    /// Wires the panel-wide keys onto its root element.
    pub(super) fn actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.reload(cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                this.confirm_forget = None;
                cx.notify();
            }))
    }

    /// The list keys: arrows move, Delete asks to forget the selected key.
    pub(super) fn list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                if let Some(index) = this.cursor {
                    this.ask_forget(index, cx);
                }
            }))
    }

    /// Moves among the rows the search leaves.
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let visible = self.visible(cx);
        let at = (self.cursor).and_then(|cursor| visible.iter().position(|row| *row == cursor));
        self.cursor = step_cursor(at, delta, visible.len()).map(|at| visible[at]);
        self.confirm_forget = None;
        cx.notify();
    }
}
