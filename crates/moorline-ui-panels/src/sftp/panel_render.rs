//! Drawing the SFTP panel.

use super::panel::SftpPanel;
use crate::actions::PANEL;
use crate::common::{element_id, render_notice, small_button};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, Window,
    div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::sftp::ConflictPolicy;
use rust_i18n::t;

/// Height of the transfer queue under the panes, side by side and stacked.
const QUEUE_HEIGHT: f32 = 170.;
const STACKED_QUEUE_HEIGHT: f32 = 120.;

impl Render for SftpPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("sftp-panel")
            .key_context(PANEL)
            .size_full()
            .bg(cx.theme().background)
            .children(render_notice(&self.notice, cx))
            .children(self.render_conflict(cx))
            .child(self.render_panes(cx))
            .child(
                div()
                    .h(px(if self.stacked {
                        STACKED_QUEUE_HEIGHT
                    } else {
                        QUEUE_HEIGHT
                    }))
                    .flex_none()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(self.queue.clone()),
            )
    }
}

impl SftpPanel {
    /// Side by side (left, right), or stacked with the right pane on top.
    fn render_panes(&self, cx: &Context<Self>) -> AnyElement {
        let border = cx.theme().border;
        if self.stacked {
            return v_flex()
                .flex_1()
                .min_h_0()
                .child(div().flex_1().min_h_0().w_full().child(self.right.clone()))
                .child(div().h(px(1.)).w_full().bg(border))
                .child(div().flex_1().min_h_0().w_full().child(self.left.clone()))
                .into_any_element();
        }
        h_flex()
            .flex_1()
            .min_h_0()
            .items_start()
            .child(div().flex_1().min_w_0().h_full().child(self.left.clone()))
            .child(div().w(px(1.)).h_full().bg(border))
            .child(div().flex_1().min_w_0().h_full().child(self.right.clone()))
            .into_any_element()
    }
}

impl SftpPanel {
    /// "Already there: replace, skip, resume or keep both?" for a copy with name clashes.
    fn render_conflict(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let plan = self.pending.as_ref()?;
        let question = match plan.conflicts.as_slice() {
            [one] => t!("sftp.conflict_one", name = one).into_owned(),
            many => t!("sftp.conflict_many", count = many.len()).into_owned(),
        };
        let answers = [
            ("replace", "sftp.replace", Some(ConflictPolicy::Overwrite)),
            ("skip", "sftp.skip", Some(ConflictPolicy::Skip)),
            ("resume", "sftp.resume", Some(ConflictPolicy::Resume)),
            ("rename", "sftp.keep_both", Some(ConflictPolicy::Rename)),
            ("cancel", "common.cancel", None),
        ];
        let buttons: Vec<Button> = answers
            .into_iter()
            .map(|(id, label, policy)| {
                let button = small_button(element_id("conflict", id), t!(label).into_owned())
                    .debug_selector(move || format!("conflict-{id}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.resolve_pending(policy, window, cx)
                    }));
                match policy {
                    Some(ConflictPolicy::Overwrite) => button.primary(),
                    None => button.ghost(),
                    Some(_) => button,
                }
            })
            .collect();
        Some(
            h_flex()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().flex_1().text_sm().child(question))
                .children(buttons),
        )
    }
}
