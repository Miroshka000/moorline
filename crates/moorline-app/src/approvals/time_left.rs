use super::approval_feed::TICK;
use super::{AnswerClock, FeedItem};
use gpui::{
    AnyElement, App, Bounds, ContentMask, Hsla, IntoElement, ParentElement as _, Pixels,
    Styled as _, Window, canvas, div, fill, point, px, size, svg,
};
use gpui_component::ActiveTheme as _;
use moorline_api::agent::ToolClass;
use moorline_ui_panels::look::{at_even_pace, blend, slow_down};
use std::time::Duration;

/// Thickness of the line.
const THICKNESS: Pixels = px(2.);
/// The line of a new card is drawn in this time; then it runs out.
const DRAWN_IN: Duration = Duration::from_millis(700);
/// The line turns to the color of a warning between these seconds left.
const HURRY: (f32, f32) = (10.6, 9.6);
/// The end of the line, a picture. Its right edge lies inside of it, so that it moves by less than
/// a pixel too; it is thicker than the line, which cuts it.
const END: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="4"><path d="M0 0H254.75V4H0z"/></svg>"#;
const END_PICTURE: (Pixels, Pixels) = (px(256.), px(4.));
/// How long the line on the picture is.
const END_LENGTH: Pixels = px(255.);
/// How far the still part of the line reaches under its end.
const OVERLAP: Pixels = px(1.);

/// The line on top of a card, as long as the share of time that is left for the answer.
pub(super) fn time_left(item: &FeedItem, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (calm, hurry) = match item.request.class {
        ToolClass::Dangerous => (theme.danger, theme.danger),
        ToolClass::Read | ToolClass::Write | ToolClass::Exec => (theme.link, theme.warning),
    };
    let clock = item.clock;
    let line = canvas(
        move |bounds, window, cx| {
            let line = RunningOut::new(clock, (calm, hurry), bounds, window, cx);
            let end = line.moving_end(window, cx);
            (line, end)
        },
        |_, (line, end), window, cx| {
            match end {
                Some(end) => line.paint(end, window, cx),
                None => line.paint_still(window),
            }
            if line.changes_shape && !cx.reduce_motion() {
                window.request_animation_frame();
            }
        },
    );
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(THICKNESS)
        .child(line.size_full())
}

/// The line in one frame. It is long and runs out slowly, so its end stands between two pixels
/// where it has to: whole pixels would make it jump.
struct RunningOut {
    /// The place of the whole line, in whole pixels of the screen.
    bounds: Bounds<Pixels>,
    /// How much of the place it fills now, and how much of it runs out in a second.
    length: Pixels,
    pace: Pixels,
    color: Hsla,
    /// It is being drawn or turns its color: every frame paints it anew. Otherwise its end moves
    /// by itself until the seconds are counted next.
    changes_shape: bool,
}

impl RunningOut {
    fn new(
        clock: AnswerClock,
        (calm, hurry): (Hsla, Hsla),
        place: Bounds<Pixels>,
        window: &Window,
        cx: &App,
    ) -> Self {
        let now = cx.background_executor().now();
        let drawn = if cx.reduce_motion() {
            1.
        } else {
            slow_down(clock.age(now).as_secs_f32() / DRAWN_IN.as_secs_f32())
        };
        let left = clock.left(now).as_secs_f32();
        let turns = calm != hurry && left > HURRY.1 && left < HURRY.0 + TICK.as_secs_f32();
        Self {
            bounds: window.pixel_snap_bounds(Bounds::new(
                place.origin,
                size(place.size.width, window.pixel_snap(THICKNESS)),
            )),
            length: place.size.width * (clock.share_left(now) * drawn),
            pace: place.size.width * clock.pace(),
            color: blend(calm, hurry, (HURRY.0 - left) / (HURRY.0 - HURRY.1)),
            changes_shape: drawn < 1. || turns,
        }
    }

    /// Where the line ends now, from its left: the last whole pixel, and the rest.
    fn end(&self, window: &Window) -> (Pixels, Pixels) {
        let pixel = 1. / window.scale_factor();
        let whole = px((f32::from(self.length) / pixel).floor() * pixel);
        (whole, self.length - whole)
    }

    /// The end as a picture on its way to the left; `None` while the line is painted anew in
    /// every frame.
    fn moving_end(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        if self.changes_shape || self.length <= px(0.) {
            return None;
        }
        let (whole, rest) = self.end(window);
        let pace = point(-f32::from(self.pace), 0.);
        let way = at_even_pace(point(rest, px(0.)), pace, cx)?;
        let mut end = svg()
            .data(END)
            .w(END_PICTURE.0)
            .h(END_PICTURE.1)
            .text_color(self.color)
            .with_timed_transformation(way)
            .into_any_element();
        let at = self.bounds.origin + point(whole - END_LENGTH, px(0.));
        let room = size(END_PICTURE.0, END_PICTURE.1);
        end.prepaint_as_root(at, room.into(), window, cx);
        Some(end)
    }

    /// The part that stands still, up to the end, and the end over it.
    fn paint(&self, mut end: AnyElement, window: &mut Window, cx: &mut App) {
        let (whole, _) = self.end(window);
        self.paint_stretch(whole - END_LENGTH + OVERLAP, window);
        let line = ContentMask {
            bounds: self.bounds,
        };
        window.with_content_mask(Some(line), |window| end.paint(window, cx));
    }

    /// The whole line as it is now. gpui paints whole pixels: the last one is as strong as the
    /// part of it the line covers.
    fn paint_still(&self, window: &mut Window) {
        let (whole, rest) = self.end(window);
        self.paint_stretch(whole, window);
        let pixel = px(1. / window.scale_factor());
        let last = Bounds::new(
            self.bounds.origin + point(whole, px(0.)),
            size(pixel, self.bounds.size.height),
        );
        window.paint_quad(fill(last, self.color.opacity(rest / pixel)));
    }

    fn paint_stretch(&self, length: Pixels, window: &mut Window) {
        let stretch = size(length.max(px(0.)), self.bounds.size.height);
        window.paint_quad(fill(Bounds::new(self.bounds.origin, stretch), self.color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::test_requests::request;
    use gpui::{Context, Render, TestAppContext, VisualTestContext};

    /// A window with the line of one card.
    struct Card(FeedItem);

    impl Render for Card {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(time_left(&self.0, cx))
        }
    }

    /// Lets the seconds pass and draws a frame; whether the line asks for the next one too.
    fn wants_every_frame(seconds: u64, cx: &mut VisualTestContext) -> bool {
        cx.executor().advance_clock(Duration::from_secs(seconds));
        // Those it asked for before come first.
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx) > 0
        })
    }

    #[gpui::test]
    fn the_window_is_drawn_for_a_line_only_when_it_changes_its_shape(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            moorline_ui_panels::init(cx);
        });
        let (_, cx) = cx.add_window_view(|_, cx| Card(FeedItem::new(request("ls", true), cx)));
        assert!(wants_every_frame(0, cx), "a new line is being drawn");
        assert!(!wants_every_frame(5, cx), "its end moves by itself");
        assert!(
            wants_every_frame(29, cx),
            "eleven seconds left: its color turns"
        );
        assert!(!wants_every_frame(3, cx), "and runs out");
    }
}
