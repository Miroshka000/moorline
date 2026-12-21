use super::{CardContext, FeedItem, element_id};
use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement, Styled as _, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme as _, Disableable as _, h_flex};
use moorline_api::agent::{ApprovalDecision, ToolClass};
use moorline_api::ids::ApprovalId;
use moorline_ui_panels::look::{SoftButton, text_button};
use rust_i18n::t;

/// Room for the seconds left, so the buttons do not move while they are counted.
const SECONDS_WIDTH: f32 = 40.;
/// What "for 10 minutes" grants.
pub const GRANT_MINUTES: u32 = 10;

/// The answers of a card: "for 10 minutes" and "always" when the request offers a grant, then
/// "deny" and "allow", and the seconds left. "Allow" is at the same place on every card.
pub fn card_buttons(item: &FeedItem, card: &CardContext, cx: &App) -> impl IntoElement + use<> {
    let request = &item.request;
    let id = request.id;
    let left = item.clock.left(cx.background_executor().now()).as_secs();
    let allow = answer_button(
        "approval-allow",
        t!("approvals.allow").into_owned(),
        ApprovalDecision::AllowOnce,
        id,
        card,
    )
    .track_focus(&item.allow_focus);
    let allow = if request.class == ToolClass::Dangerous {
        allow.danger().outline()
    } else {
        allow.primary()
    };
    let deny = answer_button(
        "approval-deny",
        t!("approvals.deny").into_owned(),
        ApprovalDecision::Deny,
        id,
        card,
    );
    let seconds = div()
        .w(px(SECONDS_WIDTH))
        .flex_none()
        .text_xs()
        .text_right()
        .text_color(cx.theme().muted_foreground)
        .child(t!("approvals.expires_in", seconds = left).into_owned());
    h_flex()
        .flex_none()
        .ml_auto()
        .gap_2()
        .when(request.grantable, |row| row.children(grants(id, card)))
        .child(deny)
        .child(allow)
        .child(seconds)
}

/// "For 10 minutes" and "always", quieter than the answers for this one time.
fn grants(id: ApprovalId, card: &CardContext) -> [SoftButton; 2] {
    let for_a_while = ApprovalDecision::AllowFor {
        minutes: GRANT_MINUTES,
    };
    let label = t!("approvals.allow_for", minutes = GRANT_MINUTES).into_owned();
    let always = t!("approvals.always").into_owned();
    [
        answer_button("approval-allow-for", label, for_a_while, id, card).ghost(),
        answer_button(
            "approval-always",
            always,
            ApprovalDecision::AllowAlways,
            id,
            card,
        )
        .ghost(),
    ]
}

/// One answer. Tests find it as `<name>-<place in the feed>`, e.g. `approval-allow-0`.
fn answer_button(
    name: &'static str,
    label: String,
    decision: ApprovalDecision,
    id: ApprovalId,
    card: &CardContext,
) -> SoftButton {
    let feed = card.feed.clone();
    let index = card.index;
    text_button(element_id(name, id), label)
        .disabled(!card.armed)
        .debug_selector(move || format!("{name}-{index}"))
        .on_click(move |_, window, cx: &mut App| {
            let _gone = feed.update(cx, |feed, cx| feed.answer(id, decision, window, cx));
        })
}
