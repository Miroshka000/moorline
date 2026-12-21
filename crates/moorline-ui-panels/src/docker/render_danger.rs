//! "Are you sure?" under the container or image it is about.

use super::view::{Danger, DockerPanel};
use crate::common::confirm_row;
use crate::look::row_note;
use gpui::{Context, Div, ParentElement};
use moorline_api::agent::ContainerAction;
use rust_i18n::t;

impl DockerPanel {
    pub(super) fn render_danger(&self, cx: &mut Context<Self>) -> Option<Div> {
        let danger = self.danger.clone()?;
        let (question, confirm) = match &danger {
            Danger::Container {
                name,
                action: ContainerAction::Stop,
            } => (t!("docker.confirm_stop", name = name), t!("docker.stop")),
            Danger::Container { name, .. } => (
                t!("docker.confirm_remove", name = name),
                t!("common.delete"),
            ),
            Danger::RemoveImage(image) => (
                t!("docker.confirm_remove_image", image = image),
                t!("common.delete"),
            ),
        };
        Some(row_note().child(confirm_row(
            "docker-danger",
            question.into_owned(),
            confirm.into_owned(),
            cx.listener(move |this, _, _, cx| match danger.clone() {
                Danger::Container { name, action } => this.container_action(name, action, true, cx),
                Danger::RemoveImage(image) => this.remove_image(image, true, cx),
            }),
            cx.listener(|this, _, _, cx| {
                this.danger = None;
                cx.notify();
            }),
        )))
    }
}
