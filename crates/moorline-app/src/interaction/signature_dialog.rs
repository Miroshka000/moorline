use super::{DIALOG_WIDTH, ReplySlot, answer_button, fact};
use crate::approvals::escape_hidden;
use gpui::{App, IntoElement, ParentElement, Styled, Window, div, px};
use gpui_component::WindowExt as _;
use gpui_component::button::ButtonVariants as _;
use gpui_component::dialog::DialogFooter;
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::interact::{AgentSignDecision, AgentSignQuestion};
use rust_i18n::t;
use std::rc::Rc;

/// "Allow for N minutes" on a forwarded-agent signature.
pub const SIGNATURE_GRANT_MINUTES: u32 = 10;

/// A program on a host asks the forwarded agent to sign with one of the user's keys: "deny",
/// "for 10 minutes", "allow" (`signature-deny`, `signature-allow-for`, `signature-allow`).
/// Closing the dialog denies.
pub fn signature_dialog(
    question: AgentSignQuestion,
    host_label: String,
    slot: Rc<ReplySlot<AgentSignDecision>>,
    window: &mut Window,
    cx: &mut App,
) {
    let title = t!("signature.title", host = escape_hidden(&host_label)).into_owned();
    let id = window.open_dialog(cx, {
        let slot = Rc::clone(&slot);
        move |dialog, _, cx| {
            let allow = answer_button(
                "signature-allow",
                t!("signature.allow").into_owned(),
                AgentSignDecision::Allow,
                &slot,
            )
            .primary();
            let allow_for = answer_button(
                "signature-allow-for",
                t!("signature.allow_for", minutes = SIGNATURE_GRANT_MINUTES).into_owned(),
                AgentSignDecision::AllowFor {
                    minutes: SIGNATURE_GRANT_MINUTES,
                },
                &slot,
            );
            let deny = answer_button(
                "signature-deny",
                t!("signature.deny").into_owned(),
                AgentSignDecision::Deny,
                &slot,
            );
            let close = Rc::clone(&slot);
            dialog
                .title(title.clone())
                .w(px(DIALOG_WIDTH))
                .overlay_closable(false)
                .child(signature_body(&question, cx))
                .footer(
                    DialogFooter::new()
                        .child(deny)
                        .child(allow_for)
                        .child(allow),
                )
                .on_close(move |_, window, cx| close.finish(window, cx))
        }
    });
    slot.set_dialog(id);
}

/// Which key, where the signature goes, and a warning when agents may run commands there.
fn signature_body(question: &AgentSignQuestion, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let destination = question.destination.as_deref().map_or_else(
        || t!("signature.unknown_destination").into_owned(),
        escape_hidden,
    );
    let mut body = v_flex()
        .gap_2()
        .text_sm()
        .child(fact(
            t!("signature.key").into_owned(),
            escape_hidden(&question.key_label),
            cx,
        ))
        .child(fact(
            t!("host_key.fingerprint").into_owned(),
            escape_hidden(&question.key_fingerprint),
            cx,
        ))
        .child(fact(
            t!("signature.destination").into_owned(),
            destination,
            cx,
        ));
    if question.agent_can_exec {
        body = body.child(
            div()
                .text_color(theme.warning)
                .child(t!("signature.agents_on_host").into_owned()),
        );
    }
    body
}
