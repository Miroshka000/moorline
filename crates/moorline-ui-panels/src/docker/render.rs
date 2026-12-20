//! Drawing the docker panel: header, tabs, the list and the "are you sure?" bar.

use super::view::{Danger, DockerPanel, DockerTab};
use crate::common::{confirm_row, empty_state, header, muted, render_notice, small_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::{ActiveTheme, Sizable as _, v_flex};
use moorline_api::agent::ContainerAction;
use rust_i18n::t;

impl Render for DockerPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("docker-panel")
            .size_full()
            .bg(cx.theme().background);
        let refresh = small_button("docker-refresh", t!("docker.refresh").into_owned())
            .ghost()
            .loading(self.loading)
            .debug_selector(|| "docker-refresh".into())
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
            .child(
                Tab::new()
                    .label(containers)
                    .debug_selector(|| "docker-tab-containers".into()),
            )
            .child(
                Tab::new()
                    .label(images)
                    .debug_selector(|| "docker-tab-images".into()),
            )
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
}
