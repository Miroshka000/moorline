//! More tabs than the strip has room for, on `FakeCore`: the wheel turns the strip right over the
//! tabs, the open tab is always in sight, and a list has all of them.

use super::left_column::open_workspace;
use super::*;
use gpui::{ScrollDelta, ScrollEvent, point, px, size};

/// Pages and hosts to open one after another, by the selectors of the column.
const OPENED: [&str; 9] = [
    "section-sftp",
    "section-keys",
    "section-forwards",
    "section-snippets",
    "section-known-hosts",
    "section-journal",
    "sidebar-host-web-1",
    "sidebar-host-web-2",
    "sidebar-host-db-1",
];

fn open_index(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<usize> {
    cx.read(|cx| workspace.read(cx).tabs().active_index())
}

/// Where the first and the last tab end: their "×" stand there.
fn ends(cx: &mut VisualTestContext) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let first = bounds(cx, "tab-close-0").expect("the first tab");
    let last = bounds(cx, "tab-close-8").expect("the last tab");
    (first, last)
}

#[gpui::test]
fn the_wheel_and_a_list_reach_tabs_that_do_not_fit(cx: &mut TestAppContext) {
    let (app, workspace, cx) = open_workspace(cx);
    let _entered = app.runtime.enter();
    cx.simulate_resize(size(px(1500.), px(800.)));
    for (count, selector) in OPENED.into_iter().enumerate() {
        assert!(click(cx, selector), "{selector} is in the column");
        assert!(settle(cx, |cx| open_index(&workspace, cx) == Some(count)));
    }
    assert_eq!(bounds(cx, "tabs-more"), None, "the strip has room for nine");

    cx.simulate_resize(size(px(860.), px(600.)));
    let more = bounds(cx, "tabs-more").expect("there are too many of them now");
    let (first, last) = ends(cx);
    assert!(last.right() <= more.left(), "the open tab is in sight");
    assert!(first.right() < px(248.), "the first one is under the plate");

    let over_a_tab = ScrollEvent {
        position: point(last.left() - px(120.), last.center().y),
        delta: ScrollDelta::Lines(point(0., 40.)),
        ..ScrollEvent::default()
    };
    cx.simulate_event(over_a_tab);
    let (first, _) = ends(cx);
    assert!(first.left() > px(248.), "the wheel turned the strip back");

    assert!(click(cx, "tabs-more"));
    cx.simulate_keystrokes("down enter");
    assert!(settle(cx, |cx| open_index(&workspace, cx) == Some(0)));
}
