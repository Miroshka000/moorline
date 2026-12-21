//! Drawing the logs panel: the field that says what to read, then the text.

use super::log_source::{LogSource, TAIL_LINES};
use super::view::LogsPanel;
use crate::actions::{PANEL, Refresh};
use crate::common::{empty_state, render_notice};
use crate::look::{IconName, code_field, icon_button, page_bar, quiet_text, soft_scroll};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window,
    div,
};
use gpui_component::{ActiveTheme, v_flex};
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
            .child(render_notice("notice", &self.notice, cx))
            .child(self.render_text(cx))
    }
}

impl LogsPanel {
    /// Enter or the button reads what the field names; nothing typed is the system journal.
    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let source = code_field(&self.source_input, cx);
        let read = icon_button(
            "logs-read",
            IconName::RefreshCw,
            t!("logs.refresh").into_owned(),
        )
        .loading(self.loading)
        .on_click(cx.listener(|this, _, _, cx| this.show_typed(cx)));
        page_bar(cx)
            .pr_1p5()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "logs-source".into())
                    .child(source),
            )
            .child(read)
    }

    fn render_text(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((source, text)) = &self.shown else {
            let message = if self.loading {
                t!("logs.loading")
            } else {
                t!("logs.nothing")
            };
            return empty_state(message.into_owned(), cx).into_any_element();
        };
        if text.is_empty() {
            return empty_state(t!("logs.empty").into_owned(), cx).into_any_element();
        }
        let name = match source {
            LogSource::Journal => t!("logs.journal").into_owned(),
            LogSource::Unit(unit) => unit.as_str().to_owned(),
            LogSource::File(path) => path.as_str().to_owned(),
        };
        let title = t!("logs.last_lines", name = name, lines = TAIL_LINES).into_owned();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(quiet_text(title, cx).flex_none().px_3().pt_2())
            .child(
                soft_scroll(
                    div()
                        .id("logs-text")
                        .flex_1()
                        .min_h_0()
                        .px_3()
                        .py_2()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(text.clone()),
                )
                .track(&self.scroll),
            )
            .into_any_element()
    }
}
