//! The transfer queue: every transfer with its progress, speed and the files in flight.

use super::queue_model::TransferBook;
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{Context, Task, Window};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;

/// Pause, resume or cancel.
#[derive(Debug, Clone, Copy)]
pub(super) enum Control {
    Pause,
    Resume,
    Cancel,
}

/// The queue of transfers (the engine's, so agent transfers show too). The SFTP panel embeds it;
/// the app may show its own in the status area.
pub struct TransferQueue {
    core: Core,
    runtime: CoreRuntime,
    pub(super) book: TransferBook,
    pub(super) notice: Option<Notice>,
    _bus: Task<()>,
}

impl TransferQueue {
    /// Every transfer of the engine, kept current by progress events.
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

    pub(super) fn control(&mut self, id: TransferId, control: Control, cx: &mut Context<Self>) {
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
}
