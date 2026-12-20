//! Drawing the SFTP panel.

use super::panel::SftpPanel;
use crate::actions::PANEL;
use crate::common::render_notice;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::sftp::ConflictPolicy;
use rust_i18n::t;

/// Height of the transfer queue under the panes.
const QUEUE_HEIGHT: f32 = 170.;

impl Render for SftpPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("sftp-panel")
            .key_context(PANEL)
            .size_full()
            .bg(cx.theme().background)
            .children(render_notice(&self.notice, cx))
            .children(self.render_conflict(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(div().flex_1().min_w_0().h_full().child(self.left.clone()))
                    .child(div().w(px(1.)).h_full().bg(cx.theme().border))
                    .child(div().flex_1().min_w_0().h_full().child(self.right.clone())),
            )
            .child(
                div()
                    .h(px(QUEUE_HEIGHT))
                    .flex_none()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(self.queue.clone()),
            )
    }
}

impl SftpPanel {
    fn render_conflict(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let plan = self.pending.as_ref()?;
        let question = match plan.conflicts.as_slice() {
            [one] => t!("sftp.conflict_one", name = one).into_owned(),
            many => t!("sftp.conflict_many", count = many.len()).into_owned(),
        };
        let answer =
            |id: &str, label: String, policy: Option<ConflictPolicy>, cx: &mut Context<Self>| {
                Button::new(SharedString::from(format!("conflict-{id}")))
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.resolve_pending(policy, cx)))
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
                    answer(
                        "replace",
                        t!("sftp.replace").into_owned(),
                        Some(ConflictPolicy::Overwrite),
                        cx,
                    )
                    .primary(),
                )
                .child(answer(
                    "skip",
                    t!("sftp.skip").into_owned(),
                    Some(ConflictPolicy::Skip),
                    cx,
                ))
                .child(answer(
                    "resume",
                    t!("sftp.resume").into_owned(),
                    Some(ConflictPolicy::Resume),
                    cx,
                ))
                .child(answer(
                    "rename",
                    t!("sftp.keep_both").into_owned(),
                    Some(ConflictPolicy::Rename),
                    cx,
                ))
                .child(answer("cancel", t!("common.cancel").into_owned(), None, cx).ghost()),
        )
    }
}
