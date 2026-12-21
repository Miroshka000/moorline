//! The line of a forward, lying between its two ends.

use super::host_line::{DASH, LINE_END, LINE_WIDTH, LineState, stretches};
use super::running_marks::{Course, RunningMarks};
use gpui::{
    App, Bounds, Canvas, Div, Hsla, IntoElement, ParentElement as _, PathBuilder, Pixels,
    RenderOnce, Styled as _, Window, canvas, div, fill, outline, point, px, size,
};
use std::time::Duration;

/// The arrowhead: how long it is and how tall.
const HEAD: (f32, f32) = (7., 11.);
/// A stretch of data running along the rope, and the space to the next one.
const PULSE: (f32, f32) = (9., 13.);
/// How long the marks take to move by one step.
const STEP_PERIOD: Duration = Duration::from_millis(620);
/// How much of its color a rope without a session keeps, and one that data runs along.
const IDLE_OPACITY: f32 = 0.7;
const UNDER_DATA_OPACITY: f32 = 0.4;

/// Which end of a rope the connections go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Towards {
    Start,
    End,
}

/// The line of a forward from one of its ends to the other: the shapes of the host line lying
/// down, an arrowhead where the connections go, and marks that run along it while data does.
#[derive(IntoElement)]
pub struct Rope {
    color: Hsla,
    state: LineState,
    towards: Towards,
    carries_data: bool,
}

impl Rope {
    /// A rope that fills the width it is given.
    pub fn new(color: Hsla, state: LineState, towards: Towards) -> Self {
        Self {
            color,
            state,
            towards,
            carries_data: false,
        }
    }

    /// Whether data runs along it right now.
    pub fn carries_data(mut self, carries: bool) -> Self {
        self.carries_data = carries;
        self
    }

    /// What runs along it: dashes while it is being laid, then the data.
    fn marks(&self) -> Option<RunningMarks> {
        let (mark, space) = match self.state {
            LineState::Busy => DASH,
            LineState::Live if self.carries_data => PULSE,
            LineState::Idle | LineState::Down | LineState::Live => return None,
        };
        Some(RunningMarks {
            mark,
            space,
            period: STEP_PERIOD,
            course: match self.towards {
                Towards::End => Course::Right,
                Towards::Start => Course::Left,
            },
        })
    }

    /// Everything but the marks.
    fn at_rest(&self) -> Canvas<()> {
        let (color, state, towards) = (self.color, self.state, self.towards);
        let data = self.carries_data;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let rope = Laid::new(bounds, towards);
                rope.paint_head(state, color, window);
                rope.paint_line(state, data, color, window);
            },
        )
        .size_full()
    }

    /// The place of the marks: the rope up to its head, and a little under it.
    fn along(&self) -> Div {
        let head = px(HEAD.0) - LINE_END;
        let place = div()
            .absolute()
            .top((px(HEAD.1) - LINE_WIDTH) / 2.)
            .h(LINE_WIDTH);
        match self.towards {
            Towards::End => place.left_0().right(head),
            Towards::Start => place.left(head).right_0(),
        }
    }
}

impl RenderOnce for Rope {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let marks = self.marks().map(|marks| marks.paint(self.color));
        div()
            .relative()
            .w_full()
            .h(px(HEAD.1))
            .child(self.at_rest())
            .children(marks.map(|marks| self.along().child(marks)))
    }
}

/// A rope laid into its bounds, measured from the end the connections come from.
struct Laid {
    bounds: Bounds<Pixels>,
    towards: Towards,
    /// Length without the arrowhead.
    length: f32,
}

impl Laid {
    fn new(bounds: Bounds<Pixels>, towards: Towards) -> Self {
        Self {
            bounds,
            towards,
            length: (f32::from(bounds.size.width) - HEAD.0).max(0.),
        }
    }

    /// The stretch from `from` to `to` along the rope, `LINE_WIDTH` thick.
    fn stretch(&self, from: f32, to: f32) -> Bounds<Pixels> {
        let left = match self.towards {
            Towards::End => from,
            Towards::Start => f32::from(self.bounds.size.width) - to,
        };
        let top = (self.bounds.size.height - LINE_WIDTH) / 2.;
        Bounds::new(
            self.bounds.origin + point(px(left), top),
            size(px(to - from), LINE_WIDTH),
        )
    }

    fn paint_line(&self, state: LineState, data: bool, color: Hsla, window: &mut Window) {
        if state == LineState::Idle {
            let edge = color.opacity(IDLE_OPACITY);
            let whole = self.stretch(0., self.length);
            let line = outline(whole, edge, gpui::BorderStyle::Solid).corner_radii(LINE_END);
            return window.paint_quad(line);
        }
        if state == LineState::Live && data {
            let under = color.opacity(UNDER_DATA_OPACITY);
            let whole = self.stretch(0., self.length);
            return window.paint_quad(fill(whole, under).corner_radii(LINE_END));
        }
        // The last stretch runs a little under the head, so its round end does not show.
        let reach = self.length + f32::from(LINE_END);
        for (from, to) in stretches(state, reach) {
            window.paint_quad(fill(self.stretch(from, to), color).corner_radii(LINE_END));
        }
    }

    fn paint_head(&self, state: LineState, color: Hsla, window: &mut Window) {
        let width = f32::from(self.bounds.size.width);
        let (base, tip) = match self.towards {
            Towards::End => (width - HEAD.0, width),
            Towards::Start => (HEAD.0, 0.),
        };
        let middle = f32::from(self.bounds.size.height) / 2.;
        let at = |x: f32, y: f32| self.bounds.origin + point(px(x), px(y));
        let mut head = PathBuilder::fill();
        head.move_to(at(base, middle - HEAD.1 / 2.));
        head.line_to(at(tip, middle));
        head.line_to(at(base, middle + HEAD.1 / 2.));
        head.close();
        let shade = match state {
            LineState::Idle => color.opacity(IDLE_OPACITY),
            LineState::Busy | LineState::Live | LineState::Down => color,
        };
        // Three points always make a path; without one the rope still shows where it leads.
        if let Ok(head) = head.build() {
            window.paint_path(head, shade);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid(towards: Towards) -> Laid {
        let bounds = Bounds::new(point(px(10.), px(0.)), size(px(107.), px(HEAD.1)));
        Laid::new(bounds, towards)
    }

    #[test]
    fn the_line_leaves_room_for_the_head_at_the_end_it_points_to() {
        let there = laid(Towards::End).stretch(0., 100.);
        assert_eq!(there.origin.x, px(10.));
        let back = laid(Towards::Start).stretch(0., 100.);
        assert_eq!(back.origin.x, px(10. + HEAD.0));
        assert_eq!(back.size.width, px(100.));
    }

    #[test]
    fn only_a_starting_forward_and_running_data_move() {
        let marks = |state, data, towards| {
            let rope = Rope::new(gpui::black(), state, towards).carries_data(data);
            rope.marks().map(|marks| (marks.mark, marks.course))
        };
        let (there, back) = (Towards::End, Towards::Start);
        assert_eq!(
            marks(LineState::Busy, false, there),
            Some((DASH.0, Course::Right))
        );
        assert_eq!(
            marks(LineState::Live, true, back),
            Some((PULSE.0, Course::Left))
        );
        assert_eq!(marks(LineState::Live, false, there), None);
        assert_eq!(marks(LineState::Down, true, there), None);
    }
}
