//! Marks that run along a line for as long as something goes on: a host connects, data passes
//! through a forward. They are a picture gpui moves by itself (see [`super::even_pace`]).

use super::even_pace::PICTURE_FPS;
use super::host_line::LINE_WIDTH;
use gpui::{
    AnyElement, App, Bounds, Canvas, ContentMask, Hsla, IntoElement as _, Pixels, Styled as _,
    TimedTransformation, Transformation, Window, canvas, point, px, svg,
};
use std::time::Duration;

/// Marks on one picture. Longer lines take several pictures, so one fits lines of any length.
const MARKS_IN_PICTURE: f32 = 16.;

/// Which way marks run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Course {
    Down,
    Right,
    Left,
}

/// Marks as thick as the line of a host, with round ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RunningMarks {
    /// Length of a mark and of the space after it.
    pub mark: f32,
    pub space: f32,
    /// How long they take to move by one mark and its space.
    pub period: Duration,
    pub course: Course,
}

impl RunningMarks {
    /// The marks on everything they are put into.
    pub(super) fn paint(self, color: Hsla) -> Canvas<Vec<AnyElement>> {
        canvas(
            move |bounds, window, cx| self.pictures(bounds, color, window, cx),
            |bounds, pictures, window, cx| {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    for mut picture in pictures {
                        picture.paint(window, cx);
                    }
                });
            },
        )
        .size_full()
    }

    fn step(&self) -> f32 {
        self.mark + self.space
    }

    fn picture_length(&self) -> f32 {
        self.step() * MARKS_IN_PICTURE
    }

    /// Where the pictures on a line of this length begin, along the way of the marks. All stand
    /// one step back and run it: the last one is seen from the start, or gpui would not draw it.
    fn places(&self, length: f32) -> impl Iterator<Item = f32> + use<> {
        let (step, picture) = (self.step(), self.picture_length());
        let count = ((length + step) / picture).ceil() as usize;
        (0..count).map(move |index| index as f32 * picture - step)
    }

    fn pictures(
        &self,
        bounds: Bounds<Pixels>,
        color: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let long = px(self.picture_length());
        let data = self.svg();
        let (size, step) = match self.course {
            Course::Down => (gpui::size(LINE_WIDTH, long), point(px(0.), px(self.step()))),
            Course::Right => (gpui::size(long, LINE_WIDTH), point(px(self.step()), px(0.))),
            Course::Left => (
                gpui::size(long, LINE_WIDTH),
                point(px(-self.step()), px(0.)),
            ),
        };
        let run = TimedTransformation::new(self.period)
            .to(Transformation::translate(step))
            .with_max_fps(PICTURE_FPS);
        let length = match self.course {
            Course::Down => bounds.size.height,
            Course::Right | Course::Left => bounds.size.width,
        };
        self.places(f32::from(length))
            .map(|place| {
                let place = px(place);
                let at = match self.course {
                    Course::Down => point(px(0.), place),
                    Course::Right => point(place, px(0.)),
                    Course::Left => point(length - place - long, px(0.)),
                };
                let picture = svg()
                    .data(data.as_bytes())
                    .w(size.width)
                    .h(size.height)
                    .text_color(color)
                    .with_timed_transformation(run);
                let mut picture = picture.into_any_element();
                picture.prepaint_as_root(bounds.origin + at, size.into(), window, cx);
                picture
            })
            .collect()
    }

    /// A dashed line. Round ends make every dash longer by the thickness of the line.
    fn svg(&self) -> String {
        let thick = f32::from(LINE_WIDTH);
        let (half, long) = (thick / 2., self.picture_length());
        let (width, height, way) = match self.course {
            Course::Down => (thick, long, 'V'),
            Course::Right | Course::Left => (long, thick, 'H'),
        };
        let (dash, gap) = (self.mark - thick, self.space + thick);
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><path d="M{half} {half}{way}{long}" fill="none" stroke="#000" stroke-width="{thick}" stroke-linecap="round" stroke-dasharray="{dash} {gap}"/></svg>"##
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks(mark: f32, space: f32) -> RunningMarks {
        RunningMarks {
            mark,
            space,
            period: Duration::from_millis(400),
            course: Course::Down,
        }
    }

    #[test]
    fn pictures_cover_the_line_all_the_way_and_are_all_seen_from_the_start() {
        for (kind, length) in
            [(4., 2.), (10., 6.), (9., 13.)]
                .into_iter()
                .flat_map(|(mark, space)| {
                    [3., 16., 80., 96., 250., 256., 2160.].map(|to| (marks(mark, space), to))
                })
        {
            let places: Vec<f32> = kind.places(length).collect();
            let picture = kind.picture_length();
            assert!(places.windows(2).all(|next| next[1] - next[0] == picture));
            let (first, last) = (places[0], places[places.len() - 1]);
            assert!(
                last < length,
                "gpui draws only what it sees at the start: {length}"
            );
            assert_eq!(
                first + kind.step(),
                0.,
                "the way ends where the line begins"
            );
            assert!(last + picture >= length, "{kind:?} on {length}");
        }
    }

    #[test]
    fn the_picture_is_a_dashed_line_as_thick_as_a_host_line() {
        let svg = marks(10., 6.).svg();
        assert!(svg.contains(r#"width="3" height="256""#), "{svg}");
        assert!(svg.contains(r#"d="M1.5 1.5V256""#), "{svg}");
        assert!(svg.contains(r#"stroke-dasharray="7 9""#), "{svg}");
    }
}
