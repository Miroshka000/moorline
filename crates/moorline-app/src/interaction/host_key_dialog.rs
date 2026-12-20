use super::{DIALOG_WIDTH, ReplySlot, answer_button, field};
use crate::approvals::escape_hidden;
use gpui::{App, IntoElement, ParentElement, Styled, Window, div, px};
use gpui_component::WindowExt as _;
use gpui_component::button::ButtonVariants as _;
use gpui_component::dialog::DialogFooter;
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::interact::{HostKeyDecision, HostKeyQuestion};
use rust_i18n::t;
use std::rc::Rc;

/// A new or changed host key: "reject", "only this time", "trust" (`host-key-reject`,
/// `host-key-once`, `host-key-trust`). For a changed key, rejecting is the prominent answer.
pub fn host_key_dialog(
    question: HostKeyQuestion,
    host_label: String,
    slot: Rc<ReplySlot<HostKeyDecision>>,
    window: &mut Window,
    cx: &mut App,
) {
    let changed = question.changed_from.is_some();
    let title = if changed {
        t!("host_key.changed_title", host = escape_hidden(&host_label))
    } else {
        t!("host_key.new_title", host = escape_hidden(&host_label))
    }
    .into_owned();
    let id = window.open_dialog(cx, {
        let slot = Rc::clone(&slot);
        move |dialog, _, cx| {
            let trust = answer_button(
                "host-key-trust",
                t!("host_key.trust").into_owned(),
                HostKeyDecision::TrustAndSave,
                &slot,
            );
            let once = answer_button(
                "host-key-once",
                t!("host_key.once").into_owned(),
                HostKeyDecision::TrustOnce,
                &slot,
            );
            let reject = answer_button(
                "host-key-reject",
                t!("host_key.reject").into_owned(),
                HostKeyDecision::Reject,
                &slot,
            );
            let (trust, reject) = if changed {
                (trust.danger(), reject.primary())
            } else {
                (trust.primary(), reject)
            };
            let close = Rc::clone(&slot);
            dialog
                .title(title.clone())
                .w(px(DIALOG_WIDTH))
                .keyboard(true)
                .overlay_closable(false)
                .child(host_key_body(&question, cx))
                .footer(DialogFooter::new().child(reject).child(once).child(trust))
                .on_close(move |_, window, cx| close.finish(window, cx))
        }
    });
    slot.set_dialog(id);
}

/// Where, which key, its fingerprint; for a changed key the old one and a warning.
fn host_key_body(question: &HostKeyQuestion, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let line = |label: std::borrow::Cow<str>, value: &str| {
        field(label.into_owned(), escape_hidden(value), muted)
    };
    let mut body = v_flex()
        .gap_2()
        .text_sm()
        .child(line(t!("host_key.endpoint"), &question.endpoint))
        .child(line(t!("host_key.key_type"), &question.key_type))
        .child(line(t!("host_key.fingerprint"), &question.fingerprint));
    if let Some(old) = &question.changed_from {
        body = body.child(line(t!("host_key.previous"), old)).child(
            div()
                .text_color(theme.danger)
                .child(t!("host_key.changed_warning").into_owned()),
        );
    }
    if let Some(client) = &question.initiator {
        let asked = t!("questions.asked_by_agent", client = escape_hidden(client));
        body = body.child(div().text_color(muted).child(asked.into_owned()));
    }
    body
}
