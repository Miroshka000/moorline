//! The platform input handler: typed text and IME composition. The composition is shown at
//! the cursor until the IME commits it; then it goes to the shell like typing.

use super::TerminalView;
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use std::ops::Range;

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Byte range of the UTF-16 range `range` in `text`.
fn byte_range(text: &str, range: &Range<usize>) -> Range<usize> {
    let mut start = text.len();
    let mut end = text.len();
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        if units == range.start {
            start = byte;
        }
        if units == range.end {
            end = byte;
            break;
        }
        units += c.len_utf16();
    }
    start.min(end)..end
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let marked = self.marked_text.as_deref()?;
        let bytes = byte_range(marked, &range);
        adjusted_range.replace(range);
        marked.get(bytes).map(str::to_owned)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked_text.as_deref().map_or(0, utf16_len);
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_text.as_deref().map(|text| 0..utf16_len(text))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_text = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text = None;
        self.type_text(text, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text = (!new_text.is_empty()).then(|| new_text.to_owned());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let frame = self.draw.frame.as_ref()?;
        if let Some(marked) = &frame.marked {
            return Some(marked.bounds);
        }
        let cursor = self.draw.snapshot.as_ref()?.cursor;
        Some(frame.geometry.cells_bounds(cursor.row, cursor.col, 1))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_ranges_map_to_bytes() {
        let text = "aé🙂z";
        assert_eq!(utf16_len(text), 5);
        assert_eq!(byte_range(text, &(0..1)), 0..1);
        assert_eq!(byte_range(text, &(1..2)), 1..3);
        assert_eq!(byte_range(text, &(2..4)), 3..7);
        assert_eq!(byte_range(text, &(4..5)), 7..8);
        assert_eq!(byte_range(text, &(0..9)), 0..8);
    }
}
