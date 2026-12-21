//! The docker panel's keys: Ctrl+R, Escape, and the list's arrows, Enter (logs) and Delete.

use super::parse::image_reference;
use super::view::{DockerPanel, DockerTab};
use crate::actions::{Cancel, Delete, LIST, Open, PANEL, Refresh, SelectNext, SelectPrevious};
use crate::common::step_cursor;
use gpui::{Context, Div, InteractiveElement as _, Stateful};
use moorline_api::agent::ContainerAction;

impl DockerPanel {
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.cursor = step_cursor(self.cursor, delta, self.row_count());
        self.danger = None;
        cx.notify();
    }

    fn open_selected(&mut self, cx: &mut Context<Self>) {
        if self.tab == DockerTab::Containers
            && let Some(container) = self.cursor.and_then(|i| self.containers.get(i))
        {
            let name = container.name.clone();
            self.show_logs(name, cx);
        }
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            DockerTab::Containers => {
                if let Some(container) = self.cursor.and_then(|i| self.containers.get(i)) {
                    let name = container.name.clone();
                    self.container_action(name, ContainerAction::Remove, false, cx);
                }
            }
            DockerTab::Images => {
                if let Some(image) = self.cursor.and_then(|i| self.images.get(i)) {
                    let reference = image_reference(image);
                    self.remove_image(reference, false, cx);
                }
            }
        }
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                this.danger = None;
                this.logs = None;
                cx.notify();
            }))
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
            .on_action(cx.listener(|this, _: &Open, _, cx| this.open_selected(cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete_selected(cx)))
    }
}
