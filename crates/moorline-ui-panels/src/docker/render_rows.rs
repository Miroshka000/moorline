//! The docker panel's rows: containers with the actions that fit their state, and images.

use super::view::DockerPanel;
use crate::common::{element_id, muted};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::agent::{Container, ContainerAction, DockerImage};
use rust_i18n::t;

impl DockerPanel {
    /// A list row that selects itself on click.
    fn row_base(&self, id: &str, index: usize, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let selected = self.cursor == Some(index);
        h_flex()
            .id(element_id(id, index))
            .w_full()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(selected, |this| this.bg(cx.theme().list_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }))
    }

    /// Name and state, then image, status, ports and compose project; the actions on the right.
    pub(super) fn render_container(
        &self,
        index: usize,
        container: &Container,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.row_base("container-row", index, cx)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(container_title(container, cx))
                    .child(muted(container_details(container), cx).text_xs().truncate()),
            )
            .child(self.container_buttons(index, container, cx))
            .into_any_element()
    }

    /// Logs, then what fits the state: start a stopped one; restart, pause or stop a running
    /// one; resume a paused one; remove a stopped one.
    fn container_buttons(
        &self,
        index: usize,
        container: &Container,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let running = container.state == "running";
        let paused = container.state == "paused";
        let actions: Vec<(&str, ContainerAction)> = match (running, paused) {
            (true, _) => vec![
                ("docker.restart", ContainerAction::Restart),
                ("docker.pause", ContainerAction::Pause),
                ("docker.stop", ContainerAction::Stop),
            ],
            (false, true) => vec![("docker.unpause", ContainerAction::Unpause)],
            (false, false) => vec![
                ("docker.start", ContainerAction::Start),
                ("common.delete", ContainerAction::Remove),
            ],
        };
        let logs_name = container.name.clone();
        let logs = xsmall(
            element_id("container-logs", index),
            t!("docker.logs").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.show_logs(logs_name.clone(), cx)));
        let buttons: Vec<Button> = actions
            .into_iter()
            .map(|(label, action)| {
                let name = container.name.clone();
                let id = element_id(&format!("container-{action:?}"), index);
                xsmall(id, t!(label).into_owned()).on_click(cx.listener(move |this, _, _, cx| {
                    this.container_action(name.clone(), action.clone(), false, cx)
                }))
            })
            .collect();
        h_flex().gap_1().flex_none().child(logs).children(buttons)
    }

    pub(super) fn render_image(
        &self,
        index: usize,
        image: &DockerImage,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reference = Self::image_ref(image);
        let details = [image.id.clone(), image.size.clone(), image.created.clone()].join(" · ");
        let removing = reference.clone();
        let remove = xsmall(
            element_id("image-remove", index),
            t!("common.delete").into_owned(),
        )
        .on_click(
            cx.listener(move |this, _, _, cx| this.remove_image(removing.clone(), false, cx)),
        );
        self.row_base("image-row", index, cx)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(reference),
                    )
                    .child(muted(details, cx).text_xs().truncate()),
            )
            .child(remove)
            .into_any_element()
    }
}

/// The quiet extra-small buttons of a row; the id is also the button's test selector.
pub(super) fn xsmall(id: impl Into<SharedString>, label: String) -> Button {
    let id: SharedString = id.into();
    let selector = id.to_string();
    Button::new(id)
        .xsmall()
        .ghost()
        .label(label)
        .debug_selector(move || selector)
}

/// The container's name, and its state in green while it runs.
fn container_title(container: &Container, cx: &Context<DockerPanel>) -> Div {
    let state_color = if container.state == "running" {
        cx.theme().success
    } else {
        cx.theme().muted_foreground
    };
    h_flex()
        .gap_2()
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .truncate()
                .child(container.name.clone()),
        )
        .child(
            div()
                .text_xs()
                .text_color(state_color)
                .child(container.state.clone()),
        )
}

/// `image · status · ports · compose project`, leaving out what is empty.
fn container_details(container: &Container) -> String {
    let mut details = vec![container.image.clone(), container.status.clone()];
    if !container.ports.is_empty() {
        details.push(container.ports.clone());
    }
    if let Some(project) = &container.compose_project {
        details.push(t!("docker.compose", project = project).into_owned());
    }
    details.join(" · ")
}
