use super::{ApprovalBroker, FeedItem, FeedUpdate, system_notification};
use crate::hosts::HostDirectory;
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, ScrollHandle, Subscription, Task, Window,
};
use moorline_api::agent::{ApprovalDecision, ApprovalRequest};
use moorline_api::ids::ApprovalId;
use moorline_ui_panels::look::Leaving;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// How often the seconds left are counted.
pub(super) const TICK: Duration = Duration::from_secs(1);
/// After the cards change (one arrives or leaves) or the window comes to the front, answers
/// wait this long and the buttons show as disabled. Cards are stacked above the status line,
/// so any change slides other cards under the pointer: a double click, or a click aimed at a
/// card a moment ago, must not answer the request that took its place unread. Longer than the
/// usual double-click interval (500 ms).
pub const ARMING_DELAY: Duration = Duration::from_millis(800);
/// Least time between two OS notifications.
const NOTIFY_COOLDOWN: Duration = Duration::from_secs(5);

/// The keyboard was in a card that left: give it back to the workspace.
#[derive(Debug, Clone)]
pub struct FeedReleasedFocus;

/// The agent's requests waiting for the user, oldest first, above the status line. Each one shows
/// who asks, on which hosts, the exact command with hidden characters escaped and why it asks,
/// with "allow", "for 10 minutes", "always" (only when a grant exists) and "deny".
pub struct ApprovalFeed {
    pub(super) items: Vec<FeedItem>,
    /// Cards that are closing after an answer, with their places among the others.
    pub(super) leaving: Vec<Leaving<(usize, FeedItem)>>,
    /// Names the colors and the sessions of the hosts.
    pub(super) directory: Entity<HostDirectory>,
    broker: Arc<ApprovalBroker>,
    /// The whole feed, a focus target of its own.
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    /// Answers are taken from this moment on.
    armed_at: Option<Instant>,
    notified_at: Option<Instant>,
    _updates: Task<()>,
    _activation: Subscription,
    ticker: Option<Task<()>>,
    rearm: Option<Task<()>>,
}

impl EventEmitter<FeedReleasedFocus> for ApprovalFeed {}

impl ApprovalFeed {
    /// The feed of `broker`'s requests; `updates` is the stream the broker publishes.
    pub fn new(
        broker: Arc<ApprovalBroker>,
        directory: Entity<HostDirectory>,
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
        // The click that brings the window to the front may land on a button nobody read.
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && !this.items.is_empty() {
                this.disarm(cx);
            }
        });
        Self {
            items: Vec::new(),
            leaving: Vec::new(),
            directory,
            broker,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            armed_at: None,
            notified_at: None,
            _updates: listener,
            _activation: activation,
            ticker: None,
            rearm: None,
        }
    }

    /// Requests waiting for an answer, oldest first.
    pub fn pending(&self) -> Vec<ApprovalRequest> {
        self.items.iter().map(|item| item.request.clone()).collect()
    }

    /// How many requests wait for an answer.
    pub fn pending_count(&self) -> usize {
        self.items.len()
    }

    /// The cards' contents as drawn, oldest first.
    #[cfg(test)]
    pub(crate) fn items(&self) -> &[FeedItem] {
        &self.items
    }

    /// Whether the buttons take answers now (see [`ARMING_DELAY`]).
    pub fn is_armed(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        self.armed_at.is_none_or(|at| now >= at)
    }

    /// The user's answer from a button. Ignored while the cards have just changed (see
    /// [`ARMING_DELAY`]); `false` then.
    pub fn answer(
        &mut self,
        id: ApprovalId,
        decision: ApprovalDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_armed(cx) {
            return false;
        }
        self.broker.answer(id, decision);
        self.remove(id, window, cx);
        true
    }

    /// Ctrl/Cmd+Shift+Y: focus on the oldest request's "allow".
    pub fn focus_first(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(first) = self.items.first() else {
            return false;
        };
        window.focus(&first.allow_focus, cx);
        true
    }

    fn apply(&mut self, update: FeedUpdate, window: &mut Window, cx: &mut Context<Self>) {
        match update {
            FeedUpdate::Added(request) => self.add(request, window, cx),
            FeedUpdate::Removed { id, .. } => self.remove(id, window, cx),
        }
    }

    fn add(&mut self, request: ApprovalRequest, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let cooled_down = self
            .notified_at
            .is_none_or(|at| now.saturating_duration_since(at) >= NOTIFY_COOLDOWN);
        if !window.is_window_active() && cooled_down {
            cx.show_system_notification(system_notification(&request));
            self.notified_at = Some(now);
        }
        self.items.push(FeedItem::new(request, cx));
        self.disarm(cx);
        self.keep_ticking(cx);
        cx.notify();
    }

    fn remove(&mut self, id: ApprovalId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.items.iter().position(|item| item.request.id == id) else {
            return;
        };
        let item = self.items.remove(index);
        self.disarm(cx);
        cx.dismiss_system_notification(&super::notification_tag(id))
            .detach();
        if self.items.is_empty() {
            self.ticker = None;
        }
        if item.card_focus.contains_focused(window, cx) {
            cx.emit(FeedReleasedFocus);
        }
        if !cx.reduce_motion() {
            let now = cx.background_executor().now();
            self.leaving.push(Leaving::new((index, item), now));
        }
        cx.notify();
    }

    /// The cards just changed under the pointer: answers wait [`ARMING_DELAY`], then the buttons
    /// redraw enabled.
    fn disarm(&mut self, cx: &mut Context<Self>) {
        self.armed_at = Some(cx.background_executor().now() + ARMING_DELAY);
        self.rearm = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ARMING_DELAY).await;
            let _gone = this.update(cx, |_, cx| cx.notify());
        }));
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
