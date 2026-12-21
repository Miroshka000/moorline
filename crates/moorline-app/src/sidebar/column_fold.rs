/// Whether the left column is folded to icons. The user folds and opens it; in a window short of
/// room it folds by itself once, and opens again when there is room.
#[derive(Debug, Clone, Copy, Default)]
pub struct ColumnFold {
    by_hand: bool,
    narrow: bool,
    /// Folded because of the narrow window, not by the user.
    squeezed: bool,
}

impl ColumnFold {
    pub fn is_folded(self) -> bool {
        self.by_hand || self.squeezed
    }

    /// The user's choice: it also wins over the narrow window.
    pub fn toggle(&mut self) {
        self.by_hand = !self.is_folded();
        self.squeezed = false;
    }

    /// Tells whether the window is short of room; `true` when that changed.
    pub fn set_narrow(&mut self, narrow: bool) -> bool {
        let changed = self.narrow != narrow;
        if changed {
            self.narrow = narrow;
            self.squeezed = narrow;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_window_folds_the_column_and_a_wide_one_opens_it() {
        let mut fold = ColumnFold::default();
        assert!(fold.set_narrow(true) && fold.is_folded());
        assert!(!fold.set_narrow(true), "nothing changed");
        assert!(fold.set_narrow(false) && !fold.is_folded());
    }

    #[test]
    fn the_user_may_open_it_in_a_narrow_window() {
        let mut fold = ColumnFold::default();
        fold.set_narrow(true);
        fold.toggle();
        assert!(!fold.is_folded());
        fold.set_narrow(true);
        assert!(
            !fold.is_folded(),
            "it does not fold again on the next frame"
        );
    }

    #[test]
    fn a_column_folded_by_hand_stays_folded() {
        let mut fold = ColumnFold::default();
        fold.toggle();
        fold.set_narrow(true);
        fold.set_narrow(false);
        assert!(fold.is_folded());
    }
}
