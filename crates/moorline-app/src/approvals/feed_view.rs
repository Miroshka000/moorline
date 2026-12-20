use super::{ApprovalFeed, CardContext, approval_card, escape_hidden};
use crate::agent_modes::mode_label;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, SystemNotification, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::agent::ApprovalRequest;
use moorline_api::ids::ApprovalId;
use rust_i18n::t;

/// Tallest the feed grows before it scrolls (with a scrollbar that stays visible).
const FEED_MAX_HEIGHT: f32 = 420.;
/// Cards drawn at once; the rest wait below a count, so a flood of requests cannot stall the UI.
const MAX_CARDS: usize = 20;

impl Render for ApprovalFeed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let armed = self.is_armed(cx);
        let feed = cx.weak_entity();
        let cards: Vec<_> = self
            .items
            .iter()
            .take(MAX_CARDS)
            .enumerate()
            .map(|(index, item)| {
                let card = CardContext {
                    index,
                    armed,
                    feed: feed.clone(),
                };
                approval_card(item, &card, cx)
            })
            .collect();
        let hidden = self.items.len().saturating_sub(MAX_CARDS);
        let theme = cx.theme();
        let list = v_flex()
            .id("approval-feed")
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .max_h(px(FEED_MAX_HEIGHT))
            .overflow_y_scroll()
            .children(cards)
            .when(hidden > 0, |feed| {
                feed.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(t!("approvals.more_waiting", count = hidden).into_owned()),
                )
            });
        div()
            .relative()
            .flex_none()
            .when(!self.items.is_empty(), |feed| {
                feed.border_t_1().border_color(theme.border)
            })
            .child(list)
            .child(Scrollbar::vertical(&self.scroll).mode(ScrollbarMode::Always))
    }
}

/// The tag of a request's OS notification, to take it back when the request leaves.
pub(super) fn notification_tag(id: ApprovalId) -> String {
    format!("moorline-approval-{id}")
}

/// What the OS notification says while the window is not in front: who asks, for what, where.
pub(super) fn system_notification(request: &ApprovalRequest) -> SystemNotification {
    let hosts = request
        .hosts
        .iter()
        .map(|host| format!("{} ({})", escape_hidden(&host.label), mode_label(host.mode)))
        .collect::<Vec<_>>()
        .join(", ");
    let title = t!(
        "approvals.notification_title",
        client = escape_hidden(&request.client),
        tool = request.tool.as_str()
    );
    let body = if hosts.is_empty() {
        escape_hidden(&request.summary)
    } else {
        format!("{hosts}: {}", escape_hidden(&request.summary))
    };
    SystemNotification {
        tag: SharedString::from(notification_tag(request.id)),
        title: SharedString::from(title.into_owned()),
        body: SharedString::from(body),
        actions: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::test_requests::request;

    #[test]
    fn the_notification_escapes_what_the_agent_wrote() {
        let mut asked = request("rm -rf ~", false);
        asked.client = "claude\u{202e}edoc".to_owned();
        asked.summary = "run\nrm".to_owned();
        let note = system_notification(&asked);
        assert!(note.title.contains("\\u{202e}"), "{}", note.title);
        assert!(note.body.contains("run\\nrm"), "{}", note.body);
        assert!(
            note.actions.is_empty(),
            "answers are given in the window only"
        );
    }
}
