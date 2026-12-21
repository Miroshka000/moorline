//! What the user does to containers and images.

use super::command::{self, LOG_LINES};
use super::exec::checked;
use super::parse::image_reference;
use super::view::{Danger, DockerPanel, Logs, PULL_TIMEOUT_SECS, QUICK_TIMEOUT_SECS};
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::agent::{ContainerAction, DockerImage};
use moorline_api::shell::{DockerName, ImageRef};
use rust_i18n::t;

impl DockerPanel {
    /// Runs a container action; Stop and Remove ask first.
    pub(super) fn container_action(
        &mut self,
        name: String,
        action: ContainerAction,
        confirmed: bool,
        cx: &mut Context<Self>,
    ) {
        let dangerous = matches!(action, ContainerAction::Stop | ContainerAction::Remove);
        if dangerous && !confirmed {
            self.danger = Some(Danger::Container { name, action });
            cx.notify();
            return;
        }
        self.danger = None;
        let built =
            DockerName::new(name).and_then(|name| command::container_action(&action, &name));
        self.exec(
            built,
            QUICK_TIMEOUT_SECS,
            cx,
            |this, output, cx| match checked(output) {
                Ok(_) => this.refresh(cx),
                Err(error) => this.show_error(&error),
            },
        );
    }

    pub(super) fn remove_image(&mut self, image: String, confirmed: bool, cx: &mut Context<Self>) {
        if !confirmed {
            self.danger = Some(Danger::RemoveImage(image));
            cx.notify();
            return;
        }
        self.danger = None;
        let built = ImageRef::new(image).and_then(|image| command::remove_image(&image));
        self.exec(
            built,
            QUICK_TIMEOUT_SECS,
            cx,
            |this, output, cx| match checked(output) {
                Ok(_) => this.refresh(cx),
                Err(error) => this.show_error(&error),
            },
        );
    }

    pub(super) fn pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let image = self.pull_input.read(cx).value().trim().to_owned();
        if image.is_empty() {
            return;
        }
        // A name that is not an image stays in the field, to be fixed.
        let reference = match ImageRef::new(image.clone()) {
            Ok(reference) => reference,
            Err(error) => {
                self.show_error(&error);
                cx.notify();
                return;
            }
        };
        self.notice = Some(Notice::info(
            t!("docker.pulling", image = image).into_owned(),
        ));
        self.pull_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let built = command::pull_image(&reference);
        self.exec(
            built,
            PULL_TIMEOUT_SECS,
            cx,
            |this, output, cx| match checked(output) {
                Ok(_) => {
                    this.notice = Some(Notice::info(t!("docker.pulled").into_owned()));
                    this.refresh(cx);
                }
                Err(error) => this.show_error(&error),
            },
        );
    }

    pub(super) fn show_logs(&mut self, name: String, cx: &mut Context<Self>) {
        self.logs = Some(Logs {
            container: name.clone(),
            text: String::new(),
            loading: true,
        });
        let built = DockerName::new(name.clone())
            .and_then(|container| command::logs(&container, LOG_LINES));
        self.exec(built, QUICK_TIMEOUT_SECS, cx, move |this, output, _| {
            let text = checked(output).unwrap_or_else(|error| crate::common::format::error(&error));
            if let Some(logs) = this.logs.as_mut().filter(|logs| logs.container == name) {
                logs.text = text;
                logs.loading = false;
                // The newest lines are the ones to read.
                this.logs_scroll.scroll_to_bottom();
            }
        });
        cx.notify();
    }

    /// The image reference of a row, as `docker rmi` takes it.
    pub(super) fn image_ref(image: &DockerImage) -> String {
        image_reference(image)
    }
}
