use super::{AnswerClock, DisplayPiece, display_lines};
use chrono::Utc;
use gpui::{App, FocusHandle, ScrollHandle, SharedString};
use moorline_api::agent::ApprovalRequest;
use std::ops::Range;

/// A waiting request with its detail escaped once, for every frame that draws it.
pub struct FeedItem {
    pub request: ApprovalRequest,
    /// Display lines of the detail: text and the byte ranges of its escapes. This is the text
    /// the card draws.
    pub lines: Vec<(SharedString, Vec<Range<usize>>)>,
    /// The card: when it leaves while the keyboard is in it, the keyboard leaves the feed too,
    /// so it never lands on the request that takes the card's place.
    pub card_focus: FocusHandle,
    /// The card's "allow" button, for Ctrl/Cmd+Shift+Y.
    pub allow_focus: FocusHandle,
    /// Scroll position of the command box, kept per request.
    pub detail_scroll: ScrollHandle,
    /// How long it still waits for an answer.
    pub clock: AnswerClock,
}

impl FeedItem {
    /// Escapes the request's detail for display.
    pub fn new(request: ApprovalRequest, cx: &mut App) -> Self {
        let lines = display_lines(&request.detail)
            .iter()
            .map(|pieces| escaped_line(pieces))
            .collect();
        let lifetime = (request.expires_at - Utc::now()).to_std();
        Self {
            request,
            lines,
            card_focus: cx.focus_handle(),
            allow_focus: cx.focus_handle(),
            detail_scroll: ScrollHandle::new(),
            // Already over: there is nothing left to show.
            clock: AnswerClock::new(cx.background_executor().now(), lifetime.unwrap_or_default()),
        }
    }

    /// Whether the detail has characters that cannot be seen or that reorder text; line breaks
    /// and tabs do not count.
    pub fn hides_characters(&self) -> bool {
        self.lines.iter().any(|(text, escapes)| {
            escapes
                .iter()
                .any(|range| text[range.clone()].starts_with("\\u"))
        })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::test_requests::request;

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

    #[gpui::test]
    fn a_request_is_escaped_once_on_arrival(cx: &mut gpui::TestAppContext) {
        let item = cx.update(|cx| FeedItem::new(request("echo safe\u{202e}x\nls", true), cx));
        assert_eq!(item.lines.len(), 2);
        assert_eq!(item.lines[0].0.as_ref(), "echo safe\\u{202e}x\\n");
        assert_eq!(item.lines[1].0.as_ref(), "ls");
        assert!(item.hides_characters());
    }

    #[gpui::test]
    fn line_breaks_alone_hide_nothing(cx: &mut gpui::TestAppContext) {
        let item = cx.update(|cx| FeedItem::new(request("cat <<EOF\n\tx\nEOF", true), cx));
        assert!(!item.hides_characters());
    }
}
