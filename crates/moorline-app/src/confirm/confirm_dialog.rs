use gpui::{App, SharedString, Window};
use gpui_component::WindowExt as _;
use gpui_component::button::ButtonVariant;
use std::cell::Cell;
use std::rc::Rc;

/// Something that loosens what agents may do, explained before it happens.
pub struct Confirmation {
    pub title: String,
    pub description: String,
    pub confirm_label: String,
}

/// Asks in a dialog and runs `then` only after an explicit "yes". Used for every change that
/// gives agents more room: "no questions" on a host or as the default, local files without
/// asking, Dangerous without asking, signatures without asking.
pub fn confirm_then(
    confirmation: Confirmation,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut App) + 'static,
) {
    let then = Rc::new(Cell::new(Some(Box::new(then) as Box<dyn FnOnce(&mut App)>)));
    let title = SharedString::from(confirmation.title);
    let description = SharedString::from(confirmation.description);
    let confirm_label = SharedString::from(confirmation.confirm_label);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let then = Rc::clone(&then);
        alert
            .title(title.clone())
            .description(description.clone())
            .show_cancel(true)
            .ok_text(confirm_label.clone())
            .ok_variant(ButtonVariant::Danger)
            .on_ok(move |_, _, cx| {
                if let Some(run) = then.take() {
                    run(cx);
                }
                true
            })
    });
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
