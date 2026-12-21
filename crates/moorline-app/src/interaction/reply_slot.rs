use super::QuestionDesk;
use gpui::{App, ClickEvent, InteractiveElement as _, WeakEntity, Window};
use gpui_component::WindowExt as _;
use gpui_component::dialog::DialogId;
use moorline_ui_panels::look::{SoftButton, text_button};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tokio::sync::oneshot;

/// Width of the question dialogs.
pub const DIALOG_WIDTH: f32 = 520.;

/// The reply of the question on screen. The value goes out once; closing the dialog any other
/// way drops the reply, which the broker turns into the safe answer.
pub struct ReplySlot<T> {
    reply: RefCell<Option<oneshot::Sender<T>>>,
    dialog: Cell<Option<DialogId>>,
    finished: Cell<bool>,
    desk: WeakEntity<QuestionDesk>,
}

impl<T: 'static> ReplySlot<T> {
    /// A slot for `reply`; `desk` shows the next question once this one is gone.
    pub fn new(reply: oneshot::Sender<T>, desk: WeakEntity<QuestionDesk>) -> Rc<Self> {
        Rc::new(Self {
            reply: RefCell::new(Some(reply)),
            dialog: Cell::new(None),
            finished: Cell::new(false),
            desk,
        })
    }

    /// The dialog that shows the question, to close it on an answer.
    pub fn set_dialog(&self, id: DialogId) {
        self.dialog.set(Some(id));
    }

    /// A button: send the answer and close this dialog.
    pub fn answer(&self, value: T, window: &mut Window, cx: &mut App) {
        if let Some(reply) = self.reply.borrow_mut().take() {
            // The asking side may have given up (timeout): nothing waits for the answer then.
            let _gone = reply.send(value);
        }
        if let Some(id) = self.dialog.get() {
            window.close_dialog_by_id(id, cx);
        }
        self.finish(window, cx);
    }

    /// The dialog is gone: unanswered questions get the safe answer, the next one shows.
    pub fn finish(&self, window: &mut Window, cx: &mut App) {
        if self.finished.replace(true) {
            return;
        }
        drop(self.reply.borrow_mut().take());
        let desk = self.desk.clone();
        window.defer(cx, move |window, cx| {
            let _gone = desk.update(cx, |desk, cx| desk.closed(window, cx));
        });
    }
}

/// A button that answers `value`; tests find it by its `id`.
pub fn answer_button<T: Copy + 'static>(
    id: &'static str,
    label: String,
    value: T,
    slot: &Rc<ReplySlot<T>>,
) -> SoftButton {
    let slot = Rc::clone(slot);
    text_button(id, label)
        .debug_selector(|| id.to_owned())
        .on_click(move |_: &ClickEvent, window, cx| slot.answer(value, window, cx))
}
