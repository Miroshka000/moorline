//! Moving a list cursor with the arrow keys.

/// The cursor after moving `delta` rows in a list of `len`: the first (or, going up, the last)
/// row when there is none yet; never past either end. `None` for an empty list.
pub fn step_cursor(cursor: Option<usize>, delta: isize, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match cursor {
        None if delta < 0 => last,
        None => 0,
        Some(current) => current.saturating_add_signed(delta).min(last),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_stays_inside_the_list() {
        assert_eq!(step_cursor(None, 1, 3), Some(0));
        assert_eq!(step_cursor(None, -1, 3), Some(2));
        assert_eq!(step_cursor(Some(2), 1, 3), Some(2));
        assert_eq!(step_cursor(Some(0), -1, 3), Some(0));
        assert_eq!(step_cursor(Some(7), 0, 3), Some(2));
        assert_eq!(step_cursor(Some(0), 1, 0), None);
    }
}
