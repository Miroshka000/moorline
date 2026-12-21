//! The docker panel's logs pane and the "pull an image" bar.

use super::command::LOG_LINES;
use super::render_rows::xsmall;
use super::view::{DockerPanel, Logs};
use crate::common::small_button;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, px,
};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

/// Height of the logs pane under the list.
const LOGS_HEIGHT: f32 = 220.;

impl DockerPanel {
    pub(super) fn render_pull(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_1().child(Input::new(&self.pull_input).small()))
            .child(
                small_button("image-pull", t!("docker.pull").into_owned())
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
