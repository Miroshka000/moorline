use super::running_marks::{Course, RunningMarks};
use gpui::{
    AnyElement, App, Bounds, Canvas, Hsla, IntoElement, ParentElement as _, Pixels, RenderOnce,
    Styled as _, Window, canvas, div, fill, outline, point, prelude::FluentBuilder as _, px, size,
};
use std::time::Duration;

/// Thickness of the line everywhere, and how round its ends are.
pub const LINE_WIDTH: Pixels = px(3.);
pub(super) const LINE_END: Pixels = px(1.5);
/// Length of the line as a mark next to a name, and how much longer the pointer pulls it.
const MARK_LENGTH: Pixels = px(16.);
const MARK_STRETCH: Pixels = px(5.);
/// Dash and space of the mark and of a line down a whole side.
const MARK_DASH: (f32, f32) = (4., 2.);
pub(super) const DASH: (f32, f32) = (10., 6.);
/// How long the dashes take to move by one dash.
const DASH_PERIOD: Duration = Duration::from_millis(420);
/// Lines up to this long get the short break, longer ones the long one.
const SHORT: f32 = 24.;
const GAP: [f32; 2] = [6., 32.];
/// How much of its color a line without a session keeps.
const IDLE_OPACITY: f32 = 0.7;
/// How much of its color the part of the line that is not drawn yet keeps.
const UNDRAWN_OPACITY: f32 = 0.25;

/// How the session of a host looks on its line. The shape says it, not only the color, so the
/// four are told apart in any color. Ordered: of two sessions of a host the greater one shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LineState {
    /// No session: an outline.
    Idle,
    /// The connection was lost or refused: a line with a break.
    Down,
    /// Connecting or reconnecting: dashes that run along the line.
    Busy,
    /// Connected: a solid line.
    Live,
}

/// The mooring line of a host, the mark Moorline puts wherever a host is meant: next to its name,
/// on its tab and along its terminal. The color is the host's, the shape its session's state.
#[derive(IntoElement)]
pub struct HostLine {
    color: Hsla,
    state: LineState,
    whole_side: bool,
    drawn: f32,
    stretch: f32,
}

impl HostLine {
    /// A short mark for a row or a tab.
    pub fn mark(color: Hsla, state: LineState) -> Self {
        Self {
            color,
            state,
            whole_side: false,
            drawn: 1.,
            stretch: 0.,
        }
    }

    /// A line down the whole side of its container.
    pub fn side(color: Hsla, state: LineState) -> Self {
        Self {
            whole_side: true,
            ..Self::mark(color, state)
        }
    }

    /// Only this share of a solid line is drawn, from the top; the rest waits in a pale shade.
    pub fn drawn(mut self, share: f32) -> Self {
        self.drawn = share.clamp(0., 1.);
        self
    }

    /// The mark is this much of the way to its longest.
    pub fn stretched(mut self, share: f32) -> Self {
        self.stretch = share.clamp(0., 1.);
        self
    }

    /// The line while it stands still.
    fn at_rest(&self) -> Canvas<()> {
        let (color, state, drawn) = (self.color, self.state, self.drawn);
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint(bounds, color, state, drawn, window),
        )
        .size_full()
    }

    /// Dashes that run along it.
    fn running(&self) -> Canvas<Vec<AnyElement>> {
        let (mark, space) = if self.whole_side { DASH } else { MARK_DASH };
        let marks = RunningMarks {
            mark,
            space,
            period: DASH_PERIOD,
            course: Course::Down,
        };
        marks.paint(self.color)
    }
}

impl RenderOnce for HostLine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let frame = div()
            .flex_none()
            .w(LINE_WIDTH)
            .map(|line| match self.whole_side {
                true => line.h_full(),
                false => line.h(MARK_LENGTH + MARK_STRETCH * self.stretch),
            });
        match self.state {
            LineState::Busy => frame.child(self.running()),
            LineState::Idle | LineState::Down | LineState::Live => frame.child(self.at_rest()),
        }
    }
}

/// [`HostLine::mark`], ready to be a child.
pub fn host_mark(color: Hsla, state: LineState) -> AnyElement {
    HostLine::mark(color, state).into_any_element()
}

fn paint(bounds: Bounds<Pixels>, color: Hsla, state: LineState, drawn: f32, window: &mut Window) {
    if state == LineState::Idle {
        let edge = color.opacity(IDLE_OPACITY);
        let line = outline(bounds, edge, gpui::BorderStyle::Solid).corner_radii(LINE_END);
        window.paint_quad(line);
        return;
    }
    let mut stretch = |from: f32, to: f32, color: Hsla| {
        let origin = bounds.origin + point(px(0.), px(from));
        let extent = size(bounds.size.width, px(to - from));
        window.paint_quad(fill(Bounds::new(origin, extent), color).corner_radii(LINE_END));
    };
    let length = f32::from(bounds.size.height);
    if state == LineState::Live && drawn < 1. {
        stretch(length * drawn, length, color.opacity(UNDRAWN_OPACITY));
        return stretch(0., length * drawn, color);
    }
    for (from, to) in stretches(state, length) {
        stretch(from, to, color);
    }
}

/// The solid stretches of a line `length` pixels long, from its top. An idle line is an outline,
/// and a busy one runs: neither has any.
pub(super) fn stretches(state: LineState, length: f32) -> Vec<(f32, f32)> {
    match state {
        LineState::Idle | LineState::Busy => Vec::new(),
        LineState::Live => vec![(0., length)],
        LineState::Down => {
            let gap = GAP[usize::from(length > SHORT)].min(length);
            let half = (length - gap) / 2.;
            vec![(0., half), (length - half, length)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connected_line_is_whole_and_a_lost_one_has_a_break() {
        assert_eq!(stretches(LineState::Live, 16.), [(0., 16.)]);
        assert_eq!(stretches(LineState::Down, 16.), [(0., 5.), (11., 16.)]);
        assert_eq!(stretches(LineState::Down, 400.), [(0., 184.), (216., 400.)]);
        for drawn_otherwise in [LineState::Idle, LineState::Busy] {
            assert_eq!(stretches(drawn_otherwise, 16.), []);
        }
    }

    #[test]
    fn a_line_too_short_for_the_break_is_all_break() {
        let painted = stretches(LineState::Down, 4.);
        assert!(painted.iter().all(|(from, to)| from == to), "{painted:?}");
    }
}
