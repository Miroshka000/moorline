use super::{mode_description, mode_label, needs_confirmation, set_host_mode};
use crate::approvals::escape_hidden;
use crate::confirm::{Confirmation, confirm_then, show_error};
use crate::services::Services;
use gpui::{App, Window};
use moorline_api::agent::AgentMode;
use moorline_api::model::Host;
use rust_i18n::t;

/// The user picked `to` for `host` (menu, status bar, Ctrl/Cmd+Shift+A). "No questions" asks
/// first; the change is saved and audited as the user's.
pub fn request_host_mode(host: &Host, to: AgentMode, window: &mut Window, cx: &mut App) {
    let id = host.id;
    let apply = move |cx: &mut App| {
        let core = Services::core(cx);
        let saved = Services::call(cx, async move { set_host_mode(&core, id, to).await });
        cx.spawn(async move |cx| {
            if let Err(error) = saved.await {
                cx.update(|cx| {
                    show_error(t!("agent_mode.save_failed", error = error).into_owned(), cx)
                });
            }
        })
        .detach();
    };
    if !needs_confirmation(host.agent_mode, to) {
        apply(cx);
        return;
    }
    let confirmation = Confirmation {
        title: t!(
            "agent_mode.confirm_title",
            host = escape_hidden(&host.label),
            mode = mode_label(to)
        )
        .into_owned(),
        description: format!(
            "{} {}",
            mode_description(to),
            t!("agent_mode.confirm_bypass_warning")
        ),
        confirm_label: t!("agent_mode.confirm_enable").into_owned(),
    };
    confirm_then(confirmation, window, cx, apply);
}
