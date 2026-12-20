//! The snippets panel's keys: Ctrl+N, Ctrl+S, Escape, Ctrl+R, and the list's arrows, Enter
//! (paste), Ctrl+Enter (run) and Delete.

use super::view::SnippetsPanel;
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, RunSnippet, Save, SelectNext,
    SelectPrevious,
};
use crate::common::step_cursor;
use gpui::{Context, Div, InteractiveElement as _, Stateful, Window};

impl SnippetsPanel {
    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = step_cursor(self.cursor, delta, self.visible.len()) {
            self.select(next, window, cx);
        }
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &NewItem, window, cx| this.open_editor(None, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save_editor(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_editor(window, cx)))
            .on_action(cx.listener(|this, _: &Refresh, window, cx| this.reload(window, cx)))
    }

    pub(super) fn wire_list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(
                cx.listener(|this, _: &SelectPrevious, window, cx| this.step(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectNext, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.paste(false, cx)))
            .on_action(cx.listener(|this, _: &RunSnippet, _, cx| this.paste(true, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.confirm_delete = this.selected().map(|snippet| snippet.id);
                cx.notify();
            }))
    }
}
