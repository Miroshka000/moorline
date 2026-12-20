//! Selection and search over scrollback and screen. Columns count characters (one cell each);
//! a match's `end` is the cell of its last character.

use super::{FakeTerminal, Selection};
use moorline_api::term::{GridPoint, SearchMatch, SelectionMode};
use regex::RegexBuilder;

/// Characters that belong to a word for word selection.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '~')
}

impl FakeTerminal {
    pub(super) fn select_points(&mut self, from: GridPoint, to: GridPoint, mode: SelectionMode) {
        let (Some(from_line), Some(to_line)) = (self.to_line(from.row), self.to_line(to.row))
        else {
            self.selection = None;
            return;
        };
        let (mut from, mut to) = ((from_line, from.col), (to_line, to.col));
        if from > to && mode != SelectionMode::Block {
            std::mem::swap(&mut from, &mut to);
        }
        self.selection = Some(Selection { from, to, mode });
    }

    pub(super) fn selected_range(&self) -> Option<(GridPoint, GridPoint)> {
        let selection = self.selection?;
        let point = |(line, col): (usize, u16)| GridPoint {
            row: self.to_row(line),
            col,
        };
        Some((point(selection.from), point(selection.to)))
    }

    pub(super) fn selected_text(&self) -> Option<String> {
        let Selection { from, to, mode } = self.selection?;
        let chars = |line: usize| -> Vec<char> { self.lines[line].text().chars().collect() };
        let text = match mode {
            SelectionMode::Line => (from.0..=to.0)
                .map(|l| chars(l).into_iter().collect::<String>())
                .collect::<Vec<_>>()
                .join("\n"),
            SelectionMode::Block => {
                let (left, right) = (from.1.min(to.1), from.1.max(to.1));
                (from.0.min(to.0)..=from.0.max(to.0))
                    .map(|l| slice(&chars(l), left, right))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            SelectionMode::Simple | SelectionMode::Word => {
                let (start, end) = if mode == SelectionMode::Word {
                    (
                        word_start(&chars(from.0), from.1),
                        word_end(&chars(to.0), to.1),
                    )
                } else {
                    (from.1, to.1)
                };
                (from.0..=to.0)
                    .map(|l| {
                        let left = if l == from.0 { start } else { 0 };
                        let right = if l == to.0 { end } else { u16::MAX };
                        slice(&chars(l), left, right)
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        Some(text)
    }

    pub(super) fn find(
        &self,
        pattern: &str,
        regex: bool,
        case_sensitive: bool,
    ) -> Vec<SearchMatch> {
        if pattern.is_empty() {
            return Vec::new();
        }
        let source = if regex {
            pattern.to_owned()
        } else {
            regex::escape(pattern)
        };
        let Ok(re) = RegexBuilder::new(&source)
            .case_insensitive(!case_sensitive)
            .build()
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (line, buf) in self.lines.iter().enumerate() {
            let text = buf.text();
            for m in re.find_iter(&text).filter(|m| !m.as_str().is_empty()) {
                let start = column_of(&text, m.start());
                let end = column_of(&text, m.end()).saturating_sub(1);
                let row = self.to_row(line);
                found.push(SearchMatch {
                    start: GridPoint { row, col: start },
                    end: GridPoint { row, col: end },
                });
            }
        }
        found
    }
}

/// Characters `left..=right` (clamped to the line).
fn slice(chars: &[char], left: u16, right: u16) -> String {
    let left = usize::from(left);
    let right = usize::from(right).min(chars.len().saturating_sub(1));
    chars
        .get(left..=right)
        .map(|c| c.iter().collect())
        .unwrap_or_default()
}

fn word_start(chars: &[char], col: u16) -> u16 {
    let mut start = usize::from(col).min(chars.len());
    while start > 0 && chars.get(start - 1).copied().is_some_and(is_word_char) {
        start -= 1;
    }
    u16::try_from(start).unwrap_or(u16::MAX)
}

fn word_end(chars: &[char], col: u16) -> u16 {
    let mut end = usize::from(col);
    while chars.get(end + 1).copied().is_some_and(is_word_char) {
        end += 1;
    }
    u16::try_from(end).unwrap_or(u16::MAX)
}

/// Column (character index) of byte offset `byte` in `text`.
fn column_of(text: &str, byte: usize) -> u16 {
    u16::try_from(text[..byte].chars().count()).unwrap_or(u16::MAX)
}
