//! Drawing the logs panel: the source field, Show and Refresh, then the text.

use super::log_source::LogSource;
use super::view::LogsPanel;
use crate::actions::{PANEL, Refresh};
use crate::common::{empty_state, muted, render_notice, small_button};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

impl Render for LogsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("logs-panel")
            .key_context(PANEL)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .child(self.render_bar(cx))
            .children(render_notice(&self.notice, cx))
            .child(self.render_text(cx))
    }
}

impl LogsPanel {
    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_1()
            .px_2()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "logs-source".into())
                    .child(Input::new(&self.source_input).small()),
            )
            .child(
                small_button("logs-show", t!("logs.show").into_owned())
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.show_typed(cx))),
            )
            .child(
                small_button("logs-refresh", t!("logs.refresh").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
    }

    fn render_text(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((source, text)) = &self.shown else {
            let message = if self.loading {
                t!("logs.loading")
            } else {
                t!("logs.nothing")
            };
            return empty_state(message.into_owned(), None, cx).into_any_element();
        };
        let title = match source {
            LogSource::Journal => t!("logs.journal").into_owned(),
            LogSource::Unit(unit) => unit.as_str().to_owned(),
            LogSource::File(path) => path.as_str().to_owned(),
        };
        let body = if text.is_empty() {
            muted(t!("logs.empty").into_owned(), cx).into_any_element()
        } else {
            div()
                .whitespace_normal()
                .text_xs()
                .font_family(cx.theme().mono_font_family.clone())
                .child(text.clone())
                .into_any_element()
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(muted(title, cx).px_3().pt_2().text_xs())
            .child(
                div()
                    .id("logs-text")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .py_2()
                    .child(body),
            )
            .into_any_element()
    }
}
