//! Drawing the docker panel.

use super::command::LOG_LINES;
use super::view::{Danger, DockerPanel, DockerTab, Logs};
use crate::common::{
    confirm_row, element_id, empty_state, header, muted, render_notice, small_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::agent::{Container, ContainerAction, DockerImage};
use rust_i18n::t;

/// Height of the logs pane under the list.
const LOGS_HEIGHT: f32 = 220.;

impl Render for DockerPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("docker-panel")
            .size_full()
            .bg(cx.theme().background);
        let refresh = small_button("docker-refresh", t!("docker.refresh").into_owned())
            .ghost()
            .loading(self.loading)
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
        self.wire_actions(root, cx)
            .child(
                header(t!("docker.title", host = self.host_label).into_owned(), cx).child(refresh),
            )
            .child(self.render_tabs(cx))
            .children(render_notice(&self.notice, cx))
            .children(self.render_danger(cx))
            .child(self.render_body(cx))
            .children(self.logs.as_ref().map(|logs| self.render_logs(logs, cx)))
    }
}

impl DockerPanel {
    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = match self.tab {
            DockerTab::Containers => 0,
            DockerTab::Images => 1,
        };
        let containers = t!("docker.containers", count = self.containers.len()).into_owned();
        let images = t!("docker.images", count = self.images.len()).into_owned();
        TabBar::new("docker-tabs")
            .underline()
            .small()
            .selected_index(selected)
            .child(Tab::new().label(containers))
            .child(Tab::new().label(images))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                let tab = if *index == 0 {
                    DockerTab::Containers
                } else {
                    DockerTab::Images
                };
                this.set_tab(tab, cx);
            }))
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.missing {
            return empty_state(t!("docker.missing").into_owned(), None, cx).into_any_element();
        }
        let rows: Vec<AnyElement> = match self.tab {
            DockerTab::Containers => (self.containers.iter().enumerate())
                .map(|(index, container)| self.render_container(index, container, cx))
                .collect(),
            DockerTab::Images => (self.images.iter().enumerate())
                .map(|(index, image)| self.render_image(index, image, cx))
                .collect(),
        };
        let empty = rows.is_empty() && !self.loading;
        let list = div()
            .id("docker-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        self.wire_list_actions(list, cx)
            .when(self.tab == DockerTab::Images, |this| {
                this.child(self.render_pull(cx))
            })
            .when(empty, |this| {
                let text = match self.tab {
                    DockerTab::Containers => t!("docker.no_containers"),
                    DockerTab::Images => t!("docker.no_images"),
                };
                this.child(div().p_3().child(muted(text.into_owned(), cx)))
            })
            .children(rows)
            .into_any_element()
    }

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

    fn render_container(
        &self,
        index: usize,
        container: &Container,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut details = vec![container.image.clone(), container.status.clone()];
        if !container.ports.is_empty() {
            details.push(container.ports.clone());
        }
        if let Some(project) = &container.compose_project {
            details.push(t!("docker.compose", project = project).into_owned());
        }
        let state_color = if container.state == "running" {
            cx.theme().success
        } else {
            cx.theme().muted_foreground
        };
        let title = h_flex()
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
            );
        self.row_base("container-row", index, cx)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(title)
                    .child(muted(details.join(" · "), cx).text_xs().truncate()),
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

    fn render_image(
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

    fn render_pull(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().child(Input::new(&self.pull_input).small()))
            .child(
                small_button("image-pull", t!("docker.pull").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.pull(window, cx))),
            )
    }

    fn render_danger(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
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
        let row = confirm_row(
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
        );
        Some(
            row.px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border),
        )
    }

    fn render_logs(&self, logs: &Logs, cx: &mut Context<Self>) -> impl IntoElement {
        let text = if logs.loading {
            t!("docker.loading_logs").into_owned()
        } else {
            logs.text.clone()
        };
        v_flex()
            .h(px(LOGS_HEIGHT))
            .flex_none()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(self.render_logs_header(&logs.container, cx))
            .child(
                div()
                    .id("logs-text")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .pb_2()
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(text),
            )
    }

    fn render_logs_header(&self, container: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let name = container.to_owned();
        let title = t!("docker.logs_of", name = container, lines = LOG_LINES).into_owned();
        let close = xsmall("logs-close", t!("common.close").into_owned()).on_click(cx.listener(
            |this, _, _, cx| {
                this.logs = None;
                cx.notify();
            },
        ));
        h_flex()
            .gap_2()
            .px_3()
            .py_1()
            .child(div().flex_1().text_sm().child(title))
            .child(
                xsmall("logs-refresh", t!("docker.refresh").into_owned())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_logs(name.clone(), cx))),
            )
            .child(close)
    }
}

/// The quiet extra-small buttons of a row.
fn xsmall(id: impl Into<gpui::ElementId>, label: String) -> Button {
    Button::new(id).xsmall().ghost().label(label)
}
