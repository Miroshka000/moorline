use super::approval_card::element_id;
use super::{ApprovalFeed, CardContext, FeedItem, approval_card, escape_hidden};
use crate::agent_modes::mode_label;
use gpui::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled,
    SystemNotification, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::agent::ApprovalRequest;
use moorline_api::ids::ApprovalId;
use moorline_ui_panels::look::{Unfold, soft_scroll, unfold};
use rust_i18n::t;
use std::time::Instant;

/// Tallest the feed grows before it scrolls (with a scrollbar that stays visible).
const FEED_MAX_HEIGHT: f32 = 420.;
/// Cards drawn at once; the rest wait below a count, so a flood of requests cannot stall the UI.
const MAX_CARDS: usize = 20;

impl Render for ApprovalFeed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        self.leaving.retain(|card| card.shown(now) > 0.);
        let cards = self.draw_cards(now, cx);
        let hidden = self.items.len().saturating_sub(MAX_CARDS);
        let theme = cx.theme();
        let list = v_flex()
            .id("approval-feed")
            .track_focus(&self.focus)
            .max_h(px(FEED_MAX_HEIGHT))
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
            .bg(theme.popover)
            .child(soft_scroll(list).track(&self.scroll))
            .child(Scrollbar::vertical(&self.scroll).mode(ScrollbarMode::Always))
    }
}

impl ApprovalFeed {
    /// The waiting requests, and between them those that have just got their answers.
    fn draw_cards(&self, now: Instant, cx: &Context<Self>) -> Vec<Unfold> {
        let armed = self.is_armed(cx);
        let waiting = self.items.iter().take(MAX_CARDS).enumerate();
        let mut cards: Vec<Unfold> = waiting
            .map(|(index, item)| {
                let card = self.draw_card(item, index, armed, cx);
                room_of(item, card).from_nothing()
            })
            .collect();
        // The last one first: the places of the others stay right.
        for leaving in self.leaving.iter().rev() {
            let (index, item) = &leaving.what;
            let place = (*index).min(cards.len());
            let card = self.draw_card(item, place, false, cx);
            // It takes no answer any more: the sheet keeps the pointer off it.
            let card = card
                .opacity(leaving.shown(now))
                .child(div().absolute().inset_0().occlude());
            cards.insert(place, room_of(item, card).closing());
        }
        cards
    }

    fn draw_card(
        &self,
        item: &FeedItem,
        index: usize,
        armed: bool,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let card = CardContext {
            index,
            armed,
            feed: cx.weak_entity(),
        };
        approval_card(item, &card, self.directory.read(cx), cx)
    }
}

/// The room of a card: it opens as the request comes and closes once it has its answer.
fn room_of(item: &FeedItem, card: impl IntoElement) -> Unfold {
    unfold(element_id("approval-room", item.request.id), Some(card))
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
