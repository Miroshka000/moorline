//! The docker panel's logs pane and the "pull an image" bar.

use super::command::LOG_LINES;
use super::view::{DockerPanel, Logs};
use crate::look::{IconName, code_field, icon_button, page_bar, soft_scroll, text_button};
use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Styled, div, px};
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

/// Height of the logs pane under the list, and of its title.
const LOGS_HEIGHT: f32 = 240.;
const TITLE_HEIGHT: f32 = 34.;

impl DockerPanel {
    pub(super) fn render_pull(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let image = code_field(&self.pull_input, cx);
        page_bar(cx)
            .child(div().flex_1().min_w_0().child(image))
            .child(
                text_button("image-pull", t!("docker.pull").into_owned())
                    .debug_selector(|| "image-pull".into())
                    .on_click(cx.listener(|this, _, window, cx| this.pull(window, cx))),
            )
    }

    pub(super) fn render_logs(&self, logs: &Logs, cx: &mut Context<Self>) -> impl IntoElement {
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
            .child(self.render_logs_title(&logs.container, cx))
            .child(
                soft_scroll(
                    div()
                        .id("logs-text")
                        .flex_1()
                        .min_h_0()
                        .px_3()
                        .pb_2()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(text),
                )
                .track(&self.logs_scroll),
            )
    }

    fn render_logs_title(&self, container: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let name = container.to_owned();
        let title = t!("docker.logs_of", name = container, lines = LOG_LINES).into_owned();
        let refresh = icon_button(
            "logs-refresh",
            IconName::RefreshCw,
            t!("docker.refresh").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.show_logs(name.clone(), cx)));
        let close = icon_button(
            "logs-close",
            IconName::Close,
            t!("common.close").into_owned(),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.logs = None;
            cx.notify();
        }));
        h_flex()
            .flex_none()
            .h(px(TITLE_HEIGHT))
            .pl_3()
            .pr_1p5()
            .child(div().flex_1().min_w_0().truncate().text_sm().child(title))
            .child(refresh)
            .child(close)
    }
}
