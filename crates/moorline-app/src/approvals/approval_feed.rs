use super::{ApprovalBroker, FeedUpdate, approval_card, escape_hidden};
use crate::agent_modes::mode_label;
use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, SystemNotification, Task, Window, px,
};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::agent::{ApprovalDecision, ApprovalRequest};
use moorline_api::ids::ApprovalId;
use rust_i18n::t;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// Tallest the feed grows before it scrolls.
const FEED_MAX_HEIGHT: f32 = 420.;
/// How often the countdowns redraw.
const TICK: Duration = Duration::from_secs(1);

/// The agent's requests waiting for the user, oldest first, above the status line. Each one shows
/// who asks, on which hosts, the exact command with hidden characters escaped and why it asks,
/// with "allow", "for 10 minutes", "always" (only when a grant exists) and "deny".
pub struct ApprovalFeed {
    requests: Vec<ApprovalRequest>,
    broker: Arc<ApprovalBroker>,
    /// The oldest request's "allow" button, for Ctrl/Cmd+Shift+Y.
    first_button: FocusHandle,
    _updates: Task<()>,
    ticker: Option<Task<()>>,
}

impl ApprovalFeed {
    pub fn new(
        broker: Arc<ApprovalBroker>,
        mut updates: mpsc::UnboundedReceiver<FeedUpdate>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let listener = cx.spawn_in(window, async move |this, cx| {
            while let Some(update) = updates.recv().await {
                let applied = this.update_in(cx, |this, window, cx| this.apply(update, window, cx));
                if applied.is_err() {
                    break;
                }
            }
        });
        Self {
            requests: Vec::new(),
            broker,
            first_button: cx.focus_handle(),
            _updates: listener,
            ticker: None,
        }
    }

    /// Requests waiting for an answer, oldest first.
    pub fn pending(&self) -> &[ApprovalRequest] {
        &self.requests
    }

    /// The user's answer from a button.
    pub fn answer(&mut self, id: ApprovalId, decision: ApprovalDecision, cx: &mut Context<Self>) {
        self.broker.answer(id, decision);
        self.remove(id, cx);
    }

    /// Ctrl/Cmd+Shift+Y: focus on the oldest request's "allow".
    pub fn focus_first(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.requests.is_empty() {
            return false;
        }
        window.focus(&self.first_button, cx);
        true
    }

    fn apply(&mut self, update: FeedUpdate, window: &mut Window, cx: &mut Context<Self>) {
        match update {
            FeedUpdate::Added(request) => {
                if !window.is_window_active() {
                    cx.show_system_notification(system_notification(&request));
                }
                self.requests.push(request);
                self.keep_ticking(cx);
            }
            FeedUpdate::Removed { id, .. } => self.remove(id, cx),
        }
        cx.notify();
    }

    fn remove(&mut self, id: ApprovalId, cx: &mut Context<Self>) {
        let before = self.requests.len();
        self.requests.retain(|request| request.id != id);
        if self.requests.len() != before {
            cx.dismiss_system_notification(&notification_tag(id))
                .detach();
        }
        if self.requests.is_empty() {
            self.ticker = None;
        }
        cx.notify();
    }

    fn keep_ticking(&mut self, cx: &mut Context<Self>) {
        if self.ticker.is_some() {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let waiting = this.update(cx, |this, cx| {
                    cx.notify();
                    !this.requests.is_empty()
                });
                if !matches!(waiting, Ok(true)) {
                    break;
                }
            }
        }));
    }
}

impl Render for ApprovalFeed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let feed = cx.weak_entity();
        let cards: Vec<_> = self
            .requests
            .iter()
            .enumerate()
            .map(|(index, request)| {
                let focus = (index == 0).then(|| self.first_button.clone());
                approval_card(request, index, focus, feed.clone(), cx)
            })
            .collect();
        v_flex()
            .id("approval-feed")
            .max_h(px(FEED_MAX_HEIGHT))
            .overflow_y_scroll()
            .border_t_1()
            .border_color(cx.theme().border)
            .children(cards)
    }
}

fn notification_tag(id: ApprovalId) -> String {
    format!("moorline-approval-{id}")
}

/// What the OS notification says while the window is not in front: who asks, for what, where.
fn system_notification(request: &ApprovalRequest) -> SystemNotification {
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
