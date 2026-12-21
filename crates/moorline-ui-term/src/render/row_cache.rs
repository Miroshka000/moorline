//! Prepared rows kept between frames, keyed by the row's content: a row that did not change, or
//! only moved because the view scrolled, is not shaped again. Rows unused for a frame are
//! dropped, so the cache holds about two screens.

use super::{PreparedRow, RowStyle};
use moorline_api::term::StyledRun;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem;
use std::rc::Rc;

type Entries = HashMap<u64, Vec<(Vec<StyledRun>, Rc<PreparedRow>)>>;

#[derive(Default)]
pub(crate) struct RowCache {
    style: Option<RowStyle>,
    previous: Entries,
    current: Entries,
}

impl RowCache {
    /// Starts a frame drawn with `style`; a different style empties the cache.
    pub(crate) fn begin_frame(&mut self, style: &RowStyle) {
        if self.style.as_ref() != Some(style) {
            self.style = Some(style.clone());
            self.previous.clear();
            self.current.clear();
        }
    }

    /// The prepared row for `runs`, built by `build` only when no frame had it yet.
    pub(crate) fn get_or_build(
        &mut self,
        runs: &[StyledRun],
        build: impl FnOnce() -> PreparedRow,
    ) -> Rc<PreparedRow> {
        let key = hash_runs(runs);
        if let Some(row) = find(&self.current, key, runs) {
            return row;
        }
        let row = take(&mut self.previous, key, runs).unwrap_or_else(|| Rc::new(build()));
        self.current
            .entry(key)
            .or_default()
            .push((runs.to_vec(), row.clone()));
        row
    }

    /// Ends the frame: rows not used in it are dropped after the next one.
    pub(crate) fn end_frame(&mut self) {
        self.previous = mem::take(&mut self.current);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.previous.values().map(Vec::len).sum::<usize>()
            + self.current.values().map(Vec::len).sum::<usize>()
    }
}

fn find(entries: &Entries, key: u64, runs: &[StyledRun]) -> Option<Rc<PreparedRow>> {
    entries
        .get(&key)?
        .iter()
        .find(|(cached, _)| cached == runs)
        .map(|(_, row)| row.clone())
}

fn take(entries: &mut Entries, key: u64, runs: &[StyledRun]) -> Option<Rc<PreparedRow>> {
    let bucket = entries.get_mut(&key)?;
    let index = bucket.iter().position(|(cached, _)| cached == runs)?;
    Some(bucket.swap_remove(index).1)
}

fn hash_runs(runs: &[StyledRun]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for run in runs {
        run.col.hash(&mut hasher);
        run.text.hash(&mut hasher);
        run.cells.hash(&mut hasher);
        run.fg.hash(&mut hasher);
        run.bg.hash(&mut hasher);
        run.underline_color.hash(&mut hasher);
        run.attrs.hash(&mut hasher);
        run.hyperlink.as_deref().hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::TermPalette;
    use crate::test_support::run;
    use gpui::{font, px};
    use gpui_component::Theme;
    use std::cell::Cell;

    fn style(size: f32) -> RowStyle {
        RowStyle {
            palette: TermPalette::from_theme(&Theme::default()),
            font: font("Mono"),
            font_size: px(size),
            cell_width: px(size * 0.6),
        }
    }

    #[test]
    fn unchanged_rows_are_reused_and_old_ones_dropped() {
        let builds = Cell::new(0);
        let build = || {
            builds.set(builds.get() + 1);
            PreparedRow::default()
        };
        let mut cache = RowCache::default();
        let a = vec![run(0, "a")];
        let b = vec![run(0, "b")];
        cache.begin_frame(&style(13.));
        let first = cache.get_or_build(&a, build);
        cache.get_or_build(&a, build);
        cache.get_or_build(&b, build);
        cache.end_frame();
        assert_eq!(builds.get(), 2);

        cache.begin_frame(&style(13.));
        let again = cache.get_or_build(&a, build);
        assert!(Rc::ptr_eq(&first, &again));
        cache.end_frame();
        cache.begin_frame(&style(13.));
        cache.end_frame();
        assert_eq!(cache.len(), 0, "rows unused for a frame are gone");
        assert_eq!(builds.get(), 2);

        cache.begin_frame(&style(14.));
        cache.get_or_build(&a, build);
        assert_eq!(builds.get(), 3, "a new style shapes again");
    }
}
