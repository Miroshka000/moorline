//! Events waiting for `take_events`. Bounded: the view drains them at most once a frame, while
//! output can arrive much faster.

use moorline_api::term::TermEvent;
use std::collections::VecDeque;
use std::mem::discriminant;

/// Most events kept between two `take_events`; the oldest go first.
const MAX_PENDING_EVENTS: usize = 256;

#[derive(Debug, Default)]
pub(super) struct EventQueue {
    pending: VecDeque<TermEvent>,
}

impl EventQueue {
    pub(super) fn push(&mut self, event: TermEvent) {
        match event {
            TermEvent::Bell if self.pending.contains(&TermEvent::Bell) => return,
            // State rather than a signal: only the latest value matters.
            TermEvent::Title(_) | TermEvent::WorkingDirectory(_) | TermEvent::ClipboardWrite(_) => {
                let kind = discriminant(&event);
                self.pending.retain(|pending| discriminant(pending) != kind);
            }
            _ => {}
        }
        if self.pending.len() >= MAX_PENDING_EVENTS {
            self.pending.pop_front();
        }
        self.pending.push_back(event);
    }

    pub(super) fn take(&mut self) -> Vec<TermEvent> {
        self.pending.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bells_collapse_titles_keep_the_latest_and_the_queue_is_bounded() {
        let mut queue = EventQueue::default();
        queue.push(TermEvent::Bell);
        queue.push(TermEvent::Title("a".into()));
        queue.push(TermEvent::Bell);
        queue.push(TermEvent::AltScreen(true));
        queue.push(TermEvent::Title("b".into()));
        assert_eq!(
            queue.take(),
            vec![
                TermEvent::Bell,
                TermEvent::AltScreen(true),
                TermEvent::Title("b".into())
            ]
        );
        for n in 0..1000 {
            queue.push(TermEvent::CommandFinished { exit_code: Some(n) });
        }
        let events = queue.take();
        assert_eq!(events.len(), MAX_PENDING_EVENTS);
        assert_eq!(
            events.last(),
            Some(&TermEvent::CommandFinished {
                exit_code: Some(999)
            })
        );
    }
}
