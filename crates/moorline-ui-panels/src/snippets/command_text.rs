//! The command of a snippet as it stands, in the colors that tell what is still missing.

use super::template::Piece;
use super::view::SnippetsPanel;
use gpui::{Context, FontWeight, HighlightStyle, StyledText};
use gpui_component::ActiveTheme;
use std::ops::Range;

/// The body with every typed value in the accent color and every name still waiting for a value
/// marked as such.
pub(super) fn command_text(pieces: &[Piece], cx: &Context<SnippetsPanel>) -> StyledText {
    let theme = cx.theme();
    let value = HighlightStyle {
        color: Some(theme.link),
        font_weight: Some(FontWeight::MEDIUM),
        ..HighlightStyle::default()
    };
    let missing = HighlightStyle {
        color: Some(theme.warning),
        ..HighlightStyle::default()
    };
    let (text, marks) = joined(pieces);
    let highlights = marks.into_iter().map(|(range, typed)| {
        let style = if typed { value } else { missing };
        (range, style)
    });
    StyledText::new(text).with_highlights(highlights.collect::<Vec<_>>())
}

/// The pieces as one text, and where its values (`true`) and missing names (`false`) are.
fn joined(pieces: &[Piece]) -> (String, Vec<(Range<usize>, bool)>) {
    let mut text = String::new();
    let mut marks = Vec::new();
    for piece in pieces {
        let start = text.len();
        match piece {
            Piece::Text(own) => text.push_str(own),
            Piece::Value(value) => {
                text.push_str(value);
                marks.push((start..text.len(), true));
            }
            Piece::Missing(name) => {
                text.push_str("{{");
                text.push_str(name);
                text.push_str("}}");
                marks.push((start..text.len(), false));
            }
        }
    }
    (text, marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_missing_names_are_marked_where_they_stand() {
        let pieces = [
            Piece::Text("tail -n ".into()),
            Piece::Value("50".into()),
            Piece::Text(" ".into()),
            Piece::Missing("file".into()),
        ];
        let (text, marks) = joined(&pieces);
        assert_eq!(text, "tail -n 50 {{file}}");
        assert_eq!(marks, [(8..10, true), (11..19, false)]);
    }
}
