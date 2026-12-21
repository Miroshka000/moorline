//! The moving parts in a window whose clock the test turns.

use super::{soft_scroll, unfold};
use crate::test_support::{draw, init, open};
use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, ScrollDelta,
    ScrollEvent, ScrollHandle, Styled as _, TestAppContext, VisualTestContext, Window, div, point,
    px,
};
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(16);

/// A long list, and a place that opens above it.
struct Page {
    scroll: ScrollHandle,
    open: bool,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let list = div().id("list").h(px(200.)).child(div().h(px(2000.)));
        div()
            .child(unfold("room", self.open.then(|| div().h(px(100.)))))
            .child(soft_scroll(list.debug_selector(|| "list".to_owned())).track(&self.scroll))
    }
}

fn page(cx: &mut TestAppContext) -> (gpui::Entity<Page>, ScrollHandle, &mut VisualTestContext) {
    init(cx);
    cx.update(|cx| cx.set_reduce_motion(false));
    let scroll = ScrollHandle::new();
    let kept = scroll.clone();
    let (view, cx) = open(cx, move |_, _| Page {
        scroll,
        open: false,
    });
    draw(cx);
    (view, kept, cx)
}

/// Lets `time` pass frame by frame; what `watched` was in every frame.
fn watch(
    time: Duration,
    cx: &mut VisualTestContext,
    mut watched: impl FnMut(&mut VisualTestContext) -> Pixels,
) -> Vec<Pixels> {
    let frames = time.as_millis() / FRAME.as_millis();
    (0..frames)
        .map(|_| {
            cx.executor().advance_clock(FRAME);
            draw(cx);
            watched(cx)
        })
        .collect()
}

/// No step of the way is longer than a third of it.
fn is_smooth(way: &[Pixels]) -> bool {
    let whole = (way[way.len() - 1] - way[0]).abs();
    way.windows(2)
        .all(|step| (step[1] - step[0]).abs() <= whole / 3.)
}

#[gpui::test]
fn the_wheel_glides_and_arrives(cx: &mut TestAppContext) {
    let (_view, scroll, cx) = page(cx);
    let notch = |lines: f32| ScrollEvent {
        position: point(px(50.), px(50.)),
        delta: ScrollDelta::Lines(point(0., lines)),
        ..ScrollEvent::default()
    };
    let line = cx.update(|window, _| window.line_height());
    cx.simulate_event(notch(-3.));
    let way = watch(Duration::from_secs(1), cx, |_| scroll.offset().y);
    assert_eq!(way.last(), Some(&(line * -3.)));
    assert!(is_smooth(&way), "{way:?}");
    // Two notches in one go add up; at the top it stops.
    cx.simulate_event(notch(3.));
    cx.simulate_event(notch(3.));
    let way = watch(Duration::from_secs(1), cx, |_| scroll.offset().y);
    assert_eq!(way.last(), Some(&px(0.)));
}

#[gpui::test]
fn somebody_else_who_scrolls_ends_the_glide(cx: &mut TestAppContext) {
    let (_view, scroll, cx) = page(cx);
    cx.simulate_event(ScrollEvent {
        position: point(px(50.), px(50.)),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..ScrollEvent::default()
    });
    watch(FRAME * 3, cx, |_| scroll.offset().y);
    scroll.set_offset(point(px(0.), px(-700.)));
    let way = watch(Duration::from_millis(500), cx, |_| scroll.offset().y);
    assert!(way.iter().all(|at| *at == px(-700.)), "{way:?}");
}

#[gpui::test]
fn a_room_opens_and_closes_without_a_jump(cx: &mut TestAppContext) {
    let (view, _, cx) = page(cx);
    let top = |cx: &mut VisualTestContext| cx.debug_bounds("list").expect("it is drawn").top();
    for (open, end) in [(true, px(100.)), (false, px(0.))] {
        view.update(cx, |page, cx| {
            page.open = open;
            cx.notify();
        });
        let way = watch(Duration::from_secs(1), cx, top);
        assert_eq!(way.last(), Some(&end));
        assert!(is_smooth(&way), "{way:?}");
    }
}
