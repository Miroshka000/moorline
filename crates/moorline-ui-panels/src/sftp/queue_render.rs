//! Drawing the transfer queue.

use super::queue::{Control, TransferQueue};
use super::queue_model::{is_finished, ratio};
use super::queue_text::{detail_text, skipped_text, state_text};
use crate::common::{element_id, format, muted, render_notice};
use crate::look::{IconName, SoftButton, glide, icon_button, text_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnimationExt as _, AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px, relative,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::sftp::{TransferProgress, TransferState};
use rust_i18n::t;

/// Height of the title line: all that is left of an empty queue.
pub(super) const TITLE_HEIGHT: f32 = 35.;
/// Thickness of the line that shows how far a transfer is.
const PROGRESS_HEIGHT: f32 = 2.;

impl Render for TransferQueue {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let newest_first: Vec<TransferProgress> = self.book.visible().rev().cloned().collect();
        let rows: Vec<AnyElement> = newest_first
            .iter()
            .map(|progress| self.render_row(progress, cx))
            .collect();
        v_flex()
            .size_full()
            .child(self.render_title(rows.is_empty(), cx))
            .child(render_notice("notice", &self.notice, cx))
            .child(
                div()
                    .id("transfer-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
    }
}

impl TransferQueue {
    /// Whether there is nothing to show but the title.
    pub(super) fn is_empty(&self) -> bool {
        self.notice.is_none() && self.book.visible().next().is_none()
    }

    /// "Transfers", how many run and how fast, and "clear finished"; how to start one while
    /// there are none.
    fn render_title(&self, empty: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (running, speed) = self.book.activity();
        let summary = if empty {
            t!("transfers.empty").into_owned()
        } else if running == 0 {
            t!("transfers.idle").into_owned()
        } else {
            t!(
                "transfers.running",
                count = running,
                speed = format::speed(speed)
            )
            .into_owned()
        };
        h_flex()
            .flex_none()
            .h(px(TITLE_HEIGHT))
            .gap_3()
            .pl_3()
            .pr_2()
            .when(!empty, |title| {
                title.border_b_1().border_color(cx.theme().border)
            })
            .child(div().flex_none().child(t!("transfers.title").into_owned()))
            .child(muted(summary, cx).flex_1().min_w_0().truncate().text_xs())
            .when(self.book.has_finished(), |title| {
                title.child(
                    text_button("transfers-clear", t!("transfers.clear").into_owned())
                        .small()
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.book.clear_finished();
                            cx.notify();
                        })),
                )
            })
    }

    fn render_row(&self, progress: &TransferProgress, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let state = match progress.state {
            TransferState::Failed { .. } => theme.danger,
            TransferState::Done => theme.success,
            _ => theme.muted_foreground,
        };
        let facts = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().child(self.title(progress)))
            .child(muted(detail_text(progress), cx).text_xs())
            .children(skipped_text(progress).map(|text| muted(text, cx).text_xs().truncate()))
            .when(progress.active_files.len() > 1, |facts| {
                facts.child(
                    muted(progress.active_files.join(", "), cx)
                        .text_xs()
                        .truncate(),
                )
            });
        h_flex()
            .relative()
            .w_full()
            .gap_3()
            .pl_3()
            .pr_1()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(facts)
            .child(
                div()
                    .flex_none()
                    .max_w_1_2()
                    .truncate()
                    .text_xs()
                    .text_color(state)
                    .child(state_text(progress)),
            )
            .children(self.controls(progress, cx))
            .children(self.progress_line(progress, cx))
            .into_any_element()
    }

    /// The bottom edge of a row fills up as its files arrive.
    fn progress_line(
        &self,
        progress: &TransferProgress,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if is_finished(&progress.state) {
            return None;
        }
        let id = element_id("transfer-progress", progress.id);
        let done = ratio(progress);
        let line = div()
            .absolute()
            .left_0()
            .bottom(px(-1.))
            .h(px(PROGRESS_HEIGHT))
            .bg(cx.theme().progress_bar);
        Some(
            line.with_spring(id, glide().with_epsilon(0.002).to(done), |line, done| {
                line.w(relative(done.clamp(0., 1.)))
            }),
        )
    }

    /// Pause or resume, and cancel, while the transfer is not finished.
    fn controls(&self, progress: &TransferProgress, cx: &mut Context<Self>) -> Vec<SoftButton> {
        let id = progress.id;
        let pause = ("pause", IconName::Pause, "transfers.pause", Control::Pause);
        let resume = (
            "resume",
            IconName::Play,
            "transfers.resume",
            Control::Resume,
        );
        let cancel = ("cancel", IconName::Close, "common.cancel", Control::Cancel);
        let shown = match progress.state {
            TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled => {
                Vec::new()
            }
            TransferState::Paused => vec![resume, cancel],
            TransferState::Queued | TransferState::Running => vec![pause, cancel],
        };
        shown
            .into_iter()
            .map(|(name, icon, tip, control)| {
                icon_button(
                    element_id(&format!("transfer-{name}"), id),
                    icon,
                    t!(tip).into_owned(),
                )
                .debug_selector(move || format!("transfer-{name}"))
                .on_click(cx.listener(move |this, _, _, cx| this.control(id, control, cx)))
            })
            .collect()
    }

    /// The panel's name for a transfer it started, else the file in flight.
    fn title(&self, progress: &TransferProgress) -> String {
        if let Some(title) = self.book.title(progress.id) {
            return title.to_owned();
        }
        match progress.active_files.first() {
            Some(file) => file.clone(),
            None => t!("transfers.untitled").into_owned(),
        }
    }
}
