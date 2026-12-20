use super::{
    ApprovalBroker, DisplayPiece, FeedUpdate, approval_card, display_lines, escape_hidden,
};
use crate::agent_modes::mode_label;
use gpui::{
    App, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, SystemNotification, Task, Window,
    div, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::agent::{ApprovalDecision, ApprovalRequest};
use moorline_api::ids::ApprovalId;
use rust_i18n::t;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Tallest the feed grows before it scrolls.
const FEED_MAX_HEIGHT: f32 = 420.;
/// How often the countdowns redraw.
const TICK: Duration = Duration::from_secs(1);
/// After cards move under the pointer (one was answered, the feed appeared), answers wait this
/// long: a double click must not approve the request that slid into place unread.
pub const ARMING_DELAY: Duration = Duration::from_millis(600);
/// Cards drawn at once; the rest wait below a count, so a flood of requests cannot stall the UI.
const MAX_CARDS: usize = 20;
/// Least time between two OS notifications.
const NOTIFY_COOLDOWN: Duration = Duration::from_secs(5);

/// The keyboard was in the feed when its request left: give it back to the workspace.
#[derive(Debug, Clone)]
pub struct FeedReleasedFocus;

/// A waiting request with its detail escaped once, for every frame that draws it.
pub struct FeedItem {
    pub request: ApprovalRequest,
    /// Display lines of the detail: text and the byte ranges of its escapes.
    pub lines: Vec<(SharedString, Vec<Range<usize>>)>,
}

impl FeedItem {
    fn new(request: ApprovalRequest) -> Self {
        let lines = display_lines(&request.detail)
            .iter()
            .map(|pieces| escaped_line(pieces))
            .collect();
        Self { request, lines }
    }
}

/// One display line as text plus the ranges of its escapes.
pub fn escaped_line(pieces: &[DisplayPiece]) -> (SharedString, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut escapes = Vec::new();
    for piece in pieces {
        match piece {
            DisplayPiece::Text(plain) => text.push_str(plain),
            DisplayPiece::Escape(escaped) => {
                let start = text.len();
                text.push_str(escaped);
                escapes.push(start..text.len());
            }
        }
    }
    (SharedString::from(text), escapes)
}

/// The agent's requests waiting for the user, oldest first, above the status line. Each one shows
/// who asks, on which hosts, the exact command with hidden characters escaped and why it asks,
/// with "allow", "for 10 minutes", "always" (only when a grant exists) and "deny".
pub struct ApprovalFeed {
    items: Vec<FeedItem>,
    broker: Arc<ApprovalBroker>,
    /// The whole feed, to know whether the keyboard is in it.
    focus: FocusHandle,
    /// The oldest request's "allow" button, for Ctrl/Cmd+Shift+Y.
    first_button: FocusHandle,
    /// When cards last moved under the pointer.
    moved_at: Option<Instant>,
    notified_at: Option<Instant>,
    _updates: Task<()>,
    ticker: Option<Task<()>>,
}

impl EventEmitter<FeedReleasedFocus> for ApprovalFeed {}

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
            items: Vec::new(),
            broker,
            focus: cx.focus_handle(),
            first_button: cx.focus_handle(),
            moved_at: None,
            notified_at: None,
            _updates: listener,
            ticker: None,
        }
    }

    /// Requests waiting for an answer, oldest first.
    pub fn pending(&self) -> Vec<ApprovalRequest> {
        self.items.iter().map(|item| item.request.clone()).collect()
    }

    pub fn pending_count(&self) -> usize {
        self.items.len()
    }

    /// The user's answer from a button. Ignored while the cards have just moved (see
    /// [`ARMING_DELAY`]); `false` then.
    pub fn answer(
        &mut self,
        id: ApprovalId,
        decision: ApprovalDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let now = cx.background_executor().now();
        if self
            .moved_at
            .is_some_and(|moved| now.saturating_duration_since(moved) < ARMING_DELAY)
        {
            return false;
        }
        let had_focus = self.focus.contains_focused(window, cx);
        self.broker.answer(id, decision);
        self.remove(id, cx);
        if had_focus {
            cx.emit(FeedReleasedFocus);
        }
        true
    }

    /// Ctrl/Cmd+Shift+Y: focus on the oldest request's "allow".
    pub fn focus_first(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.items.is_empty() {
            return false;
        }
        window.focus(&self.first_button, cx);
        true
    }

    fn apply(&mut self, update: FeedUpdate, window: &mut Window, cx: &mut Context<Self>) {
        match update {
            FeedUpdate::Added(request) => {
                let now = cx.background_executor().now();
                if !window.is_window_active()
                    && self
                        .notified_at
                        .is_none_or(|at| now.saturating_duration_since(at) >= NOTIFY_COOLDOWN)
                {
                    cx.show_system_notification(system_notification(&request));
                    self.notified_at = Some(now);
                }
                if self.items.is_empty() {
                    // The feed appears where the pointer may be about to click.
                    self.moved_at = Some(now);
                }
                self.items.push(FeedItem::new(request));
                self.keep_ticking(cx);
            }
            FeedUpdate::Removed { id, .. } => self.remove(id, cx),
        }
        cx.notify();
    }

    fn remove(&mut self, id: ApprovalId, cx: &mut Context<Self>) {
        let Some(index) = self.items.iter().position(|item| item.request.id == id) else {
            return;
        };
        self.items.remove(index);
        if index < self.items.len() {
            // The cards below slid up into the answered one's place.
            self.moved_at = Some(cx.background_executor().now());
        }
        cx.dismiss_system_notification(&notification_tag(id))
            .detach();
        if self.items.is_empty() {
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
                    !this.items.is_empty()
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
            .items
            .iter()
            .take(MAX_CARDS)
            .enumerate()
            .map(|(index, item)| {
                let focus = (index == 0).then(|| self.first_button.clone());
                approval_card(item, index, focus, feed.clone(), cx)
            })
            .collect();
        let hidden = self.items.len().saturating_sub(MAX_CARDS);
        let theme = cx.theme();
        v_flex()
            .id("approval-feed")
            .track_focus(&self.focus)
            .max_h(px(FEED_MAX_HEIGHT))
            .overflow_y_scroll()
            .border_t_1()
            .border_color(theme.border)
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
            })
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

    #[test]
    fn escapes_are_marked_and_the_text_is_kept_whole() {
        let pieces = vec![
            DisplayPiece::Text("echo a".into()),
            DisplayPiece::Escape("\\u{202e}".into()),
            DisplayPiece::Text("b".into()),
            DisplayPiece::Escape("\\n".into()),
        ];
        let (text, escapes) = escaped_line(&pieces);
        assert_eq!(text.as_ref(), "echo a\\u{202e}b\\n");
        assert_eq!(escapes, vec![6..14, 15..17]);
    }

    #[test]
    fn a_request_is_escaped_once_on_arrival() {
        let item = FeedItem::new(request("echo safe\u{202e}x\nls", true));
        assert_eq!(item.lines.len(), 2);
        assert_eq!(item.lines[0].0.as_ref(), "echo safe\\u{202e}x\\n");
        assert_eq!(item.lines[1].0.as_ref(), "ls");
    }
}
