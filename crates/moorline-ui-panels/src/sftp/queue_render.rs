//! Drawing the transfer queue.

use super::queue::{Control, TransferQueue};
use super::queue_model::{is_finished, ratio};
use super::queue_text::{detail_text, skipped_text, state_text};
use crate::common::{element_id, format, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::progress::Progress;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::sftp::{TransferProgress, TransferState};
use rust_i18n::t;

impl Render for TransferQueue {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let newest_first: Vec<TransferProgress> = self.book.visible().rev().cloned().collect();
        let rows: Vec<AnyElement> = newest_first
            .iter()
            .map(|progress| self.render_row(progress, cx))
            .collect();
        v_flex()
            .size_full()
            .child(self.render_header(cx))
            .children(render_notice(&self.notice, cx))
            .child(
                div()
                    .id("transfer-rows")
                    .flex_1()
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |this| {
                        this.child(
                            div()
                                .p_3()
                                .child(muted(t!("transfers.empty").into_owned(), cx)),
                        )
                    })
                    .children(rows),
            )
    }
}

impl TransferQueue {
    /// "Transfers", how many run and how fast, and "clear finished".
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (running, speed) = self.book.activity();
        let summary = if running == 0 {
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
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .child(t!("transfers.title").into_owned()),
            )
            .child(muted(summary, cx).text_xs())
            .when(self.book.has_finished(), |this| {
                this.child(
                    Button::new("transfers-clear")
                        .xsmall()
                        .ghost()
                        .label(t!("transfers.clear").into_owned())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.book.clear_finished();
                            cx.notify();
                        })),
                )
            })
    }

    fn render_row(&self, progress: &TransferProgress, cx: &mut Context<Self>) -> AnyElement {
        let finished = is_finished(&progress.state);
        v_flex()
            .w_full()
            .gap_1()
            .px_3()
            .py_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(self.title(progress)),
                    )
                    .child(muted(state_text(progress), cx).text_xs())
                    .children(self.controls(progress, cx)),
            )
            .when(!finished, |this| {
                this.child(
                    Progress::new(element_id("transfer-progress", progress.id))
                        .value(ratio(progress) * 100.0),
                )
            })
            .child(muted(detail_text(progress), cx).text_xs())
            .children(skipped_text(progress).map(|text| muted(text, cx).text_xs().truncate()))
            .when(progress.active_files.len() > 1, |this| {
                this.child(
                    muted(progress.active_files.join(", "), cx)
                        .text_xs()
                        .truncate(),
                )
            })
            .into_any_element()
    }

    /// Pause or resume, and cancel, while the transfer is not finished.
    fn controls(&self, progress: &TransferProgress, cx: &mut Context<Self>) -> Vec<Button> {
        let id = progress.id;
        let shown: &[(&str, &str, Control)] = match progress.state {
            TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled => &[],
            TransferState::Paused => &[
                ("resume", "transfers.resume", Control::Resume),
                ("cancel", "common.cancel", Control::Cancel),
            ],
            TransferState::Queued | TransferState::Running => &[
                ("pause", "transfers.pause", Control::Pause),
                ("cancel", "common.cancel", Control::Cancel),
            ],
        };
        (shown.iter())
            .map(|&(name, label, control)| {
                Button::new(element_id(&format!("transfer-{name}"), id))
                    .xsmall()
                    .ghost()
                    .label(t!(label).into_owned())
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
