//! The key manager's keys: Ctrl+N, Escape, Ctrl+R, and the list's arrows, Enter (copy the
//! public key) and Delete.

use super::view::{KeyForm, KeyManager};
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, SelectNext, SelectPrevious,
};
use crate::common::step_cursor;
use gpui::{Context, Div, InteractiveElement as _, Stateful};
use moorline_api::model::Identity;

impl KeyManager {
    fn selected(&self) -> Option<&Identity> {
        self.cursor.and_then(|index| self.identities.get(index))
    }

    /// Wires the panel-wide keys onto its root element.
    pub(super) fn actions(&self, root: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewItem, window, cx| {
                this.open_form(KeyForm::Generate, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_form(window, cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                this.reload(cx);
                this.look_for_keys(cx);
            }))
    }

    /// The list keys: arrows move, Enter copies the public key, Delete asks to delete.
    pub(super) fn list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| {
                if let Some(identity) = this.selected().cloned() {
                    this.copy_public_key(&identity, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.confirm_delete = this.selected().map(|identity| identity.id);
                cx.notify();
            }))
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.cursor = step_cursor(self.cursor, delta, self.identities.len());
        self.confirm_delete = None;
        cx.notify();
    }
}
