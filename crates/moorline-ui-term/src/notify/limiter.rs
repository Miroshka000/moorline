//! Desktop notifications from the remote (OSC 9 / OSC 777), at most one per interval per
//! terminal: a loop printing OSC 9 must not flood the desktop.

use crate::display_text::escape_for_display;
use std::time::{Duration, Instant};

/// Shortest time between two notifications of one terminal.
pub(crate) const NOTIFICATION_INTERVAL: Duration = Duration::from_secs(5);
/// Longest title and body shown (characters).
const MAX_TITLE_CHARS: usize = 80;
const MAX_BODY_CHARS: usize = 240;

/// A notification ready to show: escaped and cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notification {
    pub title: String,
    pub body: String,
}

/// Lets through one notification per [`NOTIFICATION_INTERVAL`] and drops the rest.
#[derive(Debug, Default)]
pub(crate) struct NotificationLimiter {
    last: Option<Instant>,
}

impl NotificationLimiter {
    /// The notification to show now, or `None` when the last one was too recent.
    pub(crate) fn admit(&mut self, title: &str, body: &str, now: Instant) -> Option<Notification> {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < NOTIFICATION_INTERVAL)
        {
            return None;
        }
        self.last = Some(now);
        Some(Notification {
            title: escape_for_display(title.trim(), MAX_TITLE_CHARS),
            body: escape_for_display(body.trim(), MAX_BODY_CHARS),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_notification_per_interval() {
        let mut limiter = NotificationLimiter::default();
        let start = Instant::now();
        assert!(limiter.admit("build", "done", start).is_some());
        assert!(
            limiter
                .admit("x", "y", start + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            limiter
                .admit("x", "y", start + Duration::from_millis(4999))
                .is_none()
        );
        let later = limiter.admit("deploy", "ok\u{202e}", start + NOTIFICATION_INTERVAL);
        assert_eq!(
            later,
            Some(Notification {
                title: "deploy".to_owned(),
                body: "ok\\u{202e}".to_owned(),
            })
        );
    }
}
