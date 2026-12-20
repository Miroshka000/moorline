/// Tabs in strip order with one active, like a browser's: new tabs open after the active one,
/// closing the active tab activates its right neighbour (or the left one at the end).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabList<T> {
    items: Vec<T>,
    active: usize,
}

impl<T> Default for TabList<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            active: 0,
        }
    }
}

impl<T> TabList<T> {
    /// How many tabs are open.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No tab is open.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The tabs in strip order.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    /// The active tab's place, `None` without tabs.
    pub fn active_index(&self) -> Option<usize> {
        (!self.items.is_empty()).then_some(self.active)
    }

    /// The active tab.
    pub fn active(&self) -> Option<&T> {
        self.items.get(self.active)
    }

    /// The active tab, to change it.
    pub fn active_mut(&mut self) -> Option<&mut T> {
        self.items.get_mut(self.active)
    }

    /// Opens `item` right after the active tab and activates it; returns its index.
    pub fn open(&mut self, item: T) -> usize {
        let index = if self.items.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.items.insert(index, item);
        self.active = index;
        index
    }

    /// Closes the tab at `index`; the active one moves to a neighbour.
    pub fn close(&mut self, index: usize) -> Option<T> {
        if index >= self.items.len() {
            return None;
        }
        let item = self.items.remove(index);
        if index < self.active || (index == self.active && self.active == self.items.len()) {
            self.active = self.active.saturating_sub(1);
        }
        Some(item)
    }

    /// Activates the tab at `index`; `false` when there is none.
    pub fn select(&mut self, index: usize) -> bool {
        let known = index < self.items.len();
        if known {
            self.active = index;
        }
        known
    }

    /// Ctrl+Tab: the next tab, wrapping around.
    pub fn select_next(&mut self) {
        if !self.items.is_empty() {
            self.active = (self.active + 1) % self.items.len();
        }
    }

    /// Ctrl+Shift+Tab: the previous tab, wrapping around.
    pub fn select_previous(&mut self) {
        if !self.items.is_empty() {
            self.active = (self.active + self.items.len() - 1) % self.items.len();
        }
    }

    /// Ctrl/Cmd+1…9: tabs one to eight by position, nine is always the last tab.
    pub fn select_number(&mut self, number: usize) -> bool {
        match number {
            9 if !self.items.is_empty() => self.select(self.items.len() - 1),
            1..=8 => self.select(number - 1),
            _ => false,
        }
    }

    /// Drag and drop: moves the tab at `from` to `to`; the moved tab stays active if it was.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        let active_was_moved = from == self.active;
        let item = self.items.remove(from);
        self.items.insert(to, item);
        if active_was_moved {
            self.active = to;
        } else if from < self.active && to >= self.active {
            self.active -= 1;
        } else if from > self.active && to <= self.active {
            self.active += 1;
        }
        true
    }

    /// The place of the first tab that `matches`.
    pub fn position(&self, matches: impl FnMut(&T) -> bool) -> Option<usize> {
        self.items.iter().position(matches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(names: &[&'static str]) -> TabList<&'static str> {
        let mut list = TabList::default();
        for name in names {
            list.open(*name);
        }
        list
    }

    #[test]
    fn new_tabs_open_after_the_active_one() {
        let mut list = tabs(&["a", "b"]);
        list.select(0);
        list.open("c");
        assert_eq!(list.iter().copied().collect::<Vec<_>>(), ["a", "c", "b"]);
        assert_eq!(list.active(), Some(&"c"));
    }

    #[test]
    fn closing_activates_a_neighbour() {
        let mut list = tabs(&["a", "b", "c"]);
        list.select(1);
        assert_eq!(list.close(1), Some("b"));
        assert_eq!(list.active(), Some(&"c"));
        assert_eq!(list.close(1), Some("c"));
        assert_eq!(list.active(), Some(&"a"));
        list.open("d");
        list.select(1);
        assert_eq!(list.close(0), Some("a"));
        assert_eq!(list.active(), Some(&"d"), "the active tab stays active");
        assert_eq!(list.close(0), Some("d"));
        assert_eq!(list.active(), None);
        assert_eq!(list.close(0), None);
    }

    #[test]
    fn next_and_previous_wrap() {
        let mut list = tabs(&["a", "b", "c"]);
        list.select_next();
        assert_eq!(list.active(), Some(&"a"));
        list.select_previous();
        assert_eq!(list.active(), Some(&"c"));
    }

    #[test]
    fn number_nine_is_the_last_tab() {
        let mut list = tabs(&["a", "b", "c"]);
        assert!(list.select_number(1));
        assert_eq!(list.active(), Some(&"a"));
        assert!(list.select_number(9));
        assert_eq!(list.active(), Some(&"c"));
        assert!(!list.select_number(5));
        assert!(!list.select_number(0));
        assert_eq!(list.active(), Some(&"c"));
    }

    #[test]
    fn moving_tabs_keeps_the_active_one() {
        let mut list = tabs(&["a", "b", "c", "d"]);
        list.select(1);
        assert!(list.move_tab(1, 3));
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["a", "c", "d", "b"]
        );
        assert_eq!(list.active(), Some(&"b"));
        assert!(list.move_tab(0, 3));
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["c", "d", "b", "a"]
        );
        assert_eq!(list.active(), Some(&"b"));
        assert!(list.move_tab(3, 0));
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["a", "c", "d", "b"]
        );
        assert_eq!(list.active(), Some(&"b"));
        assert!(!list.move_tab(0, 9));
    }
}
