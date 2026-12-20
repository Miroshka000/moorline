//! Drawing the docker panel.

use super::command::LOG_LINES;
use super::view::{Danger, DockerPanel, DockerTab};
use crate::common::{empty_state, header, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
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
        let title = t!("docker.title", host = self.host_label).into_owned();
        self.wire_actions(root, cx)
            .child(
                header(title, cx).child(
                    Button::new("docker-refresh")
                        .small()
                        .ghost()
                        .loading(self.loading)
                        .label(t!("docker.refresh").into_owned())
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                ),
            )
            .child(self.render_tabs(cx))
            .children(render_notice(&self.notice, cx))
            .children(self.render_danger(cx))
            .child(self.render_body(cx))
            .children(self.render_logs(cx))
    }
}

impl DockerPanel {
    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = match self.tab {
            DockerTab::Containers => 0,
            DockerTab::Images => 1,
        };
        TabBar::new("docker-tabs")
            .underline()
            .small()
            .selected_index(selected)
            .child(
                Tab::new()
                    .label(t!("docker.containers", count = self.containers.len()).into_owned()),
            )
            .child(Tab::new().label(t!("docker.images", count = self.images.len()).into_owned()))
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
            DockerTab::Containers => self
                .containers
                .iter()
                .enumerate()
                .map(|(index, container)| self.render_container(index, container, cx))
                .collect(),
            DockerTab::Images => self
                .images
                .iter()
                .enumerate()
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

    fn row_base(
        &self,
        id: String,
        index: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let selected = self.cursor == Some(index);
        h_flex()
            .id(SharedString::from(id))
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
        let running = container.state == "running";
        let paused = container.state == "paused";
        let mut details = vec![container.image.clone(), container.status.clone()];
        if !container.ports.is_empty() {
            details.push(container.ports.clone());
        }
        if let Some(project) = &container.compose_project {
            details.push(t!("docker.compose", project = project).into_owned());
        }
        let state_color = if running {
            cx.theme().success
        } else {
            cx.theme().muted_foreground
        };
        let name = container.name.clone();
        let action = |label: String, action: ContainerAction, cx: &mut Context<Self>| {
            let name = name.clone();
            Button::new(SharedString::from(format!("container-{action:?}-{index}")))
                .xsmall()
                .ghost()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.container_action(name.clone(), action.clone(), false, cx)
                }))
        };
        let logs_name = container.name.clone();
        self.row_base(format!("container-row-{index}"), index, cx)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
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
                            ),
                    )
                    .child(muted(details.join(" · "), cx).text_xs().truncate()),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_none()
                    .child(
                        Button::new(SharedString::from(format!("container-logs-{index}")))
                            .xsmall()
                            .ghost()
                            .label(t!("docker.logs").into_owned())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.show_logs(logs_name.clone(), cx)
                            })),
                    )
                    .when(!running && !paused, |this| {
                        this.child(action(
                            t!("docker.start").into_owned(),
                            ContainerAction::Start,
                            cx,
                        ))
                    })
                    .when(running, |this| {
                        this.child(action(
                            t!("docker.restart").into_owned(),
                            ContainerAction::Restart,
                            cx,
                        ))
                        .child(action(
                            t!("docker.pause").into_owned(),
                            ContainerAction::Pause,
                            cx,
                        ))
                        .child(action(
                            t!("docker.stop").into_owned(),
                            ContainerAction::Stop,
                            cx,
                        ))
                    })
                    .when(paused, |this| {
                        this.child(action(
                            t!("docker.unpause").into_owned(),
                            ContainerAction::Unpause,
                            cx,
                        ))
                    })
                    .when(!running && !paused, |this| {
                        this.child(action(
                            t!("common.delete").into_owned(),
                            ContainerAction::Remove,
                            cx,
                        ))
                    }),
            )
            .into_any_element()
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
        self.row_base(format!("image-row-{index}"), index, cx)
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
            .child(
                Button::new(SharedString::from(format!("image-remove-{index}")))
                    .xsmall()
                    .ghost()
                    .label(t!("common.delete").into_owned())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remove_image(removing.clone(), false, cx)
                    })),
            )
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
                Button::new("image-pull")
                    .small()
                    .label(t!("docker.pull").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.pull(window, cx))),
            )
    }

    fn render_danger(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let danger = self.danger.clone()?;
        let question = match &danger {
            Danger::Container {
                name,
                action: ContainerAction::Stop,
            } => t!("docker.confirm_stop", name = name).into_owned(),
            Danger::Container { name, .. } => t!("docker.confirm_remove", name = name).into_owned(),
            Danger::RemoveImage(image) => {
                t!("docker.confirm_remove_image", image = image).into_owned()
            }
        };
        let confirm_label = match &danger {
            Danger::Container {
                action: ContainerAction::Stop,
                ..
            } => t!("docker.stop"),
            _ => t!("common.delete"),
        };
        Some(
            h_flex()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().flex_1().text_sm().child(question))
                .child(
                    Button::new("docker-danger-yes")
                        .small()
                        .danger()
                        .label(confirm_label.into_owned())
                        .on_click(cx.listener(move |this, _, _, cx| match danger.clone() {
                            Danger::Container { name, action } => {
                                this.container_action(name, action, true, cx)
                            }
                            Danger::RemoveImage(image) => this.remove_image(image, true, cx),
                        })),
                )
                .child(
                    Button::new("docker-danger-no")
                        .small()
                        .ghost()
                        .label(t!("common.cancel").into_owned())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.danger = None;
                            cx.notify();
                        })),
                ),
        )
    }

    fn render_logs(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let logs = self.logs.as_ref()?;
        let name = logs.container.clone();
        let text = if logs.loading {
            t!("docker.loading_logs").into_owned()
        } else {
            logs.text.clone()
        };
        Some(
            v_flex()
                .h(px(LOGS_HEIGHT))
                .flex_none()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    h_flex()
                        .gap_2()
                        .px_3()
                        .py_1()
                        .child(div().flex_1().text_sm().child(
                            t!("docker.logs_of", name = name, lines = LOG_LINES).into_owned(),
                        ))
                        .child(
                            Button::new("logs-refresh")
                                .xsmall()
                                .ghost()
                                .label(t!("docker.refresh").into_owned())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.show_logs(name.clone(), cx)
                                })),
                        )
                        .child(
                            Button::new("logs-close")
                                .xsmall()
                                .ghost()
                                .label(t!("common.close").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.logs = None;
                                    cx.notify();
                                })),
                        ),
                )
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
                        .whitespace_normal()
                        .child(text),
                ),
        )
    }
}
