use super::ClosingTab;
use crate::layout::PaneId;
use gpui::{Bounds, IntoElement, Pixels, Styled as _, canvas};
use moorline_ui_panels::look::{APPEAR, slow_down};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How much sooner the page that gives way is gone than the new one has arrived.
const LEAVES_SOONER: f32 = 1.8;
/// The strip keeps the open tab in sight for as long as places in it may still move.
const PLACES_MOVE: Duration = Duration::from_millis(600);

/// What moves when the open tab changes: the page that gives way to another one, and the places
/// of tabs that open and fold up. It remembers the last frame, so whoever switches tabs does not
/// have to think of it.
#[derive(Default)]
pub struct TabMotion {
    /// The tab whose page the last frame showed, and which one it was from the left.
    shown: Option<(PaneId, usize)>,
    turn: Option<PageTurn>,
    pub(super) closing: Vec<ClosingTab>,
    /// When a tab was opened, closed, switched to or meant last.
    changed: Option<Instant>,
    page: Place,
    center: Place,
}

/// Where something stood in the window in the last frame.
type Place = Rc<Cell<Bounds<Pixels>>>;

/// One page giving way to another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageTurn {
    /// The tab of the page that leaves.
    pub from: PaneId,
    /// The side the new page comes from: 1 from the right, -1 from the left, as its tab is.
    pub side: f32,
    /// Where the leaving page stood, inside of what is right of the column.
    pub place: Bounds<Pixels>,
    started: Instant,
}

impl PageTurn {
    /// How much of the way is done, from 0 to 1.
    pub fn share(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.started);
        slow_down(elapsed.as_secs_f32() / APPEAR.as_secs_f32())
    }

    /// How much of the leaving page still shows.
    pub fn leaving(&self, now: Instant) -> f32 {
        (1. - self.share(now) * LEAVES_SOONER).max(0.)
    }
}

impl TabMotion {
    /// The page of `open` (a tab and its place among the others) is on screen from now on; the
    /// turn to it, while it can be seen.
    pub fn show(
        &mut self,
        open: Option<(PaneId, usize)>,
        now: Instant,
        still: bool,
    ) -> Option<PageTurn> {
        if self.is_new(open.map(|(tab, _)| tab)) {
            self.changed = Some(now);
            let turn = self.shown.zip(open);
            self.turn = turn
                .filter(|_| !still)
                .map(|((from, was), (_, is))| PageTurn {
                    from,
                    side: if is >= was { 1. } else { -1. },
                    place: self.page.get() - self.center.get().origin,
                    started: now,
                });
        }
        self.shown = open;
        self.turn = self.turn.filter(|turn| turn.share(now) < 1.);
        self.closing.retain(|closed| !closed.is_gone(now));
        self.turn
    }

    /// `closed` leaves its place in the strip.
    pub(super) fn fold_up(&mut self, closed: ClosingTab, now: Instant) {
        self.closing.push(closed);
        self.changed = Some(now);
    }

    /// Somebody meant the open tab, maybe the same as before: the strip shows where it is.
    pub(super) fn bring_into_sight(&mut self, now: Instant) {
        self.changed = Some(now);
    }

    /// Whether the last frame showed the page of another tab than `open`.
    pub(super) fn is_new(&self, open: Option<PaneId>) -> bool {
        self.shown.map(|(tab, _)| tab) != open
    }

    /// Since when places in the strip have been moving, while they may still be.
    pub(super) fn places_move_since(&self, now: Instant) -> Option<Instant> {
        self.changed
            .filter(|changed| now.saturating_duration_since(*changed) < PLACES_MOVE)
    }

    /// Put into the page of the open tab: remembers its place.
    pub(super) fn measure_page(&self) -> impl IntoElement + use<> {
        let page = Rc::clone(&self.page);
        measuring(move |bounds| page.set(bounds))
    }

    /// Put into what is right of the column: remembers its place.
    pub(super) fn measure_center(&self) -> impl IntoElement + use<> {
        let center = Rc::clone(&self.center);
        measuring(move |bounds| center.set(bounds))
    }
}

/// Fills what it is put into and tells where that is.
fn measuring(tell: impl FnOnce(Bounds<Pixels>) + 'static) -> impl IntoElement {
    canvas(move |bounds, _, _| tell(bounds), |_, (), _, _| ())
        .absolute()
        .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const FIRST: Option<(PaneId, usize)> = Some((PaneId(1), 0));
    const SECOND: Option<(PaneId, usize)> = Some((PaneId(2), 1));

    #[test]
    fn a_page_comes_from_the_side_its_tab_is_on() {
        let (mut motion, now) = (TabMotion::default(), Instant::now());
        assert!(motion.show(FIRST, now, false).is_none(), "the first page");
        let turn = motion.show(SECOND, now, false).expect("a turn");
        assert_eq!((turn.from, turn.side), (PaneId(1), 1.));
        let back = motion.show(FIRST, now, false).expect("a turn back");
        assert_eq!((back.from, back.side), (PaneId(2), -1.));
    }

    #[test]
    fn a_turn_ends_and_is_forgotten() {
        let (mut motion, now) = (TabMotion::default(), Instant::now());
        motion.show(FIRST, now, false);
        motion.show(SECOND, now, false);
        let half = motion
            .show(SECOND, now + APPEAR / 2, false)
            .expect("halfway");
        assert!(half.leaving(now + APPEAR / 2) < 0.5);
        let later = now + APPEAR + Duration::from_millis(1);
        assert!(motion.show(SECOND, later, false).is_none());
    }

    #[test]
    fn without_motion_pages_just_change() {
        let (mut motion, now) = (TabMotion::default(), Instant::now());
        motion.show(FIRST, now, true);
        assert!(motion.show(SECOND, now, true).is_none());
    }
}
