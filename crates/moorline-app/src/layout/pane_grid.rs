/// Most columns of panes in one tab.
pub const MAX_COLUMNS: usize = 4;
/// Most panes stacked in one column.
pub const MAX_ROWS: usize = 4;

/// A pane inside a tab. Unique across the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(pub u64);

/// Where a split puts the new pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// A new column right of the focused pane.
    Right,
    /// A new pane below the focused one, in its column.
    Down,
}

/// Where focus moves from the focused pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// The panes of one tab: up to [`MAX_COLUMNS`] columns of up to [`MAX_ROWS`] panes, one focused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneGrid {
    columns: Vec<Vec<PaneId>>,
    focused: PaneId,
}

impl PaneGrid {
    /// A grid with one pane, focused.
    pub fn new(first: PaneId) -> Self {
        Self {
            columns: vec![vec![first]],
            focused: first,
        }
    }

    /// The pane with the keyboard.
    pub fn focused(&self) -> PaneId {
        self.focused
    }

    /// Columns left to right, each top to bottom.
    pub fn columns(&self) -> &[Vec<PaneId>] {
        &self.columns
    }

    /// Every pane, column by column.
    pub fn panes(&self) -> impl Iterator<Item = PaneId> + '_ {
        self.columns.iter().flatten().copied()
    }

    /// How many panes the grid holds.
    pub fn len(&self) -> usize {
        self.columns.iter().map(Vec::len).sum()
    }

    /// Whether `pane` is in this grid.
    pub fn contains(&self, pane: PaneId) -> bool {
        self.position(pane).is_some()
    }

    /// Whether a split along `axis` still fits (4×4 at most).
    pub fn can_split(&self, axis: SplitAxis) -> bool {
        match axis {
            SplitAxis::Right => self.columns.len() < MAX_COLUMNS,
            SplitAxis::Down => self
                .position(self.focused)
                .is_some_and(|(column, _)| self.columns[column].len() < MAX_ROWS),
        }
    }

    /// Puts `new` next to the focused pane and focuses it; `false` when the grid is full that way.
    pub fn split(&mut self, axis: SplitAxis, new: PaneId) -> bool {
        if !self.can_split(axis) {
            return false;
        }
        let Some((column, row)) = self.position(self.focused) else {
            return false;
        };
        match axis {
            SplitAxis::Right => self.columns.insert(column + 1, vec![new]),
            SplitAxis::Down => self.columns[column].insert(row + 1, new),
        }
        self.focused = new;
        true
    }

    /// Removes `pane`; focus moves to a neighbour. Returns `false` when it was not here.
    pub fn remove(&mut self, pane: PaneId) -> bool {
        let Some((column, row)) = self.position(pane) else {
            return false;
        };
        self.columns[column].remove(row);
        if self.columns[column].is_empty() {
            self.columns.remove(column);
        }
        if self.focused == pane
            && let Some(next) = self.neighbour_after_removal(column, row)
        {
            self.focused = next;
        }
        true
    }

    /// `true` once the last pane is gone: the tab closes.
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// Focuses `pane`; `false` when it is not in this grid.
    pub fn focus(&mut self, pane: PaneId) -> bool {
        let known = self.contains(pane);
        if known {
            self.focused = pane;
        }
        known
    }

    /// Moves focus to the pane in `direction`; `false` at the edge.
    pub fn move_focus(&mut self, direction: Direction) -> bool {
        let Some((column, row)) = self.position(self.focused) else {
            return false;
        };
        let target = match direction {
            Direction::Up => row.checked_sub(1).map(|row| (column, row)),
            Direction::Down => (row + 1 < self.columns[column].len()).then_some((column, row + 1)),
            Direction::Left => column.checked_sub(1).map(|column| (column, row)),
            Direction::Right => (column + 1 < self.columns.len()).then_some((column + 1, row)),
        };
        let Some((column, row)) = target else {
            return false;
        };
        let rows = &self.columns[column];
        self.focused = rows[row.min(rows.len() - 1)];
        true
    }

    fn position(&self, pane: PaneId) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().find_map(|(column, rows)| {
            rows.iter()
                .position(|p| *p == pane)
                .map(|row| (column, row))
        })
    }

    /// The pane that takes focus after the one at (`column`, `row`) is removed.
    fn neighbour_after_removal(&self, column: usize, row: usize) -> Option<PaneId> {
        let rows = self
            .columns
            .get(column)
            .or_else(|| self.columns.get(column.saturating_sub(1)))?;
        rows.get(row).or_else(|| rows.last()).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_of(n: u64) -> PaneGrid {
        PaneGrid::new(PaneId(n))
    }

    #[test]
    fn splits_stop_at_four_by_four() {
        let mut grid = grid_of(0);
        let mut next = 1;
        for _ in 1..MAX_COLUMNS {
            assert!(grid.split(SplitAxis::Right, PaneId(next)));
            next += 1;
        }
        assert!(!grid.split(SplitAxis::Right, PaneId(next)));
        for _ in 1..MAX_ROWS {
            assert!(grid.split(SplitAxis::Down, PaneId(next)));
            next += 1;
        }
        assert!(!grid.split(SplitAxis::Down, PaneId(next)));
        assert_eq!(grid.columns().len(), MAX_COLUMNS);
        assert_eq!(grid.len(), MAX_COLUMNS + MAX_ROWS - 1);
    }

    #[test]
    fn split_focuses_the_new_pane_next_to_the_old_one() {
        let mut grid = grid_of(0);
        grid.split(SplitAxis::Right, PaneId(1));
        grid.focus(PaneId(0));
        grid.split(SplitAxis::Right, PaneId(2));
        assert_eq!(grid.focused(), PaneId(2));
        let order: Vec<_> = grid.panes().collect();
        assert_eq!(order, vec![PaneId(0), PaneId(2), PaneId(1)]);
    }

    #[test]
    fn focus_moves_between_columns_and_rows() {
        let mut grid = grid_of(0);
        grid.split(SplitAxis::Down, PaneId(1));
        grid.split(SplitAxis::Right, PaneId(2));
        // [0, 1] [2]; focus on 2, in row 0.
        assert!(grid.move_focus(Direction::Left));
        assert_eq!(grid.focused(), PaneId(0), "keeps the row");
        assert!(grid.move_focus(Direction::Down));
        assert_eq!(grid.focused(), PaneId(1));
        assert!(grid.move_focus(Direction::Right));
        assert_eq!(
            grid.focused(),
            PaneId(2),
            "the last row of a shorter column"
        );
        assert!(!grid.move_focus(Direction::Right));
        grid.focus(PaneId(1));
        assert!(grid.move_focus(Direction::Up));
        assert_eq!(grid.focused(), PaneId(0));
        assert!(!grid.move_focus(Direction::Up));
        assert!(!grid.move_focus(Direction::Left));
    }

    #[test]
    fn removing_the_focused_pane_focuses_a_neighbour() {
        let mut grid = grid_of(0);
        grid.split(SplitAxis::Right, PaneId(1));
        grid.split(SplitAxis::Down, PaneId(2));
        assert!(grid.remove(PaneId(2)));
        assert_eq!(grid.focused(), PaneId(1));
        assert!(grid.remove(PaneId(1)));
        assert_eq!(grid.focused(), PaneId(0));
        assert_eq!(grid.columns().len(), 1);
        assert!(!grid.remove(PaneId(7)));
        assert!(grid.remove(PaneId(0)));
        assert!(grid.is_empty());
    }
}
