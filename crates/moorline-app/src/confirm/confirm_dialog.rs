use gpui::{App, ClickEvent, InteractiveElement as _, ParentElement as _, SharedString, Window};
use gpui_component::WindowExt as _;
use gpui_component::button::ButtonVariants as _;
use gpui_component::dialog::{DialogFooter, DialogId};
use moorline_ui_panels::look::{SoftButton, text_button};
use rust_i18n::t;
use std::cell::Cell;
use std::rc::Rc;

/// Something that loosens what agents may do, explained before it happens.
pub struct Confirmation {
    pub title: String,
    pub description: String,
    pub confirm_label: String,
}

type Then = Rc<Cell<Option<Box<dyn FnOnce(&mut App)>>>>;
/// The dialog's id once it is open: the buttons close this dialog, not whichever is on top.
type OpenDialog = Rc<Cell<Option<DialogId>>>;

/// Asks in a dialog and runs `then` only after a click on the confirm button (tests find it as
/// `confirm-ok`, the cancel button as `confirm-cancel`). Enter does not confirm: loosening
/// permissions takes a deliberate click or Tab to the button; Escape cancels. Used for every
/// change that gives agents more room: "no questions" on a host or as the default, local files
/// without asking, Dangerous without asking, signatures without asking, a new bridge token.
pub fn confirm_then(
    confirmation: Confirmation,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut App) + 'static,
) {
    let then: Then = Rc::new(Cell::new(Some(Box::new(then))));
    let open: OpenDialog = Rc::new(Cell::new(None));
    let title = SharedString::from(confirmation.title);
    let description = SharedString::from(confirmation.description);
    let confirm_label = SharedString::from(confirmation.confirm_label);
    let id = window.open_alert_dialog(cx, {
        let open = Rc::clone(&open);
        move |alert, _, _| {
            let confirm = confirm_button(confirm_label.clone(), &then, &open);
            let cancel = text_button("confirm-cancel", t!("confirm.cancel").into_owned())
                .debug_selector(|| "confirm-cancel".to_owned())
                .on_click({
                    let open = Rc::clone(&open);
                    move |_: &ClickEvent, window, cx| close(&open, window, cx)
                });
            alert
                .title(title.clone())
                .description(description.clone())
                .on_ok(|_, _, _| false)
                .footer(DialogFooter::new().child(cancel).child(confirm))
        }
    });
    open.set(Some(id));
}

fn confirm_button(label: SharedString, then: &Then, open: &OpenDialog) -> SoftButton {
    let (then, open) = (Rc::clone(then), Rc::clone(open));
    text_button("confirm-ok", label)
        .debug_selector(|| "confirm-ok".to_owned())
        .danger()
        .on_click(move |_: &ClickEvent, window, cx| {
            close(&open, window, cx);
            if let Some(run) = then.take() {
                run(cx);
            }
        })
}

fn close(open: &OpenDialog, window: &mut Window, cx: &mut App) {
    if let Some(id) = open.get() {
        window.close_dialog_by_id(id, cx);
    }
}

/// [`confirm_then`] from code that has no window at hand (setting fields): asks in the active
/// window, or does nothing when there is none.
pub fn confirm_in_active_window(
    confirmation: Confirmation,
    cx: &mut App,
    then: impl FnOnce(&mut App) + 'static,
) {
    let Some(window) = cx.active_window() else {
        tracing::debug!("no active window to confirm in");
        return;
    };
    let _closed = window.update(cx, |_, window, cx| {
        confirm_then(confirmation, window, cx, then)
    });
}
