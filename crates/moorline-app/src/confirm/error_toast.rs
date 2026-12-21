use gpui::App;
use gpui_component::WindowExt as _;
use gpui_component::notification::Notification;

/// Shows a failed action in the active window (logged too, without details that could hold
/// secrets: core errors never carry them).
pub fn show_error(message: String, cx: &mut App) {
    tracing::warn!(%message, "action failed");
    let Some(window) = cx.active_window() else {
        return;
    };
    let _closed = window.update(cx, |_, window, cx| {
        window.push_notification(Notification::error(message), cx);
    });
}
