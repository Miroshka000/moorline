//! The transfer queue: every transfer with its progress, speed and the files in flight.

use super::queue_model::{TransferBook, is_finished, ratio};
use crate::common::{BusEvent, CoreRuntime, Notice, format, listen, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::progress::Progress;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferProgress, TransferState};
use rust_i18n::t;

/// Pause, resume or cancel.
#[derive(Debug, Clone, Copy)]
enum Control {
    Pause,
    Resume,
    Cancel,
}

/// The queue of transfers (the engine's, so agent transfers show too). The SFTP panel embeds it;
/// the app may show its own in the status area.
pub struct TransferQueue {
    core: Core,
    runtime: CoreRuntime,
    book: TransferBook,
    notice: Option<Notice>,
    _bus: Task<()>,
}

impl TransferQueue {
    pub fn new(core: Core, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bus = listen(
            &core,
            window,
            cx,
            |this: &mut Self, event, _, cx| match event {
                BusEvent::Core(CoreEvent::Transfer(progress)) => {
                    this.book.apply(progress);
                    cx.notify();
                }
                BusEvent::Resync => {
                    this.book.reset(this.core.transfers.list());
                    cx.notify();
                }
                BusEvent::Core(_) => {}
            },
        );
        let mut book = TransferBook::default();
        book.reset(core.transfers.list());
        Self {
            core,
            runtime: CoreRuntime::current(),
            book,
            notice: None,
            _bus: bus,
        }
    }

    /// Names a transfer this app started (`notes.txt → web-2:/tmp`).
    pub fn set_title(&mut self, id: TransferId, title: String, cx: &mut Context<Self>) {
        self.book.set_title(id, title);
        if let Some(progress) = self.core.transfers.status(id) {
            self.book.apply(progress);
        }
        cx.notify();
    }

    /// Running transfers and their combined speed.
    pub fn activity(&self) -> (usize, u64) {
        self.book.activity()
    }

    fn control(&mut self, id: TransferId, control: Control, cx: &mut Context<Self>) {
        let transfers = self.core.transfers.clone();
        self.runtime.run(
            cx,
            async move {
                match control {
                    Control::Pause => transfers.pause(id).await,
                    Control::Resume => transfers.resume(id).await,
                    Control::Cancel => transfers.cancel(id).await,
                }
            },
            |this, result, cx| {
                this.notice = result.err().map(|error| Notice::error(&error));
                cx.notify();
            },
        );
    }

    fn title(&self, progress: &TransferProgress) -> String {
        if let Some(title) = self.book.title(progress.id) {
            return title.to_owned();
        }
        match progress.active_files.first() {
            Some(file) => file.clone(),
            None => t!("transfers.untitled").into_owned(),
        }
    }

    fn render_row(&self, progress: &TransferProgress, cx: &mut Context<Self>) -> AnyElement {
        let id = progress.id;
        let state = state_text(progress);
        let detail = match &progress.state {
            TransferState::Running => format!(
                "{} / {} · {} · {}",
                format::bytes(progress.bytes_done),
                format::bytes(progress.bytes_total),
                format::speed(progress.bytes_per_sec),
                t!(
                    "transfers.files",
                    done = progress.files_done,
                    total = progress.files_total
                )
            ),
            _ => format!(
                "{} · {}",
                format::bytes(progress.bytes_total),
                t!(
                    "transfers.files",
                    done = progress.files_done,
                    total = progress.files_total
                )
            ),
        };
        let button = |name: &str, label: String, control: Control, cx: &mut Context<Self>| {
            Button::new(SharedString::from(format!("transfer-{name}-{id}")))
                .xsmall()
                .ghost()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| this.control(id, control, cx)))
        };
        let finished = is_finished(&progress.state);
        let paused = progress.state == TransferState::Paused;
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
                    .child(muted(state, cx).text_xs())
                    .when(!finished && !paused, |this| {
                        this.child(button(
                            "pause",
                            t!("transfers.pause").into_owned(),
                            Control::Pause,
                            cx,
                        ))
                    })
                    .when(paused, |this| {
                        this.child(button(
                            "resume",
                            t!("transfers.resume").into_owned(),
                            Control::Resume,
                            cx,
                        ))
                    })
                    .when(!finished, |this| {
                        this.child(button(
                            "cancel",
                            t!("common.cancel").into_owned(),
                            Control::Cancel,
                            cx,
                        ))
                    }),
            )
            .when(!finished, |this| {
                this.child(
                    Progress::new(SharedString::from(format!("transfer-progress-{id}")))
                        .value(ratio(progress) * 100.0),
                )
            })
            .child(muted(detail, cx).text_xs())
            .when(progress.active_files.len() > 1, |this| {
                this.child(
                    muted(progress.active_files.join(", "), cx)
                        .text_xs()
                        .truncate(),
                )
            })
            .into_any_element()
    }
}

fn state_text(progress: &TransferProgress) -> String {
    match &progress.state {
        TransferState::Queued => t!("transfers.queued").into_owned(),
        TransferState::Running => format!("{:.0}%", ratio(progress) * 100.0),
        TransferState::Paused => t!("transfers.paused").into_owned(),
        TransferState::Done => t!("transfers.done").into_owned(),
        TransferState::Failed { error } => t!("transfers.failed", error = error).into_owned(),
        TransferState::Cancelled => t!("transfers.cancelled").into_owned(),
    }
}

impl Render for TransferQueue {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = self
            .book
            .visible()
            .cloned()
            .collect::<Vec<_>>()
            .iter()
            .rev()
            .map(|progress| self.render_row(progress, cx))
            .collect();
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
        v_flex()
            .size_full()
            .child(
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
                    }),
            )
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
