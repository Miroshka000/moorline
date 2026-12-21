//! Which rows of a pane are selected, with a cursor for the keyboard: click, Ctrl+click,
//! Shift+click and the arrow keys behave like in a file manager.

use std::collections::BTreeSet;

/// The selected rows of a pane and its cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    selected: BTreeSet<usize>,
    /// The row the keyboard acts on.
    cursor: Option<usize>,
    /// Where a Shift range starts.
    anchor: Option<usize>,
}

impl Selection {
    /// The row the keyboard acts on.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// Whether row `index` is selected.
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    /// Selected rows in order; with nothing selected, the cursor row.
    pub fn targets(&self) -> Vec<usize> {
        if self.selected.is_empty() {
            self.cursor.into_iter().collect()
        } else {
            self.selected.iter().copied().collect()
        }
    }

    /// A click: plain selects one row, `toggle` (Ctrl/Cmd) adds or removes it, `range` (Shift)
    /// selects from the anchor.
    pub fn click(&mut self, index: usize, toggle: bool, range: bool) {
        if range && let Some(anchor) = self.anchor {
            self.selected = span(anchor, index);
        } else if toggle {
            if !self.selected.remove(&index) {
                self.selected.insert(index);
            }
            self.anchor = Some(index);
        } else {
            self.selected = BTreeSet::from([index]);
            self.anchor = Some(index);
        }
        self.cursor = Some(index);
    }

    /// Moves the cursor by `delta` rows within `len`; `extend` (Shift) grows the range.
    pub fn step(&mut self, delta: isize, len: usize, extend: bool) {
        if len == 0 {
            return;
        }
        let next = match self.cursor {
            None if delta < 0 => len - 1,
            None => 0,
            Some(current) => current.saturating_add_signed(delta).min(len - 1),
        };
        if extend {
            let anchor = *self.anchor.get_or_insert(self.cursor.unwrap_or(next));
            self.selected = span(anchor, next);
        } else {
            self.selected = BTreeSet::from([next]);
            self.anchor = Some(next);
        }
        self.cursor = Some(next);
    }

    /// Selects every one of `len` rows.
    pub fn select_all(&mut self, len: usize) {
        self.selected = (0..len).collect();
    }

    /// Nothing selected, no cursor.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

fn span(a: usize, b: usize) -> BTreeSet<usize> {
    (a.min(b)..=a.max(b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_work_like_a_file_manager() {
        let mut selection = Selection::default();
        selection.click(2, false, false);
        selection.click(5, false, true);
        assert_eq!(selection.targets(), [2, 3, 4, 5]);
        selection.click(3, true, false);
        assert_eq!(selection.targets(), [2, 4, 5]);
        selection.click(0, false, false);
        assert_eq!(selection.targets(), [0]);
    }

    #[test]
    fn arrows_move_and_shift_extends() {
        let mut selection = Selection::default();
        selection.step(1, 4, false);
        assert_eq!(selection.cursor(), Some(0));
        selection.step(1, 4, true);
        selection.step(1, 4, true);
        assert_eq!(selection.targets(), [0, 1, 2]);
        selection.step(10, 4, false);
        assert_eq!(selection.targets(), [3]);
        selection.step(-10, 4, false);
        assert_eq!(selection.cursor(), Some(0));
    }

    #[test]
    fn with_nothing_selected_the_cursor_row_is_the_target() {
        let mut selection = Selection::default();
        selection.step(-1, 3, false);
        selection.click(2, true, false);
        assert_eq!(selection.targets(), [2]);
        selection.click(2, true, false);
        assert_eq!(selection.targets(), [2], "the cursor stays on the row");
        selection.clear();
        assert!(selection.targets().is_empty());
    }
}
