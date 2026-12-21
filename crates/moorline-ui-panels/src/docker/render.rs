//! Drawing the docker panel: containers or images, the list, and the logs under it.

use super::view::{DockerPanel, DockerTab};
use crate::common::{empty_state, render_page_notice};
use crate::look::{IconName, SwitchNames, icon_button, page_bar, soft_scroll, unfold};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::{ActiveTheme, v_flex};
use rust_i18n::t;

impl Render for DockerPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("docker-panel")
            .size_full()
            .bg(cx.theme().background);
        self.wire_actions(root, cx)
            .child(self.render_bar(cx))
            .child(self.render_body(cx))
            .child(unfold(
                "logs",
                self.logs.as_ref().map(|logs| self.render_logs(logs, cx)),
            ))
            .child(render_page_notice(&self.notice, cx))
    }
}

impl DockerPanel {
    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let containers = t!("docker.containers", count = self.containers.len()).into_owned();
        let images = t!("docker.images", count = self.images.len()).into_owned();
        let refresh = icon_button(
            "docker-refresh",
            IconName::RefreshCw,
            t!("docker.refresh").into_owned(),
        )
        .loading(self.loading)
        .debug_selector(|| "docker-refresh".into())
        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
        // The ids are also the test selectors.
        let names = [
            ("docker-tab-containers", containers, DockerTab::Containers),
            ("docker-tab-images", images, DockerTab::Images),
        ];
        let names = names
            .into_iter()
            .fold(SwitchNames::new(cx), |names, (id, name, tab)| {
                let open = cx.listener(move |this, _, _, cx| this.set_tab(tab, cx));
                names.name(id, name, self.tab == tab, cx, move |name| {
                    name.debug_selector(move || id.to_owned()).on_click(open)
                })
            });
        page_bar(cx)
            .pl_0p5()
            .pr_1p5()
            .child(names.finish())
            .child(div().flex_1())
            .child(refresh)
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.missing {
            let text = empty_state(t!("docker.missing").into_owned(), cx);
            return text.flex_1().into_any_element();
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
        let list = div().id("docker-list").flex_1().min_h_0();
        let list = self
            .wire_list_actions(list, cx)
            .when(self.tab == DockerTab::Images, |this| {
                this.child(self.render_pull(cx))
            })
            .when(empty, |this| {
                let text = match self.tab {
                    DockerTab::Containers => t!("docker.no_containers"),
                    DockerTab::Images => t!("docker.no_images"),
                };
                this.child(empty_state(text.into_owned(), cx))
            })
            .children(rows);
        soft_scroll(list).into_any_element()
    }
}
