use super::{CardContext, FeedItem, element_id};
use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement, Styled as _,
    prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, Sizable as _, h_flex};
use moorline_api::agent::{ApprovalDecision, ToolClass};
use moorline_api::ids::ApprovalId;
use rust_i18n::t;

/// What "for 10 minutes" grants.
pub const GRANT_MINUTES: u32 = 10;

/// The answers of a card: "allow", then "for 10 minutes" and "always" when the request offers a
/// grant, then "deny".
pub fn card_buttons(item: &FeedItem, card: &CardContext) -> impl IntoElement {
    let request = &item.request;
    let id = request.id;
    let allow = answer_button(
        "approval-allow",
        t!("approvals.allow").into_owned(),
        ApprovalDecision::AllowOnce,
        id,
        card,
    )
    .track_focus(&item.allow_focus);
    let allow = if request.class == ToolClass::Dangerous {
        allow.danger()
    } else {
        allow.primary()
    };
    let allow_for = ApprovalDecision::AllowFor {
        minutes: GRANT_MINUTES,
    };
    h_flex()
        .gap_2()
        .child(allow)
        .when(request.grantable, |row| {
            row.child(answer_button(
                "approval-allow-for",
                t!("approvals.allow_for", minutes = GRANT_MINUTES).into_owned(),
                allow_for,
                id,
                card,
            ))
            .child(answer_button(
                "approval-always",
                t!("approvals.always").into_owned(),
                ApprovalDecision::AllowAlways,
                id,
                card,
            ))
        })
        .child(answer_button(
            "approval-deny",
            t!("approvals.deny").into_owned(),
            ApprovalDecision::Deny,
            id,
            card,
        ))
}

/// One answer. Tests find it as `<name>-<place in the feed>`, e.g. `approval-allow-0`.
fn answer_button(
    name: &'static str,
    label: String,
    decision: ApprovalDecision,
    id: ApprovalId,
    card: &CardContext,
) -> Button {
    let feed = card.feed.clone();
    let index = card.index;
    Button::new(element_id(name, id))
        .label(label)
        .small()
        .disabled(!card.armed)
        .debug_selector(move || format!("{name}-{index}"))
        .on_click(move |_, window, cx: &mut App| {
            let _gone = feed.update(cx, |feed, cx| feed.answer(id, decision, window, cx));
        })
}
