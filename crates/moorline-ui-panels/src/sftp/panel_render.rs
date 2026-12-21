//! Drawing the SFTP panel.

use super::panel::SftpPanel;
use super::queue_render::TITLE_HEIGHT;
use crate::actions::PANEL;
use crate::common::{element_id, render_notice};
use crate::look::{SoftButton, glide, text_button, unfold};
use gpui::{
    AnimationExt as _, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    Styled, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::sftp::ConflictPolicy;
use rust_i18n::t;

/// Height of the transfer queue under the panes, side by side and stacked. While it is empty
/// only its title line is left.
const QUEUE_HEIGHT: f32 = 184.;
const STACKED_QUEUE_HEIGHT: f32 = 136.;
/// Narrower than this the answers of a question go below it.
const QUESTION_MIN_WIDTH: f32 = 220.;

impl Render for SftpPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = match (self.queue.read(cx).is_empty(), self.stacked) {
            (true, _) => TITLE_HEIGHT,
            (false, true) => STACKED_QUEUE_HEIGHT,
            (false, false) => QUEUE_HEIGHT,
        };
        let queue = div()
            .flex_none()
            .overflow_hidden()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(self.queue.clone())
            .with_spring("queue-height", glide().to(px(height)), |queue, height| {
                queue.h(height)
            });
        v_flex()
            .id("sftp-panel")
            .key_context(PANEL)
            .size_full()
            .bg(cx.theme().background)
            .child(render_notice("notice", &self.notice, cx))
            .child(unfold("conflict", self.render_conflict(cx)))
            .child(self.render_panes(cx))
            .child(queue)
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
        // The answer that loses nothing comes first; the one that overwrites stands out in red.
        let answers = [
            ("rename", "sftp.keep_both", Some(ConflictPolicy::Rename)),
            ("resume", "sftp.resume", Some(ConflictPolicy::Resume)),
            ("skip", "sftp.skip", Some(ConflictPolicy::Skip)),
            ("replace", "sftp.replace", Some(ConflictPolicy::Overwrite)),
            ("cancel", "common.cancel", None),
        ];
        let buttons: Vec<SoftButton> = answers
            .into_iter()
            .map(|(id, label, policy)| {
                let button = text_button(element_id("conflict", id), t!(label).into_owned())
                    .debug_selector(move || format!("conflict-{id}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.resolve_pending(policy, window, cx)
                    }));
                match policy {
                    Some(ConflictPolicy::Rename) => button.primary(),
                    Some(ConflictPolicy::Overwrite) => button.danger().outline(),
                    None => button.ghost(),
                    Some(_) => button,
                }
            })
            .collect();
        Some(
            h_flex()
                .flex_none()
                .flex_wrap()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().flex_1().min_w(px(QUESTION_MIN_WIDTH)).child(question))
                .children(buttons),
        )
    }
}
